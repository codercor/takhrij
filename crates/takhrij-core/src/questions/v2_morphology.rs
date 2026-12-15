//! Multilingual deterministic morphological analyzer, Arabic homograph disambiguator,
//! compositional lexeme matcher, and safe typo-suggestion vocabulary for Takhrij V2 (`TR / EN / AR`).
//!
//! Zero runtime LLM, zero embeddings, zero hardcoded topic IDs.

use std::collections::BTreeSet;

use super::contract::Locale;
use super::v2_engine::{LexEntry, Tok};
use super::v2_ir::{ByteSpan, MorphCandidate, MorphRole, SpanClass, TokenSpan};
use super::v2_retrieval::strip_arabic_diacritics_conservative;
use crate::types::HadithNumberScheme;

/// Disambiguation outcome for Arabic `دين` (`الدَّيْن` debt vs `الدِّين` religion vs unvocalized `الدين`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArabicDinReading {
    /// Explicitly vocalized with fatha (`الدَّيْن`/`الدَّين`) or unambiguous debt collocation.
    Debt,
    /// Explicitly vocalized with kasra (`الدِّين`/`دِين`) — means "religion", NEVER matches `borc`.
    Religion,
    /// Unvocalized `الدين`/`دين` without debt collocation — genuinely ambiguous, requires clarification.
    Ambiguous,
}

/// Strips Arabic proclitics strictly in canonical morphological order:
/// `[و|ف]? [ب|ل|ك]? (ال | لل)?` (never stripping `ال` before `و`, so `الوالدين` never becomes `الدين`).
pub fn strip_arabic_clitics_ordered(w: &str) -> Vec<&str> {
    let mut cands = Vec::with_capacity(6);
    cands.push(w);

    let mut stage1 = vec![w];
    for conj in ["و", "ف"] {
        if let Some(rest) = w.strip_prefix(conj) {
            if rest.chars().count() >= 3 {
                stage1.push(rest);
            }
        }
    }

    let mut stage2 = Vec::with_capacity(stage1.len() * 2);
    for s in stage1 {
        stage2.push(s);
        for prep in ["ب", "ل", "ك"] {
            if let Some(rest) = s.strip_prefix(prep) {
                if rest.chars().count() >= 3 {
                    stage2.push(rest);
                }
            }
        }
        if let Some(rest) = s.strip_prefix("لل") {
            if rest.chars().count() >= 3 {
                stage2.push(rest);
            }
        }
    }

    for s in stage2 {
        if !cands.contains(&s) {
            cands.push(s);
        }
        if let Some(bare) = s.strip_prefix("ال") {
            if bare.chars().count() >= 3 && !cands.contains(&bare) {
                cands.push(bare);
            }
        }
        // Indefinite accusative tanwin alif (`حديثا` -> `حديث`, `دليلا` -> `دليل`, `صبرا` -> `صبر`)
        if let Some(no_tanwin) = s.strip_suffix('ا') {
            if no_tanwin.chars().count() >= 3 && !cands.contains(&no_tanwin) {
                cands.push(no_tanwin);
            }
        }
    }
    cands
}

/// Checks if a normalized Arabic token is an inflected form of the homograph `دين` (NOT `والدين` or `ديون`).
fn is_arabic_din_surface(norm: &str) -> bool {
    let mut s = norm;
    if let Some(r) = s.strip_prefix('و').or_else(|| s.strip_prefix('ف')) {
        if matches!(r, "دين" | "الدين" | "بالدين" | "للدين" | "كدين" | "دينا")
        {
            s = r;
        }
    }
    if let Some(r) = s
        .strip_prefix('ب')
        .or_else(|| s.strip_prefix('ل'))
        .or_else(|| s.strip_prefix('ك'))
    {
        if matches!(r, "دين" | "الدين" | "لدين" | "دينا") {
            s = r;
        }
    }
    if let Some(r) = s.strip_prefix("لل") {
        if matches!(r, "دين") {
            s = r;
        }
    }
    if let Some(r) = s.strip_prefix("ال") {
        if matches!(r, "دين") {
            s = r;
        }
    }
    matches!(s, "دين" | "دينا")
}

/// Inspects raw Arabic diacritics on `دين` (`د` + fatha vs `د` + kasra) plus debt collocations.
pub fn classify_arabic_din_token(
    raw_tok: &str,
    all_norm_words: &[&str],
) -> Option<ArabicDinReading> {
    let norm = strip_arabic_diacritics_conservative(raw_tok);
    if !is_arabic_din_surface(&norm) {
        return None;
    }

    // Locate the dal (`د`) and inspect combining marks immediately attached to it.
    let chars: Vec<char> = raw_tok.chars().collect();
    let mut has_fatha = false;
    let mut has_kasra = false;
    for (i, &c) in chars.iter().enumerate() {
        if c == 'د' {
            let mut j = i + 1;
            while j < chars.len() {
                let m = chars[j];
                if ('\u{064B}'..='\u{065F}').contains(&m) || m == '\u{0670}' {
                    if m == '\u{064E}' {
                        has_fatha = true;
                    } else if m == '\u{0650}' {
                        has_kasra = true;
                    }
                    j += 1;
                } else {
                    break;
                }
            }
            break;
        }
    }

    if has_kasra && !has_fatha {
        return Some(ArabicDinReading::Religion);
    }
    if has_fatha && !has_kasra {
        return Some(ArabicDinReading::Debt);
    }

    // Unvocalized `الدين`/`دين`: allow ONLY when accompanied by unambiguous debt-domain collocations.
    let has_debt_context = all_norm_words.iter().any(|w| {
        let stripped = strip_arabic_clitics_ordered(w);
        stripped.iter().any(|c| {
            matches!(
                *c,
                "كتابة"
                    | "توثيق"
                    | "اجل"
                    | "مسمى"
                    | "معسر"
                    | "عسرة"
                    | "ميسرة"
                    | "تداين"
                    | "تداينتم"
                    | "تيسير"
                    | "انظار"
                    | "قرض"
                    | "سداد"
                    | "وفاء"
                    | "تصدق"
                    | "ديون"
                    | "استدانة"
                    | "مالي"
                    | "مالية"
            )
        })
    });
    if has_debt_context {
        Some(ArabicDinReading::Debt)
    } else {
        Some(ArabicDinReading::Ambiguous)
    }
}

/// Checks if a Turkish word carries productive verbal negation (`-mamak`, `-memek`, `-mamanin`,
/// `-madigi`, `-medigi`, `-maksizin`, `-miyor`, etc.), never false-triggering on nouns like `namaz`/`ramazan`.
pub fn has_tr_verbal_negation(word: &str) -> bool {
    if word.len() < 6 {
        return false;
    }
    // Non-negated nouns that happen to contain `ma`/`me` sequences
    if matches!(
        word,
        "merhamet"
            | "merhameti"
            | "merhametli"
            | "emanet"
            | "emaneti"
            | "emanetleri"
            | "tamamen"
            | "tamama"
            | "hamama"
            | "imama"
            | "imame"
    ) {
        return false;
    }
    const NEG_SUFFIXES: &[&str] = &[
        "mamak",
        "memek",
        "mama",
        "meme",
        "mamanin",
        "memenin",
        "mamasi",
        "memesi",
        "mamasini",
        "memesini",
        "mamasiyla",
        "memesiyle",
        "mamaya",
        "memeye",
        "mamaktan",
        "memekten",
        "mamakla",
        "memekle",
        "madigi",
        "medigi",
        "madigini",
        "medigini",
        "madigina",
        "medigina",
        "madigindan",
        "medigindan",
        "maksizin",
        "meksizin",
        "miyor",
        "muyor",
        "miyorsa",
        "muyorsa",
    ];
    if NEG_SUFFIXES
        .iter()
        .any(|suf| word.len() > suf.len() + 1 && word.ends_with(suf))
    {
        return true;
    }
    matches!(
        word,
        "tutmaz"
            | "kilmaz"
            | "yapmaz"
            | "etmez"
            | "vermez"
            | "almaz"
            | "olmaz"
            | "tutmadan"
            | "kilmadan"
            | "yapmadan"
            | "etmeden"
            | "vermeden"
            | "almadan"
            | "olmadan"
    )
}

/// Productive Turkish nominal declension matcher supporting plural, possessive, case,
/// relative `-ki`, copula `-dir`, consonant softening (`k/g`, `t/d`, `p/b`, `c/c`), and
/// common vowel-drop stems (`sabir->sabr`, `emir->emr`, `hukum->hukm`, `vakit->vakt`, `sukur->sukr`).
/// Strictly rejects privative (`-siz/-suz`) and verbal negation (`-mama/-meme`).
pub fn tr_inflected_noun(root: &str, word: &str) -> bool {
    if root == word {
        return true;
    }
    if root.len() < 3 || word.len() < root.len() {
        return false;
    }
    if has_tr_verbal_negation(word) {
        return false;
    }
    if word.len() > 5 && (word[3..].contains("siz") || word[3..].contains("suz")) {
        return false;
    }

    // Standard stem (exact or consonant-softened before vowel)
    if word.len() > root.len() && tr_nominal_suffix_match(root, word) {
        return true;
    }

    // Turkish high-vowel elision stems (`sabir` -> `sabr+i`, `emir` -> `emr+i`, `hukum` -> `hukm+u`, `vakit` -> `vakt+i`, `sukur` -> `sukr+u`)
    // Note: single-letter suffixes after elision have `word.len() == root.len()` (e.g. `sabir` -> `sabri`, `hukum` -> `hukmu`).
    if let Some(elided) = tr_vowel_elided_stem(root) {
        if word.starts_with(&elided) && word.len() > elided.len() {
            let suf = &word[elided.len()..];
            if suf.starts_with(['i', 'u', 'e', 'a']) && is_valid_tr_nominal_suffix(suf) {
                return true;
            }
        }
    }

    false
}

fn tr_vowel_elided_stem(root: &str) -> Option<String> {
    let b = root.as_bytes();
    if b.len() < 4 {
        return None;
    }
    // Pattern: ... + C + (i|u) + C (only last two chars, e.g. sabir, emir, hukum, vakit, sukur, isim, zikir)
    let penult = b[b.len() - 2];
    let last = b[b.len() - 1];
    if matches!(penult, b'i' | b'u')
        && !matches!(last, b'a' | b'e' | b'i' | b'o' | b'u')
        && matches!(
            root,
            "sabir" | "emir" | "hukum" | "vakit" | "sukur" | "isim" | "zikir" | "zulum" | "ozur"
        )
    {
        let mut s = String::with_capacity(root.len() - 1);
        s.push_str(&root[..root.len() - 2]);
        s.push(last as char);
        return Some(s);
    }
    None
}

fn tr_nominal_suffix_match(root: &str, word: &str) -> bool {
    if word.len() <= root.len() {
        return false;
    }
    let (base, suffix) = word.split_at(root.len());
    let vowel = suffix.starts_with(['i', 'u', 'e', 'a']);
    let softened = vowel
        && root[..root.len() - 1] == base[..base.len() - 1]
        && matches!(
            (root.as_bytes().last(), base.as_bytes().last()),
            (Some(b'k'), Some(b'g'))
                | (Some(b't'), Some(b'd'))
                | (Some(b'p'), Some(b'b'))
                | (Some(b'c'), Some(b'c'))
        );
    if base != root && !softened {
        return false;
    }
    is_valid_tr_nominal_suffix(suffix)
}

