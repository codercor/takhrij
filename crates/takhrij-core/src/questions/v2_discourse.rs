//! Span-preserving peripheral discourse framing analyzer for Takhrij V2 (`TR / EN / AR`).
//!
//! Separates verified non-propositional conversational framing (greetings, closings,
//! question lead-ins, and polite request formulas) from the core doctrinal/reference
//! proposition while preserving exact UTF-8 byte offsets into the original input.
//!
//! Safety invariants:
//! - Never strips text inside quotes (`"`, `“`, `”`, `«`, `»`).
//! - Never strips a segment that would leave an empty core.
//! - Never strips ambiguous topic words (`Selam` / `سلام`) when syntactically attached to
//!   a doctrinal predicate or postposition (`Selam vermek`, `Selam hakkında`).
//! - Never silently deletes negation, personal cues, rulings, or reference numerals.

use crate::normalize::normalize_latin;

use super::contract::Locale;
use super::v2_morphology::tr_analyze_verb;
use super::v2_retrieval::{fold_english_exact, strip_arabic_diacritics_conservative};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscourseKind {
    Greeting,
    LeadIn,
    PoliteRequest,
    Closing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscourseSpan {
    pub kind: DiscourseKind,
    pub start_byte: usize,
    pub end_byte: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscourseAnalysis<'a> {
    pub original: &'a str,
    /// Exact slice of `original` with only peripheral greetings, closings, and meta lead-ins
    /// removed. Safe for quoted search, explicit references, and descriptive recall.
    pub conversational_core: &'a str,
    pub conv_start_byte: usize,
    pub conv_end_byte: usize,
    /// Exact slice of `original` with peripheral polite request verbs ("Can you show me...",
    /// "...paylaşabilir misin?", "هل يمكنك أن تذكر لي...") also removed.
    pub proposition_core: &'a str,
    pub prop_start_byte: usize,
    pub prop_end_byte: usize,
    pub had_request_lead_in: bool,
    pub stripped_spans: Vec<DiscourseSpan>,
}

#[derive(Debug, Clone)]
struct SpanToken {
    start: usize,
    end: usize,
    norm: String,
    followed_by_boundary: bool,
}

fn is_boundary_punct(c: char) -> bool {
    matches!(
        c,
        ',' | '،' | '.' | '!' | '?' | '؟' | ':' | ';' | '؛' | '—' | '–' | '-'
    )
}

fn is_quote_char(c: char) -> bool {
    matches!(c, '"' | '“' | '”' | '«' | '»')
}

fn normalize_discourse_word(raw: &str, locale: Locale) -> String {
    let trimmed = raw.trim_matches(|c: char| {
        is_boundary_punct(c) || matches!(c, '(' | ')' | '[' | ']' | '\'' | '’' | '‘')
    });
    if trimmed.is_empty() {
        return String::new();
    }
    match locale {
        Locale::Tr => normalize_latin(trimmed),
        Locale::En => fold_english_exact(&trimmed.replace(['’', '‘'], "'")),
        Locale::Ar => strip_arabic_diacritics_conservative(trimmed),
    }
}

/// Tokenizes `s` into word spans with exact byte indices in `s`, never crossing quotes.
fn tokenize_with_spans(s: &str, locale: Locale) -> Vec<SpanToken> {
    let mut out = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        // Skip whitespace and non-quote punctuation
        let ch = s[i..].chars().next().unwrap();
        if ch.is_whitespace() || is_boundary_punct(ch) || matches!(ch, '(' | ')' | '[' | ']') {
            i += ch.len_utf8();
            continue;
        }
        let start = i;
        let mut end = i;
        while end < bytes.len() {
            let c = s[end..].chars().next().unwrap();
            if c.is_whitespace() || is_boundary_punct(c) || matches!(c, '(' | ')' | '[' | ']') {
                break;
            }
            end += c.len_utf8();
        }
        let raw_piece = &s[start..end];
        let mut scan = end;
        let mut followed_by_boundary = false;
        while scan < bytes.len() {
            let c = s[scan..].chars().next().unwrap();
            if is_boundary_punct(c) {
                followed_by_boundary = true;
                scan += c.len_utf8();
            } else if c.is_whitespace() {
                scan += c.len_utf8();
            } else {
                break;
            }
        }
        let norm = normalize_discourse_word(raw_piece, locale);
        if !norm.is_empty() {
            out.push(SpanToken {
                start,
                end,
                norm,
                followed_by_boundary,
            });
        }
        i = end;
    }
    out
}

fn contains_quote(s: &str) -> bool {
    s.chars().any(is_quote_char)
}

