//! Partitioned trilingual (TR / EN / AR) passage retrieval for V2 (`03 §5`).
//!
//! Replaces single-language global `OnceLock` state with explicit edition- and
//! locale-partitioned indexes keyed by `(edition_id, locale, norm_version)`.
//!
//! Guarantees:
//!   - Quoted phrases are verified strictly against verbatim edition text
//!     (no silent loosening on mismatch -> `no_passage`).
//!   - Enforces search bounds: max 512 bytes, max 32 terms, max 5 returned hits.
//!   - Never produces a doctrinal claim (`PassageSearch` only).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use crate::TakhrijEngine;

use super::bundle::QuestionBundle;
use super::contract::{Locale, ReasonV2, TranslationLocale};
use super::v2_ir::{RetrievalStage, RetrievalTrace};
use super::v2_references::SourceRefV2;

pub const QURAN_AR_EDITION: &str = "quran.ar.tanzil.1.1";
pub const QURAN_TR_EDITION: &str = "quran.tr.yazir.1";
pub const QURAN_EN_EDITION: &str = "quran.en.pickthall.1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchScopeV2 {
    Any,
    Quran,
    Hadith,
    Bukhari,
    Muslim,
    Nawawi,
}

impl SearchScopeV2 {
    fn allows_quran(self) -> bool {
        matches!(self, Self::Any | Self::Quran)
    }
    fn allows_hadith(self) -> bool {
        !matches!(self, Self::Quran)
    }
    fn matches_hadith_collection(self, coll: &str) -> bool {
        match self {
            Self::Any | Self::Hadith => true,
            Self::Bukhari => coll == "bukhari",
            Self::Muslim => coll == "muslim",
            Self::Nawawi => coll == "nawawi40",
            Self::Quran => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct PartitionKey {
    edition_id: &'static str,
    locale: Locale,
    norm_version: u8,
}

struct VerseEntry {
    surah: u16,
    ayah: u16,
    /// Lowercased exact-spelling tokens (preserving Turkish ı/i/ş/ç/ğ/ö/ü/â/î/û and Arabic letters)
    tokens: Vec<String>,
    /// Case-folded exact text for strict quoted substring verification (NO circumflex collapsing!)
    folded_text: String,
    /// Diacritic-stripped Arabic text (ONLY used for unvocalized Arabic quotes; never conflates ة/ه or ى/ي)
    unvocalized_ar: String,
}

struct PartitionIndex {
    entries: Vec<VerseEntry>,
    postings: BTreeMap<String, Vec<usize>>,
    stem_postings: BTreeMap<String, Vec<usize>>,
    feature_postings: BTreeMap<&'static str, Vec<usize>>,
}

struct HadithIndex {
    /// Conservative unvocalized Arabic token -> sorted hadith indices into `engine.corpus.hadiths`
    postings: BTreeMap<String, Vec<u32>>,
}

struct PartitionedIndexes {
    partitions: BTreeMap<PartitionKey, PartitionIndex>,
    hadith_ar: HadithIndex,
}

/// Exact Turkish Unicode case-folding (`İ` -> `i`, `I` -> `ı`) WITHOUT collapsing
/// `ş`/`s`, `ç`/`c`, or circumflexes `â`/`î`/`û` (`P1-2` strict literal quote guarantee!).
pub fn fold_turkish_exact(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            'İ' => out.push('i'),
            'I' => out.push('ı'),
            'Â' => out.push('â'),
            'Î' => out.push('î'),
            'Û' => out.push('û'),
            _ => {
                for lc in c.to_lowercase() {
                    if lc != '\u{0307}' {
                        out.push(lc);
                    }
                }
            }
        }
    }
    out
}

/// Loose Turkish folding ONLY for unquoted descriptive/stem recall (never for quoted exact search).
fn fold_turkish_loose(s: &str) -> String {
    crate::normalize::normalize_latin(s)
}

fn tr_negative_verb_stem(folded_loose: &str) -> Option<String> {
    let w = folded_loose;
    if w.len() < 4 {
        return None;
    }
    // Check explicit negative suffixes (`-mayın`, `-mamak`, `-maz`, etc.) first
    for suf in [
        "mamak",
        "memek",
        "mamayi",
        "memeyi",
        "mamasi",
        "memesi",
        "mamasini",
        "memesini",
        "mayiniz",
        "meyiniz",
        "mayacagiz",
        "meyecegiz",
        "mayacak",
        "meyecek",
        "mayacagi",
        "meyecegi",
        "masinlar",
        "mesinlar",
        "mayin",
        "meyin",
        "mayip",
        "meyip",
        "masin",
        "mesin",
        "mayan",
        "meyen",
        "madik",
        "medik",
        "madi",
        "medi",
        "miyordu",
        "muyordu",
        "miyor",
        "muyor",
    ] {
        if let Some(root) = w.strip_suffix(suf) {
            if root.len() >= 2 {
                let neg_vowel = if suf.contains('e') { "me" } else { "ma" };
                let full = format!("{root}{neg_vowel}");
                let p: String = full.chars().take(6).collect();
                return Some(format!("!v:{p}"));
            }
        }
    }
    if w.contains("mama") || w.contains("meme") {
        let p: String = w.chars().take(6).collect();
        return Some(format!("!v:{p}"));
    }
    if (w.ends_with("maz") || w.ends_with("mez"))
        && !matches!(w, "namaz" | "beyaz" | "avaz" | "enaz")
    {
        let root = &w[..w.len() - 1];
        let p: String = root.chars().take(6).collect();
        return Some(format!("!v:{p}"));
    }
    // Bare 2sg negative imperative (`deme`, `yazma`, `etme`, `kesme`, `tanima`, `tutma`)
    if (w.ends_with("ma") || w.ends_with("me"))
        && !matches!(
            w,
            "amma"
                | "ama"
                | "zorlama"
                | "hurma"
                | "elma"
                | "asma"
                | "kelime"
                | "hikme"
                | "rahmet"
                | "dogma"
                | "sonra"
        )
        && w.len() >= 4
    {
        let p: String = w.chars().take(6).collect();
        return Some(format!("!v:{p}"));
    }
    None
}

/// Strips Arabic definite article and single-letter proclitics (`و`, `ف`, `ب`, `ل`, `ك`)
/// plus `ل+ال -> لل`, returning candidate stems for feature & recall matching.
fn arabic_clitic_stems(unvoc_word: &str) -> Vec<String> {
    let mut out = Vec::with_capacity(4);
    out.push(unvoc_word.to_string());
    if let Some(rest) = unvoc_word.strip_prefix("لل") {
        if rest.chars().count() >= 3 {
            out.push(rest.to_string());
        }
    }
    if let Some(rest) = unvoc_word.strip_prefix("ال") {
        if rest.chars().count() >= 3 {
            out.push(rest.to_string());
        }
    }
    for p in ["و", "ف", "ب", "ل", "ك"] {
        if let Some(after_p) = unvoc_word.strip_prefix(p) {
            if let Some(after_al) = after_p.strip_prefix("ال") {
                if after_al.chars().count() >= 3 {
                    out.push(after_al.to_string());
                }
            }
            if after_p.chars().count() >= 3 {
                out.push(after_p.to_string());
            }
        }
    }
    out
}

fn stem_for_recall(tok: &str, locale: Locale) -> String {
    match locale {
        Locale::Tr => {
            let s = fold_turkish_loose(tok);
            // Preserve Turkish privative polarity (`-sız/-siz/-suz/-süz`, e.g. `hayirsiz` != `hayirli`)
            // so 5-char truncation NEVER collapses an antonym onto its positive stem!
            if s.len() > 5 && (s[3..].contains("siz") || s[3..].contains("suz")) {
                let prefix: String = s.chars().take(5).collect();
                return format!("!{prefix}");
            }
            // Preserve Turkish verbal negation polarity (`yazmayin` != `yazma...`/`yazmak`)
            if let Some(neg) = tr_negative_verb_stem(&s) {
                return neg;
            }
            // Fold trailing Turkish consonant voicing alternation (`ümid` <-> `ümit`)
            let devoiced = if let Some(b) = s.strip_suffix('d').filter(|r| r.len() >= 3) {
                format!("{b}t")
            } else {
                s
            };
            let chars: Vec<char> = devoiced.chars().collect();
            if chars.len() > 5 {
                chars[..5].iter().collect()
            } else {
                devoiced
            }
        }
        Locale::En => {
            let s = fold_english_exact(tok);
            for suf in ["ing", "ed", "es", "s"] {
                if let Some(st) = s.strip_suffix(suf) {
                    if st.len() >= 4 {
                        return st.to_string();
                    }
                }
            }
            s
        }
        Locale::Ar => {
            let s = strip_arabic_diacritics_conservative(tok);
            // Choose shortest valid proclitic-stripped stem (preserving >= 3 chars)
            arabic_clitic_stems(&s)
                .into_iter()
                .min_by_key(|cand| cand.chars().count())
                .unwrap_or(s)
        }
    }
}

pub fn fold_english_exact(s: &str) -> String {
    s.to_lowercase()
}

/// Strips Arabic tashkeel/harakat, Quranic annotation marks, and tatweel while
/// strictly preserving `ة` vs `ه` and `ى` vs `ي` (`03 §2`).
pub fn strip_arabic_diacritics_conservative(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\u{0610}'..='\u{061A}'
            | '\u{0640}' // tatweel
            | '\u{064B}'..='\u{065F}'
            | '\u{0670}'
            | '\u{06D6}'..='\u{06ED}' => continue,
            'ٱ' | 'أ' | 'إ' | 'آ' => out.push('ا'),
            _ => out.push(c),
        }
    }
    out
}

/// Strips Arabic tashkeel/harakat/tatweel while PRESERVING explicit hamza forms (`أ`, `إ`, `آ`)
/// so a quoted Arabic phrase with explicit hamza (e.g. `«ألحمد لله»`) never silently matches bare `ا`.
fn strip_arabic_harakat_keep_hamza(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\u{0610}'..='\u{061A}'
            | '\u{0640}'
            | '\u{064B}'..='\u{065F}'
            | '\u{0670}'
            | '\u{06D6}'..='\u{06ED}' => continue,
            'ٱ' => out.push('ا'),
            _ => out.push(c),
        }
    }
    out
}

fn has_arabic_hamza(s: &str) -> bool {
    s.chars().any(|c| matches!(c, 'أ' | 'إ' | 'آ'))
}

fn has_arabic_diacritics(s: &str) -> bool {
    s.chars().any(|c| {
        matches!(
            c,
            '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{06D6}'..='\u{06ED}' | 'ٱ'
        )
    })
}

fn tokenize_locale(s: &str, locale: Locale) -> Vec<String> {
    let folded = match locale {
        Locale::Tr => fold_turkish_exact(s),
        Locale::En => fold_english_exact(s),
        Locale::Ar => strip_arabic_diacritics_conservative(s),
    };
    let mut tokens = Vec::new();
    let mut cur = String::new();
    for c in folded.chars() {
        if c.is_alphanumeric() {
            cur.push(c);
        } else if !cur.is_empty() {
            tokens.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

fn build_partition(engine: &TakhrijEngine, locale: Locale) -> PartitionIndex {
    let mut entries = Vec::with_capacity(engine.corpus.verses.len());
    let mut postings: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    let mut stem_postings: BTreeMap<String, Vec<usize>> = BTreeMap::new();

    let mut feature_postings: BTreeMap<&'static str, Vec<usize>> = BTreeMap::new();

    for (idx, iv) in engine.corpus.verses.iter().enumerate() {
        let v = &iv.verse;
        let raw_text = match locale {
            Locale::Tr => v.text_tr.as_str(),
            Locale::En => v.text_en.as_str(),
            Locale::Ar => v.text_ar.as_str(),
        };
        let folded_text = match locale {
            Locale::Tr => fold_turkish_exact(raw_text),
            Locale::En => fold_english_exact(raw_text),
            Locale::Ar => raw_text.to_string(),
        };
        let unvocalized_ar = if locale == Locale::Ar {
            strip_arabic_diacritics_conservative(raw_text)
        } else {
            String::new()
        };
        let tokens = tokenize_locale(raw_text, locale);
        let (feats, _) = extract_descriptive_features(&tokens, locale, false);
        for &f in feats
            .actions
            .iter()
            .chain(feats.objects.iter())
            .chain(feats.conditions.iter())
        {
            feature_postings.entry(f).or_default().push(idx);
        }
        let mut seen = BTreeSet::new();
        let mut seen_stems = BTreeSet::new();
        for tok in &tokens {
            if seen.insert(tok.clone()) {
                postings.entry(tok.clone()).or_default().push(idx);
            }
            let st = stem_for_recall(tok, locale);
            if st.chars().count() >= 3 && seen_stems.insert(st.clone()) {
                stem_postings.entry(st).or_default().push(idx);
            }
        }
        entries.push(VerseEntry {
            surah: v.surah,
            ayah: v.ayah,
            tokens,
            folded_text,
            unvocalized_ar,
        });
    }

    PartitionIndex {
        entries,
        postings,
        stem_postings,
        feature_postings,
    }
}

fn build_hadith_index(engine: &TakhrijEngine) -> HadithIndex {
    let mut postings: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    for (idx, h) in engine.corpus.hadiths.iter().enumerate() {
        let tokens = tokenize_locale(&h.text_ar, Locale::Ar);
        let mut seen = BTreeSet::new();
        for tok in tokens {
            if seen.insert(tok.clone()) {
                postings.entry(tok).or_default().push(idx as u32);
            }
        }
    }
    HadithIndex { postings }
}

fn partitioned_indexes(engine: &TakhrijEngine) -> &'static PartitionedIndexes {
    static INDEXES: OnceLock<PartitionedIndexes> = OnceLock::new();
    INDEXES.get_or_init(|| {
        let mut partitions = BTreeMap::new();
        for (edition_id, locale) in [
            (QURAN_AR_EDITION, Locale::Ar),
            (QURAN_TR_EDITION, Locale::Tr),
            (QURAN_EN_EDITION, Locale::En),
        ] {
            partitions.insert(
                PartitionKey {
                    edition_id,
                    locale,
                    norm_version: 2,
                },
                build_partition(engine, locale),
            );
        }
        let hadith_ar = build_hadith_index(engine);
        PartitionedIndexes {
            partitions,
            hadith_ar,
        }
    })
}

/// Extracted explicit passage-search request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchQueryV2 {
    pub raw_phrase: String,
    pub exact_quote: bool,
    pub search_locale: Locale,
    pub scope: SearchScopeV2,
}

/// Distinguishes literal exact matches from diacritic-normalized Arabic matches and keyword/descriptive recall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchMatchKind {
    ExactLiteral,
    NormalizedArabic,
    KeywordOrDescriptive,
}

