//! Trilingual (TR / EN / AR) explicit reference parser for V2 (`03 §5`, `04 §2`).
//!
//! Resolves explicit Quran verse/range references and Hadith collection lookups
//! across Turkish, English, and Arabic with strict bounds, surah-name agreement,
//! exact hadith sub-number strings (`2699.01` != `2699.1`), ambiguity detection
//! (`Müslim 2699` -> `ambiguous` with exact sub-number suggestions), and strict
//! mixed-intent rejection (never ignoring extra normative/personal clauses).

use crate::TakhrijEngine;
use crate::normalize::{normalize_arabic, normalize_latin};
use crate::types::HadithNumberScheme;

use super::contract::{Locale, ReasonV2, TranslationLocale};
use super::v2_morphology::{ar_word_eq, en_morph_lemmas, tr_analyze_verb, tr_nominal_lemmas};

/// Canonical resolved source target for V2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceRefV2 {
    Quran {
        surah: u16,
        ayah: u16,
    },
    Hadith {
        collection: String,
        scheme: &'static str, // "arabic" or "seq"
        number: String,
    },
}

impl SourceRefV2 {
    pub fn source_id(&self) -> String {
        match self {
            Self::Quran { surah, ayah } => format!("quran:{surah}:{ayah}"),
            Self::Hadith {
                collection,
                scheme,
                number,
            } => format!("hadith:{collection}:{scheme}:{number}"),
        }
    }
}

/// Explicit translation preference detected in a reference request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExplicitTranslation {
    /// User asked for a translation and a supported locale (`tr` or `en`) applies.
    Requested(TranslationLocale),
    /// User explicitly requested the original Arabic text only (no translation).
    ArabicOriginalOnly,
    /// User requested two conflicting target translation languages in one turn.
    Conflict,
    /// User explicitly asked for a translation that is not bundled (e.g., French, German, or Arabic-to-Arabic translation).
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranslationRequest {
    Locale(TranslationLocale),
    ArabicOnly,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefOutcome {
    NotReference,
    Resolved {
        sources: Vec<SourceRefV2>,
        explicit_translation: Option<TranslationRequest>,
    },
    Abstain {
        reason: ReasonV2,
        suggestions: Vec<String>,
    },
}

/// Converts Arabic-Indic (`٠..٩`) and Extended Arabic-Indic (`۰..۹`) digits to ASCII.
pub fn normalize_digits(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '٠'..='٩' => out.push((b'0' + (c as u32 - '٠' as u32) as u8) as char),
            '۰'..='۹' => out.push((b'0' + (c as u32 - '۰' as u32) as u8) as char),
            '–' | '—' | '−' => out.push('-'),
            '٫' => out.push('.'),
            _ => out.push(c),
        }
    }
    out
}

pub fn format_quran_reference(
    engine: &TakhrijEngine,
    surah: u16,
    ayah: u16,
    locale: Locale,
) -> String {
    if let Some(meta) = engine.corpus.get_surah(surah) {
        let name = match locale {
            Locale::Tr => meta.name_tr.as_str(),
            Locale::En => meta.name_en.as_str(),
            Locale::Ar => meta.name_ar.as_str(),
        };
        format!("{name} {surah}:{ayah}")
    } else {
        format!("{surah}:{ayah}")
    }
}

/// Returns true iff `muslim` has an Arabic-numberless sequential record whose `hadith_number`
/// collides with `arabic_num`.
pub fn muslim_collides_with_seq_only(engine: &TakhrijEngine, arabic_num: &str) -> bool {
    engine
        .corpus
        .lookup_hadith_records("muslim", arabic_num, HadithNumberScheme::Sequential)
        .into_iter()
        .any(|r| r.hadith_number == arabic_num && r.arabic_number.is_empty())
}

/// Returns true iff `muslim` has BOTH an exact integer `arabic_number == arabic_num` record
/// AND fractional sub-variants (`arabic_num.xx`, e.g. `48`, `48.02`, `48.03`).
pub fn muslim_has_arabic_subnumbers(engine: &TakhrijEngine, arabic_num: &str) -> bool {
    if arabic_num.contains('.') {
        return false;
    }
    let recs =
        engine
            .corpus
            .lookup_hadith_records("muslim", arabic_num, HadithNumberScheme::Arabic);
    recs.len() > 1 && recs.iter().any(|r| r.arabic_number == arabic_num)
}

/// Returns true iff a Muslim `arabic` number needs an explicit Arabic-scheme label so copying
/// the rendered display reference round-trips unambiguously to the exact record.
pub fn muslim_needs_explicit_arabic_label(engine: &TakhrijEngine, arabic_num: &str) -> bool {
    muslim_collides_with_seq_only(engine, arabic_num)
        || muslim_has_arabic_subnumbers(engine, arabic_num)
}

pub fn format_hadith_reference(
    engine: &TakhrijEngine,
    collection: &str,
    scheme: &str,
    number: &str,
    locale: Locale,
) -> String {
    if let Some(coll) = engine
        .corpus
        .collections
        .iter()
        .find(|c| c.id == collection)
    {
        let name = match locale {
            Locale::Tr => coll.name_tr.as_str(),
            Locale::En => coll.name.as_str(),
            Locale::Ar => coll.name_ar.as_str(),
        };
        if collection == "muslim" {
            if scheme == "seq" {
                return match locale {
                    Locale::Tr => format!("{name} (sıra no: {number})"),
                    Locale::En => format!("{name} (seq #{number})"),
                    Locale::Ar => format!("{name} (تسلسلي {number})"),
                };
            }
            if scheme == "arabic" && muslim_needs_explicit_arabic_label(engine, number) {
                return match locale {
                    Locale::Tr => format!("{name} (Arapça no: {number})"),
                    Locale::En => format!("{name} (Arabic #{number})"),
                    Locale::Ar => format!("{name} (الترقيم العربي {number})"),
                };
            }
        }
        match locale {
            Locale::Ar => format!("{name} {number}"),
            _ => format!("{name} #{number}"),
        }
    } else {
        format!("{collection} #{number}")
    }
}

pub fn format_hadith_suggestion(
    engine: &TakhrijEngine,
    collection: &str,
    scheme: &str,
    number: &str,
    locale: Locale,
) -> String {
    if collection == "muslim"
        && (scheme == "seq" || muslim_needs_explicit_arabic_label(engine, number))
    {
        return format_hadith_reference(engine, collection, scheme, number, locale);
    }
    if let Some(coll) = engine
        .corpus
        .collections
        .iter()
        .find(|c| c.id == collection)
    {
        let name = match locale {
            Locale::Tr => match collection {
                "muslim" => "Müslim",
                "bukhari" => "Buhârî",
                _ => coll.name_tr.as_str(),
            },
            Locale::En => coll.name.as_str(),
            Locale::Ar => coll.name_ar.as_str(),
        };
        format!("{name} {number}")
    } else {
        format!("{collection} {number}")
    }
}

fn is_unsupported_lang_token(lat: &str, ar: &str) -> bool {
    (!lat.is_empty()
        && matches!(
            lat,
            "french"
                | "german"
                | "spanish"
                | "russian"
                | "urdu"
                | "persian"
                | "farsi"
                | "indonesian"
                | "malay"
                | "fransizca"
                | "fransizcasi"
                | "almanca"
                | "almancasi"
                | "ispanyolca"
                | "rusca"
                | "urduca"
                | "farsca"
        ))
        || (!ar.is_empty()
            && matches!(
                ar,
                "الفرنسيه"
                    | "فرنسيه"
                    | "بالفرنسيه"
                    | "الالمانيه"
                    | "المانيه"
                    | "بالالمانيه"
                    | "الاسبانيه"
                    | "اسبانيه"
                    | "بالاسبانيه"
                    | "الارديه"
                    | "ارديه"
                    | "بالارديه"
                    | "اردو"
                    | "الفارسيه"
                    | "فارسيه"
                    | "بالفارسيه"
            ))
}