fn advance_past_leading_sep(s: &str, mut pos: usize) -> usize {
    while pos < s.len() {
        let c = s[pos..].chars().next().unwrap();
        if c.is_whitespace()
            || matches!(c, ',' | '،' | '.' | '!' | ':' | ';' | '؛' | '—' | '–' | '-')
        {
            pos += c.len_utf8();
        } else {
            break;
        }
    }
    pos
}

fn retreat_before_trailing_sep(s: &str, mut pos: usize) -> usize {
    while pos > 0 {
        let c = s[..pos].chars().next_back().unwrap();
        // Preserve terminal `?`/`؟` belonging to the core question!
        if c.is_whitespace() || matches!(c, ',' | '،' | ':' | ';' | '؛' | '—' | '–' | '-') {
            pos -= c.len_utf8();
        } else {
            break;
        }
    }
    pos
}

fn words_match_prefix(toks: &[SpanToken], pattern: &[&str]) -> bool {
    toks.len() > pattern.len() && toks.iter().zip(pattern.iter()).all(|(t, p)| t.norm == *p)
}

fn words_match_suffix(toks: &[SpanToken], pattern: &[&str]) -> bool {
    toks.len() > pattern.len()
        && toks[toks.len() - pattern.len()..]
            .iter()
            .zip(pattern.iter())
            .all(|(t, p)| t.norm == *p)
}