/// Result of running a V2 passage search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchHitsV2 {
    pub sources: Vec<SourceRefV2>,
    /// If the match occurred in a translation edition, surface that translation explicitly (`04 §2.2`).
    pub matched_translation: Option<TranslationLocale>,
    pub match_kind: SearchMatchKind,
    pub retrieval_trace: RetrievalTrace,
}

/// Detects an explicit quoted or keyword search intent in TR, EN, or AR.
/// Returns `Ok(Some(query))` if explicit search, `Ok(None)` if not a search query,
/// or `Err(ReasonV2)` on unmatched quotes or violated search bounds.
pub fn extract_search_query(
    raw: &str,
    input_locale: Locale,
) -> Result<Option<SearchQueryV2>, ReasonV2> {
    let quote_chars = ['"', '“', '”', '«', '»'];
    if raw.chars().any(|c| quote_chars.contains(&c)) {
        // Normalize quotation delimiters to inspect balanced single quoted span
        let mut open_idx = None;
        let mut close_idx = None;
        let mut count = 0usize;
        for (byte_idx, ch) in raw.char_indices() {
            if quote_chars.contains(&ch) {
                count += 1;
                if count == 1 {
                    open_idx = Some(byte_idx + ch.len_utf8());
                } else if count == 2 {
                    close_idx = Some(byte_idx);
                }
            }
        }
        if count != 2 {
            return Err(ReasonV2::Unsupported);
        }
        let phrase = raw[open_idx.unwrap()..close_idx.unwrap()].trim();
        if phrase.is_empty() {
            return Err(ReasonV2::Unsupported);
        }
        if phrase.len() > 512 || phrase.split_whitespace().count() > 32 {
            return Err(ReasonV2::TooLong);
        }

        let before =
            &raw[..open_idx.unwrap() - raw[..open_idx.unwrap()].chars().last().unwrap().len_utf8()];
        let after = &raw
            [close_idx.unwrap() + raw[close_idx.unwrap()..].chars().next().unwrap().len_utf8()..];
        let frame = format!("{before} {after}");
        let Some(scope) = parse_quote_search_frame(&frame, input_locale) else {
            // Contains extra non-search prose/judgment around the quote!
            return Ok(None);
        };

        // Select the search partition matching the quote's script (Arabic quote in any locale -> Arabic Tanzil/Hadith)
        let search_locale = if phrase.chars().any(|c| matches!(c, '\u{0600}'..='\u{06FF}')) {
            Locale::Ar
        } else {
            input_locale
        };
        return Ok(Some(SearchQueryV2 {
            raw_phrase: phrase.to_string(),
            exact_quote: true,
            search_locale,
            scope,
        }));
    }

    // Explicit unquoted search prefix (ALWAYS longest / most-specific prefix first!)
    let trimmed = raw.trim().trim_end_matches(['?', '؟', '.', '!']).trim();
    match input_locale {
        Locale::Tr => {
            let low = fold_turkish_exact(trimmed);
            for (prefix, scope) in [
                ("mealde ara ", SearchScopeV2::Quran),
                ("hadis ara ", SearchScopeV2::Hadith),
                ("ayet ara ", SearchScopeV2::Quran),
                ("ara ", SearchScopeV2::Quran),
            ] {
                if let Some(rest) = low.strip_prefix(prefix) {
                    let term = rest.trim();
                    if term.is_empty() {
                        return Err(ReasonV2::Unsupported);
                    }
                    if term.len() > 512 || term.split_whitespace().count() > 32 {
                        return Err(ReasonV2::TooLong);
                    }
                    let search_locale =
                        if term.chars().any(|c| matches!(c, '\u{0600}'..='\u{06FF}')) {
                            Locale::Ar
                        } else {
                            Locale::Tr
                        };
                    return Ok(Some(SearchQueryV2 {
                        raw_phrase: term.to_string(),
                        exact_quote: false,
                        search_locale,
                        scope,
                    }));
                }
            }
        }
        Locale::En => {
            let low = fold_english_exact(trimmed);
            for (prefix, scope) in [
                ("find verse containing ", SearchScopeV2::Quran),
                ("search hadith ", SearchScopeV2::Hadith),
                ("search verse ", SearchScopeV2::Quran),
                ("search ", SearchScopeV2::Quran),
            ] {
                if let Some(rest) = low.strip_prefix(prefix) {
                    let term = rest.trim();
                    if term.is_empty() {
                        return Err(ReasonV2::Unsupported);
                    }
                    if term.len() > 512 || term.split_whitespace().count() > 32 {
                        return Err(ReasonV2::TooLong);
                    }
                    let search_locale =
                        if term.chars().any(|c| matches!(c, '\u{0600}'..='\u{06FF}')) {
                            Locale::Ar
                        } else {
                            Locale::En
                        };
                    return Ok(Some(SearchQueryV2 {
                        raw_phrase: term.to_string(),
                        exact_quote: false,
                        search_locale,
                        scope,
                    }));
                }
            }
        }
        Locale::Ar => {
            for (prefix, scope) in [
                ("ابحث في القرآن عن ", SearchScopeV2::Quran),
                ("ابحث في الحديث عن ", SearchScopeV2::Hadith),
                ("ابحث عن ", SearchScopeV2::Any),
            ] {
                if let Some(rest) = trimmed.strip_prefix(prefix) {
                    let term = rest.trim();
                    if term.is_empty() {
                        return Err(ReasonV2::Unsupported);
                    }
                    if term.len() > 512 || term.split_whitespace().count() > 32 {
                        return Err(ReasonV2::TooLong);
                    }
                    return Ok(Some(SearchQueryV2 {
                        raw_phrase: term.to_string(),
                        exact_quote: false,
                        search_locale: Locale::Ar,
                        scope,
                    }));
                }
            }
        }
    }

    Ok(None)
}

fn parse_quote_search_frame(frame: &str, locale: Locale) -> Option<SearchScopeV2> {
    let trimmed = frame
        .trim()
        .trim_matches(|c: char| matches!(c, '?' | '؟' | '.' | '!' | ',' | '،'));
    if trimmed.is_empty() {
        return Some(SearchScopeV2::Any);
    }
    let mut wants_quran = false;
    let mut wants_hadith = false;
    let mut coll_scope: Option<SearchScopeV2> = None;

    let ok = match locale {
        Locale::Tr => {
            let lat = crate::normalize::normalize_latin(trimmed);
            if lat.split_whitespace().any(|w| {
                matches!(
                    w,
                    "haram"
                        | "helal"
                        | "gunah"
                        | "farz"
                        | "caiz"
                        | "benim"
                        | "bana"
                        | "kanitlar"
                        | "degil"
                )
            }) {
                return None;
            }
            lat.split_whitespace().all(|w| {
                if matches!(
                    w,
                    "kuranda"
                        | "mealde"
                        | "ayette"
                        | "ayetlerde"
                        | "ayet"
                        | "surede"
                        | "ayeti"
                        | "surenin"
                ) {
                    wants_quran = true;
                } else if matches!(w, "hadis" | "hadiste" | "hadisi" | "hadislerde") {
                    wants_hadith = true;
                } else if matches!(w, "buhari" | "buharide") {
                    wants_hadith = true;
                    coll_scope = Some(SearchScopeV2::Bukhari);
                } else if matches!(w, "muslim" | "muslimde") {
                    wants_hadith = true;
                    coll_scope = Some(SearchScopeV2::Muslim);
                } else if matches!(w, "nevevi" | "nevevide") {
                    wants_hadith = true;
                    coll_scope = Some(SearchScopeV2::Nawawi);
                }
                matches!(
                    w,
                    "kuranda"
                        | "mealde"
                        | "hangi"
                        | "ayette"
                        | "ayetlerde"
                        | "ayet"
                        | "surede"
                        | "hadis"
                        | "hadiste"
                        | "hadisi"
                        | "hadislerde"
                        | "ayettir"
                        | "hadistir"
                        | "buhari"
                        | "buharide"
                        | "muslim"
                        | "muslimde"
                        | "nevevi"
                        | "nevevide"
                        | "nerede"
                        | "geciyor"
                        | "gecer"
                        | "geciyormu"
                        | "mu"
                        | "mi"
                        | "tam"
                        | "olarak"
                        | "kelimesi"
                        | "sozcugu"
                        | "ifadesi"
                        | "sozu"
                        | "ara"
                        | "bul"
                        | "goster"
                        | "ayeti"
                        | "surenin"
                        | "lutfen"
                )
            })
        }
        Locale::En => {
            let low = fold_english_exact(trimmed);
            let words: Vec<&str> = low
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .collect();
            if words.iter().any(|w| {
                matches!(
                    *w,
                    "forbidden"
                        | "prohibited"
                        | "sin"
                        | "obligatory"
                        | "prove"
                        | "must"
                        | "my"
                        | "not"
                )
            }) {
                return None;
            }
            words.iter().all(|w| {
                if matches!(*w, "verse" | "verses" | "ayah" | "surah" | "quran") {
                    wants_quran = true;
                } else if matches!(*w, "hadith" | "hadiths") {
                    wants_hadith = true;
                } else if *w == "bukhari" {
                    wants_hadith = true;
                    coll_scope = Some(SearchScopeV2::Bukhari);
                } else if *w == "muslim" {
                    wants_hadith = true;
                    coll_scope = Some(SearchScopeV2::Muslim);
                } else if *w == "nawawi" {
                    wants_hadith = true;
                    coll_scope = Some(SearchScopeV2::Nawawi);
                }
                matches!(
                    *w,
                    "which"
                        | "what"
                        | "where"
                        | "verse"
                        | "verses"
                        | "ayah"
                        | "surah"
                        | "quran"
                        | "hadith"
                        | "hadiths"
                        | "bukhari"
                        | "muslim"
                        | "nawawi"
                        | "contains"
                        | "contain"
                        | "has"
                        | "have"
                        | "exact"
                        | "exactly"
                        | "literally"
                        | "the"
                        | "phrase"
                        | "words"
                        | "word"
                        | "appears"
                        | "appear"
                        | "in"
                        | "is"
                        | "does"
                        | "find"
                        | "search"
                        | "for"
                        | "please"
                )
            })
        }
        Locale::Ar => {
            let ar = strip_arabic_diacritics_conservative(trimmed);
            let words: Vec<&str> = ar
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .collect();
            if words.iter().any(|w| {
                matches!(
                    *w,
                    "حرام" | "اثم" | "فرض" | "تثبت" | "اثبات" | "مرضي" | "ليست" | "ليس"
                )
            }) {
                return None;
            }
            words.iter().all(|w| {
                if matches!(*w, "اية" | "ايات" | "سورة" | "القران") {
                    wants_quran = true;
                } else if matches!(*w, "حديث" | "الحديث" | "احاديث") {
                    wants_hadith = true;
                } else if matches!(*w, "البخاري" | "بخاري") {
                    wants_hadith = true;
                    coll_scope = Some(SearchScopeV2::Bukhari);
                } else if *w == "مسلم" {
                    wants_hadith = true;
                    coll_scope = Some(SearchScopeV2::Muslim);
                } else if matches!(*w, "النووي" | "النووية") {
                    wants_hadith = true;
                    coll_scope = Some(SearchScopeV2::Nawawi);
                }
                matches!(
                    *w,
                    "في" | "اي"
                        | "اية"
                        | "ايات"
                        | "سورة"
                        | "القران"
                        | "حديث"
                        | "الحديث"
                        | "احاديث"
                        | "البخاري"
                        | "بخاري"
                        | "صحيح"
                        | "مسلم"
                        | "النووي"
                        | "النووية"
                        | "ورد"
                        | "وردت"
                        | "جاء"
                        | "جاءت"
                        | "ذكر"
                        | "ذكرت"
                        | "حرفيا"
                        | "نصا"
                        | "اين"
                        | "توجد"
                        | "يوجد"
                        | "عبارة"
                        | "كلمة"
                        | "قوله"
                        | "ابحث"
                        | "عن"
                )
            })
        }
    };
    if !ok {
        return None;
    }
    if wants_quran && wants_hadith {
        return None;
    }
    if let Some(cs) = coll_scope {
        return Some(cs);
    }
    if wants_hadith {
        return Some(SearchScopeV2::Hadith);
    }
    if wants_quran {
        return Some(SearchScopeV2::Quran);
    }
    Some(SearchScopeV2::Any)
}