fn is_valid_tr_nominal_suffix(mut suf: &str) -> bool {
    if suf.is_empty() {
        return true;
    }
    // Optional plural
    if let Some(rest) = suf.strip_prefix("lar").or_else(|| suf.strip_prefix("ler")) {
        suf = rest;
        if suf.is_empty() {
            return true;
        }
    }
    // Optional possessive (`-imiz/-umuz/-iniz/-unuz/-si/-su/-i/-u/-im/-um` - Note: avoid eating standalone case suffixes prematurely)
    let poss_candidates: &[&str] = &[
        "", "imiz", "umuz", "iniz", "unuz", "miz", "muz", "niz", "nuz", "si", "su", "i", "u",
    ];
    for poss in poss_candidates {
        if let Some(after_poss) = suf.strip_prefix(poss) {
            if is_valid_tr_case_or_copula(after_poss, !poss.is_empty()) {
                return true;
            }
        }
    }
    false
}

fn is_valid_tr_case_or_copula(suf: &str, had_poss: bool) -> bool {
    if suf.is_empty() {
        return true;
    }
    // Optional copula / relative `-ki` tail
    let stripped_cop = suf
        .strip_suffix("dir")
        .or_else(|| suf.strip_suffix("dur"))
        .or_else(|| suf.strip_suffix("tir"))
        .or_else(|| suf.strip_suffix("tur"))
        .unwrap_or(suf);
    if stripped_cop.is_empty() {
        return true;
    }
    let core = stripped_cop.strip_suffix("ki").unwrap_or(stripped_cop);
    if core.is_empty() {
        return stripped_cop == "ki";
    }
    if had_poss {
        matches!(
            core,
            "ni" | "nu"
                | "na"
                | "ne"
                | "nda"
                | "nde"
                | "ndan"
                | "nden"
                | "nin"
                | "nun"
                | "nla"
                | "nle"
                | "yla"
                | "yle"
                | "i"
                | "u"
                | "a"
                | "e"
                | "in"
                | "un"
                | "da"
                | "de"
                | "dan"
                | "den"
                | "la"
                | "le"
        )
    } else {
        matches!(
            core,
            "la" | "le"
                | "yla"
                | "yle"
                | "dan"
                | "den"
                | "tan"
                | "ten"
                | "in"
                | "un"
                | "nin"
                | "nun"
                | "i"
                | "u"
                | "a"
                | "e"
                | "yi"
                | "yu"
                | "ya"
                | "ye"
                | "ni"
                | "nu"
                | "na"
                | "ne"
                | "da"
                | "de"
                | "ta"
                | "te"
                | "nda"
                | "nde"
                | "ndan"
                | "nden"
        )
    }
}

/// Productive Turkish lexicon word matching (nouns, verbal nouns `-mak/-mek`,
/// positive nominalized participles `olmasi <-> oldugunu`, plural-to-singular stems).
pub fn tr_word_eq(lex: &str, inp: &str, is_final: bool) -> bool {
    if lex == inp {
        return true;
    }
    if has_tr_verbal_negation(inp) {
        return false;
    }
    if !is_final {
        if matches!(
            (lex, inp),
            ("biri", "birisi")
                | ("birisi", "biri")
                | ("biriyle", "birisiyle")
                | ("birisiyle", "biriyle")
                | ("birinin", "birisinin")
                | ("birisinin", "birinin")
                | ("birini", "birisini")
                | ("birisini", "birini")
                | ("birine", "birisine")
                | ("birisine", "birine")
                | ("birinden", "birisinden")
                | ("birisinden", "birinden")
        ) {
            return true;
        }
        return tr_inflected_noun(lex, inp);
    }

    if tr_inflected_noun(lex, inp) {
        return true;
    }

    // Productive Turkish verbal-noun inflection (`-mak/-mek` -> `-ma/-me` + poss + case, or passive `-nma/-ilma`).
    if let Some(stem) = lex.strip_suffix("mak").or_else(|| lex.strip_suffix("mek")) {
        if stem.len() >= 2 && inp.starts_with(stem) {
            let suf = &inp[stem.len()..];
            if matches!(
                suf,
                "mak"
                    | "mek"
                    | "makla"
                    | "mekle"
                    | "maktan"
                    | "mekten"
                    | "ip"
                    | "up"
                    | "yip"
                    | "yup"
            ) {
                return true;
            }
            for vn_prefix in ["ma", "me", "nma", "nme", "ilma", "ilme", "ulma", "ulme"] {
                if let Some(after_vn) = suf.strip_prefix(vn_prefix) {
                    // Reject negation `-ma + ma` / `-me + me`!
                    if after_vn.starts_with("ma") || after_vn.starts_with("me") {
                        return false;
                    }
                    if is_valid_tr_nominal_suffix(after_vn)
                        || matches!(
                            after_vn,
                            "m" | "n"
                                | "si"
                                | "sini"
                                | "sinin"
                                | "sina"
                                | "sinda"
                                | "sindan"
                                | "siyla"
                                | "siyle"
                                | "miz"
                                | "mizin"
                                | "mizi"
                                | "miza"
                                | "mizda"
                                | "niz"
                                | "nizin"
                                | "nizi"
                                | "lari"
                                | "leri"
                                | "larin"
                                | "lerin"
                                | "larinin"
                                | "lerinin"
                                | "ya"
                                | "ye"
                                | "yi"
                                | "yu"
                                | "nin"
                                | "nun"
                                | "dan"
                                | "den"
                                | "da"
                                | "de"
                        )
                    {
                        return true;
                    }
                }
            }
        }
    }

    // Positive Turkish nominalized verbal noun <-> participial clause (`olmasi` <-> `oldugu`/`oldugunu`/`olduguna`)
    if let Some(stem) = lex
        .strip_suffix("masi")
        .or_else(|| lex.strip_suffix("mesi"))
    {
        if stem.len() >= 2 && inp.starts_with(stem) {
            let suf = &inp[stem.len()..];
            if matches!(
                suf,
                "dugu"
                    | "dugunu"
                    | "duguna"
                    | "dugunda"
                    | "dugundan"
                    | "digi"
                    | "digini"
                    | "digine"
                    | "diginde"
                    | "diginden"
                    | "tugu"
                    | "tugunu"
                    | "tuguna"
                    | "tigi"
                    | "tigini"
                    | "tigine"
            ) {
                return true;
            }
        }
    }

    // General Turkish plural-to-singular stem inflection (`ameller` <-> `amel`, `amellerin`)
    if let Some(base) = lex.strip_suffix("ler").or_else(|| lex.strip_suffix("lar")) {
        if base.len() >= 4 && tr_inflected_noun(base, inp) {
            return true;
        }
    }
    false
}

/// Productive English inflectional morphology matcher (`-s`, `-es`, `-ed`, `-ing`, `'s`,
/// silent-`e` drop, `-y`/`-ies`/`-ied`, final consonant doubling on short stems).
pub fn en_word_eq(lex: &str, inp: &str) -> bool {
    if lex == inp {
        return true;
    }
    let check_pair = |short: &str, long: &str| -> bool {
        if short.len() >= 3 && long.starts_with(short) {
            let suf = &long[short.len()..];
            if matches!(suf, "s" | "es" | "ed" | "ing" | "'s") {
                return true;
            }
            // Consonant doubling (`sin` -> `sinning`/`sinned`, `ban` -> `banning`/`banned`, `forbid` -> `forbidding`)
            if short.chars().last().is_some_and(|last| {
                !matches!(last, 'a' | 'e' | 'i' | 'o' | 'u' | 'w' | 'x' | 'y')
                    && (suf == format!("{last}ing") || suf == format!("{last}ed"))
            }) {
                return true;
            }
        }
        // Silent-`e` drop (`give` <-> `giving`, `backbite` <-> `backbiting`)
        if let Some(stem) = short.strip_suffix('e') {
            if stem.len() >= 3 && (long == format!("{stem}ing") || long == format!("{stem}ed")) {
                return true;
            }
        }
        // `-y` <-> `-ies`/`-ied` (`charity` <-> `charities`)
        if let Some(stem) = short.strip_suffix('y') {
            if stem.len() >= 3 && (long == format!("{stem}ies") || long == format!("{stem}ied")) {
                return true;
            }
        }
        false
    };
    check_pair(lex, inp) || check_pair(inp, lex)
}

/// Checks Arabic `أفعال` (`af'al`) broken-plural pattern between two clitic-stripped stems:
/// `ا + C1 + C2 + ا + C3` <-> `C1 + C2 + C3` (e.g. `اعمال` <-> `عمل`, `احكام` <-> `حكم`).
fn ar_afal_plural_eq(a: &str, b: &str) -> bool {
    let check = |pl: &str, sg: &str| -> bool {
        let pc: Vec<char> = pl.chars().collect();
        let sc: Vec<char> = sg.chars().collect();
        pc.len() == 5
            && sc.len() == 3
            && pc[0] == 'ا'
            && pc[3] == 'ا'
            && pc[1] == sc[0]
            && pc[2] == sc[1]
            && pc[4] == sc[2]
    };
    check(a, b) || check(b, a)
}

/// Checks Arabic sound feminine plural (`ـات` <-> `ـة`) between two clitic-stripped stems.
fn ar_fem_plural_eq(a: &str, b: &str) -> bool {
    let check = |pl: &str, sg: &str| -> bool {
        pl.strip_suffix("ات")
            .zip(sg.strip_suffix('ة'))
            .is_some_and(|(p, s)| p == s && s.chars().count() >= 2)
    };
    check(a, b) || check(b, a)
}

/// Arabic Form VIII masdar <-> finite verb derivation:
/// - Hollow: `اغتياب` (`ا C1 ت ي ا C3`) <-> `يغتاب` / `تغتاب` / `نغتاب` / `اغتاب` (`[يتنا] C1 ت ا C3`)
/// - Defective: `افتراء` (`ا C1 ت C2 ا ء`) <-> `افترى` / `يفتري` / `تفتري` (`[ايتن] C1 ت C2 [ىي]`)
/// - Sound: `اجتناب` (`ا C1 ت C2 ا C3`) <-> `يجتنب` / `تجتنب` (`[يتن] C1 ت C2 C3`)
fn ar_form8_verb_eq(a: &str, b: &str) -> bool {
    let check = |masdar: &str, verb: &str| -> bool {
        let mc: Vec<char> = masdar.chars().collect();
        let vc: Vec<char> = verb.chars().collect();
        // Hollow Form VIII: `اغتياب` (6 chars) <-> `يغتاب` (5 chars)
        if mc.len() == 6
            && vc.len() == 5
            && mc[0] == 'ا'
            && mc[2] == 'ت'
            && mc[3] == 'ي'
            && mc[4] == 'ا'
            && matches!(vc[0], 'ي' | 'ت' | 'ن' | 'ا')
            && vc[1] == mc[1]
            && vc[2] == 'ت'
            && vc[3] == 'ا'
            && vc[4] == mc[5]
        {
            return true;
        }
        // Defective Form VIII: `افتراء` (6 chars) <-> `افترى` / `يفتري` (5 chars)
        if mc.len() == 6
            && vc.len() == 5
            && mc[0] == 'ا'
            && mc[2] == 'ت'
            && mc[4] == 'ا'
            && mc[5] == 'ء'
            && matches!(vc[0], 'ا' | 'ي' | 'ت' | 'ن')
            && vc[1] == mc[1]
            && vc[2] == 'ت'
            && vc[3] == mc[3]
            && matches!(vc[4], 'ى' | 'ي')
        {
            return true;
        }
        // Sound Form VIII: `اجتناب` (6 chars) <-> `يجتنب` (5 chars)
        if mc.len() == 6
            && vc.len() == 5
            && mc[0] == 'ا'
            && mc[2] == 'ت'
            && mc[4] == 'ا'
            && mc[5] != 'ء'
            && matches!(vc[0], 'ي' | 'ت' | 'ن')
            && vc[1] == mc[1]
            && vc[2] == 'ت'
            && vc[3] == mc[3]
            && vc[4] == mc[5]
        {
            return true;
        }
        false
    };
    check(a, b) || check(b, a)
}