fn match_leading_conv(toks: &[SpanToken], locale: Locale) -> Option<(usize, DiscourseKind)> {
    if toks.len() < 2 {
        return None;
    }
    match locale {
        Locale::Tr => {
            // Unambiguous greetings (longest first)
            const GREETINGS: &[&[&str]] = &[
                &["selamun", "aleykum"],
                &["selamin", "aleykum"],
                &["esselamu", "aleykum"],
                &["selamunaleykum"],
                &["selaminaleykum"],
                &["esselamualeykum"],
                &["iyi", "gunler"],
                &["iyi", "aksamlar"],
                &["iyi", "geceler"],
                &["hayirli", "gunler"],
                &["hayirli", "aksamlar"],
                &["merhabalar"],
                &["merhaba"],
                &["gunaydin"],
                &["selamlar"],
            ];
            for pat in GREETINGS {
                if words_match_prefix(toks, pat) {
                    return Some((pat.len(), DiscourseKind::Greeting));
                }
            }
            // Bare "selam": strip ONLY when separated by punctuation or NOT attached to topic-continuation predicates
            if toks[0].norm == "selam" {
                let next = toks[1].norm.as_str();
                let topic_attached = matches!(
                    next,
                    "vermek"
                        | "verme"
                        | "vermenin"
                        | "vermesi"
                        | "verilir"
                        | "almak"
                        | "alma"
                        | "almanin"
                        | "hakkinda"
                        | "ile"
                        | "konusunda"
                        | "dair"
                        | "nedir"
                        | "farz"
                        | "haram"
                        | "sunnet"
                        | "emri"
                        | "ayeti"
                        | "hadisi"
                        | "delil"
                        | "icin"
                        | "ve"
                );
                if toks[0].followed_by_boundary || !topic_attached {
                    return Some((1, DiscourseKind::Greeting));
                }
            }
            // Meta question lead-ins
            const LEAD_INS: &[&[&str]] = &[
                &["bir", "konuda", "danisacaktim"],
                &["bir", "konu", "danisacaktim"],
                &["bir", "konuda", "danismak", "istiyorum"],
                &["bir", "sey", "sorabilir", "miyim"],
                &["bi", "sey", "sorabilir", "miyim"],
                &["bir", "soru", "sorabilir", "miyim"],
                &["sorabilir", "miyim"],
                &["sunu", "sormak", "istiyorum"],
                &["bir", "sey", "soracagim"],
                &["bi", "sey", "soracagim"],
                &["bir", "sey", "sorcam"],
                &["bi", "sey", "sorcam"],
                &["bir", "sorum", "olacak"],
                &["bir", "sorum", "var"],
                &["sormak", "istedigim", "su"],
                &["merak", "ettigim", "su"],
                &["sunu", "merak", "ediyorum"],
                &["kisa", "bir", "soru"],
                &["sormak", "istedigim"],
                &["merak", "ediyorum"],
                &["sorum", "su"],
                &["rica", "etsem"],
                &["kusura", "bakmazsaniz"],
                &["kusura", "bakmayin"],
                &["musaitseniz"],
                &["izninizle"],
                &["affedersiniz"],
                &["pardon"],
                &["mumkunse"],
                &["lutfen"],
                &["hocam"],
            ];
            for pat in LEAD_INS {
                if words_match_prefix(toks, pat) {
                    if *pat == ["lutfen"] && match_leading_polite_request(toks, locale).is_some() {
                        continue;
                    }
                    return Some((pat.len(), DiscourseKind::LeadIn));
                }
            }
            // Same-topic comma-separated curiosity lead-in (`"Faizle ilgili yasağı merak ediyorum, faiz haram mı?"`)
            if let Some(comma_end) = toks.iter().position(|t| t.followed_by_boundary) {
                if comma_end >= 2
                    && comma_end + 2 < toks.len()
                    && toks[comma_end - 1].norm == "merak"
                    && toks[comma_end].norm == "ediyorum"
                {
                    let c1 = &toks[..=comma_end];
                    let c2 = &toks[comma_end + 1..];
                    let c1_clean = !c1.iter().any(|t| {
                        matches!(
                            t.norm.as_str(),
                            "miyim" | "muyum" | "degil" | "benim" | "neden" | "nicin"
                        )
                    });
                    let shared_content = c1.iter().any(|t1| {
                        t1.norm.len() >= 4
                            && !matches!(
                                t1.norm.as_str(),
                                "merak" | "ediyorum" | "ilgili" | "hakkinda" | "icin"
                            )
                            && c2.iter().any(|t2| {
                                t2.norm.len() >= 4
                                    && (t1.norm.starts_with(&t2.norm[..4])
                                        || t2.norm.starts_with(&t1.norm[..4]))
                            })
                    });
                    if c1_clean && shared_content {
                        return Some((comma_end + 1, DiscourseKind::LeadIn));
                    }
                }
            }
        }
        Locale::En => {
            const GREETINGS: &[&[&str]] = &[
                &["as", "salamu", "alaykum"],
                &["assalamu", "alaykum"],
                &["assalamu", "alaikum"],
                &["salam", "alaikum"],
                &["salam", "alaykum"],
                &["good", "morning"],
                &["good", "afternoon"],
                &["good", "evening"],
                &["hi", "there"],
                &["hello", "there"],
                &["hey", "there"],
                &["greetings"],
                &["hello"],
                &["salam"],
                &["hi"],
                &["hey"],
            ];
            for pat in GREETINGS {
                if words_match_prefix(toks, pat) {
                    return Some((pat.len(), DiscourseKind::Greeting));
                }
            }
            const LEAD_INS: &[&[&str]] = &[
                &["i", "have", "a", "quick", "question"],
                &["i", "have", "a", "question"],
                &["i", "had", "a", "question"],
                &["i", "would", "like", "to", "ask"],
                &["i", "want", "to", "ask"],
                &["i", "was", "just", "wondering"],
                &["i", "am", "wondering"],
                &["i", "was", "wondering"],
                &["out", "of", "curiosity"],
                &["quick", "question"],
                &["one", "question"],
                &["just", "wondering"],
                &["excuse", "me"],
                &["pardon", "me"],
                &["please"],
            ];
            for pat in LEAD_INS {
                if words_match_prefix(toks, pat) {
                    // For "I have a question about X", only strip when a subsequent clause follows
                    // ("I have a question about backbiting. Is it prohibited?"), keeping single-clause questions intact.
                    if pat.last() == Some(&"question")
                        && !toks[pat.len() - 1].followed_by_boundary
                        && matches!(toks[pat.len()].norm.as_str(), "about" | "regarding" | "on")
                    {
                        let has_followup_clause = toks
                            .get(pat.len() + 1..toks.len().saturating_sub(1))
                            .is_some_and(|mid| mid.iter().any(|t| t.followed_by_boundary));
                        if !has_followup_clause {
                            continue;
                        }
                    }
                    if *pat == ["please"] && match_leading_polite_request(toks, locale).is_some() {
                        continue;
                    }
                    return Some((pat.len(), DiscourseKind::LeadIn));
                }
            }
        }
        Locale::Ar => {
            const GREETINGS: &[&[&str]] = &[
                &["السلام", "عليكم", "ورحمة", "الله", "وبركاته"],
                &["السلام", "عليكم", "ورحمة", "الله"],
                &["السلام", "عليكم"],
                &["سلام", "عليكم"],
                &["اهلا", "وسهلا"],
                &["اهلا", "بك"],
                &["تحية", "طيبة"],
                &["صباح", "الخير"],
                &["مساء", "الخير"],
                &["مرحبا"],
                &["اهلا"],
            ];
            for pat in GREETINGS {
                if words_match_prefix(toks, pat) {
                    return Some((pat.len(), DiscourseKind::Greeting));
                }
            }
            const LEAD_INS: &[&[&str]] = &[
                &["اريد", "ان", "اسال"],
                &["اود", "ان", "اسال"],
                &["سؤال", "من", "فضلك"],
                &["سؤال", "لو", "سمحت"],
                &["عندي", "سؤال"],
                &["لدي", "سؤال"],
                &["عندي", "استفسار"],
                &["لدي", "استفسار"],
                &["ممكن", "سؤال"],
                &["من", "فضلك"],
                &["لو", "سمحت"],
                &["لو", "سمحتم"],
                &["لو", "تكرمت"],
                &["لو", "تكرمتم"],
                &["بعد", "اذنك"],
                &["عفوا"],
            ];
            for pat in LEAD_INS {
                if words_match_prefix(toks, pat) {
                    if matches!(pat.last(), Some(&"سؤال" | &"استفسار"))
                        && !toks[pat.len() - 1].followed_by_boundary
                        && matches!(toks[pat.len()].norm.as_str(), "عن" | "حول" | "في" | "بخصوص")
                    {
                        let has_followup_clause = toks
                            .get(pat.len() + 1..toks.len().saturating_sub(1))
                            .is_some_and(|mid| mid.iter().any(|t| t.followed_by_boundary));
                        if !has_followup_clause {
                            continue;
                        }
                    }
                    if (*pat == ["من", "فضلك"] || *pat == ["لو", "سمحت"])
                        && match_leading_polite_request(toks, locale).is_some()
                    {
                        continue;
                    }
                    return Some((pat.len(), DiscourseKind::LeadIn));
                }
            }
        }
    }
    None
}