fn hadith_record_to_ref(rec: &crate::types::SahihHadith) -> SourceRefV2 {
    if rec.collection == "muslim" && !rec.arabic_number.is_empty() {
        SourceRefV2::Hadith {
            collection: rec.collection.clone(),
            scheme: "arabic",
            number: rec.arabic_number.clone(),
        }
    } else {
        SourceRefV2::Hadith {
            collection: rec.collection.clone(),
            scheme: "seq",
            number: rec.hadith_number.clone(),
        }
    }
}

fn collection_rank(coll: &str) -> u8 {
    match coll {
        "bukhari" => 0,
        "muslim" => 1,
        "nawawi40" => 2,
        _ => 3,
    }
}

/// Executes a V2 passage search strictly within the selected `(edition_id, locale, norm_version)` partition(s).
pub fn run_search_v2(engine: &TakhrijEngine, q: &SearchQueryV2) -> Result<SearchHitsV2, ReasonV2> {
    let edition_id = match q.search_locale {
        Locale::Ar => QURAN_AR_EDITION,
        Locale::Tr => QURAN_TR_EDITION,
        Locale::En => QURAN_EN_EDITION,
    };
    let all_idx = partitioned_indexes(engine);
    let q_tokens = tokenize_locale(&q.raw_phrase, q.search_locale);
    if q_tokens.is_empty() {
        return Err(ReasonV2::Unsupported);
    }
    if q_tokens.len() > 32 {
        return Err(ReasonV2::TooLong);
    }

    let q_folded = match q.search_locale {
        Locale::Tr => fold_turkish_exact(&q.raw_phrase),
        Locale::En => fold_english_exact(&q.raw_phrase),
        Locale::Ar => q.raw_phrase.clone(),
    };
    let q_ar_vocalized = q.search_locale == Locale::Ar && has_arabic_diacritics(&q.raw_phrase);
    let q_ar_has_hamza = q.search_locale == Locale::Ar && has_arabic_hamza(&q.raw_phrase);
    let q_ar_keep_hamza = if q.search_locale == Locale::Ar {
        strip_arabic_harakat_keep_hamza(&q.raw_phrase)
    } else {
        String::new()
    };
    let q_ar_unvoc = if q.search_locale == Locale::Ar {
        strip_arabic_diacritics_conservative(&q.raw_phrase)
    } else {
        String::new()
    };

    // 1. Search Quran partition when allowed by scope
    let mut quran_scored: Vec<(u8, u8, usize, u16, u16)> = Vec::new();
    if q.scope.allows_quran() {
        let key = PartitionKey {
            edition_id,
            locale: q.search_locale,
            norm_version: 2,
        };
        if let Some(part) = all_idx.partitions.get(&key) {
            let mut lists: Vec<&Vec<usize>> = Vec::with_capacity(q_tokens.len());
            let mut all_found = true;
            for tok in &q_tokens {
                if let Some(p) = part.postings.get(tok) {
                    lists.push(p);
                } else {
                    all_found = false;
                    break;
                }
            }
            if all_found && !lists.is_empty() {
                lists.sort_by_key(|l| l.len());
                for &doc_idx in lists[0] {
                    let entry = &part.entries[doc_idx];
                    if q.exact_quote {
                        let exact_ok = match q.search_locale {
                            Locale::Tr | Locale::En => {
                                entry.folded_text.contains(&q_folded)
                                    && contains_contiguous_tokens(&entry.tokens, &q_tokens)
                            }
                            Locale::Ar => {
                                if q_ar_vocalized {
                                    entry.folded_text.contains(&q_folded)
                                } else if q_ar_has_hamza {
                                    strip_arabic_harakat_keep_hamza(&entry.folded_text)
                                        .contains(&q_ar_keep_hamza)
                                        && contains_contiguous_tokens(&entry.tokens, &q_tokens)
                                } else {
                                    entry.unvocalized_ar.contains(&q_ar_unvoc)
                                        && contains_contiguous_tokens(&entry.tokens, &q_tokens)
                                }
                            }
                        };
                        if exact_ok {
                            quran_scored.push((1, 1, q_tokens.len(), entry.surah, entry.ayah));
                        }
                    } else if let Some((ordered, window)) =
                        match_all_terms(&entry.tokens, &q_tokens)
                    {
                        let exact_phrase =
                            u8::from(contains_contiguous_tokens(&entry.tokens, &q_tokens));
                        quran_scored.push((
                            exact_phrase,
                            u8::from(ordered),
                            window,
                            entry.surah,
                            entry.ayah,
                        ));
                    }
                }
            }
        }
    }

    // 2. Search Arabic Hadith partition (all 14,982 Bukhari/Muslim/Nawawi records) when Arabic & scope allows Hadith
    let mut hadith_scored: Vec<(u8, u8, usize, u8, usize)> = Vec::new();
    if q.search_locale == Locale::Ar && q.scope.allows_hadith() {
        let mut hlists: Vec<&Vec<u32>> = Vec::with_capacity(q_tokens.len());
        let mut all_found = true;
        for tok in &q_tokens {
            if let Some(p) = all_idx.hadith_ar.postings.get(tok) {
                hlists.push(p);
            } else {
                all_found = false;
                break;
            }
        }
        if all_found && !hlists.is_empty() {
            hlists.sort_by_key(|l| l.len());
            // Intersect posting lists linearly in sorted u32 order before inspecting strings
            let mut candidates: Vec<u32> = hlists[0].clone();
            for other in &hlists[1..] {
                candidates.retain(|id| other.binary_search(id).is_ok());
                if candidates.is_empty() {
                    break;
                }
            }
            for hidx_u32 in candidates {
                let hidx = hidx_u32 as usize;
                let rec = &engine.corpus.hadiths[hidx];
                if !q.scope.matches_hadith_collection(&rec.collection) {
                    continue;
                }
                let h_tokens = tokenize_locale(&rec.text_ar, Locale::Ar);
                if q.exact_quote {
                    let exact_ok = if q_ar_vocalized {
                        rec.text_ar.contains(&q_folded)
                    } else if q_ar_has_hamza {
                        strip_arabic_harakat_keep_hamza(&rec.text_ar).contains(&q_ar_keep_hamza)
                            && contains_contiguous_tokens(&h_tokens, &q_tokens)
                    } else {
                        strip_arabic_diacritics_conservative(&rec.text_ar).contains(&q_ar_unvoc)
                            && contains_contiguous_tokens(&h_tokens, &q_tokens)
                    };
                    if exact_ok {
                        hadith_scored.push((
                            1,
                            1,
                            q_tokens.len(),
                            collection_rank(&rec.collection),
                            hidx,
                        ));
                    }
                } else if let Some((ordered, window)) = match_all_terms(&h_tokens, &q_tokens) {
                    let exact_phrase = u8::from(contains_contiguous_tokens(&h_tokens, &q_tokens));
                    hadith_scored.push((
                        exact_phrase,
                        u8::from(ordered),
                        window,
                        collection_rank(&rec.collection),
                        hidx,
                    ));
                }
            }
        }
    }

    if quran_scored.is_empty() && hadith_scored.is_empty() {
        return Err(ReasonV2::NoPassage);
    }

    quran_scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| a.3.cmp(&b.3))
            .then_with(|| a.4.cmp(&b.4))
    });
    hadith_scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| a.3.cmp(&b.3))
            .then_with(|| a.4.cmp(&b.4))
    });

    // Prefer Quran results when Quran matched (unless scope is Hadith-only); otherwise Hadith results.
    // Never mix source types in a single search hit list.
    let sources: Vec<SourceRefV2> = if !quran_scored.is_empty() {
        quran_scored
            .into_iter()
            .take(5)
            .map(|(_, _, _, surah, ayah)| SourceRefV2::Quran { surah, ayah })
            .collect()
    } else {
        hadith_scored
            .into_iter()
            .take(5)
            .map(|(_, _, _, _, hidx)| hadith_record_to_ref(&engine.corpus.hadiths[hidx]))
            .collect()
    };

    let matched_translation = if sources
        .first()
        .is_some_and(|s| matches!(s, SourceRefV2::Quran { .. }))
    {
        match q.search_locale {
            Locale::Tr => Some(TranslationLocale::Tr),
            Locale::En => Some(TranslationLocale::En),
            Locale::Ar => None,
        }
    } else {
        None
    };

    let match_kind = if !q.exact_quote {
        SearchMatchKind::KeywordOrDescriptive
    } else if q.search_locale == Locale::Ar && !q_ar_vocalized {
        SearchMatchKind::NormalizedArabic
    } else {
        SearchMatchKind::ExactLiteral
    };

    let retrieval_trace = RetrievalTrace {
        stage: RetrievalStage::ExactQuote,
        matched_action_features: vec![],
        matched_object_features: vec![],
        matched_condition_features: vec![],
        unmatched_distinguishing_count: 0,
        candidate_count: sources.len(),
    };

    Ok(SearchHitsV2 {
        sources,
        matched_translation,
        match_kind,
        retrieval_trace,
    })
}

/// Detects whether an unquoted query is an explicit descriptive passage-locating request
/// ("hangi ayette", "nerede yazıyor", "hangi hadis", "which verse", "which hadith", "في أي آية/حديث")
/// WITHOUT deontic/personal predicates, returning the requested source scope.
pub fn detect_descriptive_recall_scope(raw: &str, locale: Locale) -> Option<SearchScopeV2> {
    if raw.contains(['"', '“', '”', '«', '»']) {
        return None;
    }
    match locale {
        Locale::Tr => {
            let lat = fold_turkish_loose(raw);
            let words: Vec<&str> = lat.split_whitespace().collect();
            // Reject deontic rulings & personal requests
            if words.iter().any(|w| {
                matches!(
                    *w,
                    "haram"
                        | "helal"
                        | "gunah"
                        | "farz"
                        | "caiz"
                        | "yasak"
                        | "benim"
                        | "hastayim"
                        | "fetva"
                )
            }) {
                return None;
            }
            let has_locating_cue = words.iter().any(|w| {
                matches!(
                    *w,
                    "nerede"
                        | "kacinci"
                        | "hangisi"
                        | "hangisidir"
                        | "hangisiydi"
                        | "kaynagi"
                        | "numarada"
                        | "bulabilir"
                        | "bulur"
                        | "ariyorum"
                        | "hatirliyorum"
                        | "goster"
                        | "gosterir"
                        | "yaziyor"
                        | "gecer"
                        | "geciyor"
                        | "anlamindaki"
                        | "sozunun"
                        | "sozunu"
                        | "sozu"
                        | "soyleyen"
                        | "ogutleyen"
                        | "anlatan"
                        | "anlatiliyor"
                        | "emreden"
                        | "bildiren"
                        | "isteyen"
                        | "yasaklayan"
                        | "diyen"
                        | "diye"
                        | "dedigi"
                        | "yeri"
                )
            }) || words.windows(2).any(|p| {
                matches!(
                    p,
                    [
                        "hangi",
                        "ayet" | "ayette" | "surede" | "hadis" | "hadiste" | "numarada"
                    ] | ["bir", "ayet" | "hadis"]
                )
            });
            if !has_locating_cue {
                return None;
            }
            let wants_quran = words.iter().any(|w| {
                matches!(
                    *w,
                    "ayet"
                        | "ayeti"
                        | "ayetin"
                        | "ayette"
                        | "sure"
                        | "surede"
                        | "surenin"
                        | "meal"
                        | "kuran"
                )
            });
            let mut coll = None;
            let mut wants_hadith = words.iter().any(|w| {
                matches!(
                    *w,
                    "hadis" | "hadisi" | "hadisin" | "hadisini" | "hadiste" | "rivayet"
                )
            });
            if words
                .iter()
                .any(|w| matches!(*w, "buhari" | "buharide" | "buharinin"))
            {
                wants_hadith = true;
                coll = Some(SearchScopeV2::Bukhari);
            } else if words
                .iter()
                .any(|w| matches!(*w, "muslim" | "muslimde" | "muslimin"))
            {
                wants_hadith = true;
                coll = Some(SearchScopeV2::Muslim);
            } else if words.iter().any(|w| matches!(*w, "nevevi" | "nevevide")) {
                wants_hadith = true;
                coll = Some(SearchScopeV2::Nawawi);
            }
            if wants_quran && wants_hadith {
                return None;
            }
            if let Some(c) = coll {
                return Some(c);
            }
            if wants_hadith {
                return Some(SearchScopeV2::Hadith);
            }
            if wants_quran {
                return Some(SearchScopeV2::Quran);
            }
            Some(SearchScopeV2::Any)
        }
        Locale::En => {
            let low = fold_english_exact(raw);
            let words: Vec<&str> = low
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .collect();
            if words.iter().any(|w| {
                matches!(
                    *w,
                    "forbidden" | "prohibited" | "haram" | "sin" | "obligatory" | "fatwa" | "my"
                )
            }) {
                return None;
            }
            let has_cue = words.windows(2).any(|p| {
                matches!(
                    p,
                    ["which" | "what", "verse" | "surah" | "ayah" | "hadith"]
                        | ["which" | "what", "quranic"]
                        | ["where", "in" | "does"]
                        | ["find", "the" | "a"]
                        | ["point", "me"]
                        | ["quranic", "passage" | "verse"]
                )
            });
            if !has_cue {
                return None;
            }
            let wants_quran = words
                .iter()
                .any(|w| matches!(*w, "verse" | "ayah" | "surah" | "quran" | "quranic"));
            let wants_hadith = words
                .iter()
                .any(|w| matches!(*w, "hadith" | "bukhari" | "muslim" | "nawawi"));
            if wants_quran && wants_hadith {
                return None;
            }
            if words.contains(&"bukhari") {
                Some(SearchScopeV2::Bukhari)
            } else if words.contains(&"muslim") {
                Some(SearchScopeV2::Muslim)
            } else if words.contains(&"nawawi") {
                Some(SearchScopeV2::Nawawi)
            } else if wants_hadith {
                Some(SearchScopeV2::Hadith)
            } else if wants_quran {
                Some(SearchScopeV2::Quran)
            } else {
                Some(SearchScopeV2::Any)
            }
        }
        Locale::Ar => {
            let ar = strip_arabic_diacritics_conservative(raw);
            let words: Vec<&str> = ar
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .collect();
            if words
                .iter()
                .any(|w| matches!(*w, "حرام" | "فرض" | "واجب" | "اثم" | "فتوى"))
            {
                return None;
            }
            let has_cue = words.windows(2).any(|p| {
                matches!(
                    p,
                    ["اي", "اية" | "سورة" | "حديث"]
                        | ["ما", "الاية" | "الحديث"]
                        | ["اين", "ورد" | "وردت" | "جاء" | "توجد"]
                )
            });
            if !has_cue {
                return None;
            }
            let wants_quran = words.iter().any(|w| {
                arabic_clitic_stems(w)
                    .iter()
                    .any(|s| matches!(s.as_str(), "اية" | "ايات" | "سورة" | "قران"))
            });
            let wants_hadith = words.iter().any(|w| {
                arabic_clitic_stems(w)
                    .iter()
                    .any(|s| matches!(s.as_str(), "حديث" | "احاديث" | "بخاري" | "مسلم"))
            });
            if wants_quran && wants_hadith {
                return None;
            }
            if words.contains(&"البخاري") {
                Some(SearchScopeV2::Bukhari)
            } else if words.contains(&"مسلم") {
                Some(SearchScopeV2::Muslim)
            } else if wants_hadith {
                Some(SearchScopeV2::Hadith)
            } else if wants_quran {
                Some(SearchScopeV2::Quran)
            } else {
                Some(SearchScopeV2::Any)
            }
        }
    }
}