/// Arabic Form I hollow masdar <-> finite verb derivation:
/// - `صوم` (`C1 و C3`) or `صيام` (`C1 ي ا C3`) <-> `يصوم` / `تصوم` / `نصوم` (`[يتن] C1 و C3`) or `صام` (`C1 ا C3`)
///
/// Explicitly excludes `دين` (handled strictly by `classify_arabic_din_token`).
fn ar_form1_hollow_verb_eq(a: &str, b: &str) -> bool {
    if a == "دين" || b == "دين" {
        return false;
    }
    let check = |masdar: &str, verb: &str| -> bool {
        let mc: Vec<char> = masdar.chars().collect();
        let vc: Vec<char> = verb.chars().collect();
        let root_pair = if mc.len() == 3 && mc[1] == 'و' {
            Some((mc[0], mc[2]))
        } else if mc.len() == 4 && mc[1] == 'ي' && mc[2] == 'ا' {
            Some((mc[0], mc[3]))
        } else {
            None
        };
        let Some((c1, c3)) = root_pair else {
            return false;
        };
        // Imperfect `[ي|ت|ن] + C1 + و + C3` (`يصوم`, `تصوم`, `نصوم`)
        if vc.len() == 4
            && matches!(vc[0], 'ي' | 'ت' | 'ن')
            && vc[1] == c1
            && vc[2] == 'و'
            && vc[3] == c3
        {
            return true;
        }
        // Perfect `C1 + ا + C3` (`صام`)
        if vc.len() == 3 && vc[0] == c1 && vc[1] == 'ا' && vc[2] == c3 {
            return true;
        }
        false
    };
    check(a, b) || check(b, a)
}

/// Controlled Arabic lexicon word matching with ordered clitics, broken/sound plurals,
/// Form I hollow and Form VIII verbal derivations. Never conflates `ة` with `ه` or `ى` with `ي`.
pub fn ar_word_eq(lex: &str, inp: &str) -> bool {
    if lex == inp {
        return true;
    }
    let lc = strip_arabic_clitics_ordered(lex);
    let ic = strip_arabic_clitics_ordered(inp);
    for a in &lc {
        for b in &ic {
            if a == b
                || ar_afal_plural_eq(a, b)
                || ar_fem_plural_eq(a, b)
                || ar_form8_verb_eq(a, b)
                || ar_form1_hollow_verb_eq(a, b)
            {
                return true;
            }
        }
    }
    false
}

/// Intratopic compositional English recombination derived strictly from the active bundle's
/// OWN lexicon (zero hardcoded topic IDs):
/// 1. Same-topic verb + prepositional idiom tail: e.g. `gossip` + `behind someone's back`
///    (from `gossip` + `speaking behind someone's back` on the same topic).
/// 2. Same-topic verb + derived-adjective head noun: e.g. `charging` + `interest`
///    (from `charging usury` + `usurious interest` on the same topic where `usurious` shares
///    a >=4-char prefix with `usury`).
pub fn match_en_intratopic_composition<'a>(
    words: &[&str],
    lexicon: &'a [LexEntry],
) -> Option<(&'a LexEntry, usize)> {
    if words.len() < 2 {
        return None;
    }

    // Pattern 1: Single-word alias V + prepositional idiom tail (`behind ...`, `about ...`, `for ...`, `to ...`)
    // belonging to a multi-word alias of the SAME topic.
    for single in lexicon {
        if single.words.len() != 1 || !en_word_eq(&single.words[0], words[0]) {
            continue;
        }
        for multi in lexicon {
            if multi.topic_id != single.topic_id || multi.words.len() < 3 {
                continue;
            }
            if !matches!(
                multi.words[1].as_str(),
                "behind" | "about" | "for" | "to" | "with" | "from" | "between" | "in" | "on"
            ) {
                continue;
            }
            let tail = &multi.words[1..];
            if words.len() > tail.len()
                && tail
                    .iter()
                    .enumerate()
                    .all(|(i, tw)| en_word_eq(tw, words[1 + i]))
            {
                return Some((multi, 1 + tail.len()));
            }
        }
    }

    // Pattern 2: `[V, N1]` + `[Adj, N2]` on the SAME topic where `Adj` and `N1` share a >=4-char stem -> `[V, N2]`
    for vn in lexicon {
        if vn.words.len() != 2 || !en_word_eq(&vn.words[0], words[0]) {
            continue;
        }
        let n1 = &vn.words[1];
        if n1.len() < 4 {
            continue;
        }
        let stem4 = &n1[..4];
        for an in lexicon {
            if an.topic_id != vn.topic_id || an.words.len() != 2 {
                continue;
            }
            let adj = &an.words[0];
            let n2 = &an.words[1];
            if adj != n1 && adj.starts_with(stem4) && en_word_eq(n2, words[1]) {
                return Some((vn, 2));
            }
        }
    }

    None
}

/// Checks if an Arabic giving/discharging light masdar or imperfect verb (`اخراج`, `دفع`, `بذل`,
/// `نؤدي`, `يؤدي`, `تؤدي`, `نقيم`) is licensed for the matched topic based strictly on the topic's
/// own existing Arabic aliases (containing `ايتاء`, `اداء`, `اعطاء`, `انفاق`, `التصدق`, `اقامة`).
pub fn is_ar_giving_masdar_licensed_for_topic(
    word: &str,
    topic_id: &str,
    lexicon: &[LexEntry],
) -> bool {
    let cands = strip_arabic_clitics_ordered(word);
    let is_giving = cands.iter().any(|c| {
        matches!(
            *c,
            "اخراج"
                | "دفع"
                | "بذل"
                | "اداء"
                | "ايتاء"
                | "اعطاء"
                | "نؤدي"
                | "يؤدي"
                | "تؤدي"
                | "تؤدى"
                | "نخرج"
                | "يخرج"
                | "تخرج"
                | "ندفع"
                | "يدفع"
                | "تدفع"
                | "نؤتي"
                | "يؤتي"
                | "تؤتي"
                | "نقيم"
                | "يقيم"
                | "تقيم"
        )
    });
    if !is_giving {
        return false;
    }
    lexicon.iter().any(|e| {
        e.topic_id == topic_id
            && e.words.iter().any(|w| {
                strip_arabic_clitics_ordered(w).iter().any(|c| {
                    matches!(
                        *c,
                        "ايتاء"
                            | "اداء"
                            | "اعطاء"
                            | "انفاق"
                            | "تصدق"
                            | "صدقة"
                            | "زكاة"
                            | "اقامة"
                    )
                })
            })
    })
}

/// 1-edit Damerau-Levenshtein distance check (insertion, deletion, substitution, adjacent transposition)
/// on UTF-8 char slices, strictly for safe abstention suggestions (NEVER authorizes a grounded answer).
pub fn close_spelling_chars_min(a: &str, b: &str, min_len: usize) -> bool {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    if ac.len() < min_len || bc.len() < min_len || ac.len().abs_diff(bc.len()) > 1 {
        return false;
    }
    if ac == bc {
        return false;
    }
    let (s, l) = if ac.len() <= bc.len() {
        (&ac[..], &bc[..])
    } else {
        (&bc[..], &ac[..])
    };
    let n = s.iter().zip(l).take_while(|(x, y)| x == y).count();
    if s.len() < l.len() {
        return s[n..] == l[n + 1..];
    }
    n < s.len()
        && (s[n + 1..] == l[n + 1..]
            || (n + 1 < s.len()
                && s[n] == l[n + 1]
                && s[n + 1] == l[n]
                && s[n + 2..] == l[n + 2..]))
}

/// Collapses any single doubled adjacent character in `raw` to test exact typo-collapse candidates
/// while preserving original casing and diacritics (`Gıybbet` -> `Gıybet`, `obligaatory` -> `obligatory`,
/// `القرررآن` -> `القرآن`, `Sabıırla` -> `Sabırla`).
pub fn single_dedup_variants(raw: &str) -> Vec<String> {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = Vec::new();
    for i in 0..chars.len().saturating_sub(1) {
        if chars[i] == chars[i + 1] {
            let mut v = String::with_capacity(raw.len());
            for (idx, &ch) in chars.iter().enumerate() {
                if idx != i {
                    v.push(ch);
                }
            }
            if !out.contains(&v) {
                out.push(v);
            }
        }
    }
    out
}

/// Replaces the first exact occurrence of `old_tok` in `original` with `replacement` at token boundaries.
pub fn replace_token_in_question(
    original: &str,
    old_tok: &str,
    replacement: &str,
) -> Option<String> {
    let pos = original.find(old_tok)?;
    let mut out = String::with_capacity(original.len() + replacement.len());
    out.push_str(&original[..pos]);
    out.push_str(replacement);
    out.push_str(&original[pos + old_tok.len()..]);
    Some(out)
}

/// Checks if a Turkish/English/Arabic unknown token's single-dedup variant matches a known
/// lexicon, source, or predicate word. Returns the corrected raw word preserving casing.
pub(crate) fn find_typo_correction_for_token(
    tok: &Tok,
    locale: Locale,
    lexicon: &[LexEntry],
    is_known_word: &dyn Fn(&str) -> bool,
) -> Option<String> {
    if tok.norm.chars().count() < 4 {
        return None;
    }

    // 1. Try collapsing any single doubled character (handles doubled-letter typos with exact casing & inflections,
    //    e.g. `Sabıırla` -> `Sabırla`, `niyettlere` -> `niyetlere`, `hakkıında` -> `hakkında`, `القرررآن` -> `القرآن`!)
    for cand_raw in single_dedup_variants(&tok.raw) {
        let cand_norm = match locale {
            Locale::Tr => crate::normalize::normalize_latin(&cand_raw),
            Locale::En => super::v2_retrieval::fold_english_exact(&cand_raw),
            Locale::Ar => strip_arabic_diacritics_conservative(&cand_raw),
        };
        if cand_norm.is_empty() || cand_norm == tok.norm {
            continue;
        }
        if is_known_word(&cand_norm) {
            return Some(cand_raw);
        }
        // Check against lexicon words using the locale's own morphological matcher!
        let matches_lex = lexicon.iter().any(|entry| {
            entry.words.iter().any(|lw| match locale {
                Locale::Tr => tr_word_eq(lw, &cand_norm, true),
                Locale::En => en_word_eq(lw, &cand_norm),
                Locale::Ar => ar_word_eq(lw, &cand_norm),
            })
        });
        if matches_lex {
            return Some(cand_raw);
        }
    }

    // 2. Fallback: 1-edit match against canonical single-word lexicon aliases (substitutions/transpositions/deletions)
    let first_upper = tok.raw.chars().next().is_some_and(|c| c.is_uppercase());
    for entry in lexicon {
        if entry.words.len() == 1 && close_spelling_chars_min(&tok.norm, &entry.words[0], 4) {
            let alias = entry.raw_alias.trim();
            if first_upper && locale != Locale::Ar {
                let mut chs = alias.chars();
                if let Some(f) = chs.next() {
                    let mut cap = f.to_uppercase().to_string();
                    cap.push_str(chs.as_str());
                    return Some(cap);
                }
            }
            return Some(alias.to_string());
        }
    }

    None
}

// ============================================================================
// Productive Finite-State Morphological Analyzers (`Mimari-5 §2.1, §2.2`)
// ============================================================================