fn match_trailing_conv(toks: &[SpanToken], locale: Locale) -> Option<(usize, DiscourseKind)> {
    if toks.len() < 2 {
        return None;
    }
    match locale {
        Locale::Tr => {
            const CLOSINGS: &[&[&str]] = &[
                &["yanitiniz", "icin", "simdiden", "tesekkur", "ederim"],
                &["yanitiniz", "icin", "simdiden", "tesekkurler"],
                &["yanitiniz", "icin", "tesekkur", "ederim"],
                &["cevabiniz", "icin", "simdiden", "tesekkur", "ederim"],
                &["cevabiniz", "icin", "tesekkur", "ederim"],
                &["allah", "razi", "olsun"],
                &["simdi", "tesekkur", "ederim"],
                &["simdiden", "tesekkur", "ederim"],
                &["cok", "tesekkur", "ederim"],
                &["cok", "tesekkurler"],
                &["tesekkur", "ederim"],
                &["tesekkur", "ediyorum"],
                &["simdiden", "tesekkurler"],
                &["rica", "ederim"],
                &["simdiden", "sag", "olun"],
                &["sag", "olunuz"],
                &["sag", "olun"],
                &["sag", "ol"],
                &["iyi", "calismalar"],
                &["kolay", "gelsin"],
                &["tesekkurler"],
                &["tesekkur"],
                &["sagolasin"],
                &["eyvallah"],
                &["lutfen"],
            ];
            for pat in CLOSINGS {
                if words_match_suffix(toks, pat) {
                    return Some((pat.len(), DiscourseKind::Closing));
                }
            }
        }
        Locale::En => {
            const CLOSINGS: &[&[&str]] = &[
                &["thanks", "in", "advance", "for", "your", "answer"],
                &["thank", "you", "very", "much"],
                &["thank", "you", "so", "much"],
                &["i", "really", "appreciate", "it"],
                &["i", "appreciate", "it"],
                &["thanks", "in", "advance"],
                &["thanks", "so", "much"],
                &["thanks", "very", "much"],
                &["thanks", "a", "lot"],
                &["jazakallahu", "khayran"],
                &["jazakallah", "khair"],
                &["many", "thanks"],
                &["much", "appreciated"],
                &["appreciate", "it"],
                &["thank", "you"],
                &["thanks"],
                &["please"],
                &["thx"],
            ];
            for pat in CLOSINGS {
                if words_match_suffix(toks, pat) {
                    return Some((pat.len(), DiscourseKind::Closing));
                }
            }
        }
        Locale::Ar => {
            const CLOSINGS: &[&[&str]] = &[
                &["شكرا", "مقدما", "على", "الاجابة"],
                &["شكرا", "على", "الاجابة"],
                &["جزاك", "الله", "خيرا"],
                &["جزاكم", "الله", "خيرا"],
                &["بارك", "الله", "فيك"],
                &["بارك", "الله", "فيكم"],
                &["شكرا", "جزيلا"],
                &["شكرا", "لك"],
                &["شكرا", "لكم"],
                &["من", "فضلك"],
                &["لو", "سمحت"],
                &["لو", "سمحتم"],
                &["لو", "تكرمت"],
                &["لو", "تكرمتم"],
                &["لو", "تفضلت"],
                &["لو", "تفضلتم"],
                &["شكرا"],
                &["مشكور"],
                &["فضلا"],
                &["ارجوك"],
            ];
            for pat in CLOSINGS {
                if words_match_suffix(toks, pat) {
                    return Some((pat.len(), DiscourseKind::Closing));
                }
            }
        }
    }
    None
}