fn is_recall_stopword(w: &str, locale: Locale) -> bool {
    match locale {
        Locale::Tr => matches!(
            w,
            "bir"
                | "bu"
                | "su"
                | "ve"
                | "ile"
                | "hem"
                | "da"
                | "de"
                | "ki"
                | "mi"
                | "mu"
                | "ne"
                | "nedir"
                | "nerede"
                | "neresi"
                | "hangi"
                | "hangisi"
                | "hangisidir"
                | "hangisiydi"
                | "kacinci"
                | "var"
                | "vardi"
                | "yok"
                | "icin"
                | "gore"
                | "gibi"
                | "kadar"
                | "daha"
                | "cok"
                | "olan"
                | "oldugu"
                | "oldugunu"
                | "olanlar"
                | "ayet"
                | "ayeti"
                | "ayetin"
                | "ayette"
                | "ayetini"
                | "sure"
                | "surede"
                | "surenin"
                | "hadis"
                | "hadisi"
                | "hadisin"
                | "hadisini"
                | "hadiste"
                | "kaynagi"
                | "kaynak"
                | "numarada"
                | "buhari"
                | "buharide"
                | "muslim"
                | "muslimde"
                | "nevevi"
                | "nevevide"
                | "sozu"
                | "sozunu"
                | "sozunun"
                | "anlamindaki"
                | "diye"
                | "diyen"
                | "emreden"
                | "bildiren"
                | "soyleyen"
                | "soylenen"
                | "ogutleyen"
                | "anlatan"
                | "anlatiliyor"
                | "yaziyor"
                | "gecer"
                | "geciyor"
                | "bulabilir"
                | "bulur"
                | "bulabilirim"
                | "goster"
                | "gosterir"
                | "misin"
                | "musun"
                | "ariyorum"
                | "hatirliyorum"
                | "ilgili"
                | "hakkinda"
                | "yeri"
                | "peygamberimizin"
                | "peygamber"
                | "dedigi"
                | "olarak"
                | "bunun"
                | "bununla"
                | "peki"
                | "kisiye"
                | "kisi"
                | "kendisine"
                | "sonra"
                | "allah"
                | "allahin"
                | "kuran"
                | "kuranda"
                | "olsa"
        ),
        Locale::En => matches!(
            w,
            "the"
                | "a"
                | "an"
                | "is"
                | "are"
                | "was"
                | "were"
                | "in"
                | "on"
                | "of"
                | "to"
                | "for"
                | "with"
                | "about"
                | "and"
                | "or"
                | "that"
                | "this"
                | "it"
                | "which"
                | "what"
                | "where"
                | "who"
                | "does"
                | "do"
                | "say"
                | "says"
                | "said"
                | "speaks"
                | "mentions"
                | "calls"
                | "tells"
                | "orders"
                | "down"
                | "by"
                | "upon"
                | "verse"
                | "ayah"
                | "surah"
                | "quran"
                | "quranic"
                | "hadith"
                | "bukhari"
                | "muslim"
                | "nawawi"
                | "find"
                | "show"
                | "me"
                | "person"
                | "someone"
                | "anyone"
                | "there"
                | "any"
                | "please"
                | "allah"
                | "god"
                | "prophet"
        ),
        Locale::Ar => matches!(
            w,
            "في" | "من"
                | "عن"
                | "على"
                | "عند"
                | "عليه"
                | "فيها"
                | "الى"
                | "ما"
                | "ماذا"
                | "هل"
                | "اي"
                | "اين"
                | "التي"
                | "الذي"
                | "اية"
                | "الاية"
                | "الايات"
                | "سورة"
                | "القران"
                | "حديث"
                | "الحديث"
                | "البخاري"
                | "مسلم"
                | "ورد"
                | "وردت"
                | "جاء"
                | "جاءت"
                | "يقول"
                | "تقول"
                | "تامر"
                | "يامر"
                | "تدعو"
                | "يدعو"
                | "تتحدث"
                | "يتحدث"
                | "الله"
                | "النبي"
        ),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum SemanticUnit {
    Year,
    Month,
    Day,
    Week,
    Night,
    Daytime,
    Morning,
    Evening,
}

fn classify_semantic_unit(tok: &str, locale: Locale) -> Option<SemanticUnit> {
    match locale {
        Locale::Tr => {
            let s = fold_turkish_loose(tok);
            match s.as_str() {
                "yil" | "yildan" | "yilda" | "yillar" | "yili" | "yilin" | "yillik" | "sene"
                | "seneden" | "seneler" => Some(SemanticUnit::Year),
                "ay" | "aydan" | "ayda" | "aylar" | "ayi" | "ayin" | "aylik" => {
                    Some(SemanticUnit::Month)
                }
                "gun" | "gunden" | "gunde" | "gunler" | "gunu" | "gunun" | "gunluk" => {
                    Some(SemanticUnit::Day)
                }
                "hafta" | "haftadan" | "haftada" | "haftalar" => Some(SemanticUnit::Week),
                "gece" | "gecesi" | "geceden" | "gecede" | "geceler" | "geceleri" | "geceyi" => {
                    Some(SemanticUnit::Night)
                }
                "gunduz" | "gunduzu" | "gunduzden" | "gunduzde" | "gunduzler" | "gunduzleri" => {
                    Some(SemanticUnit::Daytime)
                }
                "sabah" | "sabahi" | "sabahtan" | "sabahlar" => Some(SemanticUnit::Morning),
                "aksam" | "aksami" | "aksamdan" | "aksamlar" => Some(SemanticUnit::Evening),
                _ => None,
            }
        }
        Locale::En => match fold_english_exact(tok).as_str() {
            "year" | "years" => Some(SemanticUnit::Year),
            "month" | "months" => Some(SemanticUnit::Month),
            "day" | "days" => Some(SemanticUnit::Day),
            "week" | "weeks" => Some(SemanticUnit::Week),
            "night" | "nights" => Some(SemanticUnit::Night),
            "daytime" => Some(SemanticUnit::Daytime),
            "morning" | "mornings" => Some(SemanticUnit::Morning),
            "evening" | "evenings" => Some(SemanticUnit::Evening),
            _ => None,
        },
        Locale::Ar => match strip_arabic_diacritics_conservative(tok).as_str() {
            "سنة" | "سنوات" | "عام" | "اعوام" => Some(SemanticUnit::Year),
            "شهر" | "اشهر" | "شهور" => Some(SemanticUnit::Month),
            "يوم" | "ايام" => Some(SemanticUnit::Day),
            "اسبوع" | "اسابيع" => Some(SemanticUnit::Week),
            "ليل" | "ليلة" | "الليل" | "الليلة" | "ليالي" => {
                Some(SemanticUnit::Night)
            }
            "نهار" | "النهار" => Some(SemanticUnit::Daytime),
            "صباح" | "الصباح" | "فجر" | "الفجر" => Some(SemanticUnit::Morning),
            "مساء" | "المساء" => Some(SemanticUnit::Evening),
            _ => None,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum SemanticNumber {
    Two,
    Three,
    Seven,
    Ten,
    Forty,
    Hundred,
    Thousand,
    Million,
}

fn classify_semantic_number(tok: &str, locale: Locale) -> Option<SemanticNumber> {
    match locale {
        Locale::Tr => match fold_turkish_loose(tok).as_str() {
            "iki" => Some(SemanticNumber::Two),
            "uc" => Some(SemanticNumber::Three),
            "yedi" => Some(SemanticNumber::Seven),
            "on" => Some(SemanticNumber::Ten),
            "kirk" => Some(SemanticNumber::Forty),
            "yuz" => Some(SemanticNumber::Hundred),
            "bin" | "binlerce" => Some(SemanticNumber::Thousand),
            "milyon" | "milyonlarca" => Some(SemanticNumber::Million),
            _ => None,
        },
        Locale::En => match fold_english_exact(tok).as_str() {
            "two" => Some(SemanticNumber::Two),
            "three" => Some(SemanticNumber::Three),
            "seven" => Some(SemanticNumber::Seven),
            "ten" => Some(SemanticNumber::Ten),
            "forty" => Some(SemanticNumber::Forty),
            "hundred" | "hundreds" => Some(SemanticNumber::Hundred),
            "thousand" | "thousands" => Some(SemanticNumber::Thousand),
            "million" | "millions" => Some(SemanticNumber::Million),
            _ => None,
        },
        Locale::Ar => match strip_arabic_diacritics_conservative(tok).as_str() {
            "اثنين" | "اثنان" => Some(SemanticNumber::Two),
            "ثلاث" | "ثلاثة" => Some(SemanticNumber::Three),
            "سبع" | "سبعة" => Some(SemanticNumber::Seven),
            "عشر" | "عشرة" => Some(SemanticNumber::Ten),
            "اربعين" | "اربعون" => Some(SemanticNumber::Forty),
            "مئة" | "مائة" | "مية" => Some(SemanticNumber::Hundred),
            "الف" | "الاف" => Some(SemanticNumber::Thousand),
            "مليون" => Some(SemanticNumber::Million),
            _ => None,
        },
    }
}

fn has_negative_eval_polarity(tokens: &[String], locale: Locale) -> bool {
    tokens.iter().any(|tok| match locale {
        Locale::Tr => matches!(
            fold_turkish_loose(tok).as_str(),
            "kotu"
                | "kotudur"
                | "ser"
                | "serli"
                | "degersiz"
                | "olmadigi"
                | "olmayan"
                | "degil"
                | "degildir"
        ),
        Locale::En => matches!(
            fold_english_exact(tok).as_str(),
            "worse" | "worst" | "bad" | "evil" | "worthless" | "not" | "never"
        ),
        Locale::Ar => matches!(
            strip_arabic_diacritics_conservative(tok).as_str(),
            "اسوا" | "شر" | "ليس" | "ليست"
        ),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ClausePolarity {
    Positive,
    Negative,
    Ambiguous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum DescriptiveActionKind {
    RespiteGrant,
    RecordDebt,
    CharityRemit,
    Witness,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct DescriptiveFeatures {
    actions: BTreeSet<&'static str>,
    objects: BTreeSet<&'static str>,
    conditions: BTreeSet<&'static str>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct DescriptivePredicateFrame {
    positive_actions: BTreeSet<DescriptiveActionKind>,
    negative_actions: BTreeSet<DescriptiveActionKind>,
    ambiguous_actions: BTreeSet<DescriptiveActionKind>,
    has_unattested_modifier: bool,
    has_ambiguous_or_negated_general: bool,
    has_positive_general_imperative: bool,
    /// Adjacent `[object_stem, light_imperative_stem]` pair in Turkish general queries (e.g. `israf edin`, `umit kesin`)
    /// so cross-clause bag-of-words collisions (`teslim edin ... israf ederek yemeyin` in 4:6) are rejected.
    general_light_verb_pairs: Vec<(String, String)>,
}

impl DescriptivePredicateFrame {
    fn record_action(&mut self, kind: DescriptiveActionKind, pol: ClausePolarity) {
        match pol {
            ClausePolarity::Positive => {
                self.positive_actions.insert(kind);
            }
            ClausePolarity::Negative => {
                self.negative_actions.insert(kind);
            }
            ClausePolarity::Ambiguous => {
                self.ambiguous_actions.insert(kind);
            }
        }
    }

    fn has_rejected_polarity(&self) -> bool {
        self.has_unattested_modifier
            || !self.negative_actions.is_empty()
            || !self.ambiguous_actions.is_empty()
    }

    fn has_any_action(&self) -> bool {
        !self.positive_actions.is_empty()
            || !self.negative_actions.is_empty()
            || !self.ambiguous_actions.is_empty()
    }

    fn entails(&self, candidate: &Self) -> bool {
        if self.has_rejected_polarity() {
            return false;
        }
        // Every queried action must occur with Positive polarity in the candidate verse
        // (subordinate anti-refusal clauses like "No scribe should refuse to write" in 2:282
        // do not erase the primary positive command "record it in writing").
        for kind in &self.positive_actions {
            if !candidate.positive_actions.contains(kind) {
                return false;
            }
        }
        // If query asks for a positive non-debt imperative/statement ("Öf deyin", "İsraf edin", "Ümit kesin"),
        // never return a candidate that only has a negative prohibition unless it also has positive imperative.
        if !self.has_any_action()
            && self.has_positive_general_imperative
            && candidate.has_ambiguous_or_negated_general
            && !candidate.has_positive_general_imperative
        {
            return false;
        }
        // Adjacent Turkish light-verb pair must co-occur locally in candidate rather than across unrelated clauses.
        for pair in &self.general_light_verb_pairs {
            if !candidate.general_light_verb_pairs.contains(pair) {
                return false;
            }
        }
        true
    }
}

impl DescriptiveFeatures {
    fn total_count(&self) -> usize {
        self.actions.len() + self.objects.len() + self.conditions.len()
    }

    fn is_subset_of(&self, other: &Self) -> bool {
        self.actions.is_subset(&other.actions)
            && self.objects.is_subset(&other.objects)
            && self.conditions.is_subset(&other.conditions)
    }

    fn to_trace(
        &self,
        stage: RetrievalStage,
        unmatched_distinguishing_count: usize,
        candidate_count: usize,
    ) -> RetrievalTrace {
        RetrievalTrace {
            stage,
            matched_action_features: self.actions.iter().map(|s| (*s).to_string()).collect(),
            matched_object_features: self.objects.iter().map(|s| (*s).to_string()).collect(),
            matched_condition_features: self.conditions.iter().map(|s| (*s).to_string()).collect(),
            unmatched_distinguishing_count,
            candidate_count,
        }
    }
}

fn tr_verb_tail_polarity(tail: &str, is_query: bool, next_tok: Option<&str>) -> ClausePolarity {
    let followed_by_quote =
        next_tok.is_some_and(|n| matches!(n, "diyen" | "diye" | "dedigi" | "emreden" | "isteyen"));
    // Passive or direct negative suffixes
    if tail.starts_with("nmam")
        || tail.starts_with("nmem")
        || tail.starts_with("nmay")
        || tail.starts_with("nmey")
        || tail.starts_with("nmaz")
        || tail.starts_with("nmez")
        || tail.starts_with("lmam")
        || tail.starts_with("lmem")
        || tail.starts_with("ilmam")
        || tail.starts_with("ilmem")
        || tail.starts_with("ilmay")
        || tail.starts_with("ilmaz")
        || matches!(
            tail,
            "ilmasin" | "ilmesin" | "masin" | "mesin" | "masinlar" | "mesinlar"
        )
        || tail.starts_with("mam")
        || tail.starts_with("mem")
        || tail.starts_with("maz")
        || tail.starts_with("mez")
        || tail.starts_with("mad")
        || tail.starts_with("med")
        || tail.starts_with("miy")
        || tail.starts_with("muy")
        || tail.starts_with("mayip")
        || tail.starts_with("meyip")
        || tail.starts_with("mayin")
        || tail.starts_with("meyin")
        || tail.starts_with("mayacag")
        || tail.starts_with("meyeceg")
        || tail.starts_with("mayacak")
        || tail.starts_with("meyecek")
        || tail.starts_with("mayan")
        || tail.starts_with("meyen")
    {
        return ClausePolarity::Negative;
    }
    if matches!(tail, "ma" | "me") {
        if followed_by_quote {
            return ClausePolarity::Negative;
        }
        return if is_query {
            ClausePolarity::Ambiguous
        } else {
            ClausePolarity::Negative
        };
    }
    if matches!(tail, "maya" | "meye") && is_query {
        return ClausePolarity::Ambiguous;
    }
    ClausePolarity::Positive
}

fn tr_is_negated_privative_canceler(w: &str) -> bool {
    matches!(
        w,
        "unutmayin"
            | "unutmayiniz"
            | "unutma"
            | "unutmamali"
            | "usanmayin"
            | "kacinmayin"
            | "kacinmasin"
    )
}

fn extract_descriptive_features_and_frame(
    tokens: &[String],
    locale: Locale,
    is_query: bool,
) -> (DescriptiveFeatures, DescriptivePredicateFrame, Vec<bool>) {
    let mut feats = DescriptiveFeatures::default();
    let mut frame = DescriptivePredicateFrame::default();
    let mut consumed = vec![false; tokens.len()];

    match locale {
        Locale::Tr => {
            let folded: Vec<String> = tokens.iter().map(|t| fold_turkish_loose(t)).collect();
            let has_external_clause_neg = folded.iter().any(|w| {
                w.starts_with("yasakla")
                    || w.starts_with("menet")
                    || w.starts_with("nehyet")
                    || matches!(w.as_str(), "degil" | "degildir")
            });

            // Track general verb polarity and local `[complement_stem, light_imperative]` pairs
            // for non-debt imperative/flip protection
            for (idx, w) in folded.iter().enumerate() {
                if tr_negative_verb_stem(w).is_some()
                    || matches!(w.as_str(), "yok" | "yoktur" | "degil" | "degildir")
                {
                    frame.has_ambiguous_or_negated_general = true;
                } else if matches!(
                    w.as_str(),
                    "deyin" | "edin" | "kesin" | "yapin" | "soyleyin"
                ) {
                    frame.has_positive_general_imperative = true;
                    if let Some(prev_idx) = idx.checked_sub(1) {
                        let pw = folded[prev_idx].as_str();
                        if !is_recall_stopword(pw, Locale::Tr) && pw.chars().count() >= 3 {
                            frame
                                .general_light_verb_pairs
                                .push((stem_for_recall(pw, Locale::Tr), w.clone()));
                        }
                    }
                }
                if matches!(w.as_str(), "ayricalik" | "imtiyaz") {
                    frame.has_unattested_modifier = true;
                }
            }

            let is_dur = |w: &str| {
                matches!(
                    w,
                    "sure"
                        | "sureyi"
                        | "sureye"
                        | "muhlet"
                        | "muhleti"
                        | "vakit"
                        | "vakti"
                        | "zaman"
                        | "zamani"
                        | "kolaylik"
                        | "kolayligi"
                        | "kolayligina"
                )
            };
            let tr_grant_verb_pol = |idx: usize| -> Option<ClausePolarity> {
                let w = folded[idx].as_str();
                let next = folded.get(idx + 1).map(String::as_str);
                if w.starts_with("tani")
                    && !w.starts_with("taninmis")
                    && !matches!(w, "tanik" | "taniklar" | "tanikligi")
                {
                    let tail = if let Some(rest) = w.strip_prefix("tanin") {
                        // passive tanin- (taninmasi, taninmasini, taninmamasini)
                        return Some(tr_verb_tail_polarity(rest, is_query, next));
                    } else {
                        &w[4..]
                    };
                    return Some(tr_verb_tail_polarity(tail, is_query, next));
                }
                if let Some(tail) = w.strip_prefix("ertele") {
                    // Check passive ertele-n-
                    let eff_tail = tail
                        .strip_prefix('n')
                        .filter(|r| !r.is_empty())
                        .unwrap_or(tail);
                    return Some(tr_verb_tail_polarity(eff_tail, is_query, next));
                }
                if let Some(tail) = w.strip_prefix("geciktir") {
                    let eff_tail = tail.strip_prefix("il").unwrap_or(tail);
                    return Some(tr_verb_tail_polarity(eff_tail, is_query, next));
                }
                if matches!(
                    w,
                    "ver"
                        | "verin"
                        | "vermek"
                        | "vermesi"
                        | "verilmesini"
                        | "verilsin"
                        | "verme"
                        | "vermeyin"
                        | "vermemek"
                        | "vermemesi"
                        | "verilmemesi"
                        | "verilmeyin"
                ) {
                    let tail = w
                        .strip_prefix("veril")
                        .or_else(|| w.strip_prefix("ver"))
                        .unwrap_or("");
                    return Some(tr_verb_tail_polarity(tail, is_query, next));
                }
                None
            };

            let mut negate_window_indices: Vec<usize> = Vec::new();
            for (i, w) in folded.iter().enumerate() {
                if w.starts_with("ertele") || w.starts_with("geciktir") {
                    if let Some(mut pol) = tr_grant_verb_pol(i) {
                        if folded
                            .get(i + 1)
                            .is_some_and(|n| tr_is_negated_privative_canceler(n))
                        {
                            consumed[i + 1] = true;
                        } else if has_external_clause_neg && pol == ClausePolarity::Positive {
                            pol = ClausePolarity::Negative;
                        }
                        frame.record_action(DescriptiveActionKind::RespiteGrant, pol);
                        if pol == ClausePolarity::Positive {
                            feats.actions.insert("act:respite_grant");
                        }
                        consumed[i] = true;
                    }
                }
                if is_dur(w) {
                    let grant_win = if is_query { 8 } else { 3 };
                    for j in 0..folded.len() {
                        if i != j && i.abs_diff(j) <= grant_win {
                            if let Some(mut pol) = tr_grant_verb_pol(j) {
                                // Skip if this `tanima*` token actually belongs to another check and is unrelated? No, within window of dur it's grant!
                                if folded
                                    .get(j + 1)
                                    .is_some_and(|n| tr_is_negated_privative_canceler(n))
                                {
                                    consumed[j + 1] = true;
                                } else if has_external_clause_neg && pol == ClausePolarity::Positive
                                {
                                    pol = ClausePolarity::Negative;
                                }
                                frame.record_action(DescriptiveActionKind::RespiteGrant, pol);
                                if pol == ClausePolarity::Positive {
                                    feats.actions.insert("act:respite_grant");
                                }
                                consumed[i] = true;
                                consumed[j] = true;
                                if matches!(w.as_str(), "kolaylik" | "kolayligi" | "kolayligina")
                                    && i > 0
                                    && folded[i - 1] == "odeme"
                                {
                                    consumed[i - 1] = true;
                                }
                            }
                        }
                    }
                }

                // Record debt verbs (`yaz*`, `kaydet*`, `kayded*`) with full morphological polarity
                let mut matched_rec_pol: Option<ClausePolarity> = None;
                let next = folded.get(i + 1).map(String::as_str);
                if let Some(tail) = w.strip_prefix("yaz") {
                    if matches!(
                        w.as_str(),
                        "yaz"
                            | "yazin"
                            | "yaziniz"
                            | "yazsin"
                            | "yazan"
                            | "yazdir"
                            | "yazdirin"
                            | "yazdirsin"
                            | "yazdirma"
                            | "yazdirmayin"
                            | "yazma"
                            | "yazmayi"
                            | "yazmayin"
                            | "yazmayiniz"
                            | "yazmayip"
                            | "yazmamak"
                            | "yazmamayi"
                            | "yazmamasi"
                            | "yazmamasini"
                            | "yazmasi"
                            | "yazmasini"
                            | "yazmak"
                            | "yazmakla"
                            | "yazili"
                            | "yazil"
                            | "yazilsin"
                            | "yazilma"
                            | "yazilmasi"
                            | "yazilmasini"
                            | "yazilmasin"
                            | "yazilmama"
                            | "yazilmamasi"
                            | "yazilmamasini"
                    ) || (!is_query && w == "yaziyor")
                    {
                        let eff_tail = tail
                            .strip_prefix("dir")
                            .or_else(|| tail.strip_prefix("il"))
                            .unwrap_or(tail);
                        matched_rec_pol = Some(tr_verb_tail_polarity(eff_tail, is_query, next));
                    }
                } else if w.starts_with("kaydet") || w.starts_with("kayded") {
                    let tail = w
                        .strip_prefix("kaydedil")
                        .or_else(|| w.strip_prefix("kayded"))
                        .or_else(|| w.strip_prefix("kaydet"))
                        .unwrap_or("");
                    matched_rec_pol = Some(tr_verb_tail_polarity(tail, is_query, next));
                }
                if let Some(mut pol) = matched_rec_pol {
                    if is_query
                        && folded
                            .get(i + 1)
                            .is_some_and(|n| tr_is_negated_privative_canceler(n))
                    {
                        // Double negation: `Neg(forget(yazmayı))` == Positive, `Neg(forget(yazmamayı))` == Negative!
                        consumed[i + 1] = true;
                        negate_window_indices.push(i + 1);
                    } else if has_external_clause_neg && pol == ClausePolarity::Positive {
                        pol = ClausePolarity::Negative;
                    }
                    frame.record_action(DescriptiveActionKind::RecordDebt, pol);
                    if pol == ClausePolarity::Positive {
                        feats.actions.insert("act:record_debt");
                    }
                    consumed[i] = true;
                }

                if w == "kayit" {
                    let altina_idx = (i + 1..=(i + 2).min(folded.len().saturating_sub(1)))
                        .find(|&k| matches!(folded[k].as_str(), "altina" | "altinda"));
                    if let Some(ak) = altina_idx {
                        let al_idx =
                            (ak + 1..=(ak + 2).min(folded.len().saturating_sub(1))).find(|&k| {
                                folded[k].starts_with("al")
                                    && matches!(
                                        folded[k].as_str(),
                                        "almak" | "alin" | "alinmasi" | "almayin" | "almamak"
                                    )
                            });
                        if let Some(alk) = al_idx {
                            let pol = tr_verb_tail_polarity(
                                folded[alk]
                                    .strip_prefix("alin")
                                    .or_else(|| folded[alk].strip_prefix("al"))
                                    .unwrap_or(""),
                                is_query,
                                folded.get(alk + 1).map(String::as_str),
                            );
                            frame.record_action(DescriptiveActionKind::RecordDebt, pol);
                            if pol == ClausePolarity::Positive {
                                feats.actions.insert("act:record_debt");
                            }
                            consumed[i] = true;
                            consumed[ak] = true;
                            consumed[alk] = true;
                        }
                    }
                }

                if w.starts_with("sadaka") || w.starts_with("bagisla") {
                    let pol = if let Some(tail) = w.strip_prefix("bagisla") {
                        tr_verb_tail_polarity(tail, is_query, next)
                    } else {
                        ClausePolarity::Positive
                    };
                    frame.record_action(DescriptiveActionKind::CharityRemit, pol);
                    if pol == ClausePolarity::Positive {
                        feats.actions.insert("act:charity_remit");
                    }
                    consumed[i] = true;
                }

                if w.starts_with("sahit") || matches!(w.as_str(), "tanik" | "taniklar") {
                    let pol = if let Some(nt) = next {
                        if let Some(t) = nt.strip_prefix("tut") {
                            let p = tr_verb_tail_polarity(
                                t,
                                is_query,
                                folded.get(i + 2).map(String::as_str),
                            );
                            consumed[i + 1] = true;
                            p
                        } else {
                            ClausePolarity::Positive
                        }
                    } else {
                        ClausePolarity::Positive
                    };
                    frame.record_action(DescriptiveActionKind::Witness, pol);
                    if pol == ClausePolarity::Positive {
                        feats.actions.insert("act:witness");
                    }
                    consumed[i] = true;
                }

                // Semantic role separation: DebtTheme vs Debtor vs Creditor!
                if w.starts_with("alacakli") {
                    feats.objects.insert("obj:creditor");
                    consumed[i] = true;
                } else if w.starts_with("borclu") {
                    feats.objects.insert("obj:debtor");
                    consumed[i] = true;
                } else if w.starts_with("borc")
                    || w.starts_with("alacak")
                    || w.starts_with("alacag")
                {
                    feats.objects.insert("obj:debt_theme");
                    consumed[i] = true;
                }

                if w.starts_with("darlik")
                    || w.starts_with("zorlan")
                    || w.starts_with("sikinti")
                    || matches!(w.as_str(), "zorda" | "darda" | "gucluk" | "guclukte")
                {
                    feats.conditions.insert("cond:hardship");
                    consumed[i] = true;
                }
                if w == "zor"
                    && folded.get(i + 1).is_some_and(|n| {
                        matches!(n.as_str(), "durum" | "durumda" | "halde" | "sartta")
                    })
                {
                    feats.conditions.insert("cond:hardship");
                    consumed[i] = true;
                    consumed[i + 1] = true;
                }
                if matches!(
                    w.as_str(),
                    "vade" | "vadeli" | "vadesi" | "vadesine" | "vadesini"
                ) {
                    feats.conditions.insert("cond:fixed_term");
                    consumed[i] = true;
                }
            }

            // Also reject if query has an uncancelled negation word before a known action in TR (e.g. `sadaka olarak bağışlamayın`)
            let _ = negate_window_indices;
            if is_query && has_external_clause_neg && !frame.has_any_action() {
                frame.has_unattested_modifier = true;
            }
        }
        Locale::En => {
            let folded: Vec<String> = tokens.iter().map(|t| fold_english_exact(t)).collect();
            let is_en_neg = |w: &str| {
                matches!(
                    w,
                    "not"
                        | "never"
                        | "dont"
                        | "no"
                        | "forbid"
                        | "forbids"
                        | "forbidding"
                        | "prohibit"
                        | "prohibits"
                        | "prohibiting"
                        | "refuse"
                        | "against"
                )
            };
            let is_en_privative_verb =
                |w: &str| matches!(w, "forget" | "neglect" | "omit" | "refuse");
            let en_pol_at = |idx: usize| -> ClausePolarity {
                let lo = idx.saturating_sub(4);
                let negs: Vec<usize> = (lo..idx)
                    .filter(|&k| is_en_neg(folded[k].as_str()))
                    .collect();
                if negs.is_empty() {
                    return ClausePolarity::Positive;
                }
                // Check double negation `not <forget> to <verb>`
                let has_priv = (lo..idx).any(|k| is_en_privative_verb(folded[k].as_str()));
                if has_priv && negs.len() == 1 {
                    ClausePolarity::Positive
                } else {
                    ClausePolarity::Negative
                }
            };

            let is_dur = |w: &str| {
                matches!(
                    w,
                    "time" | "delay" | "extension" | "grace" | "respite" | "postponement"
                )
            };
            let is_grant = |w: &str| {
                matches!(
                    w,
                    "give"
                        | "gives"
                        | "giving"
                        | "grant"
                        | "grants"
                        | "granting"
                        | "allow"
                        | "allows"
                        | "extend"
                        | "extends"
                        | "more"
                )
            };

            for (i, w) in folded.iter().enumerate() {
                if matches!(w.as_str(), "privilege" | "privileges") {
                    frame.has_unattested_modifier = true;
                }
                if matches!(
                    w.as_str(),
                    "postpone" | "postponement" | "respite" | "defer" | "deferral"
                ) {
                    let pol = en_pol_at(i);
                    frame.record_action(DescriptiveActionKind::RespiteGrant, pol);
                    if pol == ClausePolarity::Positive {
                        feats.actions.insert("act:respite_grant");
                    }
                    consumed[i] = true;
                    if i > 0
                        && matches!(
                            folded[i - 1].as_str(),
                            "give" | "gives" | "giving" | "grant" | "grants" | "granting" | "allow"
                        )
                    {
                        consumed[i - 1] = true;
                    }
                }
                if is_dur(w) {
                    let grant_win = if is_query { 8 } else { 3 };
                    for j in 0..folded.len() {
                        if i != j && i.abs_diff(j) <= grant_win && is_grant(&folded[j]) {
                            let pol = en_pol_at(j.min(i));
                            frame.record_action(DescriptiveActionKind::RespiteGrant, pol);
                            if pol == ClausePolarity::Positive {
                                feats.actions.insert("act:respite_grant");
                            }
                            consumed[i] = true;
                            consumed[j] = true;
                        }
                    }
                }
                if is_query && w == "ease" && i > 0 && is_grant(&folded[i - 1]) {
                    let pol = en_pol_at(i - 1);
                    frame.record_action(DescriptiveActionKind::RespiteGrant, pol);
                    if pol == ClausePolarity::Positive {
                        feats.actions.insert("act:respite_grant");
                    }
                    consumed[i] = true;
                    consumed[i - 1] = true;
                }
                if matches!(
                    w.as_str(),
                    "write"
                        | "writes"
                        | "written"
                        | "writing"
                        | "record"
                        | "records"
                        | "recording"
                        | "contract"
                        | "scribe"
                        | "dictate"
                ) {
                    let pol = en_pol_at(i);
                    frame.record_action(DescriptiveActionKind::RecordDebt, pol);
                    if pol == ClausePolarity::Positive {
                        feats.actions.insert("act:record_debt");
                    }
                    consumed[i] = true;
                }
                if matches!(
                    w.as_str(),
                    "charity" | "alms" | "forgive" | "forgives" | "remit"
                ) {
                    let pol = en_pol_at(i);
                    frame.record_action(DescriptiveActionKind::CharityRemit, pol);
                    if pol == ClausePolarity::Positive {
                        feats.actions.insert("act:charity_remit");
                    }
                    consumed[i] = true;
                }
                if matches!(w.as_str(), "witness" | "witnesses" | "testimony") {
                    let pol = en_pol_at(i);
                    frame.record_action(DescriptiveActionKind::Witness, pol);
                    if pol == ClausePolarity::Positive {
                        feats.actions.insert("act:witness");
                    }
                    consumed[i] = true;
                }
                if matches!(w.as_str(), "creditor" | "creditors" | "lender" | "lenders") {
                    feats.objects.insert("obj:creditor");
                    consumed[i] = true;
                } else if matches!(
                    w.as_str(),
                    "debtor" | "debtors" | "indebted" | "borrower" | "borrowers"
                ) {
                    feats.objects.insert("obj:debtor");
                    consumed[i] = true;
                } else if matches!(w.as_str(), "debt" | "debts" | "loan" | "loans") {
                    feats.objects.insert("obj:debt_theme");
                    consumed[i] = true;
                }
                if matches!(
                    w.as_str(),
                    "straitened"
                        | "difficulty"
                        | "difficulties"
                        | "hardship"
                        | "hardships"
                        | "struggling"
                        | "distress"
                ) {
                    feats.conditions.insert("cond:hardship");
                    consumed[i] = true;
                }
                if w == "fixed" && folded.get(i + 1).is_some_and(|n| n == "term") {
                    feats.conditions.insert("cond:fixed_term");
                    consumed[i] = true;
                    consumed[i + 1] = true;
                } else if !is_query
                    && w == "term"
                    && folded
                        .get(i.saturating_sub(1))
                        .is_some_and(|p| p == "fixed")
                {
                    feats.conditions.insert("cond:fixed_term");
                    consumed[i] = true;
                }
            }
        }
        Locale::Ar => {
            let norm_tokens: Vec<String> = tokens
                .iter()
                .map(|t| strip_arabic_diacritics_conservative(t))
                .collect();
            let has_ar_stem = |w: &str, targets: &[&str]| -> bool {
                arabic_clitic_stems(w)
                    .iter()
                    .any(|s| targets.contains(&s.as_str()))
            };
            let is_ar_neg = |w: &str| {
                has_ar_stem(
                    w,
                    &[
                        "لا", "عدم", "ليس", "ليست", "غير", "تنهى", "ينهى", "نهى", "تحرم", "يحرم",
                        "لم", "لن",
                    ],
                )
            };
            let ar_pol_at = |idx: usize| -> ClausePolarity {
                let lo = idx.saturating_sub(3);
                if (lo..idx).any(|k| is_ar_neg(&norm_tokens[k])) {
                    ClausePolarity::Negative
                } else {
                    ClausePolarity::Positive
                }
            };

            for (i, w) in norm_tokens.iter().enumerate() {
                if has_ar_stem(w, &["امتياز"]) {
                    frame.has_unattested_modifier = true;
                }
                if has_ar_stem(
                    w,
                    &[
                        "امهال",
                        "امهل",
                        "تمهيل",
                        "يمهل",
                        "تمهلوا",
                        "انظار",
                        "نظرة",
                        "تاجيل",
                    ],
                ) {
                    let pol = ar_pol_at(i);
                    frame.record_action(DescriptiveActionKind::RespiteGrant, pol);
                    if pol == ClausePolarity::Positive {
                        feats.actions.insert("act:respite_grant");
                    }
                    consumed[i] = true;
                }
                if has_ar_stem(
                    w,
                    &[
                        "اكتب",
                        "اكتبوه",
                        "تكتبوا",
                        "تكتبوه",
                        "تكتبوها",
                        "يكتب",
                        "كتابة",
                        "كاتب",
                        "يملي",
                        "ليكتب",
                        "تدوين",
                    ],
                ) {
                    let pol = ar_pol_at(i);
                    frame.record_action(DescriptiveActionKind::RecordDebt, pol);
                    if pol == ClausePolarity::Positive {
                        feats.actions.insert("act:record_debt");
                    }
                    consumed[i] = true;
                }
                if has_ar_stem(w, &["تصدقوا", "صدقة"]) {
                    let pol = ar_pol_at(i);
                    frame.record_action(DescriptiveActionKind::CharityRemit, pol);
                    if pol == ClausePolarity::Positive {
                        feats.actions.insert("act:charity_remit");
                    }
                    consumed[i] = true;
                }
                if has_ar_stem(w, &["استشهدوا", "شهيدين", "شهداء", "شهادة"])
                {
                    let pol = ar_pol_at(i);
                    frame.record_action(DescriptiveActionKind::Witness, pol);
                    if pol == ClausePolarity::Positive {
                        feats.actions.insert("act:witness");
                    }
                    consumed[i] = true;
                }
                if has_ar_stem(w, &["دائن", "مقرض"]) {
                    feats.objects.insert("obj:creditor");
                    consumed[i] = true;
                } else if has_ar_stem(w, &["مدين", "غريم"]) {
                    feats.objects.insert("obj:debtor");
                    consumed[i] = true;
                } else if has_ar_stem(w, &["دين", "تداينتم", "ديون", "قرض"]) {
                    feats.objects.insert("obj:debt_theme");
                    consumed[i] = true;
                }
                if has_ar_stem(w, &["عسرة", "معسر", "ضيق", "مشقة", "عسر"]) {
                    feats.conditions.insert("cond:hardship");
                    consumed[i] = true;
                }
                if has_ar_stem(w, &["اجل", "مؤجل", "مؤجلا"]) {
                    feats.conditions.insert("cond:fixed_term");
                    consumed[i] = true;
                }
                if w == "ذو"
                    && norm_tokens
                        .get(i + 1)
                        .is_some_and(|nw| has_ar_stem(nw, &["عسرة"]))
                {
                    feats.objects.insert("obj:debtor");
                    feats.conditions.insert("cond:hardship");
                    consumed[i] = true;
                    consumed[i + 1] = true;
                }
            }
        }
    }
    (feats, frame, consumed)
}

fn extract_descriptive_features(
    tokens: &[String],
    locale: Locale,
    is_query: bool,
) -> (DescriptiveFeatures, Vec<bool>) {
    let (feats, _, consumed) = extract_descriptive_features_and_frame(tokens, locale, is_query);
    (feats, consumed)
}

fn candidate_matches_units_and_polarity(
    cand_tokens: &[String],
    req_units: &[SemanticUnit],
    req_numbers: &[SemanticNumber],
    req_privatives: &[String],
    req_neg_eval: bool,
    locale: Locale,
) -> bool {
    if !req_units.is_empty() {
        let cand_units: BTreeSet<SemanticUnit> = cand_tokens
            .iter()
            .filter_map(|t| classify_semantic_unit(t, locale))
            .collect();
        if !req_units.iter().all(|u| cand_units.contains(u)) {
            return false;
        }
    }
    if !req_numbers.is_empty() {
        let cand_nums: BTreeSet<SemanticNumber> = cand_tokens
            .iter()
            .filter_map(|t| classify_semantic_number(t, locale))
            .collect();
        if !req_numbers.iter().all(|n| cand_nums.contains(n)) {
            return false;
        }
    }
    if !req_privatives.is_empty() {
        let cand_stems: BTreeSet<String> = cand_tokens
            .iter()
            .map(|t| stem_for_recall(t, locale))
            .collect();
        if !req_privatives.iter().all(|p| cand_stems.contains(p)) {
            return false;
        }
    }
    !(req_neg_eval && !has_negative_eval_polarity(cand_tokens, locale))
}

/// Safe descriptive passage recall (`P1-2`): returns ONLY `SearchHitsV2` (for `mode: passage_search`,
/// `claims: []`), respecting explicit source type constraints (`Quran` vs `Hadith` / collection)
/// and strict 100%-distinguishing action/object/condition/unit/polarity consistency.
pub fn try_descriptive_recall_v2(
    engine: &TakhrijEngine,
    bundle: &QuestionBundle,
    raw: &str,
    input_locale: Locale,
) -> Option<SearchHitsV2> {
    try_descriptive_recall_with_trace(engine, bundle, raw, input_locale).0
}

pub fn try_descriptive_recall_with_trace(
    engine: &TakhrijEngine,
    bundle: &QuestionBundle,
    raw: &str,
    input_locale: Locale,
) -> (Option<SearchHitsV2>, Option<RetrievalTrace>) {
    let Some(scope) = detect_descriptive_recall_scope(raw, input_locale) else {
        return (None, None);
    };

    let raw_toks: Vec<String> = match input_locale {
        Locale::Tr => fold_turkish_loose(raw)
            .split_whitespace()
            .map(str::to_string)
            .collect(),
        Locale::En => fold_english_exact(raw)
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_string)
            .collect(),
        Locale::Ar => tokenize_locale(raw, Locale::Ar),
    };
    let req_units: Vec<SemanticUnit> = {
        let set: BTreeSet<SemanticUnit> = raw_toks
            .iter()
            .filter_map(|t| classify_semantic_unit(t, input_locale))
            .collect();
        set.into_iter().collect()
    };
    let req_numbers: Vec<SemanticNumber> = {
        let set: BTreeSet<SemanticNumber> = raw_toks
            .iter()
            .filter_map(|t| classify_semantic_number(t, input_locale))
            .collect();
        set.into_iter().collect()
    };
    let req_neg_eval = has_negative_eval_polarity(&raw_toks, input_locale);
    let (mut q_features, q_frame, feature_consumed) =
        extract_descriptive_features_and_frame(&raw_toks, input_locale, true);
    if q_frame.has_rejected_polarity() {
        let miss_trace = q_features.to_trace(RetrievalStage::StrictDescriptive, 1, 0);
        return (None, Some(miss_trace));
    }
    for u in &req_units {
        match u {
            SemanticUnit::Year => {
                q_features.conditions.insert("cond:unit:year");
            }
            SemanticUnit::Month => {
                q_features.conditions.insert("cond:unit:month");
            }
            SemanticUnit::Day => {
                q_features.conditions.insert("cond:unit:day");
            }
            SemanticUnit::Week => {
                q_features.conditions.insert("cond:unit:week");
            }
            SemanticUnit::Night => {
                q_features.conditions.insert("cond:unit:night");
            }
            SemanticUnit::Daytime => {
                q_features.conditions.insert("cond:unit:daytime");
            }
            SemanticUnit::Morning => {
                q_features.conditions.insert("cond:unit:morning");
            }
            SemanticUnit::Evening => {
                q_features.conditions.insert("cond:unit:evening");
            }
        }
    }
    for n in &req_numbers {
        match n {
            SemanticNumber::Two => {
                q_features.conditions.insert("cond:number:two");
            }
            SemanticNumber::Three => {
                q_features.conditions.insert("cond:number:three");
            }
            SemanticNumber::Seven => {
                q_features.conditions.insert("cond:number:seven");
            }
            SemanticNumber::Ten => {
                q_features.conditions.insert("cond:number:ten");
            }
            SemanticNumber::Forty => {
                q_features.conditions.insert("cond:number:forty");
            }
            SemanticNumber::Hundred => {
                q_features.conditions.insert("cond:number:hundred");
            }
            SemanticNumber::Thousand => {
                q_features.conditions.insert("cond:number:thousand");
            }
            SemanticNumber::Million => {
                q_features.conditions.insert("cond:number:million");
            }
        }
    }
    if req_neg_eval {
        q_features.conditions.insert("cond:neg_eval");
    }

    let is_extra_query_wrapper = |idx: usize, w: &str| -> bool {
        match input_locale {
            Locale::Tr => {
                matches!(
                    w,
                    "kalan"
                        | "isteyen"
                        | "bildiren"
                        | "anlatan"
                        | "ogutleyen"
                        | "icinde"
                        | "icindeki"
                        | "hakkinda"
                        | "ilgili"
                        | "alakali"
                ) || (!q_features.actions.is_empty() && matches!(w, "emreden" | "buyuran"))
            }
            Locale::En => {
                matches!(
                    w,
                    "would"
                        | "could"
                        | "can"
                        | "point"
                        | "passage"
                        | "quranic"
                        | "about"
                        | "regarding"
                        | "more"
                        | "facing"
                ) || (!q_features.actions.is_empty() && matches!(w, "instructs" | "instructing"))
            }
            Locale::Ar => {
                matches!(w, "تدعو" | "يدعو" | "تدل" | "يدل")
                    || (w == "حين" && idx > 0 && raw_toks[idx - 1] == "الى")
            }
        }
    };

    let mut residual_stems: Vec<String> = Vec::new();
    let mut residual_raws: Vec<String> = Vec::new();
    let mut req_privatives: Vec<String> = Vec::new();
    let mut seen = BTreeSet::new();
    for (idx, t) in raw_toks.iter().enumerate() {
        if feature_consumed[idx] {
            continue;
        }
        // Unit and number constraints are verified strictly via req_units / req_numbers
        // so inflected forms (e.g. `gece` vs `gecesi`) don't break 5-char stem equality.
        if classify_semantic_unit(t, input_locale).is_some()
            || classify_semantic_number(t, input_locale).is_some()
        {
            continue;
        }
        if t.chars().count() < 3
            || is_recall_stopword(t, input_locale)
            || is_extra_query_wrapper(idx, t)
        {
            continue;
        }
        let st = stem_for_recall(t, input_locale);
        if st.starts_with('!') && !req_privatives.contains(&st) {
            req_privatives.push(st.clone());
            q_features.conditions.insert("cond:privative");
        }
        if st.chars().count() >= 3 && seen.insert(st.clone()) {
            residual_stems.push(st);
            residual_raws.push(t.clone());
        }
    }

    // 0. For Turkish, first try the strict all-features concept recall index (`recall.rs`),
    //    verifying BOTH source scope AND distinguishing action/object/condition/unit/polarity agreement!
    if input_locale == Locale::Tr {
        let norm_q = fold_turkish_loose(raw);
        if let Some((src, features)) = super::recall::query(&norm_q) {
            if let Some(loc) = super::recall::search_features(engine, src, &features) {
                match loc {
                    super::Locator::Quran(surah, ayah) if scope.allows_quran() => {
                        let cand_ok = engine.corpus.get_verse(surah, ayah).is_some_and(|v| {
                            let toks = tokenize_locale(&v.verse.text_tr, Locale::Tr);
                            let unit_ok = candidate_matches_units_and_polarity(
                                &toks,
                                &req_units,
                                &req_numbers,
                                &req_privatives,
                                req_neg_eval,
                                Locale::Tr,
                            );
                            let (cand_feats, cand_frame, _) =
                                extract_descriptive_features_and_frame(&toks, Locale::Tr, false);
                            let feat_ok = DescriptiveFeatures {
                                actions: q_features.actions.clone(),
                                objects: q_features.objects.clone(),
                                conditions: q_features
                                    .conditions
                                    .iter()
                                    .copied()
                                    .filter(|c| matches!(*c, "cond:hardship" | "cond:fixed_term"))
                                    .collect(),
                            }
                            .is_subset_of(&cand_feats);
                            unit_ok && feat_ok && q_frame.entails(&cand_frame)
                        });
                        if cand_ok {
                            let rtrace =
                                q_features.to_trace(RetrievalStage::ConceptAllFeatures, 0, 1);
                            return (
                                Some(SearchHitsV2 {
                                    sources: vec![SourceRefV2::Quran { surah, ayah }],
                                    matched_translation: Some(TranslationLocale::Tr),
                                    match_kind: SearchMatchKind::KeywordOrDescriptive,
                                    retrieval_trace: rtrace.clone(),
                                }),
                                Some(rtrace),
                            );
                        }
                    }
                    super::Locator::Hadith(collection, number)
                        if scope.allows_hadith()
                            && scope.matches_hadith_collection(&collection)
                            && req_privatives.is_empty() =>
                    {
                        let scheme = if collection == "muslim" {
                            "arabic"
                        } else {
                            "seq"
                        };
                        let rtrace = q_features.to_trace(RetrievalStage::ConceptAllFeatures, 0, 1);
                        return (
                            Some(SearchHitsV2 {
                                sources: vec![SourceRefV2::Hadith {
                                    collection,
                                    scheme,
                                    number,
                                }],
                                matched_translation: None,
                                match_kind: SearchMatchKind::KeywordOrDescriptive,
                                retrieval_trace: rtrace.clone(),
                            }),
                            Some(rtrace),
                        );
                    }
                    _ => {}
                }
            }
        }
    }

    let canonical_signal_count = q_features.actions.len()
        + q_features.objects.len()
        + (q_features.conditions.contains("cond:hardship") as usize)
        + (q_features.conditions.contains("cond:fixed_term") as usize)
        + req_units.len()
        + req_numbers.len();
    if residual_stems.len() + canonical_signal_count < 2
        || (canonical_signal_count > 0
            && q_features.actions.is_empty()
            && q_features.objects.is_empty()
            && !q_features.conditions.contains("cond:hardship")
            && !q_features.conditions.contains("cond:fixed_term")
            && residual_stems.is_empty())
    {
        let miss_trace = q_features.to_trace(
            RetrievalStage::StrictDescriptive,
            residual_stems.len() + canonical_signal_count,
            0,
        );
        return (None, Some(miss_trace));
    }

    let all_idx = partitioned_indexes(engine);

    // 1. Quran strict descriptive recall: ALL distinguishing action/object/condition features AND ALL residual stems MUST match!
    let mut best_quran: Vec<(u64, usize, u16, u16)> = Vec::new();
    if scope.allows_quran() {
        let edition_id = match input_locale {
            Locale::Tr => QURAN_TR_EDITION,
            Locale::En => QURAN_EN_EDITION,
            Locale::Ar => QURAN_AR_EDITION,
        };
        if let Some(part) = all_idx.partitions.get(&PartitionKey {
            edition_id,
            locale: input_locale,
            norm_version: 2,
        }) {
            let core_req_feats: Vec<&'static str> = q_features
                .actions
                .iter()
                .chain(q_features.objects.iter())
                .chain(
                    q_features
                        .conditions
                        .iter()
                        .filter(|c| matches!(**c, "cond:hardship" | "cond:fixed_term")),
                )
                .copied()
                .collect();

            // Intersect posting lists across BOTH core canonical features AND residual stems
            let mut posting_lists: Vec<&Vec<usize>> = Vec::new();
            let mut all_present = true;
            for feat in &core_req_feats {
                if let Some(docs) = part.feature_postings.get(feat) {
                    posting_lists.push(docs);
                } else {
                    all_present = false;
                    break;
                }
            }
            if all_present {
                for st in &residual_stems {
                    if let Some(docs) = part.stem_postings.get(st) {
                        posting_lists.push(docs);
                    } else {
                        all_present = false;
                        break;
                    }
                }
            }

            if all_present && !posting_lists.is_empty() {
                posting_lists.sort_by_key(|v| v.len());
                let mut cand_docs = posting_lists[0].clone();
                for other in &posting_lists[1..] {
                    cand_docs.retain(|id| other.binary_search(id).is_ok());
                    if cand_docs.is_empty() {
                        break;
                    }
                }
                for doc_idx in cand_docs {
                    let v = &part.entries[doc_idx];
                    if !candidate_matches_units_and_polarity(
                        &v.tokens,
                        &req_units,
                        &req_numbers,
                        &req_privatives,
                        req_neg_eval,
                        input_locale,
                    ) {
                        continue;
                    }
                    let (_, cand_frame, _) =
                        extract_descriptive_features_and_frame(&v.tokens, input_locale, false);
                    if !q_frame.entails(&cand_frame) {
                        continue;
                    }
                    let mut score = (core_req_feats.len() as u64) * 500_000;
                    for (qi, st) in residual_stems.iter().enumerate() {
                        let df = part.stem_postings.get(st).map_or(1, |d| d.len() as u64);
                        let weight = 1_000_000 / (df + 3);
                        score += weight;
                        if v.tokens
                            .iter()
                            .any(|t| fold_turkish_loose(t) == residual_raws[qi])
                        {
                            score += weight / 3;
                        }
                    }
                    let hits = core_req_feats.len() + residual_stems.len();
                    best_quran.push((score, hits, v.surah, v.ayah));
                }
                best_quran.sort_by(|a, b| {
                    b.0.cmp(&a.0)
                        .then_with(|| b.1.cmp(&a.1))
                        .then_with(|| a.2.cmp(&b.2))
                        .then_with(|| a.3.cmp(&b.3))
                });
            }
        }
    }

    // 2. Hadith strict descriptive recall: require ALL distinguishing features & residual stems (zero 50% guessing!)
    let mut best_hadith: Vec<(u64, usize, SourceRefV2)> = Vec::new();
    let mut all_stems_for_hadith = residual_stems.clone();
    if all_stems_for_hadith.is_empty() {
        for t in &raw_toks {
            if t.chars().count() >= 3 && !is_recall_stopword(t, input_locale) {
                let st = stem_for_recall(t, input_locale);
                if st.chars().count() >= 3 && !all_stems_for_hadith.contains(&st) {
                    all_stems_for_hadith.push(st);
                }
            }
        }
    }
    if scope.allows_hadith()
        && all_stems_for_hadith.len() >= 2
        && q_features.actions.is_empty()
        && !q_features.conditions.contains("cond:hardship")
    {
        if input_locale == Locale::Ar {
            let mut acc: BTreeMap<u32, (u64, usize)> = BTreeMap::new();
            for st in &all_stems_for_hadith {
                if let Some(docs) = all_idx.hadith_ar.postings.get(st) {
                    let df = docs.len() as u64;
                    if df > 2000 {
                        continue;
                    }
                    let weight = 1_000_000 / (df + 3);
                    for &hidx in docs {
                        let rec = &engine.corpus.hadiths[hidx as usize];
                        if !scope.matches_hadith_collection(&rec.collection) {
                            continue;
                        }
                        let e = acc.entry(hidx).or_insert((0, 0));
                        e.0 += weight;
                        e.1 += 1;
                    }
                }
            }
            let min_hits = all_stems_for_hadith.len();
            for (hidx, (score, hits)) in acc {
                if hits >= min_hits && score >= 50_000 {
                    let rec = &engine.corpus.hadiths[hidx as usize];
                    let toks = tokenize_locale(&rec.text_ar, Locale::Ar);
                    if !candidate_matches_units_and_polarity(
                        &toks,
                        &req_units,
                        &req_numbers,
                        &req_privatives,
                        req_neg_eval,
                        Locale::Ar,
                    ) {
                        continue;
                    }
                    best_hadith.push((score, hits, hadith_record_to_ref(rec)));
                }
            }
        } else if !scope.allows_quran() && req_privatives.is_empty() {
            if let Some(pack) = bundle.locales.get(&input_locale) {
                let mut by_src: BTreeMap<String, (u64, usize)> = BTreeMap::new();
                let min_hits = all_stems_for_hadith.len();
                for claim in &bundle.claims {
                    if !claim.source_id.starts_with("hadith:") {
                        continue;
                    }
                    let coll = claim.source_id.split(':').nth(1).unwrap_or("");
                    if !scope.matches_hadith_collection(coll) {
                        continue;
                    }
                    let mut corpus_stems = BTreeSet::new();
                    if let Some(ti) = pack.topics.get(&claim.topic_id) {
                        for text in std::iter::once(&ti.label).chain(ti.aliases.iter()) {
                            for w in fold_turkish_loose(text).split_whitespace() {
                                let st = stem_for_recall(w, input_locale);
                                if st.chars().count() >= 3 && !is_recall_stopword(w, input_locale) {
                                    corpus_stems.insert(st);
                                }
                            }
                        }
                    }
                    let hits = all_stems_for_hadith
                        .iter()
                        .filter(|st| corpus_stems.contains(*st))
                        .count();
                    if hits >= min_hits {
                        let score = (hits as u64) * 200_000;
                        let entry = by_src.entry(claim.source_id.clone()).or_insert((0, 0));
                        if score > entry.0 {
                            *entry = (score, hits);
                        }
                    }
                }
                for (sid, (score, hits)) in by_src {
                    let mut parts = sid.splitn(4, ':');
                    if parts.next() == Some("hadith") {
                        if let (Some(c), Some(sch), Some(n)) =
                            (parts.next(), parts.next(), parts.next())
                        {
                            let scheme = if sch == "arabic" { "arabic" } else { "seq" };
                            best_hadith.push((
                                score,
                                hits,
                                SourceRefV2::Hadith {
                                    collection: c.to_string(),
                                    scheme,
                                    number: n.to_string(),
                                },
                            ));
                        }
                    }
                }
            }
        }
        best_hadith.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.cmp(&a.1))
                .then_with(|| a.2.source_id().cmp(&b.2.source_id()))
        });
    }

    let select_quran =
        |list: &Vec<(u64, usize, u16, u16)>| -> Option<(Vec<SourceRefV2>, RetrievalTrace)> {
            if list.is_empty() {
                return None;
            }
            // Ambiguous top tie -> abstain safely rather than picking an arbitrary candidate!
            if list.len() > 1 && list[0].0 == list[1].0 {
                return None;
            }
            let top = list[0].0;
            let sources: Vec<SourceRefV2> = list
                .iter()
                .filter(|(s, _, _, _)| *s * 10 >= top * 7)
                .take(3)
                .map(|(_, _, surah, ayah)| SourceRefV2::Quran {
                    surah: *surah,
                    ayah: *ayah,
                })
                .collect();
            let tr = q_features.to_trace(RetrievalStage::StrictDescriptive, 0, sources.len());
            Some((sources, tr))
        };

    if scope == SearchScopeV2::Quran {
        if let Some((sources, tr)) = select_quran(&best_quran) {
            let matched_translation = match input_locale {
                Locale::Tr => Some(TranslationLocale::Tr),
                Locale::En => Some(TranslationLocale::En),
                Locale::Ar => None,
            };
            return (
                Some(SearchHitsV2 {
                    sources,
                    matched_translation,
                    match_kind: SearchMatchKind::KeywordOrDescriptive,
                    retrieval_trace: tr.clone(),
                }),
                Some(tr),
            );
        }
        let unmatched = if best_quran.len() > 1 {
            0
        } else {
            core_miss_count(&q_features, &residual_stems)
        };
        let tr = q_features.to_trace(
            RetrievalStage::StrictDescriptive,
            unmatched,
            best_quran.len(),
        );
        return (None, Some(tr));
    }

    if !scope.allows_quran() {
        if best_hadith.is_empty() || (best_hadith.len() > 1 && best_hadith[0].0 == best_hadith[1].0)
        {
            let unmatched = if best_hadith.len() > 1 {
                0
            } else {
                core_miss_count(&q_features, &residual_stems)
            };
            return (
                None,
                Some(q_features.to_trace(
                    RetrievalStage::StrictDescriptive,
                    unmatched,
                    best_hadith.len(),
                )),
            );
        }
        let mut seen_s = BTreeSet::new();
        let sources: Vec<SourceRefV2> = best_hadith
            .into_iter()
            .filter(|(_, _, sr)| seen_s.insert(sr.source_id()))
            .take(3)
            .map(|(_, _, sr)| sr)
            .collect();
        let tr = q_features.to_trace(RetrievalStage::StrictDescriptive, 0, sources.len());
        return (
            Some(SearchHitsV2 {
                sources,
                matched_translation: None,
                match_kind: SearchMatchKind::KeywordOrDescriptive,
                retrieval_trace: tr.clone(),
            }),
            Some(tr),
        );
    }

    if !best_quran.is_empty() && (best_hadith.is_empty() || best_quran[0].0 >= best_hadith[0].0) {
        if let Some((sources, tr)) = select_quran(&best_quran) {
            let matched_translation = match input_locale {
                Locale::Tr => Some(TranslationLocale::Tr),
                Locale::En => Some(TranslationLocale::En),
                Locale::Ar => None,
            };
            return (
                Some(SearchHitsV2 {
                    sources,
                    matched_translation,
                    match_kind: SearchMatchKind::KeywordOrDescriptive,
                    retrieval_trace: tr.clone(),
                }),
                Some(tr),
            );
        }
    }
    if !best_hadith.is_empty() && !(best_hadith.len() > 1 && best_hadith[0].0 == best_hadith[1].0) {
        let mut seen_s = BTreeSet::new();
        let sources: Vec<SourceRefV2> = best_hadith
            .into_iter()
            .filter(|(_, _, sr)| seen_s.insert(sr.source_id()))
            .take(3)
            .map(|(_, _, sr)| sr)
            .collect();
        let tr = q_features.to_trace(RetrievalStage::StrictDescriptive, 0, sources.len());
        return (
            Some(SearchHitsV2 {
                sources,
                matched_translation: None,
                match_kind: SearchMatchKind::KeywordOrDescriptive,
                retrieval_trace: tr.clone(),
            }),
            Some(tr),
        );
    }
    let unmatched = core_miss_count(&q_features, &residual_stems);
    let tr = q_features.to_trace(RetrievalStage::StrictDescriptive, unmatched, 0);
    (None, Some(tr))
}

fn core_miss_count(q_features: &DescriptiveFeatures, residual_stems: &[String]) -> usize {
    (q_features.total_count() + residual_stems.len()).max(1)
}

fn contains_contiguous_tokens(haystack: &[String], needle: &[String]) -> bool {
    if needle.is_empty() || needle.len() > haystack.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|w| w == needle)
}

fn match_all_terms(haystack: &[String], needle: &[String]) -> Option<(bool, usize)> {
    // Check multiplicity via distinct positions
    let mut used = vec![false; haystack.len()];
    let mut positions = Vec::with_capacity(needle.len());
    let mut last_pos = 0usize;
    let mut ordered = true;

    for term in needle {
        let mut found = None;
        for (i, w) in haystack.iter().enumerate() {
            if !used[i] && w == term && i >= last_pos {
                found = Some(i);
                break;
            }
        }
        if found.is_none() {
            ordered = false;
            for (i, w) in haystack.iter().enumerate() {
                if !used[i] && w == term {
                    found = Some(i);
                    break;
                }
            }
        }
        let pos = found?;
        used[pos] = true;
        positions.push(pos);
        last_pos = pos;
    }

    let min_p = *positions.iter().min().unwrap_or(&0);
    let max_p = *positions.iter().max().unwrap_or(&0);
    Some((ordered, max_p - min_p + 1))
}