/// Vowel-elision nominal stem pairs in Turkish (`stem_elided -> lemma`).
pub(crate) fn reverse_tr_vowel_elision(elided: &str) -> Option<&'static str> {
    match elided {
        "metn" => Some("metin"),
        "sabr" => Some("sabir"),
        "emr" => Some("emir"),
        "hukm" => Some("hukum"),
        "vakt" => Some("vakit"),
        "ism" => Some("isim"),
        "zikr" => Some("zikir"),
        "sukr" => Some("sukur"),
        "sekl" => Some("sekil"),
        "akl" => Some("akil"),
        "kadr" => Some("kadir"),
        "huzn" => Some("huzun"),
        "ozr" => Some("ozur"),
        "zulm" => Some("zulum"),
        "asli" => Some("asil"),
        "asl" => Some("asil"),
        _ => None,
    }
}

fn unsoften_tr_final(stem: &str) -> Vec<String> {
    let mut out = vec![stem.to_string()];
    if let Some(prefix) = stem.strip_suffix('b') {
        out.push(format!("{prefix}p"));
    } else if let Some(prefix) = stem.strip_suffix('c') {
        out.push(format!("{prefix}c")); // already 'c' when folded; keep for clarity
    } else if let Some(prefix) = stem.strip_suffix('d') {
        out.push(format!("{prefix}t"));
    } else if let Some(prefix) = stem.strip_suffix('g') {
        out.push(format!("{prefix}k"));
    }
    if let Some(restored) = reverse_tr_vowel_elision(stem) {
        if !out.iter().any(|s| s == restored) {
            out.push(restored.to_string());
        }
    }
    out
}