fn match_leading_polite_request(toks: &[SpanToken], locale: Locale) -> Option<usize> {
    if toks.len() < 3 {
        return None;
    }
    match locale {
        Locale::Tr => {
            const PATS: &[&[&str]] = &[
                &["bana", "gosterebilir", "misin"],
                &["bana", "soyleyebilir", "misin"],
                &["bana", "aciklayabilir", "misin"],
            ];
            for pat in PATS {
                if words_match_prefix(toks, pat) {
                    return Some(pat.len());
                }
            }
        }
        Locale::En => {
            const PATS: &[&[&str]] = &[
                &["could", "you", "please", "show", "me"],
                &["could", "you", "please", "tell", "me"],
                &["could", "you", "please", "give", "me"],
                &["could", "you", "please", "give"],
                &["could", "you", "please", "provide"],
                &["could", "you", "please", "share"],
                &["could", "you", "please", "explain"],
                &["can", "you", "please", "show", "me"],
                &["can", "you", "please", "tell", "me"],
                &["can", "you", "please", "give", "me"],
                &["can", "you", "please", "give"],
                &["can", "you", "please", "provide"],
                &["can", "you", "please", "share"],
                &["can", "you", "please", "explain"],
                &["would", "you", "show", "me"],
                &["would", "you", "tell", "me"],
                &["would", "you", "inform", "me"],
                &["would", "you", "give", "me"],
                &["would", "you", "point", "me", "to"],
                &["would", "you", "mind", "telling", "me", "whether"],
                &["would", "you", "mind", "telling", "me", "if"],
                &["would", "you", "mind", "telling", "me"],
                &["would", "you", "mind", "explaining", "whether"],
                &["would", "you", "mind", "explaining", "if"],
                &["would", "you", "mind", "explaining"],
                &["would", "you", "mind", "clarifying"],
                &["would", "you", "mind", "sharing"],
                &["would", "you", "mind"],
                &["would", "you", "give"],
                &["would", "you", "share"],
                &["would", "you", "explain"],
                &["would", "you", "check"],
                &["would", "you", "clarify"],
                &["could", "you", "show", "me"],
                &["could", "you", "tell", "me"],
                &["could", "you", "inform", "me"],
                &["could", "you", "give", "me"],
                &["could", "you", "point", "me", "to"],
                &["could", "you", "give"],
                &["could", "you", "provide"],
                &["could", "you", "share"],
                &["could", "you", "explain"],
                &["could", "you", "check"],
                &["could", "you", "clarify"],
                &["can", "you", "show", "me"],
                &["can", "you", "tell", "me"],
                &["can", "you", "inform", "me"],
                &["can", "you", "give", "me"],
                &["can", "you", "point", "me", "to"],
                &["can", "you", "give"],
                &["can", "you", "provide"],
                &["can", "you", "share"],
                &["can", "you", "explain"],
                &["can", "you", "check"],
                &["can", "you", "clarify"],
                &["do", "you", "know"],
                &["may", "i", "ask"],
                &["please", "show", "me"],
                &["please", "tell", "me"],
                &["please", "share"],
                &["please", "explain"],
                &["i", "would", "like", "to", "know"],
                &["i'd", "like", "to", "know"],
                &["id", "like", "to", "know"],
                &["i", "would", "like", "to", "ask"],
                &["i'd", "like", "to", "ask"],
                &["id", "like", "to", "ask"],
                &["i", "would", "like", "to", "read"],
                &["i'd", "like", "to", "read"],
                &["id", "like", "to", "read"],
                &["i", "would", "like", "to", "see"],
                &["i'd", "like", "to", "see"],
                &["id", "like", "to", "see"],
                &["i", "would", "like", "to", "view"],
                &["i'd", "like", "to", "view"],
                &["id", "like", "to", "view"],
                &["i", "want", "to", "know"],
                &["show", "me"],
                &["tell", "me"],
            ];
            for pat in PATS {
                if words_match_prefix(toks, pat) {
                    return Some(pat.len());
                }
            }
            if toks.len() >= 5
                && toks[0].norm == "do"
                && toks[1].norm == "you"
                && toks[2].norm == "have"
                && matches!(toks[3].norm.as_str(), "a" | "an" | "any")
                && matches!(
                    toks[4].norm.as_str(),
                    "verse" | "ayah" | "hadith" | "narration" | "source" | "quranic"
                )
            {
                return Some(3);
            }
            // Bare sentence-initial imperative request (`Share a narration...`, `Show a verse...`)
            if matches!(
                toks[0].norm.as_str(),
                "share" | "show" | "display" | "provide"
            ) && toks.get(1).is_some_and(|t| {
                matches!(
                    t.norm.as_str(),
                    "a" | "an"
                        | "the"
                        | "some"
                        | "any"
                        | "quranic"
                        | "evidence"
                        | "verses"
                        | "hadith"
                        | "narrations"
                )
            }) {
                return Some(1);
            }
        }
        Locale::Ar => {
            const PATS: &[&[&str]] = &[
                &["اليس", "من", "الممكن", "ان", "تخبرني"],
                &["اليس", "من", "الممكن", "ان", "تخبروني"],
                &["اليس", "من", "الممكن", "ان", "توضح", "لي"],
                &["اليس", "من", "الممكن", "ان", "تبين", "لي"],
                &["اليس", "من", "الممكن", "ان", "تذكر", "لي"],
                &["هل", "يمكنك", "ان", "تذكر", "لي"],
                &["هل", "يمكنك", "ان", "توضح", "لي"],
                &["هل", "يمكنك", "ان", "تبين", "لي"],
                &["هل", "يمكنك", "ان", "تشرح", "لي"],
                &["هل", "يمكنك", "ان", "تعرض", "لي"],
                &["هل", "يمكنك", "ان", "تشارك", "معي"],
                &["هل", "يمكنك", "ان", "تذكر"],
                &["هل", "يمكنك", "ان", "توضح"],
                &["هل", "يمكنك", "ان", "تبين"],
                &["هل", "يمكنك", "ان", "تشرح"],
                &["هل", "يمكن", "ان", "تذكر", "لي"],
                &["هل", "يمكن", "ان", "توضح", "لي"],
                &["هل", "يمكن", "ان", "تبين", "لي"],
                &["هل", "يمكن", "ان", "تشرح", "لي"],
                &["هل", "لك", "ان", "تدلني", "على"],
                &["هل", "لك", "ان", "تدلني"],
                &["هل", "تورد", "لي"],
                &["هل", "يمكنك", "ان", "تورد", "لي"],
                &["هل", "تذكر", "لي"],
                &["هل", "توضح", "لي"],
                &["هل", "تبين", "لي"],
                &["هل", "تشرح", "لي"],
                &["هل", "تعرض", "لي"],
                &["هل", "تشارك", "معي"],
                &["هل", "يمكنني", "الاطلاع", "على"],
                &["هل", "يمكنني", "قراءة"],
                &["هل", "يمكنني", "قراءه"],
                &["هل", "يمكنني", "رؤية"],
                &["هل", "يمكنني", "رؤيه"],
                &["هل", "يمكن", "توضيح"],
                &["هل", "يمكن", "بيان"],
                &["اريد", "ان", "اعرف"],
                &["اود", "ان", "اعرف"],
                &["اريد", "ان", "اقرا"],
                &["اود", "ان", "اقرا"],
                &["اريد", "معرفة"],
                &["اريد", "معرفه"],
                &["اود", "معرفة"],
                &["اود", "معرفه"],
                &["ارجو", "توضيح"],
                &["ارجو", "بيان"],
            ];
            for pat in PATS {
                if words_match_prefix(toks, pat) {
                    return Some(pat.len());
                }
            }
            // Productive AR 2sg/2pl polite verbal OR masdar lead-in (`هل يمكنكم توضيح ...` / `هل يمكن [أن] تذكروا لي ...`)
            if toks.len() >= 4
                && toks[0].norm == "هل"
                && matches!(toks[1].norm.as_str(), "يمكن" | "يمكنك" | "يمكنكم")
                && matches!(
                    toks[2].norm.as_str(),
                    "توضيح" | "بيان" | "شرح" | "تعريف" | "ذكر" | "عرض"
                )
            {
                let next = 3;
                if toks
                    .get(next)
                    .is_some_and(|t| matches!(t.norm.as_str(), "لي" | "لنا" | "معي"))
                {
                    return Some(next + 1);
                }
                return Some(next);
            }
            let stem_len = if toks.len() >= 4
                && toks[0].norm == "هل"
                && matches!(toks[1].norm.as_str(), "يمكن" | "يمكنك" | "يمكنكم")
                && toks[2].norm == "ان"
            {
                Some(3usize)
            } else if toks.len() >= 3
                && toks[0].norm == "هل"
                && matches!(toks[1].norm.as_str(), "يمكن" | "يمكنك" | "يمكنكم")
            {
                Some(2usize)
            } else {
                None
            };
            if let Some(vi) = stem_len {
                let vnorm = toks[vi].norm.as_str();
                let vbase = if vnorm.starts_with('ت') && vnorm.chars().count() >= 5 {
                    vnorm.strip_suffix("وا").unwrap_or(vnorm)
                } else {
                    vnorm
                };
                if matches!(
                    vbase,
                    "تذكر" | "توضح" | "تبين" | "تشرح" | "تعرض" | "تشارك" | "تقول"
                ) {
                    let next = vi + 1;
                    if toks
                        .get(next)
                        .is_some_and(|t| matches!(t.norm.as_str(), "لي" | "معي"))
                    {
                        return Some(next + 1);
                    }
                    return Some(next);
                }
            }
        }
    }
    None
}