fn detect_explicit_translation(
    raw: &str,
    output_locale: Locale,
    is_hadith_target: bool,
) -> Option<ExplicitTranslation> {
    let lat = normalize_latin(raw);
    let ar = normalize_arabic(raw);
    let lat_tokens: Vec<&str> = lat.split_whitespace().collect();
    let ar_tokens: Vec<&str> = ar.split_whitespace().collect();

    let has_unsupported_lang = lat_tokens.iter().any(|w| is_unsupported_lang_token(w, ""))
        || ar_tokens.iter().any(|w| is_unsupported_lang_token("", w));

    // Separate target language names from generic translation nouns ("meal", "çeviri", "translation", "ترجمة").
    // All Arabic literals match `normalize_arabic()` canonical output (`ة` -> `ه`, `أ/إ/آ` -> `ا`).
    let asks_tr_lang = lat_tokens
        .iter()
        .any(|w| matches!(*w, "turkce" | "turkcesi" | "turkcesini" | "turkish"))
        || ar_tokens.iter().any(|w| {
            matches!(
                *w,
                "التركيه"
                    | "تركيه"
                    | "بالتركيه"
                    | "للتركيه"
                    | "تركي"
                    | "التركي"
                    | "بالتركي"
            )
        });

    let asks_en_lang = lat_tokens.iter().any(|w| {
        matches!(
            *w,
            "english" | "ingilizce" | "ingilizcesi" | "ingilizcesini"
        )
    }) || ar_tokens.iter().any(|w| {
        matches!(
            *w,
            "الانجليزيه"
                | "انجليزيه"
                | "بالانجليزيه"
                | "للانجليزيه"
                | "الانكليزيه"
                | "انكليزيه"
                | "بالانكليزيه"
                | "للانكليزيه"
        )
    });

    let asks_ar_lang = !is_hadith_target
        && (lat_tokens
            .iter()
            .any(|w| matches!(*w, "arabic" | "arapca" | "arapcasi" | "arapcasini"))
            || ar_tokens
                .iter()
                .any(|w| matches!(*w, "العربيه" | "عربيه" | "بالعربيه")));

    let asks_generic_translation = lat_tokens.iter().any(|w| {
        matches!(
            *w,
            "meal"
                | "meali"
                | "mealini"
                | "mealine"
                | "tercume"
                | "tercumesi"
                | "tercumesini"
                | "translation"
                | "translate"
                | "ceviri"
                | "cevirisi"
                | "cevirisini"
                | "cevirir"
                | "meaning"
        )
    }) || ar_tokens
        .iter()
        .any(|w| matches!(*w, "ترجمه" | "الترجمه" | "معني" | "معنى"));

    if has_unsupported_lang {
        return Some(ExplicitTranslation::Unavailable);
    }
    if asks_tr_lang && asks_en_lang {
        return Some(ExplicitTranslation::Conflict);
    }
    if asks_tr_lang {
        return Some(ExplicitTranslation::Requested(TranslationLocale::Tr));
    }
    if asks_en_lang {
        return Some(ExplicitTranslation::Requested(TranslationLocale::En));
    }
    if asks_ar_lang {
        if asks_generic_translation {
            return Some(ExplicitTranslation::Unavailable);
        }
        return Some(ExplicitTranslation::ArabicOriginalOnly);
    }
    if asks_generic_translation {
        return match output_locale {
            Locale::Tr => Some(ExplicitTranslation::Requested(TranslationLocale::Tr)),
            Locale::En => Some(ExplicitTranslation::Requested(TranslationLocale::En)),
            Locale::Ar => Some(ExplicitTranslation::Unavailable),
        };
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScriptKind {
    Latin,
    Arabic,
    Other,
}

#[derive(Debug, Clone)]
struct RefToken {
    raw: String,
    start_byte: usize,
    end_byte: usize,
    script: ScriptKind,
    is_hadith_kw: bool,
    is_connector_of: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RefEntity {
    Surah(u16),
    Collection(usize),
}

#[derive(Debug, Clone)]
struct SpanEntity {
    entity: RefEntity,
    start_byte: usize,
    end_byte: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct OrdinalSpec {
    ayah: Option<u16>,
    is_last: bool,
}

struct ClassifiedRefTokens {
    wants_quran: bool,
    wants_hadith: bool,
    ordinals: Vec<OrdinalSpec>,
    /// Non-numeric tokens in order with exact byte spans and script kind.
    /// Keeps standalone hadith keywords / "of" flagged so multi-word collection names match
    /// without treating stray wrappers as unmatched prose.
    tokens: Vec<RefToken>,
    numeric_tokens: Vec<(String, usize, usize)>,
    /// All raw tokens (including keywords & numbers) with byte offsets for structured patterns like `Surah 2 verse 183`.
    all_tokens: Vec<(String, usize, usize)>,
}

fn char_script(c: char) -> Option<ScriptKind> {
    if ('\u{0600}'..='\u{06FF}').contains(&c)
        || ('\u{0750}'..='\u{077F}').contains(&c)
        || ('\u{08A0}'..='\u{08FF}').contains(&c)
        || ('\u{FB50}'..='\u{FDFF}').contains(&c)
        || ('\u{FE70}'..='\u{FEFF}').contains(&c)
    {
        Some(ScriptKind::Arabic)
    } else if c.is_ascii_alphabetic()
        || matches!(
            c,
            'Ç' | 'ç'
                | 'Ğ'
                | 'ğ'
                | 'İ'
                | 'ı'
                | 'Ö'
                | 'ö'
                | 'Ş'
                | 'ş'
                | 'Ü'
                | 'ü'
                | 'Â'
                | 'â'
                | 'Î'
                | 'î'
                | 'Û'
                | 'û'
                | 'Ā'
                | 'ā'
                | 'Ī'
                | 'ī'
                | 'Ū'
                | 'ū'
                | 'Ḥ'
                | 'ḥ'
                | 'Ṣ'
                | 'ṣ'
                | 'Ṭ'
                | 'ṭ'
                | 'Ẓ'
                | 'ẓ'
                | 'Ḍ'
                | 'ḍ'
        )
        || (c.is_alphabetic() && (c as u32) < 0x0250)
    {
        Some(ScriptKind::Latin)
    } else if c.is_alphabetic() {
        Some(ScriptKind::Other)
    } else {
        None
    }
}

/// Splits whitespace-delimited tokens while preserving exact UTF-8 byte spans in `norm`,
/// and splits any token that concatenates distinct scripts (e.g. Latin directly glued to Arabic).
fn tokenize_with_spans(norm: &str) -> Vec<(String, usize, usize)> {
    let mut out = Vec::new();
    let bytes = norm.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && norm[i..].chars().next().is_some_and(char::is_whitespace) {
            i += norm[i..].chars().next().unwrap().len_utf8();
        }
        if i >= bytes.len() {
            break;
        }
        let start = i;
        while i < bytes.len() && norm[i..].chars().next().is_some_and(|c| !c.is_whitespace()) {
            i += norm[i..].chars().next().unwrap().len_utf8();
        }
        let mut s = start;
        let mut e = i;
        while s < e {
            let c = norm[s..e].chars().next().unwrap();
            if matches!(c, ',' | ';' | '?' | '؟' | '!' | '(' | ')' | '،') {
                s += c.len_utf8();
            } else {
                break;
            }
        }
        while e > s {
            let c = norm[s..e].chars().next_back().unwrap();
            if matches!(c, ',' | ';' | '?' | '؟' | '!' | '(' | ')' | '،') {
                e -= c.len_utf8();
            } else {
                break;
            }
        }
        if s >= e {
            continue;
        }
        let slice = &norm[s..e];
        if slice.bytes().any(|b| b.is_ascii_digit()) {
            out.push((slice.to_string(), s, e));
            continue;
        }
        if slice == ":" || slice == "/" {
            out.push((slice.to_string(), s, e));
            continue;
        }
        // Strip leading/trailing colons on purely alphabetic labels (e.g. "no:" in "(sıra no: 1220)")
        let mut ws = s;
        let mut we = e;
        while ws < we && norm.as_bytes()[ws] == b':' {
            ws += 1;
        }
        while we > ws && norm.as_bytes()[we - 1] == b':' {
            we -= 1;
        }
        if ws >= we {
            continue;
        }
        let slice = &norm[ws..we];
        // Split at script boundaries if a single token mixes scripts (e.g. Latin + Arabic)
        let mut seg_start = 0;
        let mut cur_script: Option<ScriptKind> = None;
        for (off, ch) in slice.char_indices() {
            if let Some(sc) = char_script(ch) {
                if let Some(prev) = cur_script {
                    if prev != sc {
                        let part = &slice[seg_start..off];
                        if !part.is_empty() {
                            out.push((part.to_string(), ws + seg_start, ws + off));
                        }
                        seg_start = off;
                        cur_script = Some(sc);
                    }
                } else {
                    cur_script = Some(sc);
                }
            }
        }
        let tail = &slice[seg_start..];
        if !tail.is_empty() {
            out.push((tail.to_string(), ws + seg_start, we));
        }
    }
    // Rejoin spaced Quran coordinate triples like `2 : 183`, `2: 183`, `2 / 183`
    let mut merged: Vec<(String, usize, usize)> = Vec::with_capacity(out.len());
    let mut idx = 0;
    while idx < out.len() {
        if idx + 2 < out.len()
            && out[idx].0.bytes().all(|b| b.is_ascii_digit())
            && matches!(out[idx + 1].0.as_str(), ":" | "/")
            && out[idx + 2]
                .0
                .trim_matches(|c: char| matches!(c, ',' | '.' | ';' | '?' | '؟' | '!'))
                .bytes()
                .all(|b| b.is_ascii_digit() || b == b'-')
        {
            merged.push((
                format!("{}{}{}", out[idx].0, out[idx + 1].0, out[idx + 2].0),
                out[idx].1,
                out[idx + 2].2,
            ));
            idx += 3;
            continue;
        }
        if idx + 1 < out.len()
            && (out[idx].0.ends_with(':') || out[idx].0.ends_with('/'))
            && out[idx].0[..out[idx].0.len() - 1]
                .bytes()
                .all(|b| b.is_ascii_digit())
            && out[idx + 1]
                .0
                .trim_matches(|c: char| matches!(c, ',' | '.' | ';' | '?' | '؟' | '!'))
                .bytes()
                .all(|b| b.is_ascii_digit() || b == b'-')
        {
            merged.push((
                format!("{}{}", out[idx].0, out[idx + 1].0),
                out[idx].1,
                out[idx + 1].2,
            ));
            idx += 2;
            continue;
        }
        merged.push(out[idx].clone());
        idx += 1;
    }
    merged
}

fn is_quran_type_word(raw_tok: &str, lat: &str, ar: &str) -> bool {
    // Distinguish Turkish Surah 42 "Şûrâ" (which normalizes to "sura") from English "sura".
    let is_ascii_sura = lat == "sura" && raw_tok.eq_ignore_ascii_case("sura");
    let lat_match = !lat.is_empty()
        && (is_ascii_sura
            || tr_nominal_lemmas(lat)
                .iter()
                .any(|lm| matches!(lm.as_str(), "sure" | "ayet" | "kuran" | "kerim"))
            || en_morph_lemmas(lat).iter().any(|lm| {
                matches!(
                    lm.as_str(),
                    "surah" | "chapter" | "verse" | "ayah" | "ayat" | "quran"
                )
            }));
    let ar_match = !ar.is_empty()
        && (matches!(
            ar,
            "سوره" | "السوره" | "ايه" | "ايات" | "الايه" | "الايات" | "القران" | "قران"
        ) || ["سوره", "ايه", "ايات", "قران"]
            .iter()
            .any(|stem| ar_word_eq(stem, ar)));
    lat_match || ar_match
}

fn is_hadith_type_word(lat: &str, ar: &str) -> bool {
    let lat_match = !lat.is_empty()
        && (tr_nominal_lemmas(lat)
            .iter()
            .any(|lm| matches!(lm.as_str(), "hadis" | "rivayet"))
            || en_morph_lemmas(lat)
                .iter()
                .any(|lm| matches!(lm.as_str(), "hadith" | "narration")));
    let ar_match = !ar.is_empty()
        && (matches!(ar, "حديث" | "الحديث" | "احاديث" | "الاحاديث" | "روايه")
            || ["حديث", "روايه"].iter().any(|stem| ar_word_eq(stem, ar)));
    lat_match || ar_match
}

fn parse_ayah_ordinal(lat: &str, ar: &str) -> Option<OrdinalSpec> {
    if !lat.is_empty() && ar.is_empty() {
        return match lat {
            "ilk" | "birinci" | "first" | "1st" => Some(OrdinalSpec {
                ayah: Some(1),
                is_last: false,
            }),
            "ikinci" | "second" | "2nd" => Some(OrdinalSpec {
                ayah: Some(2),
                is_last: false,
            }),
            "ucuncu" | "third" | "3rd" => Some(OrdinalSpec {
                ayah: Some(3),
                is_last: false,
            }),
            "dorduncu" | "fourth" | "4th" => Some(OrdinalSpec {
                ayah: Some(4),
                is_last: false,
            }),
            "besinci" | "fifth" | "5th" => Some(OrdinalSpec {
                ayah: Some(5),
                is_last: false,
            }),
            "son" | "sonuncu" | "last" | "final" => Some(OrdinalSpec {
                ayah: None,
                is_last: true,
            }),
            _ => None,
        };
    }
    if !ar.is_empty() && lat.is_empty() {
        return match ar {
            "اول" | "الاول" | "الاولي" | "اولي" => Some(OrdinalSpec {
                ayah: Some(1),
                is_last: false,
            }),
            "ثاني" | "الثاني" | "ثانيه" | "الثانيه" => Some(OrdinalSpec {
                ayah: Some(2),
                is_last: false,
            }),
            "ثالث" | "الثالث" | "ثالثه" | "الثالثه" => Some(OrdinalSpec {
                ayah: Some(3),
                is_last: false,
            }),
            "رابع" | "الرابع" | "رابعه" | "الرابعه" => Some(OrdinalSpec {
                ayah: Some(4),
                is_last: false,
            }),
            "خامس" | "الخامس" | "خامسه" | "الخامسه" => Some(OrdinalSpec {
                ayah: Some(5),
                is_last: false,
            }),
            "اخر" | "الاخير" | "اخير" | "الاخيره" | "اخيره" => {
                Some(OrdinalSpec {
                    ayah: None,
                    is_last: true,
                })
            }
            _ => None,
        };
    }
    None
}

fn is_neutral_ref_wrapper(lat: &str, ar: &str) -> bool {
    if is_unsupported_lang_token(lat, ar) {
        return true;
    }
    // Only treat as wrapper if the token is strictly in the matching script (never matching empty string!).
    if !lat.is_empty() && ar.is_empty() {
        if tr_nominal_lemmas(lat).iter().any(|lm| {
            matches!(
                lm.as_str(),
                "numara"
                    | "kaynak"
                    | "numarali"
                    | "numaralandirma"
                    | "baski"
                    | "sayili"
                    | "sira"
                    | "seq"
                    | "sequential"
                    | "meal"
                    | "tercume"
                    | "ceviri"
                    | "metin"
                    | "orijinal"
                    | "arapca"
                    | "turkce"
                    | "ingilizce"
            )
        }) || tr_analyze_verb(lat).iter().any(|vp| {
            !vp.is_first_person
                && !vp.is_negated
                && matches!(
                    vp.stem.as_str(),
                    "goster"
                        | "paylas"
                        | "ver"
                        | "getir"
                        | "ac"
                        | "yaz"
                        | "oku"
                        | "de"
                        | "anlat"
                        | "soyle"
                        | "aktar"
                        | "ilet"
                        | "sun"
                        | "belirt"
                        | "bildir"
                        | "al"
                        | "gor"
                        | "bak"
                )
        }) || en_morph_lemmas(lat).iter().any(|lm| {
            matches!(
                lm.as_str(),
                "number"
                    | "numbering"
                    | "edition"
                    | "no"
                    | "text"
                    | "wording"
                    | "original"
                    | "arabic"
                    | "translation"
                    | "translate"
                    | "turkish"
                    | "english"
                    | "show"
                    | "display"
                    | "share"
                    | "give"
                    | "provide"
                    | "read"
                    | "lookup"
                    | "find"
                    | "quote"
                    | "say"
                    | "see"
                    | "view"
                    | "bring"
                    | "pull"
                    | "fetch"
                    | "retrieve"
                    | "check"
                    | "look"
                    | "have"
                    | "get"
            )
        }) {
            return true;
        }
        return matches!(
            lat,
            "ne" | "nedir"
                | "neydi"
                | "nasildi"
                | "nasil"
                | "diyor"
                | "buraya"
                | "burada"
                | "ekrana"
                | "oldugu"
                | "gibi"
                | "aynen"
                | "tam"
                | "olarak"
                | "harfiyen"
                | "mumkunse"
                | "misin"
                | "musun"
                | "misiniz"
                | "musunuz"
                | "miyim"
                | "muyum"
                | "mumkun"
                | "mu"
                | "lutfen"
                | "what"
                | "does"
                | "is"
                | "the"
                | "of"
                | "in"
                | "to"
                | "for"
                | "from"
                | "with"
                | "can"
                | "could"
                | "would"
                | "may"
                | "mind"
                | "like"
                | "want"
                | "you"
                | "i"
                | "i'd"
                | "id"
                | "me"
                | "up"
                | "out"
                | "here"
                | "exact"
                | "verbatim"
                | "full"
                | "complete"
                | "please"
        );
    }
    if !ar.is_empty() && lat.is_empty() {
        return matches!(
            ar,
            "رقم"
                | "الترقيم"
                | "ترقيم"
                | "تسلسلي"
                | "التسلسلي"
                | "العربي"
                | "عربي"
                | "العربيه"
                | "عربيه"
                | "بالعربيه"
                | "نص"
                | "النص"
                | "نصه"
                | "الاصلي"
                | "اصلي"
                | "متن"
                | "ما"
                | "ماذا"
                | "هل"
                | "يمكنك"
                | "يمكنكم"
                | "يمكنني"
                | "يمكن"
                | "لك"
                | "ان"
                | "الاطلاع"
                | "اطلاع"
                | "على"
                | "علي"
                | "عرض"
                | "اعرض"
                | "تعرض"
                | "تعرضوا"
                | "اظهر"
                | "تظهر"
                | "تظهروا"
                | "اذكر"
                | "تذكر"
                | "تذكروا"
                | "اكتب"
                | "انقل"
                | "اقرا"
                | "قراءه"
                | "رؤيه"
                | "اريد"
                | "اود"
                | "لي"
                | "هو"
                | "هي"
                | "هنا"
                | "بالكامل"
                | "كاملا"
                | "فضلك"
                | "لو"
                | "سمحت"
                | "تكرمت"
                | "تفضلت"
                | "تفضلتم"
                | "فضلا"
                | "ارجوك"
                | "هات"
                | "في"
                | "من"
                | "عن"
                | "ترجمه"
                | "الترجمه"
                | "معني"
                | "معنى"
                | "التركيه"
                | "تركيه"
                | "بالتركيه"
                | "للتركيه"
                | "تركي"
                | "التركي"
                | "بالتركي"
                | "الانجليزيه"
                | "انجليزيه"
                | "بالانجليزيه"
                | "للانجليزيه"
                | "الانكليزيه"
                | "انكليزيه"
                | "بالانكليزيه"
                | "للانكليزيه"
        );
    }
    false
}

fn classify_reference_tokens(all_tokens: Vec<(String, usize, usize)>) -> ClassifiedRefTokens {
    let mut wants_quran = false;
    let mut wants_hadith = false;
    let mut ordinals = Vec::new();
    let mut tokens = Vec::new();
    let mut numeric_tokens = Vec::new();

    for (tok, start_byte, end_byte) in &all_tokens {
        let lat = normalize_latin(tok);
        let ar = normalize_arabic(tok);
        if let Some(ord) = parse_ayah_ordinal(&lat, &ar) {
            ordinals.push(ord);
            continue;
        }
        if tok.bytes().any(|b| b.is_ascii_digit()) {
            numeric_tokens.push((tok.clone(), *start_byte, *end_byte));
            continue;
        }
        if lat.is_empty() && ar.is_empty() && !tok.chars().any(char::is_alphabetic) {
            continue;
        }
        if is_quran_type_word(tok, &lat, &ar) {
            wants_quran = true;
            continue;
        }
        let script = if !ar.is_empty() && lat.is_empty() {
            ScriptKind::Arabic
        } else if !lat.is_empty() && ar.is_empty() {
            ScriptKind::Latin
        } else {
            ScriptKind::Other
        };
        if is_hadith_type_word(&lat, &ar) {
            wants_hadith = true;
            tokens.push(RefToken {
                raw: tok.clone(),
                start_byte: *start_byte,
                end_byte: *end_byte,
                script,
                is_hadith_kw: true,
                is_connector_of: false,
            });
            continue;
        }
        if lat == "of" && ar.is_empty() {
            tokens.push(RefToken {
                raw: tok.clone(),
                start_byte: *start_byte,
                end_byte: *end_byte,
                script,
                is_hadith_kw: false,
                is_connector_of: true,
            });
            continue;
        }
        if is_neutral_ref_wrapper(&lat, &ar) {
            continue;
        }
        tokens.push(RefToken {
            raw: tok.clone(),
            start_byte: *start_byte,
            end_byte: *end_byte,
            script,
            is_hadith_kw: false,
            is_connector_of: false,
        });
    }

    ClassifiedRefTokens {
        wants_quran,
        wants_hadith,
        ordinals,
        tokens,
        numeric_tokens,
        all_tokens,
    }
}

fn has_non_ref_prose_cue(tokens: &[String]) -> bool {
    tokens.iter().any(|tok| {
        let lat = normalize_latin(tok);
        let ar = normalize_arabic(tok);
        matches!(
            lat.as_str(),
            "haram"
                | "gunah"
                | "farz"
                | "caiz"
                | "kanitlar"
                | "gerektigini"
                | "durumda"
                | "benim"
                | "hastayim"
                | "forbidden"
                | "prohibited"
                | "obligatory"
                | "prove"
                | "proves"
                | "must"
                | "always"
                | "sin"
                | "my"
                | "not"
        ) || matches!(
            ar.as_str(),
            "حرام"
                | "فرض"
                | "واجب"
                | "تثبت"
                | "اثبات"
                | "دائما"
                | "مرضي"
                | "ليست"
                | "ليس"
        )
    })
}

/// Strict single-script surah name lookup — never drops non-matching scripts.
fn lookup_surah_name_in_script(
    engine: &TakhrijEngine,
    candidate: &str,
    script: ScriptKind,
) -> Option<u16> {
    match script {
        ScriptKind::Latin => {
            let lat = normalize_latin(candidate);
            if lat.is_empty() {
                return None;
            }
            if let Some(&idx) = engine.corpus.surah_alias_map.get(&lat) {
                return Some(idx);
            }
            let compact: String = lat.chars().filter(|c| !c.is_whitespace()).collect();
            if let Some(&idx) = engine.corpus.surah_alias_map.get(&compact) {
                return Some(idx);
            }
            for suf in ["nin", "nun", "in", "un", "si", "su", "yi", "yu"] {
                if let Some(stem) = lat.strip_suffix(suf) {
                    if stem.len() >= 3 {
                        if let Some(&idx) = engine.corpus.surah_alias_map.get(stem) {
                            return Some(idx);
                        }
                    }
                }
            }
            None
        }
        ScriptKind::Arabic => {
            let ar = normalize_arabic(candidate);
            if ar.is_empty() {
                return None;
            }
            if let Some(&idx) = engine.corpus.surah_alias_map.get(&ar) {
                return Some(idx);
            }
            for pref in ["ب", "و", "ف", "ل"] {
                if let Some(stripped) = ar.strip_prefix(pref) {
                    if let Some(&idx) = engine.corpus.surah_alias_map.get(stripped) {
                        return Some(idx);
                    }
                    if pref == "ل" {
                        let with_al = format!("ال{stripped}");
                        if let Some(&idx) = engine.corpus.surah_alias_map.get(&with_al) {
                            return Some(idx);
                        }
                    }
                }
            }
            None
        }
        ScriptKind::Other => None,
    }
}

/// Strict single-script hadith collection lookup — never drops non-matching scripts.
fn lookup_collection_name_in_script(
    engine: &TakhrijEngine,
    candidate: &str,
    script: ScriptKind,
) -> Option<usize> {
    match script {
        ScriptKind::Latin => {
            let lat = normalize_latin(candidate);
            if lat.is_empty() {
                return None;
            }
            if let Some(&idx) = engine.corpus.collection_alias_map.get(&lat) {
                return Some(idx);
            }
            for suf in ["nin", "nun", "in", "un", "de", "da", "den", "dan"] {
                if let Some(stem) = lat.strip_suffix(suf) {
                    if stem.len() >= 4 {
                        if let Some(&idx) = engine.corpus.collection_alias_map.get(stem) {
                            return Some(idx);
                        }
                    }
                }
            }
            None
        }
        ScriptKind::Arabic => {
            let ar = normalize_arabic(candidate);
            if ar.is_empty() {
                return None;
            }
            if let Some(&idx) = engine.corpus.collection_alias_map.get(&ar) {
                return Some(idx);
            }
            for pref in ["ب", "و", "ف", "ل"] {
                if let Some(stripped) = ar.strip_prefix(pref) {
                    if let Some(&idx) = engine.corpus.collection_alias_map.get(stripped) {
                        return Some(idx);
                    }
                }
            }
            None
        }
        ScriptKind::Other => None,
    }
}

struct ExtractedRefNames {
    entities: Vec<SpanEntity>,
    unmatched: Vec<String>,
}

/// Partitions `tokens` into contiguous script runs and greedily extracts ALL
/// explicit surah and hadith collection names with their exact byte spans.
/// Never drops a second name in another script (e.g. `Bakara الفاتحة` -> `[Surah(2), Surah(1)]`,
/// `Bakara مسلم` -> `[Surah(2), Collection("muslim")]`, `Bakara البقرة` -> `[Surah(2), Surah(2)]`).
fn extract_ref_entities(engine: &TakhrijEngine, tokens: &[RefToken]) -> ExtractedRefNames {
    let mut entities = Vec::new();
    let mut unmatched = Vec::new();

    let mut run_start = 0;
    while run_start < tokens.len() {
        let script = tokens[run_start].script;
        let mut run_end = run_start + 1;
        while run_end < tokens.len() && tokens[run_end].script == script {
            run_end += 1;
        }
        let run = &tokens[run_start..run_end];

        let mut i = 0;
        while i < run.len() {
            let mut matched: Option<(usize, RefEntity)> = None;
            // Try longest span `[i..j)` first so multi-word names like "Forty Hadith of al-Nawawi"
            // or "آل عمران" or "Sahih al-Bukhari" bind before shorter tokens.
            for j in (i + 1..=run.len()).rev() {
                let slice = &run[i..j];
                // Skip pure wrapper spans (`"hadith"`, `"of"`) unless combined with a real name token
                if slice.iter().all(|t| t.is_hadith_kw || t.is_connector_of) {
                    continue;
                }
                let joined: String = slice
                    .iter()
                    .map(|t| t.raw.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                let surah_match = if slice.iter().any(|t| t.is_hadith_kw) {
                    None
                } else {
                    lookup_surah_name_in_script(engine, &joined, script).map(RefEntity::Surah)
                };
                let coll_match = lookup_collection_name_in_script(engine, &joined, script)
                    .map(RefEntity::Collection);
                if let Some(ent) = coll_match.or(surah_match) {
                    matched = Some((j, ent));
                    break;
                }
            }
            if let Some((next_i, entity)) = matched {
                entities.push(SpanEntity {
                    entity,
                    start_byte: run[i].start_byte,
                    end_byte: run[next_i - 1].end_byte,
                });
                i = next_i;
            } else {
                // Standalone hadith wrapper or "of" connector doesn't count as unmatched prose
                if !run[i].is_hadith_kw && !run[i].is_connector_of {
                    unmatched.push(run[i].raw.clone());
                }
                i += 1;
            }
        }
        run_start = run_end;
    }

    ExtractedRefNames {
        entities,
        unmatched,
    }
}

/// Parses a Quran numeric specifier (`S:A`, `S/A`, `S:A-B`, `S/A-B`).
fn strip_turkish_apos_suffix(s: &str) -> &str {
    for sep in ['\'', '’'] {
        if let Some((head, tail)) = s.rsplit_once(sep) {
            if !head.is_empty()
                && head.bytes().any(|b| b.is_ascii_digit())
                && !tail.is_empty()
                && tail.chars().count() <= 5
                && tail.chars().all(char::is_alphabetic)
            {
                return head;
            }
        }
    }
    s
}

fn parse_quran_coord(tok: &str) -> Option<Result<(u16, u16, u16), ReasonV2>> {
    let trimmed = tok.trim_matches(|c: char| {
        matches!(
            c,
            ',' | '.' | ';' | '?' | '؟' | '!' | '(' | ')' | '\'' | '’'
        )
    });
    let clean = strip_turkish_apos_suffix(trimmed);
    let sep = if clean.contains(':') {
        ':'
    } else if clean.contains('/') {
        '/'
    } else {
        return None;
    };
    let (s_part, a_part) = clean.split_once(sep)?;
    if a_part.contains(':') || a_part.contains('/') {
        return Some(Err(ReasonV2::InvalidReference));
    }
    if s_part.is_empty() || !s_part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let surah: u16 = match s_part.parse() {
        Ok(v) if (1..=114).contains(&v) => v,
        _ => return Some(Err(ReasonV2::InvalidReference)),
    };
    if let Some((start_s, end_s)) = a_part.split_once('-') {
        if start_s.is_empty()
            || end_s.is_empty()
            || !start_s.bytes().all(|b| b.is_ascii_digit())
            || !end_s.bytes().all(|b| b.is_ascii_digit())
        {
            return Some(Err(ReasonV2::InvalidReference));
        }
        let start: u16 = match start_s.parse() {
            Ok(v) if v >= 1 => v,
            _ => return Some(Err(ReasonV2::InvalidReference)),
        };
        let end: u16 = match end_s.parse() {
            Ok(v) if v >= 1 => v,
            _ => return Some(Err(ReasonV2::InvalidReference)),
        };
        if end < start || (end - start) >= 10 {
            return Some(Err(ReasonV2::InvalidReference));
        }
        Some(Ok((surah, start, end)))
    } else {
        if a_part.is_empty() || !a_part.bytes().all(|b| b.is_ascii_digit()) {
            return Some(Err(ReasonV2::InvalidReference));
        }
        let ayah: u16 = match a_part.parse() {
            Ok(v) if v >= 1 => v,
            _ => return Some(Err(ReasonV2::InvalidReference)),
        };
        Some(Ok((surah, ayah, ayah)))
    }
}

fn parse_single_number_or_sub(tok: &str) -> Option<String> {
    let clean = tok.trim_matches(|c: char| matches!(c, ',' | ';' | '?' | '؟' | '!' | '(' | ')'));
    let clean = clean
        .strip_prefix("seq:")
        .or_else(|| clean.strip_prefix("arabic:"))
        .unwrap_or(clean)
        .trim_start_matches('#');
    // Strip trailing dot (ordinal e.g. "280.") only if there is no sub-number after dot
    let clean = clean.strip_suffix('.').unwrap_or(clean);
    if clean.is_empty() {
        return None;
    }
    if let Some((head, tail)) = clean.split_once('.') {
        if !head.is_empty()
            && !tail.is_empty()
            && head.bytes().all(|b| b.is_ascii_digit())
            && tail.bytes().all(|b| b.is_ascii_digit())
            && !head.starts_with('0')
        {
            return Some(format!("{head}.{tail}"));
        }
        return None;
    }
    if clean.bytes().all(|b| b.is_ascii_digit()) && !clean.starts_with('0') {
        return Some(clean.to_string());
    }
    None
}

fn parse_ayah_range_only(tok: &str) -> Option<Result<(u16, u16), ReasonV2>> {
    let trimmed = tok
        .trim_matches(|c: char| matches!(c, ',' | '.' | ';' | '?' | '؟' | '!' | '(' | ')' | '#'));
    let clean = strip_turkish_apos_suffix(trimmed);
    if let Some((a, b)) = clean.split_once('-') {
        if a.bytes().all(|c| c.is_ascii_digit()) && b.bytes().all(|c| c.is_ascii_digit()) {
            let start: u16 = a.parse().ok()?;
            let end: u16 = b.parse().ok()?;
            if start == 0 || end < start || (end - start) >= 10 {
                return Some(Err(ReasonV2::InvalidReference));
            }
            return Some(Ok((start, end)));
        }
    }
    if !clean.is_empty() && clean.bytes().all(|c| c.is_ascii_digit()) {
        let ayah: u16 = match clean.parse() {
            Ok(v) if v >= 1 => v,
            _ => return Some(Err(ReasonV2::InvalidReference)),
        };
        return Some(Ok((ayah, ayah)));
    }
    None
}

fn is_surah_kw(raw: &str) -> bool {
    let lat = normalize_latin(raw);
    let ar = normalize_arabic(raw);
    let is_ascii_sura = lat == "sura" && raw.eq_ignore_ascii_case("sura");
    (!lat.is_empty()
        && (is_ascii_sura
            || matches!(
                lat.as_str(),
                "sure" | "surenin" | "suresi" | "suresinin" | "surah" | "chapter"
            )))
        || (!ar.is_empty() && matches!(ar.as_str(), "سوره" | "السوره"))
}

fn is_ayah_kw(raw: &str) -> bool {
    let lat = normalize_latin(raw);
    let ar = normalize_arabic(raw);
    (!lat.is_empty()
        && matches!(
            lat.as_str(),
            "ayet"
                | "ayeti"
                | "ayetin"
                | "ayetini"
                | "ayetler"
                | "ayetleri"
                | "verse"
                | "verses"
                | "ayah"
                | "ayahs"
                | "ayat"
        ))
        || (!ar.is_empty() && matches!(ar.as_str(), "ايه" | "ايات" | "الايه" | "الايات"))
}

/// Parses structured two-number Quran specifiers in either order:
/// `Surah 2 verse 183`, `2. surenin 183. ayeti`, `سورة ٢ آية ١٨٣`,
/// `verse 183 of chapter 2`, `183. ayet 2. sure`, `الآية ١٨٣ من السورة ٢`.
fn parse_two_number_quran_spec(
    all_tokens: &[(String, usize, usize)],
    numeric_tokens: &[(String, usize, usize)],
) -> Option<Result<(u16, u16, u16), ReasonV2>> {
    if numeric_tokens.len() != 2 {
        return None;
    }
    let idx0 = all_tokens.iter().position(|t| t.1 == numeric_tokens[0].1)?;
    let idx1 = all_tokens.iter().position(|t| t.1 == numeric_tokens[1].1)?;
    let is_near_surah = |idx: usize| {
        (idx > 0 && is_surah_kw(&all_tokens[idx - 1].0))
            || (idx + 1 < all_tokens.len() && is_surah_kw(&all_tokens[idx + 1].0))
    };
    let is_near_ayah = |idx: usize| {
        (idx > 0 && is_ayah_kw(&all_tokens[idx - 1].0))
            || (idx + 1 < all_tokens.len() && is_ayah_kw(&all_tokens[idx + 1].0))
    };
    let (surah_tok, ayah_tok) = if is_near_surah(idx0) && is_near_ayah(idx1) {
        (&numeric_tokens[0].0, &numeric_tokens[1].0)
    } else if is_near_ayah(idx0) && is_near_surah(idx1) {
        (&numeric_tokens[1].0, &numeric_tokens[0].0)
    } else {
        return None;
    };
    let s_clean =
        strip_turkish_apos_suffix(surah_tok.trim_matches(|c: char| matches!(c, '.' | ',' | '#')));
    if s_clean.is_empty() || !s_clean.bytes().all(|b| b.is_ascii_digit()) {
        return Some(Err(ReasonV2::InvalidReference));
    }
    let surah: u16 = match s_clean.parse() {
        Ok(v) if (1..=114).contains(&v) => v,
        _ => return Some(Err(ReasonV2::InvalidReference)),
    };
    match parse_ayah_range_only(ayah_tok)? {
        Ok((start, end)) => Some(Ok((surah, start, end))),
        Err(e) => Some(Err(e)),
    }
}

/// Detects explicit hadith numbering scheme cues (`seq` vs `arabic`) strictly separately
/// from text-language phrases like `"Arapça metni"`, `"Arabic text"`, `"in Arabic"`, `"النص العربي"`.
fn detect_hadith_scheme(
    all_tokens: &[(String, usize, usize)],
) -> Result<Option<HadithNumberScheme>, ReasonV2> {
    let mut wants_seq = false;
    let mut wants_ar = false;
    let len = all_tokens.len();

    let is_num_tok = |s: &str| -> bool {
        let t = s.trim_matches(|c: char| matches!(c, '(' | ')' | ',' | '.' | ':' | ';' | '#'));
        !t.is_empty() && t.bytes().any(|b| b.is_ascii_digit())
    };
    let is_scheme_marker_lat = |s: &str| -> bool {
        matches!(
            s,
            "no" | "numara"
                | "numarasi"
                | "numarali"
                | "numaralandirma"
                | "number"
                | "numbering"
                | "edition"
                | "baski"
        )
    };
    let is_text_lang_cue_lat = |s: &str| -> bool {
        matches!(
            s,
            "metin" | "metni" | "metnini" | "text" | "original" | "orijinal"
        )
    };

    for (i, (tok, _, _)) in all_tokens.iter().enumerate() {
        let low = tok.to_ascii_lowercase();
        if low.starts_with("seq:") {
            wants_seq = true;
            continue;
        }
        if low.starts_with("arabic:") {
            wants_ar = true;
            continue;
        }
        let lat = normalize_latin(tok);
        let ar = normalize_arabic(tok);
        if matches!(lat.as_str(), "seq" | "sequential" | "sira")
            || matches!(ar.as_str(), "تسلسلي" | "التسلسلي")
        {
            wants_seq = true;
            continue;
        }

        // Arabic numbering scheme ONLY when explicitly bound to a numbering marker (`no`, `#N`, `numbering`, `edition`,
        // or parenthesized `(Arabic #N)` / `(Arapça no: N)`) — NEVER for text language (`Arapça metni`, `in Arabic`, `Arabic text`, `النص العربي`).
        if matches!(lat.as_str(), "arabic" | "arapca") {
            let prev_lat = i.checked_sub(1).map(|p| normalize_latin(&all_tokens[p].0));
            let next_raw = all_tokens.get(i + 1).map(|t| t.0.as_str());
            let next_lat = next_raw.map(normalize_latin);
            let followed_by_text = next_lat.as_deref().is_some_and(is_text_lang_cue_lat);
            let preceded_by_in = prev_lat.as_deref() == Some("in");
            let next_is_scheme = next_lat.as_deref().is_some_and(is_scheme_marker_lat);
            let prev_is_scheme = prev_lat.as_deref().is_some_and(is_scheme_marker_lat);
            let next_is_hash_num = next_raw.is_some_and(|r| r.starts_with('#') && is_num_tok(r));
            let in_parens_with_num =
                tok.starts_with('(') && (next_is_scheme || next_raw.is_some_and(is_num_tok));

            if !followed_by_text
                && !preceded_by_in
                && (next_is_scheme || prev_is_scheme || next_is_hash_num || in_parens_with_num)
            {
                wants_ar = true;
            }
        } else if matches!(ar.as_str(), "العربي" | "عربي") {
            let prev_ar = i.checked_sub(1).map(|p| normalize_arabic(&all_tokens[p].0));
            let next_ar = all_tokens.get(i + 1).map(|t| normalize_arabic(&t.0));
            let bound_to_num_kw = matches!(prev_ar.as_deref(), Some("الترقيم" | "ترقيم" | "رقم"))
                || matches!(next_ar.as_deref(), Some("الترقيم" | "ترقيم" | "رقم"));
            let bound_to_text_kw =
                matches!(prev_ar.as_deref(), Some("النص" | "نص" | "نصه" | "متن"));
            if bound_to_num_kw && !bound_to_text_kw && i < len {
                wants_ar = true;
            }
        }
    }
    if wants_seq && wants_ar {
        return Err(ReasonV2::InvalidReference);
    }
    if wants_seq {
        Ok(Some(HadithNumberScheme::Sequential))
    } else if wants_ar {
        Ok(Some(HadithNumberScheme::Arabic))
    } else {
        Ok(None)
    }
}

fn try_parse_canonical_source_id(engine: &TakhrijEngine, raw: &str) -> Option<RefOutcome> {
    let t = raw.trim();
    if t.contains(char::is_whitespace) {
        return None;
    }
    if let Some(rest) = t.strip_prefix("quran:") {
        let (s_str, a_str) = rest.split_once(':')?;
        let surah: u16 = s_str.parse().ok()?;
        let ayah: u16 = a_str.parse().ok()?;
        return Some(resolve_quran_range(engine, surah, ayah, ayah, None));
    }
    if let Some(rest) = t.strip_prefix("hadith:") {
        let mut parts = rest.splitn(3, ':');
        let coll = parts.next()?;
        let scheme_str = parts.next()?;
        let num = parts.next()?;
        let (scheme, hscheme) = match scheme_str {
            "arabic" => ("arabic", HadithNumberScheme::Arabic),
            "seq" => ("seq", HadithNumberScheme::Sequential),
            _ => {
                return Some(RefOutcome::Abstain {
                    reason: ReasonV2::InvalidReference,
                    suggestions: vec![],
                });
            }
        };
        if !matches!(coll, "bukhari" | "muslim" | "nawawi40") {
            return Some(RefOutcome::Abstain {
                reason: ReasonV2::SourceUnavailable,
                suggestions: vec![],
            });
        }
        let recs = engine.corpus.lookup_hadith_records(coll, num, hscheme);
        let exact = recs.into_iter().find(|r| {
            if scheme == "seq" {
                r.hadith_number == num
            } else {
                r.arabic_number == num
            }
        });
        return match exact {
            Some(_) => Some(RefOutcome::Resolved {
                sources: vec![SourceRefV2::Hadith {
                    collection: coll.to_string(),
                    scheme,
                    number: num.to_string(),
                }],
                explicit_translation: None,
            }),
            None => Some(RefOutcome::Abstain {
                reason: ReasonV2::InvalidReference,
                suggestions: vec![],
            }),
        };
    }
    None
}

/// Attempts to parse `raw` as an explicit V2 reference lookup.
pub fn parse_reference_v2(
    engine: &TakhrijEngine,
    raw: &str,
    _input_locale: Locale,
    output_locale: Locale,
) -> RefOutcome {
    if let Some(direct) = try_parse_canonical_source_id(engine, raw) {
        return direct;
    }
    let norm = normalize_digits(raw);
    // Reject if wrapped in quotes (those are quote searches, not reference lookups)
    if raw.contains(['"', '“', '”', '«', '»']) {
        return RefOutcome::NotReference;
    }

    let all_tokens = tokenize_with_spans(&norm);
    let has_any_ordinal = all_tokens
        .iter()
        .any(|(t, _, _)| parse_ayah_ordinal(&normalize_latin(t), &normalize_arabic(t)).is_some());
    if !norm.bytes().any(|b| b.is_ascii_digit()) && !has_any_ordinal {
        return RefOutcome::NotReference;
    }
    if !all_tokens
        .iter()
        .any(|(t, _, _)| t.bytes().any(|b| b.is_ascii_digit()))
        && !has_any_ordinal
    {
        return RefOutcome::NotReference;
    }

    let parsed = classify_reference_tokens(all_tokens);

    // Contradictory explicit source types (e.g. "Hadis suresi 2:183" or "Kırk Hadis 1 ayeti")
    if parsed.wants_quran && parsed.wants_hadith {
        return RefOutcome::Abstain {
            reason: ReasonV2::InvalidReference,
            suggestions: vec![],
        };
    }

    // Extract ALL explicit surah & hadith collection names across ALL scripts with exact byte spans.
    let extracted = extract_ref_entities(engine, &parsed.tokens);
    let mut distinct_surahs: Vec<u16> = Vec::new();
    let mut distinct_collections: Vec<usize> = Vec::new();
    for se in &extracted.entities {
        debug_assert!(se.start_byte < se.end_byte);
        match se.entity {
            RefEntity::Surah(s) => {
                if !distinct_surahs.contains(&s) {
                    distinct_surahs.push(s);
                }
            }
            RefEntity::Collection(c) => {
                if !distinct_collections.contains(&c) {
                    distinct_collections.push(c);
                }
            }
        }
    }

    if let Some((first_ord, rest)) = parsed.ordinals.split_first() {
        if rest.iter().any(|o| o != first_ord)
            || parsed.wants_hadith
            || !distinct_collections.is_empty()
        {
            return RefOutcome::Abstain {
                reason: ReasonV2::InvalidReference,
                suggestions: vec![],
            };
        }
    }
    let unique_ordinal = parsed.ordinals.first().copied();

    // Conflict: both a surah name AND a hadith collection name (e.g. `Bakara مسلم 2:183`)
    if !distinct_surahs.is_empty() && !distinct_collections.is_empty() {
        return RefOutcome::Abstain {
            reason: ReasonV2::InvalidReference,
            suggestions: vec![],
        };
    }
    // Conflict: two different surah names (same-script OR cross-script, e.g. `Bakara الفاتحة 2:183`, `Fâtiha البقرة 1:1`, `الفاتحة البقرة 2:183`)
    if distinct_surahs.len() > 1 {
        return RefOutcome::Abstain {
            reason: ReasonV2::InvalidReference,
            suggestions: vec![],
        };
    }
    // Conflict: two different hadith collections (e.g. `Buhârî Müslim 1`)
    if distinct_collections.len() > 1 {
        return RefOutcome::Abstain {
            reason: ReasonV2::InvalidReference,
            suggestions: vec![],
        };
    }

    let unique_surah = distinct_surahs.first().copied();
    let unique_collection = distinct_collections.first().copied();
    let explicit_translation =
        detect_explicit_translation(raw, output_locale, unique_collection.is_some());

    // Structured two-number Quran pattern: `Surah 2 verse 183` / `Sure 2 ayet 183` / `سورة ٢ آية ١٨٣`
    if parsed.numeric_tokens.len() == 2 {
        if let Some(two_res) =
            parse_two_number_quran_spec(&parsed.all_tokens, &parsed.numeric_tokens)
        {
            if parsed.wants_hadith || unique_collection.is_some() || !extracted.unmatched.is_empty()
            {
                return RefOutcome::Abstain {
                    reason: ReasonV2::InvalidReference,
                    suggestions: vec![],
                };
            }
            return match two_res {
                Err(reason) => RefOutcome::Abstain {
                    reason,
                    suggestions: vec![],
                },
                Ok((surah, start, end)) => {
                    if let Some(named) = unique_surah {
                        if named != surah {
                            return RefOutcome::Abstain {
                                reason: ReasonV2::InvalidReference,
                                suggestions: vec![],
                            };
                        }
                    }
                    resolve_quran_range(engine, surah, start, end, explicit_translation)
                }
            };
        }
        return RefOutcome::Abstain {
            reason: ReasonV2::InvalidReference,
            suggestions: vec![],
        };
    }

    // Reject other multi-numeric inputs (e.g. "Buhari 1 ve Müslim 5" or "2:255 ve 2:256")
    if parsed.numeric_tokens.len() > 1 {
        return RefOutcome::Abstain {
            reason: ReasonV2::InvalidReference,
            suggestions: vec![],
        };
    }
    if parsed.numeric_tokens.is_empty() {
        if let Some(ord) = unique_ordinal {
            if parsed.wants_hadith || unique_collection.is_some() {
                return RefOutcome::Abstain {
                    reason: ReasonV2::InvalidReference,
                    suggestions: vec![],
                };
            }
            if let Some(surah) = unique_surah {
                if !extracted.unmatched.is_empty() {
                    if explicit_translation == Some(ExplicitTranslation::Conflict)
                        && extracted.unmatched.iter().all(|w| {
                            matches!(
                                normalize_latin(w).as_str(),
                                "ve" | "ile" | "veya" | "and" | "or"
                            ) || matches!(normalize_arabic(w).as_str(), "و" | "او")
                        })
                    {
                        return RefOutcome::Abstain {
                            reason: ReasonV2::Ambiguous,
                            suggestions: vec![],
                        };
                    }
                    if extracted.unmatched.len() > 2 || has_non_ref_prose_cue(&extracted.unmatched)
                    {
                        return RefOutcome::NotReference;
                    }
                    return RefOutcome::Abstain {
                        reason: ReasonV2::InvalidReference,
                        suggestions: vec![],
                    };
                }
                let target_ayah = if ord.is_last {
                    engine.corpus.get_surah(surah).map(|m| m.ayas)
                } else {
                    ord.ayah
                };
                if let Some(ayah) = target_ayah {
                    return resolve_quran_range(engine, surah, ayah, ayah, explicit_translation);
                }
                return RefOutcome::Abstain {
                    reason: ReasonV2::InvalidReference,
                    suggestions: vec![],
                };
            }
        }
        return RefOutcome::NotReference;
    }
    let Some((num_tok, _, _)) = parsed.numeric_tokens.first() else {
        return RefOutcome::NotReference;
    };

    // Case 1: `S:A` or `S:A-B` Quran coordinate
    if let Some(coord_res) = parse_quran_coord(num_tok) {
        // Explicit hadith keyword or hadith collection contradicts a Quran coordinate
        if parsed.wants_hadith || unique_collection.is_some() {
            return RefOutcome::Abstain {
                reason: ReasonV2::InvalidReference,
                suggestions: vec![],
            };
        }
        if !extracted.unmatched.is_empty() {
            if explicit_translation == Some(ExplicitTranslation::Conflict)
                && extracted.unmatched.iter().all(|w| {
                    matches!(
                        normalize_latin(w).as_str(),
                        "ve" | "ile" | "veya" | "and" | "or"
                    ) || matches!(normalize_arabic(w).as_str(), "و" | "او")
                })
            {
                return RefOutcome::Abstain {
                    reason: ReasonV2::Ambiguous,
                    suggestions: vec![],
                };
            }
            // Extra non-reference prose (e.g. "Bakara 2:183 her durumda oruç tutmam gerektiğini kanıtlar mı?")
            // -> mixed intent! Let semantic layer classify (personal / unclear_premise / unsupported_relation).
            if extracted.unmatched.len() > 2 || has_non_ref_prose_cue(&extracted.unmatched) {
                return RefOutcome::NotReference;
            }
            // Short unrecognized word beside a coordinate -> never fall back to bare number!
            return RefOutcome::Abstain {
                reason: ReasonV2::InvalidReference,
                suggestions: vec![],
            };
        }
        return match coord_res {
            Err(reason) => RefOutcome::Abstain {
                reason,
                suggestions: vec![],
            },
            Ok((surah, start, end)) => {
                if let Some(named_surah) = unique_surah {
                    if named_surah != surah {
                        return RefOutcome::Abstain {
                            reason: ReasonV2::InvalidReference,
                            suggestions: vec![],
                        };
                    }
                }
                if let Some(ord) = unique_ordinal {
                    if start != end
                        || ord.ayah.is_some_and(|idx| idx != start)
                        || (ord.is_last
                            && engine
                                .corpus
                                .get_surah(surah)
                                .is_none_or(|m| start != m.ayas))
                    {
                        return RefOutcome::Abstain {
                            reason: ReasonV2::InvalidReference,
                            suggestions: vec![],
                        };
                    }
                }
                resolve_quran_range(engine, surah, start, end, explicit_translation)
            }
        };
    }

    // Case 2: Named Surah + single ayah or ayah range (e.g. "Bakara 255", "Bakara suresinin 183. ayeti")
    if let Some(surah) = unique_surah {
        if parsed.wants_hadith {
            return RefOutcome::Abstain {
                reason: ReasonV2::InvalidReference,
                suggestions: vec![],
            };
        }
        if !extracted.unmatched.is_empty() {
            if explicit_translation == Some(ExplicitTranslation::Conflict)
                && extracted.unmatched.iter().all(|w| {
                    matches!(
                        normalize_latin(w).as_str(),
                        "ve" | "ile" | "veya" | "and" | "or"
                    ) || matches!(normalize_arabic(w).as_str(), "و" | "او")
                })
            {
                return RefOutcome::Abstain {
                    reason: ReasonV2::Ambiguous,
                    suggestions: vec![],
                };
            }
            if extracted.unmatched.len() > 2 || has_non_ref_prose_cue(&extracted.unmatched) {
                return RefOutcome::NotReference;
            }
            return RefOutcome::Abstain {
                reason: ReasonV2::InvalidReference,
                suggestions: vec![],
            };
        }
        if let Some(range_res) = parse_ayah_range_only(num_tok) {
            return match range_res {
                Err(reason) => RefOutcome::Abstain {
                    reason,
                    suggestions: vec![],
                },
                Ok((start, end)) => {
                    if let Some(ord) = unique_ordinal {
                        if start != end
                            || ord.ayah.is_some_and(|idx| idx != start)
                            || (ord.is_last
                                && engine
                                    .corpus
                                    .get_surah(surah)
                                    .is_none_or(|m| start != m.ayas))
                        {
                            return RefOutcome::Abstain {
                                reason: ReasonV2::InvalidReference,
                                suggestions: vec![],
                            };
                        }
                    }
                    resolve_quran_range(engine, surah, start, end, explicit_translation)
                }
            };
        }
        return RefOutcome::Abstain {
            reason: ReasonV2::InvalidReference,
            suggestions: vec![],
        };
    }

    // Case 3: Named Hadith Collection + exact number / sub-number
    if let Some(coll_idx) = unique_collection {
        if parsed.wants_quran {
            return RefOutcome::Abstain {
                reason: ReasonV2::InvalidReference,
                suggestions: vec![],
            };
        }
        if !extracted.unmatched.is_empty() {
            if explicit_translation == Some(ExplicitTranslation::Conflict)
                && extracted.unmatched.iter().all(|w| {
                    matches!(
                        normalize_latin(w).as_str(),
                        "ve" | "ile" | "veya" | "and" | "or"
                    ) || matches!(normalize_arabic(w).as_str(), "و" | "او")
                })
            {
                return RefOutcome::Abstain {
                    reason: ReasonV2::Ambiguous,
                    suggestions: vec![],
                };
            }
            if extracted.unmatched.len() > 2 || has_non_ref_prose_cue(&extracted.unmatched) {
                return RefOutcome::NotReference;
            }
            return RefOutcome::Abstain {
                reason: ReasonV2::InvalidReference,
                suggestions: vec![],
            };
        }
        let coll = &engine.corpus.collections[coll_idx];
        let Some(num_str) = parse_single_number_or_sub(num_tok) else {
            return RefOutcome::Abstain {
                reason: ReasonV2::InvalidReference,
                suggestions: vec![],
            };
        };
        if !matches!(coll.id.as_str(), "bukhari" | "muslim" | "nawawi40") {
            return RefOutcome::Abstain {
                reason: ReasonV2::SourceUnavailable,
                suggestions: vec![],
            };
        }
        // Explicit translation requested on Arabic-only hadith -> translation_unavailable
        if explicit_translation.is_some() {
            return RefOutcome::Abstain {
                reason: ReasonV2::TranslationUnavailable,
                suggestions: vec![],
            };
        }
        let explicit_scheme = match detect_hadith_scheme(&parsed.all_tokens) {
            Ok(s) => s,
            Err(reason) => {
                return RefOutcome::Abstain {
                    reason,
                    suggestions: vec![],
                };
            }
        };
        if coll.id == "muslim" {
            match explicit_scheme {
                Some(HadithNumberScheme::Sequential) => {
                    let recs = engine.corpus.lookup_hadith_records(
                        "muslim",
                        &num_str,
                        HadithNumberScheme::Sequential,
                    );
                    let Some(rec) = recs.into_iter().find(|r| r.hadith_number == num_str) else {
                        return RefOutcome::Abstain {
                            reason: ReasonV2::InvalidReference,
                            suggestions: vec![],
                        };
                    };
                    return RefOutcome::Resolved {
                        sources: vec![SourceRefV2::Hadith {
                            collection: coll.id.clone(),
                            scheme: "seq",
                            number: rec.hadith_number.clone(),
                        }],
                        explicit_translation: None,
                    };
                }
                Some(HadithNumberScheme::Arabic) => {
                    let recs = engine.corpus.lookup_hadith_records(
                        "muslim",
                        &num_str,
                        HadithNumberScheme::Arabic,
                    );
                    if recs.is_empty() {
                        return RefOutcome::Abstain {
                            reason: ReasonV2::InvalidReference,
                            suggestions: vec![],
                        };
                    }
                    // When the user explicitly specifies the Arabic numbering scheme (e.g.
                    // `Sahih-i Müslim (Arapça no: 48)` / `Sahih Muslim (Arabic #48)` / `صحيح مسلم (الترقيم العربي 48)`)
                    // and an exact integer record exists (`arabic_number == "48"`), resolve uniquely to that record!
                    if let Some(exact) = recs.iter().find(|r| r.arabic_number == num_str) {
                        return RefOutcome::Resolved {
                            sources: vec![SourceRefV2::Hadith {
                                collection: coll.id.clone(),
                                scheme: "arabic",
                                number: exact.arabic_number.clone(),
                            }],
                            explicit_translation: None,
                        };
                    }
                    if recs.len() > 1 {
                        let mut suggestions = Vec::new();
                        for rec in recs.iter().take(3) {
                            let s = format_hadith_suggestion(
                                engine,
                                &coll.id,
                                "arabic",
                                &rec.arabic_number,
                                output_locale,
                            );
                            if !suggestions.contains(&s) {
                                suggestions.push(s);
                            }
                        }
                        return RefOutcome::Abstain {
                            reason: ReasonV2::Ambiguous,
                            suggestions,
                        };
                    }
                    let rec = recs[0];
                    if num_str.contains('.') && rec.arabic_number != num_str {
                        return RefOutcome::Abstain {
                            reason: ReasonV2::InvalidReference,
                            suggestions: vec![],
                        };
                    }
                    return RefOutcome::Resolved {
                        sources: vec![SourceRefV2::Hadith {
                            collection: coll.id.clone(),
                            scheme: "arabic",
                            number: rec.arabic_number.clone(),
                        }],
                        explicit_translation: None,
                    };
                }
                None | Some(HadithNumberScheme::Default) => {
                    let ar_recs = engine.corpus.lookup_hadith_records(
                        "muslim",
                        &num_str,
                        HadithNumberScheme::Arabic,
                    );
                    let seq_only: Vec<_> = engine
                        .corpus
                        .lookup_hadith_records("muslim", &num_str, HadithNumberScheme::Sequential)
                        .into_iter()
                        .filter(|r| r.hadith_number == num_str && r.arabic_number.is_empty())
                        .collect();

                    // Never silently prefer arabic over an Arabic-numberless sequential record on collision!
                    if !ar_recs.is_empty() && !seq_only.is_empty() {
                        let mut suggestions = Vec::new();
                        for rec in ar_recs.iter().take(2) {
                            let s = format_hadith_reference(
                                engine,
                                "muslim",
                                "arabic",
                                &rec.arabic_number,
                                output_locale,
                            );
                            if !suggestions.contains(&s) {
                                suggestions.push(s);
                            }
                        }
                        let seq_s = format_hadith_reference(
                            engine,
                            "muslim",
                            "seq",
                            &seq_only[0].hadith_number,
                            output_locale,
                        );
                        if !suggestions.contains(&seq_s) && suggestions.len() < 3 {
                            suggestions.push(seq_s);
                        }
                        return RefOutcome::Abstain {
                            reason: ReasonV2::Ambiguous,
                            suggestions,
                        };
                    }
                    if ar_recs.is_empty() && seq_only.len() == 1 {
                        return RefOutcome::Resolved {
                            sources: vec![SourceRefV2::Hadith {
                                collection: coll.id.clone(),
                                scheme: "seq",
                                number: seq_only[0].hadith_number.clone(),
                            }],
                            explicit_translation: None,
                        };
                    }
                    if ar_recs.is_empty() {
                        return RefOutcome::Abstain {
                            reason: ReasonV2::InvalidReference,
                            suggestions: vec![],
                        };
                    }
                    if ar_recs.len() > 1 {
                        // Put exact whole-number record FIRST (formatted with unambiguous explicit Arabic label),
                        // followed by sub-numbers so exact integer `48` is always directly reachable!
                        let mut ordered = ar_recs;
                        ordered.sort_by_key(|r| if r.arabic_number == num_str { 0 } else { 1 });
                        let mut suggestions = Vec::new();
                        for rec in ordered.iter().take(3) {
                            let s = format_hadith_suggestion(
                                engine,
                                &coll.id,
                                "arabic",
                                &rec.arabic_number,
                                output_locale,
                            );
                            if !suggestions.contains(&s) {
                                suggestions.push(s);
                            }
                        }
                        return RefOutcome::Abstain {
                            reason: ReasonV2::Ambiguous,
                            suggestions,
                        };
                    }
                    let rec = ar_recs[0];
                    if num_str.contains('.') && rec.arabic_number != num_str {
                        return RefOutcome::Abstain {
                            reason: ReasonV2::InvalidReference,
                            suggestions: vec![],
                        };
                    }
                    return RefOutcome::Resolved {
                        sources: vec![SourceRefV2::Hadith {
                            collection: coll.id.clone(),
                            scheme: "arabic",
                            number: rec.arabic_number.clone(),
                        }],
                        explicit_translation: None,
                    };
                }
            }
        }

        // Bukhari & Nawawi40 (arabic_number == hadith_number for 100% of records)
        let records = engine.corpus.lookup_hadith_records(
            &coll.id,
            &num_str,
            explicit_scheme.unwrap_or(HadithNumberScheme::Default),
        );
        if records.is_empty() {
            return RefOutcome::Abstain {
                reason: ReasonV2::InvalidReference,
                suggestions: vec![],
            };
        }
        if records.len() > 1 {
            let mut suggestions = Vec::new();
            for rec in records.iter().take(3) {
                let s = format_hadith_suggestion(
                    engine,
                    &coll.id,
                    "seq",
                    &rec.hadith_number,
                    output_locale,
                );
                if !suggestions.contains(&s) {
                    suggestions.push(s);
                }
            }
            return RefOutcome::Abstain {
                reason: ReasonV2::Ambiguous,
                suggestions,
            };
        }
        let rec = records[0];
        let exact_num = rec.hadith_number.clone();
        if num_str.contains('.') && exact_num != num_str {
            return RefOutcome::Abstain {
                reason: ReasonV2::InvalidReference,
                suggestions: vec![],
            };
        }
        return RefOutcome::Resolved {
            sources: vec![SourceRefV2::Hadith {
                collection: coll.id.clone(),
                scheme: "seq",
                number: exact_num,
            }],
            explicit_translation: None,
        };
    }

    // Unrecognized words beside a number -> not a clean reference; let caller decide
    if !extracted.unmatched.is_empty() {
        return RefOutcome::NotReference;
    }

    // Bare number with no surah/collection (e.g. "2 numara ne diyor?")
    RefOutcome::Abstain {
        reason: ReasonV2::InvalidReference,
        suggestions: vec![],
    }
}

fn resolve_quran_range(
    engine: &TakhrijEngine,
    surah: u16,
    start: u16,
    end: u16,
    explicit_translation: Option<ExplicitTranslation>,
) -> RefOutcome {
    let trans_req = match explicit_translation {
        Some(ExplicitTranslation::Unavailable) => {
            return RefOutcome::Abstain {
                reason: ReasonV2::TranslationUnavailable,
                suggestions: vec![],
            };
        }
        Some(ExplicitTranslation::Conflict) => {
            return RefOutcome::Abstain {
                reason: ReasonV2::Ambiguous,
                suggestions: vec![],
            };
        }
        Some(ExplicitTranslation::ArabicOriginalOnly) => Some(TranslationRequest::ArabicOnly),
        Some(ExplicitTranslation::Requested(locale)) => Some(TranslationRequest::Locale(locale)),
        None => None,
    };
    let Some(meta) = engine.corpus.get_surah(surah) else {
        return RefOutcome::Abstain {
            reason: ReasonV2::InvalidReference,
            suggestions: vec![],
        };
    };
    if start == 0 || end < start || end > meta.ayas || (end - start) >= 10 {
        return RefOutcome::Abstain {
            reason: ReasonV2::InvalidReference,
            suggestions: vec![],
        };
    }
    let mut sources = Vec::with_capacity((end - start + 1) as usize);
    for ayah in start..=end {
        if engine.corpus.get_verse(surah, ayah).is_none() {
            return RefOutcome::Abstain {
                reason: ReasonV2::InvalidReference,
                suggestions: vec![],
            };
        }
        sources.push(SourceRefV2::Quran { surah, ayah });
    }
    RefOutcome::Resolved {
        sources,
        explicit_translation: trans_req,
    }
}