/// Productively decomposes a folded Turkish token along nominal declension chains:
/// `stem + (plural -lAr)? + (possessive -(I)m/-(I)n/-(s)I/-(I)mIz/-(I)nIz)? + (case)? + (-kI)? + (-dIr)?`.
pub fn tr_nominal_lemmas(norm: &str) -> Vec<String> {
    let mut out = vec![norm.to_string()];
    if norm.len() < 3 {
        return out;
    }

    let copula_stripped = norm
        .strip_suffix("dir")
        .or_else(|| norm.strip_suffix("dur"))
        .or_else(|| norm.strip_suffix("tir"))
        .or_else(|| norm.strip_suffix("tur"))
        .unwrap_or(norm);

    let mut stage_cop = vec![norm];
    if copula_stripped != norm && copula_stripped.len() >= 2 {
        stage_cop.push(copula_stripped);
    }

    let mut stage_case = Vec::new();
    const CASES: &[&str] = &[
        "", "nin", "nun", "in", "un", "ndan", "nden", "nda", "nde", "na", "ne", "ni", "nu", "nla",
        "nle", "yla", "yle", "dan", "den", "tan", "ten", "da", "de", "ta", "te", "ya", "ye", "yi",
        "yu", "la", "le", "ki", "a", "e", "i", "u",
    ];
    for s in stage_cop {
        let no_ki = s.strip_suffix("ki").unwrap_or(s);
        let bases = if no_ki != s && no_ki.len() >= 2 {
            vec![s, no_ki]
        } else {
            vec![s]
        };
        for b in bases {
            for case_suf in CASES {
                if let Some(stem) = b.strip_suffix(case_suf) {
                    if stem.len() >= 2 && !stage_case.contains(&stem) {
                        stage_case.push(stem);
                    }
                }
            }
        }
    }

    let mut stage_poss = Vec::new();
    const POSS: &[&str] = &[
        "", "imiz", "umuz", "iniz", "unuz", "miz", "muz", "niz", "nuz", "si", "su", "im", "um",
        "in", "un", "i", "u",
    ];
    for s in stage_case {
        for poss_suf in POSS {
            if let Some(stem) = s.strip_suffix(poss_suf) {
                if stem.len() >= 2 && !stage_poss.contains(&stem) {
                    stage_poss.push(stem);
                }
            }
        }
    }

    let mut stage_pl = Vec::new();
    for s in stage_poss {
        stage_pl.push(s);
        if let Some(sg) = s.strip_suffix("lar").or_else(|| s.strip_suffix("ler")) {
            if sg.len() >= 2 && !stage_pl.contains(&sg) {
                stage_pl.push(sg);
            }
        }
    }

    for stem in stage_pl {
        for candidate in unsoften_tr_final(stem) {
            if candidate.len() >= 2 && !out.contains(&candidate) {
                out.push(candidate);
            }
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrVerbParse {
    pub stem: String,
    pub is_first_person: bool,
    pub is_second_person_or_polite: bool,
    pub is_passive: bool,
    pub is_negated: bool,
    pub is_infinitive_or_verbal_noun: bool,
    pub is_participle: bool,
}

/// Productively decomposes finite and non-finite Turkish verbs (`gösterir`, `gösterebilir`,
/// `açıklar`, `öğrenebilir`, `ettiğim`, `tutmamak`, `kılınmış`, `yasaklandı`, ...).
pub fn tr_analyze_verb(norm: &str) -> Vec<TrVerbParse> {
    let mut parses = Vec::new();
    if norm.len() < 2
        || matches!(
            norm,
            "mi" | "mu"
                | "midir"
                | "mudur"
                | "misin"
                | "musun"
                | "misiniz"
                | "musunuz"
                | "miyim"
                | "muyum"
                | "miyiz"
                | "muyuz"
                | "faiz"
                | "caiz"
                | "temiz"
                | "namaz"
                | "bizim"
                | "benim"
                | "sizin"
                | "kimin"
                | "tamam"
                | "hamam"
                | "imam"
        )
    {
        return parses;
    }

    // 1. Person endings on finite/participial forms (`1sg` = personal; `1pl` `-Iz/-yIz` = communal, NOT personal singular!)
    let person_rules: &[(&str, bool, bool)] = &[
        ("siniz", false, true),
        ("sunuz", false, true),
        ("iyim", true, false),
        ("uyum", true, false),
        ("iyiz", false, false),
        ("uyuz", false, false),
        ("yim", true, false),
        ("yum", true, false),
        ("yiz", false, false),
        ("yuz", false, false),
        ("im", true, false),
        ("um", true, false),
        ("maniz", false, true),
        ("meniz", false, true),
        ("man", false, true),
        ("men", false, true),
        ("sin", false, true),
        ("sun", false, true),
        ("iz", false, false),
        ("uz", false, false),
        ("arsam", true, false),
        ("ersem", true, false),
        ("irsam", true, false),
        ("ursam", true, false),
        ("masam", true, false),
        ("mesem", true, false),
        ("mazsam", true, false),
        ("mezsem", true, false),
        ("sam", true, false),
        ("sem", true, false),
        ("mam", true, false),
        ("mem", true, false),
        ("lar", false, false),
        ("ler", false, false),
        ("", false, false),
    ];

    for &(p_suf, is_1p, is_2p) in person_rules {
        let Some(after_p) = norm.strip_suffix(p_suf) else {
            continue;
        };
        if after_p.len() < 2 {
            continue;
        }
        // Tense / aspect / ability / verbal noun endings
        const TAM: &[(&str, bool, bool)] = &[
            ("ebilir", false, false),
            ("abilir", false, false),
            ("ebil", false, false),
            ("abil", false, false),
            ("iyor", false, false),
            ("uyor", false, false),
            ("acakt", false, false),
            ("ecekt", false, false),
            ("iyord", false, false),
            ("uyord", false, false),
            ("acak", false, false),
            ("ecek", false, false),
            ("mali", false, false),
            ("meli", false, false),
            ("mis", false, false),
            ("mus", false, false),
            ("digim", false, true),
            ("dugum", false, true),
            ("tigim", false, true),
            ("tugum", false, true),
            ("digi", false, true),
            ("dugu", false, true),
            ("tigi", false, true),
            ("tugu", false, true),
            ("dik", false, true),
            ("duk", false, true),
            ("tik", false, true),
            ("tuk", false, true),
            ("di", false, false),
            ("du", false, false),
            ("ti", false, false),
            ("tu", false, false),
            ("ir", false, false),
            ("ur", false, false),
            ("ar", false, false),
            ("er", false, false),
            ("r", false, false),
            ("mak", true, false),
            ("mek", true, false),
            ("ma", true, false),
            ("me", true, false),
            ("sa", false, false),
            ("se", false, false),
            ("", false, false),
        ];

        for &(tam_suf, is_vn, is_part) in TAM {
            // 2sg/2pl verbal-noun possessive (`paylasman`, `gostermeniz`) excludes TAM and non-verbal nouns (`zaman`, `ramazan`, `musluman`).
            if matches!(p_suf, "man" | "men" | "maniz" | "meniz")
                && (!tam_suf.is_empty()
                    || matches!(norm, "zaman" | "ramazan" | "musluman" | "duman" | "uzman"))
            {
                continue;
            }
            // Conditional/negated 1sg endings (`yaparsam`, `tutmam`) already stripped TAM/negation in `p_suf`.
            if matches!(
                p_suf,
                "arsam"
                    | "ersem"
                    | "irsam"
                    | "ursam"
                    | "masam"
                    | "mesem"
                    | "mazsam"
                    | "mezsem"
                    | "sam"
                    | "sem"
                    | "mam"
                    | "mem"
            ) && !tam_suf.is_empty()
            {
                continue;
            }
            // Bare person suffixes (`-im/-iz`) on non-verbal stems without TAM/copula must never parse as 1st-person finite verbs!
            if tam_suf.is_empty()
                && !p_suf.is_empty()
                && !matches!(
                    p_suf,
                    "iyim"
                        | "uyum"
                        | "siniz"
                        | "sunuz"
                        | "maniz"
                        | "meniz"
                        | "man"
                        | "men"
                        | "arsam"
                        | "ersem"
                        | "irsam"
                        | "ursam"
                        | "masam"
                        | "mesem"
                        | "mazsam"
                        | "mezsem"
                        | "sam"
                        | "sem"
                        | "mam"
                        | "mem"
                )
            {
                continue;
            }
            let Some(after_tam) = after_p.strip_suffix(tam_suf) else {
                continue;
            };
            // Single `-r` aorist allomorph attaches ONLY to vowel-final verb stems (`acikla-r`, `iste-r`, `soyle-r`).
            if tam_suf == "r" && !after_tam.ends_with(['a', 'e', 'i', 'u', 'o']) {
                continue;
            }
            if after_tam.len() < 2 {
                continue;
            }
            // Also unwrap aorist epenthetic vowel + ability stem (`gosterebilir` -> `goster`, `soyleyebilir` -> `soyle`)
            let mut candidates: Vec<(String, bool, bool)> = Vec::new();
            let mut s = after_tam.to_string();
            // Reverse final stop softening in Turkish verbs before vowel-initial suffixes (`eder->et`, `gider->git`, `emreder->emret`)
            if tam_suf.starts_with(['e', 'a', 'i', 'u']) {
                if let Some(pref) = s.strip_suffix('d') {
                    s = format!("{pref}t");
                }
            }
            let mut negated = false;
            if !tam_suf.starts_with('t') {
                if let Some(st) = s.strip_suffix("maz").or_else(|| s.strip_suffix("mez")) {
                    if st.len() >= 2 && st != "na" {
                        candidates.push((st.to_string(), true, false));
                    }
                } else if let Some(st) = (!tam_suf.is_empty() || !p_suf.is_empty())
                    .then(|| s.strip_suffix("ma").or_else(|| s.strip_suffix("me")))
                    .flatten()
                    .filter(|st| st.len() >= 2)
                {
                    candidates.push((st.to_string(), true, false));
                }
            }
            if tam_suf.starts_with("ebil") || tam_suf.starts_with("abil") {
                if let Some(st) = s.strip_suffix('y') {
                    if st.len() >= 2 {
                        s = st.to_string();
                    }
                }
            }
            if is_part {
                if let Some(prev) = reverse_tr_vowel_elision(&s) {
                    s = prev.to_string();
                }
            }
            if tam_suf.starts_with(['i', 'u']) && !s.ends_with(['a', 'e', 'i', 'u']) {
                // Vowel harmony for Turkish `-Iyor` open-vowel raising: front vowels take `e`, back vowels take `a`.
                let front_vowel = s
                    .chars()
                    .rev()
                    .find(|c| matches!(c, 'e' | 'i' | 'o' | 'u'))
                    .is_some_and(|v| matches!(v, 'e' | 'i'));
                // Note `normalize_latin` folds ö->o, ü->u, ı->i; keep front/back conservatively only for clear front `e`/`i` or `o`/`u` on known stems:
                if s.contains('i') && !s.contains('a') && !s.contains('u') {
                    candidates.push((format!("{s}e"), negated, false));
                } else {
                    candidates.push((format!("{s}a"), negated, false));
                    if front_vowel || s.contains('o') || s.contains('u') {
                        candidates.push((format!("{s}e"), negated, false));
                    }
                }
            }
            candidates.push((s.clone(), negated, false));
            for (mut stem_c, neg_c, _) in candidates {
                let mut passive_c = false;
                for p_pass in ["il", "ul", "in", "un", "lan", "len"] {
                    if let Some(base) = stem_c.strip_suffix(p_pass) {
                        if base.len() >= 3 {
                            stem_c = base.to_string();
                            passive_c = true;
                            break;
                        }
                    }
                }
                if !negated && has_tr_verbal_negation(norm) {
                    negated = true;
                }
                let eff_1p =
                    is_1p || (is_part && matches!(tam_suf, "digim" | "dugum" | "tigim" | "tugum"));
                let eff_vn = is_vn || matches!(p_suf, "man" | "men" | "maniz" | "meniz");
                let tp = TrVerbParse {
                    stem: stem_c,
                    is_first_person: eff_1p,
                    is_second_person_or_polite: is_2p,
                    is_passive: passive_c,
                    is_negated: neg_c || negated,
                    is_infinitive_or_verbal_noun: eff_vn,
                    is_participle: is_part,
                };
                if !parses.contains(&tp) {
                    parses.push(tp);
                }
            }
        }
    }
    parses
}

fn tr_classify_token(
    raw: &str,
    norm: &str,
    lexicon_words: &BTreeSet<String>,
) -> Vec<MorphCandidate> {
    let mut out = Vec::new();
    let lemmas = tr_nominal_lemmas(norm);
    let verb_parses = tr_analyze_verb(norm);

    // 1. Nominal roles from productive lemmas
    let mut nom_roles = BTreeSet::new();
    let mut best_lemma = norm.to_string();
    for lm in &lemmas {
        if lexicon_words.contains(lm) {
            nom_roles.insert(MorphRole::TopicLexeme);
            best_lemma = lm.clone();
        }
        match lm.as_str() {
            "sure" | "ayet" | "kuran" => {
                nom_roles.insert(MorphRole::QuranTypeNoun);
                best_lemma = lm.clone();
            }
            "hadis" | "rivayet" => {
                nom_roles.insert(MorphRole::HadithTypeNoun);
                best_lemma = lm.clone();
            }
            "metin" | "lafiz" | "ibare" | "yazi" | "orijinal" | "numara" | "numarali" | "baski" => {
                if lm == "yazi" {
                    nom_roles.insert(MorphRole::MetaSpeechVerb);
                } else {
                    nom_roles.insert(MorphRole::TextUnitNoun);
                }
                best_lemma = lm.clone();
            }
            "arapca" => {
                nom_roles.insert(MorphRole::ArabicOnlyMarker);
                best_lemma = lm.clone();
            }
            "turkce" => {
                nom_roles.insert(MorphRole::TranslationMarker(Some(
                    super::contract::TranslationLocale::Tr,
                )));
                best_lemma = lm.clone();
            }
            "ingilizce" => {
                nom_roles.insert(MorphRole::TranslationMarker(Some(
                    super::contract::TranslationLocale::En,
                )));
                best_lemma = lm.clone();
            }
            "meal" | "tercume" | "ceviri" => {
                nom_roles.insert(MorphRole::TranslationGenericMarker);
                best_lemma = lm.clone();
            }
            "anlam" | "mana" | "tanim" | "tarif" => {
                nom_roles.insert(MorphRole::DefinitionMarker);
                best_lemma = lm.clone();
            }
            "hikmet" | "sebep" | "amac" | "gaye" => {
                nom_roles.insert(MorphRole::PurposeMarker);
                best_lemma = lm.clone();
            }
            "haram" | "gunah" | "yasak" => {
                if matches!(
                    norm,
                    "yasagi" | "yasagina" | "yasagini" | "yasakligi" | "haramligi"
                ) {
                    nom_roles.insert(MorphRole::NominalizedRulingMarker(super::Kind::Prohibition));
                } else {
                    nom_roles.insert(MorphRole::DeonticPredicate(super::Kind::Prohibition));
                }
                best_lemma = lm.clone();
            }
            "farz" | "vacip" | "gerekli" | "zorunlu" | "yukumlu" | "yukumluluk" => {
                if matches!(norm, "farzligi" | "farziyeti" | "farzlar" | "farzlari") {
                    if matches!(norm, "farzlar" | "farzlari") {
                        nom_roles.insert(MorphRole::FiqhDetailNoun);
                    } else {
                        nom_roles.insert(MorphRole::NominalizedRulingMarker(super::Kind::Duty));
                    }
                } else {
                    nom_roles.insert(MorphRole::DeonticPredicate(super::Kind::Duty));
                }
                best_lemma = lm.clone();
            }
            "sart" | "rukun" => {
                nom_roles.insert(MorphRole::FiqhDetailNoun);
                best_lemma = lm.clone();
            }
            "sorum" => {
                nom_roles.insert(MorphRole::ExplainVerb);
                best_lemma = lm.clone();
            }
            "soru" | "soz" | "makale" | "konusma" | "ifade" => {
                nom_roles.insert(MorphRole::MetaSpeechVerb);
                best_lemma = lm.clone();
            }
            "konu" => {
                if matches!(norm, "konusunda" | "konusunu" | "konusu" | "konuda") {
                    nom_roles.insert(MorphRole::NeutralConnector);
                } else {
                    nom_roles.insert(MorphRole::MetaSpeechVerb);
                }
                best_lemma = lm.clone();
            }
            "delil" | "hukum" | "bilgi" => {
                nom_roles.insert(MorphRole::EvidenceMarker);
                best_lemma = lm.clone();
            }
            _ => {}
        }
    }

    // 2. Closed grammatical / syntactic classes (pronouns, quantifiers, question particles)
    match norm {
        "bana" => {
            // Syntactic binding resolves whether Viewer or Subject! Emit BOTH candidates so grammar picks by governing verb.
            nom_roles.insert(MorphRole::PronounSpeakerViewer);
            nom_roles.insert(MorphRole::PronounSpeakerSubject);
        }
        "benim" | "bence" | "benimle" | "kendim" | "hastayim" | "hastayken" | "hamileyim"
        | "seferiyim" | "yolcuyum" | "hastaligim" | "hastaligimla" | "durumumda" | "ozel"
        | "fetva" | "kredim" | "ilacimi" => {
            nom_roles.insert(MorphRole::PronounSpeakerSubject);
        }
        "kime" | "kimlere" | "kimler" | "kim" => {
            nom_roles.insert(MorphRole::PronounAgentInterrogative);
        }
        "her" | "butun" | "tum" | "daima" | "surekli" => {
            nom_roles.insert(MorphRole::UniversalQuantifier);
        }
        "kosul" | "kosulda" | "sartta" | "durumda" | "halde" | "hasta" | "yolcu" | "hastalik"
        | "yolculuk" => {
            nom_roles.insert(MorphRole::ConditionalMarker);
        }
        "istisna" | "kaza" | "muaf" | "mazeret" | "ertele" | "erteleyebilir" => {
            nom_roles.insert(MorphRole::ExceptionMarker);
        }
        "neden" | "nicin" | "niye" => {
            nom_roles.insert(MorphRole::PurposeMarker);
        }
        "degil" | "degildir" | "hayir" | "yok" => {
            nom_roles.insert(MorphRole::NegationMarker);
        }
        "sira" | "seq" | "sequential" => {
            nom_roles.insert(MorphRole::SchemeMarker(HadithNumberScheme::Sequential));
        }
        "mi" | "mu" | "midir" | "mudur" | "misin" | "musun" | "misiniz" | "musunuz" | "miyim"
        | "muyum" | "miyiz" | "muyuz" | "su" | "sunu" | "bu" | "bunu" | "buna" | "o" | "onu"
        | "oldugu" | "oldugunu" | "olduguna" | "ne" | "neler" | "neyi" | "neye" | "nasil"
        | "hangi" | "hangisi" | "hangisiydi" | "var" | "hakkinda" | "ilgili" | "gore" | "dair"
        | "uzerine" | "icin" | "ile" | "ve" | "veya" | "ya" | "ki" | "bir" | "sey" | "lutfen"
        | "mumkun" | "mumkunse" | "simdiden" | "tesekkur" | "tesekkurler" | "yanit"
        | "yanitiniz" | "cevap" | "cevabiniz" | "merak" | "selam" | "merhaba" | "islamda"
        | "islam" | "dinen" | "peki" | "acaba" | "kelime" | "kelimesi" | "kelimesini"
        | "derken" | "kastediliyor" | "kastedilir" | "kastedilen" | "geliyor" | "gelir"
        | "degerlendirilir" | "degerlendiriliyor" | "olculur" | "ileti" | "sorum" | "husus"
        | "hususta" | "hususunda" | "hususla" | "bagli" | "arasinda" => {
            nom_roles.insert(MorphRole::NeutralConnector);
        }
        _ => {}
    }

    if !nom_roles.is_empty() {
        out.push(MorphCandidate {
            lemma: best_lemma,
            roles: nom_roles,
            is_first_person: matches!(
                norm,
                "benim"
                    | "bana"
                    | "bence"
                    | "benimle"
                    | "miyim"
                    | "muyum"
                    | "hastayim"
                    | "hastayken"
                    | "hamileyim"
                    | "seferiyim"
                    | "yolcuyum"
                    | "hastaligim"
                    | "hastaligimla"
                    | "durumumda"
                    | "kredim"
                    | "ilacimi"
            ),
            is_passive: false,
            is_negated: has_tr_verbal_negation(norm) || matches!(norm, "degil" | "degildir"),
            is_question_inflected: matches!(
                norm,
                "mi" | "mu"
                    | "midir"
                    | "mudur"
                    | "misin"
                    | "musun"
                    | "misiniz"
                    | "musunuz"
                    | "miyim"
                    | "muyum"
            ),
            rule_tag: "tr_nom",
        });
    }

    // 3. Productive verbal roles from FST decomposition
    let has_specific_verb_role = verb_parses.iter().any(|vp| {
        matches!(
            vp.stem.as_str(),
            "paylas"
                | "goster"
                | "bil"
                | "ogren"
                | "ezberle"
                | "yayinla"
                | "naklet"
                | "nakled"
                | "danis"
                | "aktar"
                | "alintila"
                | "ver"
                | "getir"
                | "ac"
                | "sun"
                | "gonder"
                | "ilet"
                | "acikla"
                | "anlat"
                | "belirt"
                | "soyle"
                | "bildir"
                | "sor"
                | "izah"
                | "tanimla"
                | "iste"
                | "yaz"
                | "oku"
                | "konus"
                | "bahset"
                | "tartis"
                | "incele"
                | "arastir"
                | "degin"
                | "zikret"
                | "emret"
                | "emred"
                | "yasakla"
                | "et"
                | "ed"
                | "diy"
                | "yap"
                | "sagla"
                | "say"
                | "kastet"
                | "kasted"
                | "tani"
        )
    });
    for vp in verb_parses {
        let mut vroles = BTreeSet::new();
        match vp.stem.as_str() {
            "goster" | "paylas" | "ver" | "getir" | "ac" | "sun" | "aktar" | "gonder" | "ilet" => {
                vroles.insert(MorphRole::DisplayVerb);
                if vp.is_infinitive_or_verbal_noun && !vp.is_second_person_or_polite {
                    vroles.insert(MorphRole::MetaSpeechVerb);
                }
            }
            "kastet" | "kasted" => {
                if vp.is_passive {
                    vroles.insert(MorphRole::DefinitionMarker);
                } else {
                    vroles.insert(MorphRole::ExplainVerb);
                }
            }
            "acikla" | "anlat" | "belirt" | "soyle" | "bildir" | "ogren" | "et" | "sor"
            | "izah" | "tanimla" | "iste" | "de" | "danis" => {
                if vp.stem == "et" {
                    if norm.starts_with("ettig") || vp.is_first_person {
                        vroles.insert(MorphRole::ExplainVerb);
                    }
                } else {
                    vroles.insert(MorphRole::ExplainVerb);
                }
                if (vp.stem == "sor"
                    && (vp.is_infinitive_or_verbal_noun || !vp.is_second_person_or_polite))
                    || (matches!(
                        vp.stem.as_str(),
                        "anlat" | "acikla" | "soyle" | "ogren" | "bildir" | "tanimla"
                    ) && vp.is_infinitive_or_verbal_noun)
                {
                    vroles.insert(MorphRole::MetaSpeechVerb);
                }
            }
            "diy" => {
                // `diyor` ("says")
                vroles.insert(MorphRole::ExplainVerb);
            }
            "yaz" | "oku" | "konus" | "bahset" | "tartis" | "incele" | "arastir" | "degin"
            | "zikret" | "bil" | "ezberle" | "yayinla" | "naklet" | "nakled" | "alintila" => {
                if matches!(vp.stem.as_str(), "yaz" | "oku" | "naklet" | "nakled")
                    && (!vp.is_infinitive_or_verbal_noun || vp.is_second_person_or_polite)
                {
                    vroles.insert(MorphRole::DisplayVerb);
                }
                if !vp.is_second_person_or_polite {
                    vroles.insert(MorphRole::MetaSpeechVerb);
                }
            }
            "yap" | "sagla" | "say" | "tani" => {
                if vp.is_passive || vp.is_participle || !vp.is_first_person {
                    vroles.insert(MorphRole::NeutralConnector);
                }
            }
            "emret" | "emred" | "yasakla" | "haram" => {
                if vp.stem.starts_with("emre") {
                    vroles.insert(MorphRole::DeonticPredicate(super::Kind::Duty));
                } else {
                    vroles.insert(MorphRole::DeonticPredicate(super::Kind::Prohibition));
                }
            }
            "ol" => {
                if !vp.is_infinitive_or_verbal_noun && !vp.is_participle {
                    vroles.insert(MorphRole::ContentVerb);
                } else {
                    vroles.insert(MorphRole::NeutralConnector);
                }
            }
            _ => {
                if !has_specific_verb_role
                    && !nom_has_function_word(norm)
                    && (vp.is_first_person || vp.is_negated || lexicon_words.contains(&vp.stem))
                {
                    vroles.insert(MorphRole::ContentVerb);
                }
            }
        }
        if !vroles.is_empty() {
            out.push(MorphCandidate {
                lemma: vp.stem,
                roles: vroles,
                is_first_person: vp.is_first_person,
                is_passive: vp.is_passive,
                is_negated: vp.is_negated,
                is_question_inflected: false,
                rule_tag: "tr_verb",
            });
        }
    }

    let _ = raw;
    out
}

pub fn en_morph_lemmas(norm: &str) -> Vec<String> {
    let mut out = vec![norm.to_string()];
    let irr = match norm {
        "shown" | "showed" | "showing" | "shows" => Some("show"),
        "given" | "gave" | "giving" | "gives" => Some("give"),
        "told" | "telling" | "tells" => Some("tell"),
        "written" | "wrote" | "writing" | "writes" => Some("write"),
        "spoken" | "spoke" | "speaking" | "speaks" => Some("speak"),
        "forbidden" | "forbade" | "forbidding" | "forbids" => Some("forbid"),
        "said" | "saying" | "says" => Some("say"),
        "meant" | "meaning" | "means" => Some("mean"),
        "taught" | "teaching" | "teaches" => Some("teach"),
        "paid" | "paying" | "pays" => Some("pay"),
        "taken" | "took" | "taking" | "takes" => Some("take"),
        "known" | "knew" | "knowing" | "knows" => Some("know"),
        "reconciliation" => Some("reconcile"),
        "payment" | "payments" => Some("pay"),
        "accusation" | "accusations" | "accusing" => Some("accuse"),
        "verses" => Some("verse"),
        "ayahs" => Some("ayah"),
        "surahs" => Some("surah"),
        "hadiths" => Some("hadith"),
        "texts" => Some("text"),
        "translations" => Some("translation"),
        "circumstances" => Some("circumstance"),
        _ => None,
    };
    if let Some(base) = irr {
        if !out.iter().any(|s| s == base) {
            out.push(base.to_string());
        }
    }
    if norm.len() >= 4 {
        for suf in ["ies", "ied", "ing", "ed", "es", "s", "'s"] {
            if let Some(stem) = norm.strip_suffix(suf) {
                if stem.len() >= 3 {
                    let cand = if suf == "ies" || suf == "ied" {
                        format!("{stem}y")
                    } else {
                        stem.to_string()
                    };
                    if !out.contains(&cand) {
                        out.push(cand);
                    }
                    if matches!(suf, "ing" | "ed") {
                        let with_e = format!("{stem}e");
                        if !out.contains(&with_e) {
                            out.push(with_e);
                        }
                    }
                }
            }
        }
    }
    out
}

fn en_classify_token(norm: &str, lexicon_words: &BTreeSet<String>) -> Vec<MorphCandidate> {
    let mut out = Vec::new();
    let lemmas = en_morph_lemmas(norm);
    let mut roles = BTreeSet::new();
    let mut best = norm.to_string();

    for lm in &lemmas {
        if lexicon_words.contains(lm) {
            roles.insert(MorphRole::TopicLexeme);
            best = lm.clone();
        }
        match lm.as_str() {
            "surah" | "sura" | "verse" | "ayah" | "ayat" | "quran" | "chapter" => {
                roles.insert(MorphRole::QuranTypeNoun);
                best = lm.clone();
            }
            "hadith" | "narration" => {
                roles.insert(MorphRole::HadithTypeNoun);
                best = lm.clone();
            }
            "text" | "wording" | "original" | "script" | "number" | "numbering" | "edition" => {
                roles.insert(MorphRole::TextUnitNoun);
                best = lm.clone();
            }
            "arabic" => {
                roles.insert(MorphRole::ArabicOnlyMarker);
                best = lm.clone();
            }
            "turkish" => {
                roles.insert(MorphRole::TranslationMarker(Some(
                    super::contract::TranslationLocale::Tr,
                )));
                best = lm.clone();
            }
            "english" => {
                roles.insert(MorphRole::TranslationMarker(Some(
                    super::contract::TranslationLocale::En,
                )));
                best = lm.clone();
            }
            "translation" | "translate" => {
                roles.insert(MorphRole::TranslationGenericMarker);
                best = lm.clone();
            }
            "show" | "display" | "share" | "give" | "provide" | "cite" | "quote" | "bring"
            | "print" | "read" | "see" | "view" | "pull" | "fetch" | "retrieve" | "check"
            | "look" | "post" | "publish" | "send" | "forward" | "copy" => {
                roles.insert(MorphRole::DisplayVerb);
                if matches!(
                    lm.as_str(),
                    "read" | "quote" | "cite" | "post" | "publish" | "send" | "forward" | "copy"
                ) {
                    roles.insert(MorphRole::MetaSpeechVerb);
                }
                best = lm.clone();
            }
            "explain" | "clarify" | "tell" | "describe" | "state" | "inform" | "answer"
            | "know" | "wonder" | "learn" | "ask" | "question" | "report" | "point" => {
                roles.insert(MorphRole::ExplainVerb);
                if matches!(lm.as_str(), "ask" | "learn" | "report") {
                    roles.insert(MorphRole::MetaSpeechVerb);
                }
                best = lm.clone();
            }
            "talk" | "speak" | "discuss" | "mention" | "write" | "study" | "debate"
            | "memorize" | "recite" | "research" | "repeat" | "circulate" => {
                roles.insert(MorphRole::MetaSpeechVerb);
                best = lm.clone();
            }
            "forbid" | "forbidden" | "prohibit" | "prohibited" | "sin" | "sinful" | "haram"
            | "unlawful" => {
                roles.insert(MorphRole::DeonticPredicate(super::Kind::Prohibition));
                best = lm.clone();
            }
            "obligatory" | "mandatory" | "required" | "require" | "compulsory" | "duty"
            | "must" | "command" | "commanded" => {
                roles.insert(MorphRole::DeonticPredicate(super::Kind::Duty));
                best = lm.clone();
            }
            "mean" | "meaning" | "definition" | "define" => {
                roles.insert(MorphRole::DefinitionMarker);
                best = lm.clone();
            }
            "why" | "purpose" | "reason" => {
                roles.insert(MorphRole::PurposeMarker);
                best = lm.clone();
            }
            _ => {}
        }
    }

    match norm {
        "me" | "my" | "mine" | "myself" => {
            roles.insert(MorphRole::PronounSpeakerViewer);
            roles.insert(MorphRole::PronounSpeakerSubject);
        }
        "i" | "i'm" | "im" | "i'd" | "personal" | "fatwa" => {
            roles.insert(MorphRole::PronounSpeakerSubject);
        }
        "who" | "whom" => {
            roles.insert(MorphRole::PronounAgentInterrogative);
        }
        "all" | "every" | "always" => {
            roles.insert(MorphRole::UniversalQuantifier);
        }
        "circumstance" | "circumstances" | "under" | "if" | "sick" | "ill" | "travel"
        | "traveling" => {
            roles.insert(MorphRole::ConditionalMarker);
        }
        "exempt" | "exception" => {
            roles.insert(MorphRole::ExceptionMarker);
        }
        "not" | "never" | "without" | "no" => {
            roles.insert(MorphRole::NegationMarker);
        }
        "seq" | "sequential" => {
            roles.insert(MorphRole::SchemeMarker(HadithNumberScheme::Sequential));
        }
        "can" | "could" | "would" | "may" | "might" | "should" | "do" | "does" | "did" | "is"
        | "are" | "was" | "were" | "be" | "been" | "have" | "has" | "there" | "the" | "a"
        | "an" | "of" | "to" | "for" | "in" | "on" | "about" | "from" | "with" | "and" | "or"
        | "we" | "us" | "our" | "you" | "your" | "this" | "that" | "it" | "what" | "which"
        | "how" | "say" | "says" | "any" | "whether" | "following" | "thanks" | "thank"
        | "advance" | "answer" | "appreciate" | "please" | "like" | "mind" | "want" | "islam"
        | "islamic" | "evidence" | "proof" | "during" | "upon" | "unto" | "among"
        | "concerning" | "regarding" | "they" | "them" | "their" | "one's" | "ones" | "someone"
        | "somebody" | "believer" | "believers" | "believing" | "innocent" | "daily" | "then"
        | "falsely" | "being" | "deal" | "dealing" | "taking" | "ease" | "even" | "same"
        | "counts" | "count" | "calls" | "call" | "taught" | "describes" | "reconcile" | "al"
        | "subject" | "matter" => {
            roles.insert(MorphRole::NeutralConnector);
        }
        _ => {}
    }

    if !roles.is_empty() {
        out.push(MorphCandidate {
            lemma: best,
            roles,
            is_first_person: matches!(
                norm,
                "i" | "i'm" | "im" | "i'd" | "me" | "my" | "mine" | "myself"
            ),
            is_passive: norm.ends_with("ed")
                || matches!(norm, "forbidden" | "required" | "mandated"),
            is_negated: matches!(norm, "not" | "never" | "n't" | "without"),
            is_question_inflected: false,
            rule_tag: "en_morph",
        });
    }
    out
}

fn ar_classify_token(
    raw: &str,
    norm: &str,
    lexicon_words: &BTreeSet<String>,
) -> Vec<MorphCandidate> {
    let mut out = Vec::new();
    let mut roles = BTreeSet::new();
    let mut best = norm.to_string();
    let mut cands = strip_arabic_clitics_ordered(norm);
    // Strip attached 1sg `-ني`, 2sg/2pl `-ك`/`-كم`, 3sg `-ه`/`-ها`, and productive 2pl imperfect `-وا` (`تذكروا` -> `تذكر`)
    for &c in &cands.clone() {
        if let Some(v) = c.strip_suffix("ني") {
            if v.chars().count() >= 2 && !cands.contains(&v) {
                cands.push(v);
                roles.insert(MorphRole::PronounSpeakerViewer);
            }
        }
        if let Some(v) = c.strip_suffix("كم").or_else(|| c.strip_suffix('ك')) {
            if v.chars().count() >= 3 && !cands.contains(&v) {
                cands.push(v);
            }
        }
        if let Some(v) = c.strip_suffix("ها").or_else(|| c.strip_suffix('ه')) {
            if v.chars().count() >= 3 && !matches!(v, "الل" | "ايا" | "الي") && !cands.contains(&v)
            {
                cands.push(v);
            }
        }
        if c.starts_with('ت') && c.chars().count() >= 5 {
            if let Some(v) = c.strip_suffix("وا") {
                if !cands.contains(&v) {
                    cands.push(v);
                }
            }
        }
    }

    for &c in &cands {
        if lexicon_words.contains(c) {
            roles.insert(MorphRole::TopicLexeme);
            best = c.to_string();
        }
        match c {
            "سوره" | "سورة" | "ايه" | "آيه" | "آية" | "اية" | "ايات" | "آيات" | "قران" | "قرآن"
            | "قرانية" | "قرآنية" | "قراني" | "قرآني" => {
                roles.insert(MorphRole::QuranTypeNoun);
                best = c.to_string();
            }
            "حديث" | "احاديث" | "روايه" | "رواية" => {
                roles.insert(MorphRole::HadithTypeNoun);
                best = c.to_string();
            }
            "نص" | "متن" | "رقم" | "ترقيم" | "اصلي" => {
                roles.insert(MorphRole::TextUnitNoun);
                best = c.to_string();
            }
            "عربي" | "عربيه" | "عربية" => {
                roles.insert(MorphRole::ArabicOnlyMarker);
                best = c.to_string();
            }
            "تركي" | "تركيه" | "تركية" => {
                roles.insert(MorphRole::TranslationMarker(Some(
                    super::contract::TranslationLocale::Tr,
                )));
                best = c.to_string();
            }
            "انجليزي" | "انجليزيه" | "انجليزية" | "انكليزيه" | "انكليزية" =>
            {
                roles.insert(MorphRole::TranslationMarker(Some(
                    super::contract::TranslationLocale::En,
                )));
                best = c.to_string();
            }
            "ترجمه" | "ترجمة" => {
                roles.insert(MorphRole::TranslationGenericMarker);
                best = c.to_string();
            }
            "اعرض" | "أعرض" | "عرض" | "ارني" | "أرني" | "ار" | "أر" | "اظهر" | "أظهر" | "تذكر"
            | "اذكر" | "أذكر" | "اقرا" | "أقرأ" | "هات" | "شارك" | "مشاركة" | "اكتب" | "أكتب"
            | "انقل" | "أنقل" | "قراءة" | "قراءه" | "رؤية" | "رؤيه" | "تورد" | "اورد" | "أورد"
            | "يورد" | "اطلاع" | "نقل" => {
                roles.insert(MorphRole::DisplayVerb);
                if matches!(
                    c,
                    "تذكر"
                        | "اذكر"
                        | "أذكر"
                        | "اقرا"
                        | "أقرأ"
                        | "قراءة"
                        | "قراءه"
                        | "مشاركة"
                        | "عرض"
                        | "نقل"
                ) {
                    roles.insert(MorphRole::MetaSpeechVerb);
                }
                best = c.to_string();
            }
            "توضح" | "وضح" | "توضيح" | "تشرح" | "شرح" | "تبين" | "بين" | "اعرف" | "أعرف"
            | "معرفة" | "سؤال" | "سؤالي" | "اود" | "أود" | "تدلني" | "دلني" =>
            {
                roles.insert(MorphRole::ExplainVerb);
                if matches!(c, "سؤال" | "معرفة" | "توضيح" | "شرح") {
                    roles.insert(MorphRole::MetaSpeechVerb);
                }
                best = c.to_string();
            }
            "تحدث" | "يتحدث" | "تتكلم" | "يتكلم" | "سأل" | "يسال" | "يكتب" | "كتابه" | "كتابة"
            | "يقرا" | "تطرق" | "نشر" | "حفظ" | "تلاوة" | "تعلم" | "تعليم" | "مناقشة" =>
            {
                roles.insert(MorphRole::MetaSpeechVerb);
                best = c.to_string();
            }
            "حرام" | "محرم" | "محرمة" | "نهي" | "نهى" | "ذنب" | "ذنوب" | "اثم" =>
            {
                roles.insert(MorphRole::DeonticPredicate(super::Kind::Prohibition));
                best = c.to_string();
            }
            "فرض" | "فريضة" | "فريضه" | "فرائض" | "واجب" | "يجب" | "تجب" | "الزام" =>
            {
                roles.insert(MorphRole::DeonticPredicate(super::Kind::Duty));
                best = c.to_string();
            }
            "مقصد" | "معنى" | "مقصود" | "تعريف" | "يقصد" | "تقصد" => {
                roles.insert(MorphRole::DefinitionMarker);
                best = c.to_string();
            }
            "لماذا" | "حكمه" | "حكمة" | "علة" | "عله" | "سبب" => {
                roles.insert(MorphRole::PurposeMarker);
                best = c.to_string();
            }
            "تسلسلي" => {
                roles.insert(MorphRole::SchemeMarker(HadithNumberScheme::Sequential));
            }
            "ثابت" | "ثابته" | "ثابتة" | "مذكور" | "مذكورة" | "مذكوره" | "متعلق" | "متعلقه"
            | "متعلقة" | "شأن" | "شان" | "يرخص" | "رخصة" | "رخصه" | "مجرد" | "ابرياء"
            | "أبرياء" | "رمي" | "صح" | "تعد" | "يعد" | "بينهم" | "لمن" | "كان" | "ثم" | "شهر"
            | "افطار" | "إفطار" => {
                roles.insert(MorphRole::NeutralConnector);
            }
            _ => {}
        }
    }

    if raw.contains("عليّ")
        || matches!(
            norm,
            "علي"
                | "مرضي"
                | "اصوم"
                | "أصوم"
                | "حالتي"
                | "فتوى"
                | "شخصي"
                | "بنفسي"
                | "انني"
                | "اني"
                | "لانني"
                | "لاني"
                | "افطر"
                | "أفطر"
        )
    {
        roles.insert(MorphRole::PronounSpeakerSubject);
    }
    if matches!(norm, "لي" | "ني") {
        roles.insert(MorphRole::PronounSpeakerViewer);
    }
    if matches!(norm, "سؤالي" | "اود" | "أود" | "اريد" | "أريد") {
        roles.insert(MorphRole::NeutralConnector);
    }
    if matches!(norm, "كل" | "جميع" | "دائما") {
        roles.insert(MorphRole::UniversalQuantifier);
    }
    if matches!(norm, "احوال" | "أحوال" | "مريض" | "مسافر" | "مرض" | "سفر")
    {
        roles.insert(MorphRole::ConditionalMarker);
    }
    if matches!(
        norm,
        "هل" | "ما"
            | "ماذا"
            | "كيف"
            | "من"
            | "في"
            | "عن"
            | "على"
            | "الى"
            | "إلى"
            | "ان"
            | "أن"
            | "هو"
            | "هي"
            | "بين"
            | "مع"
            | "لك"
            | "لدي"
            | "يمكن"
            | "يمكنك"
            | "يمكنكم"
            | "يمكنني"
            | "يلي"
            | "يقول"
            | "تقول"
            | "ورد"
            | "جاء"
            | "شكرا"
            | "شكراً"
            | "مقدما"
            | "مقدماً"
            | "اجابه"
            | "اجابة"
            | "إجابة"
            | "الاجابه"
            | "الاجابة"
            | "الإجابة"
            | "السلام"
            | "عليكم"
            | "الاسلام"
            | "الإسلام"
            | "دليل"
            | "بالتحديد"
            | "تحديدا"
            | "بالضبط"
            | "فضلك"
            | "لو"
            | "سمحت"
            | "تكرمت"
            | "فضل"
            | "فضلا"
            | "ارجوك"
    ) {
        roles.insert(MorphRole::NeutralConnector);
    }

    if !roles.is_empty() {
        out.push(MorphCandidate {
            lemma: best,
            roles,
            is_first_person: raw.contains("عليّ")
                || matches!(
                    norm,
                    "علي"
                        | "لي"
                        | "ني"
                        | "ارني"
                        | "أرني"
                        | "سؤالي"
                        | "اود"
                        | "أود"
                        | "مرضي"
                        | "اصوم"
                        | "أصوم"
                        | "حالتي"
                        | "بنفسي"
                ),
            is_passive: false,
            is_negated: matches!(norm, "لا" | "ليس" | "ليست" | "لم" | "لن" | "غير"),
            is_question_inflected: norm == "هل",
            rule_tag: "ar_morph",
        });
    }
    out
}

/// Extracts quoted byte ranges (`"`, `“”`, `«»`, `﴿﴾`) in `raw`.
pub fn extract_quote_spans_v2(raw: &str) -> Vec<ByteSpan> {
    let mut out = Vec::new();
    let mut open: Option<(usize, char)> = None;
    for (idx, ch) in raw.char_indices() {
        let close_expected = match ch {
            '"' => Some('"'),
            '“' => Some('”'),
            '«' => Some('»'),
            '﴿' => Some('﴾'),
            _ => None,
        };
        match (open, close_expected) {
            (None, Some(exp)) => {
                open = Some((idx, exp));
            }
            (Some((st, exp)), _) if ch == exp => {
                out.push(ByteSpan::new(st, idx + ch.len_utf8()));
                open = None;
            }
            _ => {}
        }
    }
    out
}

fn is_lexical_stopword(w: &str) -> bool {
    matches!(
        w,
        "bir"
            | "ve"
            | "veya"
            | "ya"
            | "ile"
            | "icin"
            | "bu"
            | "su"
            | "o"
            | "her"
            | "ne"
            | "mi"
            | "mu"
            | "midir"
            | "mudur"
            | "misin"
            | "misiniz"
            | "da"
            | "de"
            | "ki"
            | "the"
            | "a"
            | "an"
            | "of"
            | "to"
            | "for"
            | "in"
            | "on"
            | "at"
            | "by"
            | "and"
            | "or"
            | "with"
            | "from"
            | "about"
            | "this"
            | "that"
            | "it"
            | "is"
            | "are"
            | "be"
            | "can"
            | "could"
            | "would"
            | "may"
            | "should"
            | "must"
            | "do"
            | "does"
            | "what"
            | "which"
            | "who"
            | "how"
            | "why"
            | "when"
            | "if"
            | "not"
            | "عن"
            | "في"
            | "من"
            | "على"
            | "الى"
            | "إلى"
            | "و"
            | "او"
            | "أو"
            | "ما"
            | "ماذا"
            | "هل"
            | "كيف"
            | "لماذا"
            | "ان"
            | "أن"
            | "لا"
            | "مع"
            | "بين"
            | "كل"
            | "ben"
            | "sen"
            | "biz"
            | "siz"
            | "onlar"
            | "bana"
            | "sana"
            | "bize"
            | "size"
            | "i"
            | "me"
            | "my"
            | "you"
            | "your"
            | "yourself"
            | "we"
            | "us"
            | "our"
            | "he"
            | "him"
            | "his"
            | "she"
            | "they"
            | "them"
            | "their"
            | "هو"
            | "هي"
            | "هم"
            | "انت"
            | "أنت"
            | "نحن"
            | "انا"
            | "أنا"
            | "لك"
            | "لي"
    )
}

fn nom_has_function_word(norm: &str) -> bool {
    is_lexical_stopword(norm)
        || matches!(
            norm,
            "sey"
                | "sunu"
                | "bunu"
                | "buna"
                | "onu"
                | "hakkinda"
                | "ilgili"
                | "gore"
                | "dair"
                | "uzerine"
                | "lutfen"
                | "simdiden"
                | "tesekkur"
                | "tesekkurler"
                | "yanit"
                | "yanitiniz"
                | "cevap"
                | "cevabiniz"
                | "merak"
                | "selam"
                | "merhaba"
                | "islam"
                | "islamda"
                | "dinen"
                | "peki"
        )
}

/// Tokenizes `raw` with exact UTF-8 byte spans, preserving quote spans and attaching
/// Precomputes the morpholexical vocabulary set (`BTreeSet<String>`) once per `QuestionBundle`
/// and locale so request-time `analyze_tokens_v2_with_lex_words` performs zero per-lexicon
/// stem/inflection expansions per query.
pub fn build_lex_word_set(locale: Locale, lexicon: &[LexEntry]) -> BTreeSet<String> {
    let is_generic_frame_word = |w: &str| {
        is_lexical_stopword(w)
            || matches!(
                w,
                "sor"
                    | "iste"
                    | "konus"
                    | "yaz"
                    | "oku"
                    | "et"
                    | "ol"
                    | "bil"
                    | "gor"
                    | "ver"
                    | "al"
                    | "gel"
                    | "git"
                    | "tut"
                    | "kil"
                    | "yap"
                    | "de"
                    | "soyle"
                    | "acikla"
                    | "anlat"
                    | "paylas"
                    | "goster"
                    | "say"
                    | "ask"
                    | "give"
                    | "take"
                    | "read"
                    | "write"
                    | "speak"
                    | "tell"
                    | "know"
                    | "make"
                    | "do"
                    | "want"
                    | "like"
                    | "need"
                    | "question"
                    | "answer"
                    | "word"
                    | "text"
                    | "verse"
                    | "hadith"
                    | "surah"
                    | "sura"
                    | "ayah"
                    | "ayet"
                    | "sure"
                    | "metin"
                    | "kuran"
                    | "قران"
                    | "قرآن"
                    | "سورة"
                    | "اية"
                    | "آية"
                    | "حديث"
                    | "نص"
                    | "acik"
                    | "oldugu"
                    | "oldugunu"
                    | "olduguna"
                    | "olup"
                    | "olan"
                    | "eden"
                    | "edilen"
                    | "yapilan"
                    | "kimsedir"
                    | "kimse"
                    | "birisi"
                    | "insan"
                    | "biri"
                    | "kendi"
                    | "gibi"
                    | "kadar"
                    | "gore"
            )
    };
    let mut lex_words = BTreeSet::new();
    for entry in lexicon {
        for w in &entry.words {
            if !is_generic_frame_word(w) {
                lex_words.insert(w.clone());
                match locale {
                    Locale::Tr => {
                        for lm in tr_nominal_lemmas(w) {
                            if lm.len() >= 5 && !is_generic_frame_word(&lm) {
                                lex_words.insert(lm);
                            }
                        }
                        for vp in tr_analyze_verb(w) {
                            if vp.stem.len() >= 5 && !is_generic_frame_word(&vp.stem) {
                                lex_words.insert(vp.stem);
                            }
                        }
                    }
                    Locale::En => {
                        for lm in en_morph_lemmas(w) {
                            if lm.len() >= 4 && !is_generic_frame_word(&lm) {
                                lex_words.insert(lm);
                            }
                        }
                    }
                    Locale::Ar => {
                        for cl in strip_arabic_clitics_ordered(w) {
                            if cl.chars().count() >= 4 && !is_generic_frame_word(cl) {
                                lex_words.insert(cl.to_string());
                            }
                        }
                    }
                }
            }
        }
    }
    lex_words
}

/// Segments raw user text into byte-bounded tokens (respecting quoted spans) and attaches
/// finite-state morphological analyses (`TR / EN / AR`) using raw `LexEntry` slices.
pub fn analyze_tokens_v2(
    raw: &str,
    locale: Locale,
    lexicon: &[LexEntry],
) -> (Vec<ByteSpan>, Vec<TokenSpan>) {
    let lex_words = build_lex_word_set(locale, lexicon);
    analyze_tokens_v2_with_lex_words(raw, locale, &lex_words)
}

/// Fast path over a precomputed morpholexical `lex_words` set (`QuestionBundle::lex_word_set_for`).
pub fn analyze_tokens_v2_with_lex_words(
    raw: &str,
    locale: Locale,
    lex_words: &BTreeSet<String>,
) -> (Vec<ByteSpan>, Vec<TokenSpan>) {
    let quote_spans = extract_quote_spans_v2(raw);

    let is_sep = |c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '?' | '؟'
                    | '!'
                    | ','
                    | '،'
                    | ';'
                    | '؛'
                    | '('
                    | ')'
                    | '['
                    | ']'
                    | '"'
                    | '“'
                    | '”'
                    | '«'
                    | '»'
                    | '﴿'
                    | '﴾'
                    | '—'
                    | '–'
            )
    };

    let mut raw_tokens: Vec<(usize, usize)> = Vec::new();
    let mut cur_start: Option<usize> = None;
    for (idx, c) in raw.char_indices() {
        if is_sep(c) {
            if let Some(st) = cur_start.take() {
                raw_tokens.push((st, idx));
            }
        } else if cur_start.is_none() {
            cur_start = Some(idx);
        }
    }
    if let Some(st) = cur_start {
        raw_tokens.push((st, raw.len()));
    }

    // Trim trailing sentence punctuation (`.:` except inside numeric coords like `112:1` or `2699.01` or `hadith:muslim:seq:1220`)
    let mut tokens = Vec::new();
    for (st, mut en) in raw_tokens {
        while en > st {
            let tail = raw[st..en].chars().next_back().unwrap();
            if matches!(tail, '.' | ':' | '\'') {
                en -= tail.len_utf8();
            } else {
                break;
            }
        }
        let mut s = st;
        while s < en {
            let head = raw[s..en].chars().next().unwrap();
            if matches!(head, '.' | ':' | '\'') {
                s += head.len_utf8();
            } else {
                break;
            }
        }
        if s >= en {
            continue;
        }
        let raw_tok = &raw[s..en];
        let in_quotes = quote_spans
            .iter()
            .any(|q| s >= q.start_byte && en <= q.end_byte);
        let norm = match locale {
            Locale::Tr => crate::normalize::normalize_latin(raw_tok),
            Locale::En => {
                super::v2_retrieval::fold_english_exact(&raw_tok.replace(['’', '‘'], "'"))
            }
            Locale::Ar => strip_arabic_diacritics_conservative(raw_tok),
        };
        let analyses = if in_quotes {
            vec![]
        } else {
            match locale {
                Locale::Tr => tr_classify_token(raw_tok, &norm, lex_words),
                Locale::En => en_classify_token(&norm, lex_words),
                Locale::Ar => ar_classify_token(raw_tok, &norm, lex_words),
            }
        };
        let assigned_class = if in_quotes {
            SpanClass::QuoteContent
        } else if analyses.is_empty() {
            SpanClass::UnresolvedConstraint
        } else {
            SpanClass::PropositionPart
        };
        tokens.push(TokenSpan {
            raw: raw_tok.to_string(),
            norm,
            span: ByteSpan::new(s, en),
            in_quotes,
            analyses,
            assigned_class,
        });
    }

    (quote_spans, tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arabic_din_homograph_distinguishes_religion_debt_and_ambiguous() {
        assert_eq!(
            classify_arabic_din_token("الدِّين", &["ماذا", "يقول", "القران", "عن", "الدين"]),
            Some(ArabicDinReading::Religion)
        );
        assert_eq!(
            classify_arabic_din_token("الدِّين", &["ما", "الدليل", "على", "كتابة", "الدين"]),
            Some(ArabicDinReading::Religion)
        );
        assert_eq!(
            classify_arabic_din_token("الدَّيْن", &["ماذا", "يقول", "القران", "عن", "الدين"]),
            Some(ArabicDinReading::Debt)
        );
        assert_eq!(
            classify_arabic_din_token("الدَّين", &["ما", "الايات", "عن", "الدين"]),
            Some(ArabicDinReading::Debt)
        );
        assert_eq!(
            classify_arabic_din_token("الدين", &["ماذا", "يقول", "القران", "عن", "الدين"]),
            Some(ArabicDinReading::Ambiguous)
        );
        assert_eq!(
            classify_arabic_din_token("الدين", &["ما", "الدليل", "على", "كتابة", "الدين"]),
            Some(ArabicDinReading::Debt)
        );
        // Never misclassify "الوالدين" (parents) as din/dayn!
        assert_eq!(
            classify_arabic_din_token("الوالدين", &["بر", "الوالدين"]),
            None
        );
        assert_eq!(
            classify_arabic_din_token("للوالدين", &["دعاء", "للوالدين"]),
            None
        );
    }

    #[test]
    fn tr_en_ar_productive_morphology() {
        assert!(tr_inflected_noun("giybet", "giybetini"));
        assert!(tr_inflected_noun("ayet", "ayetlerini"));
        assert!(tr_inflected_noun("borc", "borcla"));
        assert!(tr_word_eq("tutmak", "tutmamizin", true));
        assert!(!tr_word_eq("tutmak", "tutmamanin", true));
        assert!(!tr_word_eq("tutmak", "tutmamak", true));
        assert!(tr_word_eq("olmasi", "oldugunu", true));
        assert!(!tr_word_eq("olmasi", "olmadigini", true));
        assert!(has_tr_verbal_negation("tutmamak"));
        assert!(has_tr_verbal_negation("tutmamanin"));
        assert!(!has_tr_verbal_negation("tutmamizin"));

        assert!(en_word_eq("paying", "pay"));
        assert!(en_word_eq("backbite", "backbiting"));
        assert!(en_word_eq("charity", "charities"));

        assert!(ar_word_eq("اغتياب", "يغتاب"));
        assert!(ar_word_eq("افتراء", "افترى"));
        assert!(ar_word_eq("صوم", "يصوم"));
        assert!(ar_word_eq("صيام", "يصوم"));
        assert!(ar_word_eq("حديث", "حديثا"));
    }
}