fn match_trailing_polite_request(toks: &[SpanToken], locale: Locale) -> Option<usize> {
    if toks.len() < 3 {
        return None;
    }
    match locale {
        Locale::Tr => {
            const PATS: &[&[&str]] = &[
                &["paylasabilir", "misin"],
                &["paylasabilir", "misiniz"],
                &["gosterebilir", "misin"],
                &["gosterebilir", "misiniz"],
                &["soyleyebilir", "misin"],
                &["soyleyebilir", "misiniz"],
                &["aciklayabilir", "misin"],
                &["aciklayabilir", "misiniz"],
                &["verebilir", "misin"],
                &["verebilir", "misiniz"],
                &["yazabilir", "misin"],
                &["yazabilir", "misiniz"],
                &["aktarabilir", "misin"],
                &["aktarabilir", "misiniz"],
                &["aciklar", "misin"],
                &["aciklar", "misiniz"],
                &["soyler", "misin"],
                &["soyler", "misiniz"],
                &["gosterir", "misin"],
                &["gosterir", "misiniz"],
                &["paylasir", "misin"],
                &["paylasir", "misiniz"],
                &["verir", "misin"],
                &["verir", "misiniz"],
                &["yazar", "misin"],
                &["yazar", "misiniz"],
                &["anlatir", "misin"],
                &["anlatir", "misiniz"],
                &["belirtir", "misin"],
                &["belirtir", "misiniz"],
                &["aktarir", "misin"],
                &["aktarir", "misiniz"],
                &["ogrenebilir", "miyim"],
                &["bilebilir", "miyim"],
                &["merak", "ediyorum"],
                &["ogrenmek", "istiyorum"],
            ];
            for pat in PATS {
                if words_match_suffix(toks, pat) {
                    return Some(pat.len());
                }
            }
            let last = toks[toks.len() - 1].norm.as_str();
            let prev = toks[toks.len() - 2].norm.as_str();
            if matches!(last, "misin" | "misiniz" | "musun" | "musunuz")
                && tr_analyze_verb(prev).iter().any(|vp| {
                    !vp.is_first_person
                        && !vp.is_negated
                        && matches!(
                            vp.stem.as_str(),
                            "goster"
                                | "paylas"
                                | "ver"
                                | "yaz"
                                | "aktar"
                                | "ilet"
                                | "naklet"
                                | "nakled"
                                | "gonder"
                                | "sun"
                                | "getir"
                                | "acikla"
                                | "soyle"
                                | "anlat"
                                | "belirt"
                                | "bildir"
                                | "tanimla"
                                | "izah"
                        )
                })
            {
                return Some(2);
            }
        }
        Locale::En | Locale::Ar => {}
    }
    None
}

/// Analyzes and strips verified peripheral discourse framing while preserving exact byte offsets.
pub fn analyze_discourse<'a>(raw: &'a str, locale: Locale) -> DiscourseAnalysis<'a> {
    let trimmed_start = raw.len() - raw.trim_start().len();
    let trimmed_end = raw.trim_end().len();
    if trimmed_start >= trimmed_end {
        return DiscourseAnalysis {
            original: raw,
            conversational_core: "",
            conv_start_byte: trimmed_start,
            conv_end_byte: trimmed_start,
            proposition_core: "",
            prop_start_byte: trimmed_start,
            prop_end_byte: trimmed_start,
            had_request_lead_in: false,
            stripped_spans: vec![],
        };
    }

    let mut conv_start = trimmed_start;
    let mut conv_end = trimmed_end;
    let mut stripped_spans = Vec::new();

    // Stage 1: Iterative peripheral greetings, closings, and meta lead-ins (max 4 passes).
    for _ in 0..4 {
        let mut changed = false;
        let slice = &raw[conv_start..conv_end];
        let toks = tokenize_with_spans(slice, locale);

        if let Some((count, kind)) = match_leading_conv(&toks, locale) {
            let cut_rel = toks[count - 1].end;
            let stripped_piece = &slice[..cut_rel];
            let next_start_rel = advance_past_leading_sep(slice, cut_rel);
            if !contains_quote(stripped_piece) && next_start_rel < slice.len() {
                stripped_spans.push(DiscourseSpan {
                    kind,
                    start_byte: conv_start,
                    end_byte: conv_start + cut_rel,
                });
                conv_start += next_start_rel;
                changed = true;
            }
        }

        let slice = &raw[conv_start..conv_end];
        let toks = tokenize_with_spans(slice, locale);
        if let Some((count, kind)) = match_trailing_conv(&toks, locale) {
            let first_idx = toks.len() - count;
            let cut_rel = toks[first_idx].start;
            let stripped_piece = &slice[cut_rel..];
            let next_end_rel = retreat_before_trailing_sep(slice, cut_rel);
            if !contains_quote(stripped_piece) && next_end_rel > 0 {
                stripped_spans.push(DiscourseSpan {
                    kind,
                    start_byte: conv_start + cut_rel,
                    end_byte: conv_end,
                });
                conv_end = conv_start + next_end_rel;
                changed = true;
            }
        }

        if !changed {
            break;
        }
    }

    // Stage 2: Peripheral polite request frames ("Can you show me...", "...paylaşabilir misin?").
    let mut prop_start = conv_start;
    let mut prop_end = conv_end;
    let mut had_request_lead_in = false;

    for _ in 0..2 {
        let mut changed = false;
        let slice = &raw[prop_start..prop_end];
        let toks = tokenize_with_spans(slice, locale);
        if let Some(count) = match_leading_polite_request(&toks, locale) {
            let cut_rel = toks[count - 1].end;
            let stripped_piece = &slice[..cut_rel];
            let next_start_rel = advance_past_leading_sep(slice, cut_rel);
            if !contains_quote(stripped_piece) && next_start_rel < slice.len() {
                stripped_spans.push(DiscourseSpan {
                    kind: DiscourseKind::PoliteRequest,
                    start_byte: prop_start,
                    end_byte: prop_start + cut_rel,
                });
                prop_start += next_start_rel;
                had_request_lead_in = true;
                changed = true;
            }
        }

        let slice = &raw[prop_start..prop_end];
        let toks = tokenize_with_spans(slice, locale);
        if let Some(count) = match_trailing_polite_request(&toks, locale) {
            let first_idx = toks.len() - count;
            let cut_rel = toks[first_idx].start;
            let stripped_piece = &slice[cut_rel..];
            let next_end_rel = retreat_before_trailing_sep(slice, cut_rel);
            if !contains_quote(stripped_piece) && next_end_rel > 0 {
                stripped_spans.push(DiscourseSpan {
                    kind: DiscourseKind::PoliteRequest,
                    start_byte: prop_start + cut_rel,
                    end_byte: prop_end,
                });
                prop_end = prop_start + next_end_rel;
                had_request_lead_in = true;
                changed = true;
            }
        }

        if !changed {
            break;
        }
    }

    DiscourseAnalysis {
        original: raw,
        conversational_core: &raw[conv_start..conv_end],
        conv_start_byte: conv_start,
        conv_end_byte: conv_end,
        proposition_core: &raw[prop_start..prop_end],
        prop_start_byte: prop_start,
        prop_end_byte: prop_end,
        had_request_lead_in,
        stripped_spans,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_tr_en_ar_greetings_leadins_and_thanks_preserving_spans() {
        let a = analyze_discourse("Selam, Gıybet haram mı? Teşekkürler.", Locale::Tr);
        assert_eq!(a.conversational_core, "Gıybet haram mı?");
        assert_eq!(
            &a.original[a.conv_start_byte..a.conv_end_byte],
            "Gıybet haram mı?"
        );

        let b = analyze_discourse(
            "I have a question. Is fasting obligatory? Thanks.",
            Locale::En,
        );
        assert_eq!(b.conversational_core, "Is fasting obligatory?");

        let c = analyze_discourse("السلام عليكم، هل الغيبة حرام؟ شكرا.", Locale::Ar);
        assert_eq!(c.conversational_core, "هل الغيبة حرام؟");

        let d = analyze_discourse("Can you show me Quranic verses about patience?", Locale::En);
        assert_eq!(d.proposition_core, "Quranic verses about patience?");
        assert!(d.had_request_lead_in);

        let e = analyze_discourse("Sabır konusunda bir hadis paylaşabilir misin?", Locale::Tr);
        assert_eq!(e.proposition_core, "Sabır konusunda bir hadis");
        assert!(e.had_request_lead_in);

        let f = analyze_discourse("هل يمكنك أن تذكر لي حديثًا عن الصبر؟", Locale::Ar);
        assert_eq!(f.proposition_core, "حديثًا عن الصبر؟");
        assert!(f.had_request_lead_in);
    }

    #[test]
    fn preserves_selam_topic_and_pure_greetings() {
        let a = analyze_discourse("Selam vermek hakkında delil var mı?", Locale::Tr);
        assert_eq!(a.conversational_core, "Selam vermek hakkında delil var mı?");

        let b = analyze_discourse("Selam", Locale::Tr);
        assert_eq!(b.conversational_core, "Selam");

        let c = analyze_discourse("Hi", Locale::En);
        assert_eq!(c.conversational_core, "Hi");
    }
}
