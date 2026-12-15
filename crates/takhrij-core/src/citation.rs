use regex_lite::Regex;
use std::sync::OnceLock;

use crate::corpus::Corpus;
use crate::normalize::{
    LineIndex, convert_arabic_indic_digits, is_arabic_char, normalize_arabic, normalize_latin,
};
use crate::types::{Diagnostic, DiagnosticCode, HadithNumberScheme, Severity};

#[derive(Debug, Clone)]
pub struct ExtractedQuranCitation {
    pub surah: u16,
    pub ayah_start: u16,
    pub ayah_end: Option<u16>,
    pub start: usize,
    pub end: usize,
    pub raw: String,
}

#[derive(Debug, Clone)]
pub struct ExtractedHadithCitation {
    pub collection_id: String,
    pub collection_name: String,
    pub number_raw: String,
    pub number_stem: u32,
    pub scheme: Option<HadithNumberScheme>,
    pub start: usize,
    pub end: usize,
    pub raw: String,
}

fn re_hadith_canonical_id() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)\bhadith:(bukhari|muslim|nawawi40):(arabic|seq):([0-9]{1,6}(?:\.[0-9]{1,2})?)\b",
        )
        .expect("valid canonical hadith id regex")
    })
}

fn re_hadith_scheme_latin() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b((?:sahih[\s\-]+(?:al[\s\-]+|i[\s\-]+)?)?(?:bukhari|buhari|buhârî|muslim|müslim)|k[ıi]rk\s+hadis(?:\s*\(nevev[iî]\))?|forty\s+hadith(?:\s+of\s+(?:al[\s\-]+|an[\s\-]+)?nawawi)?|nawawi(?:\s+40|\s+forty)?)\s*\u{200e}*\u{200f}*\s*\(\s*(s[ıi]ra\s+no\s*:?|seq(?:uential)?\s*#?:?|arap[cç]a\s+no\s*:?|arabic\s*#?:?)\s*([0-9]{1,6}(?:\.[0-9]{1,2})?)\s*\)",
        )
        .expect("valid latin scheme hadith regex")
    })
}

fn re_hadith_scheme_arabic() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(صحيح\s+البخاري|البخاري|صحيح\s+مسلم|مسلم|الأربعون\s+النووية)[\s\u{200e}\u{200f}]*\(\s*(تسلسلي|التسلسلي|الترقيم\s+العربي|ترقيم\s+عربي)\s*[:#]?\s*([0-9]{1,6}(?:\.[0-9]{1,2})?)\s*\)",
        )
        .expect("valid arabic scheme hadith regex")
    })
}

fn re_hadith_latin() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b((?:sahih[\s\-]+(?:al[\s\-]+|i[\s\-]+)?)?(?:bukhari|buhari|buhârî|muslim|müslim)|(?:sunan|sünen[\s\-]+i|jami'?|câmi'?|cami'?)\s+(?:abi\s+dawud|abu\s+dawud|ebu\s+davud|ebû\s+dâvûd|at[\s\-]+tirmidhi|tirmidhi|tirmizi|tirmizî|an[\s\-]+nasa'?i|nasai|nesai|nesâî|ibn\s+majah?|ibn\s+m[aâ]ce)|(?:abi\s+dawud|abu\s+dawud|ebu\s+davud|ebû\s+dâvûd|tirmidhi|tirmizi|tirmizî|an[\s\-]+nasa'?i|nasai|nesai|nesâî|ibn\s+majah?|ibn\s+m[aâ]ce|muwatta(?:\s+malik)?|muvatta|musnad(?:\s+ahmad)?|müsned|riyad\s+as[\s\-]+salihin|riyaz[uü]s[\s\-]+salihin|hisn\s+al[\s\-]+muslim|h[ıi]sn[uü]l[\s\-]+m[uü]slim|(?:al[\s\-]+)?adab\s+al[\s\-]+mufrad|el[\s\-]+edeb[uü]'?l[\s\-]+m[uü]fred|edeb[uü]'?l[\s\-]+m[uü]fred|nawawi(?:\s+40|\s+forty)?|an[\s\-]+nawawi(?:\s+40)?|40\s+hadith(?:\s+of\s+(?:al[\s\-]+|an[\s\-]+)?nawawi)?|forty\s+hadith(?:\s+of\s+(?:al[\s\-]+|an[\s\-]+)?nawawi)?|k[ıi]rk\s+hadis(?:\s*\(nevev[iî]\))?|nevev[iî]\s+k[ıi]rk\s+hadis|bulugh\s+al[\s\-]+maram|bulu[gğ]u'?l[\s\-]+meram|mishkat(?:\s+al[\s\-]+masabih)?|mi[sş]k[aâ]t(?:\s+[uü]l[\s\-]+mes[aâ]b[iî]h)?))[,:\s#]+(?:hadith\s+|hadis\s+|no\.?\s*|#)?([0-9]{1,6}(?:\.[0-9]{1,2}|[a-z])?)\b",
        )
        .expect("valid latin hadith regex")
    })
}

fn re_hadith_arabic() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(صحيح\s+البخاري|البخاري|صحيح\s+مسلم|مسلم|سنن\s+أبي\s+داود|أبو\s+داود|سنن\s+الترمذي|الترمذي|سنن\s+النسائي|النسائي|سنن\s+ابن\s+ماجه|ابن\s+ماجه|موطأ\s+مالك|مسند\s+أحمد|رياض\s+الصالحين|الأربعون\s+النووية|الأدب\s+المفرد|حصن\s+المسلم)[\s,:،#]+(?:رقم\s+|حديث\s+|#)?([0-9]{1,6}(?:\.[0-9]{1,2})?)",
        )
        .expect("valid arabic hadith regex")
    })
}

fn re_numeric_quran() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // Only match the numbers here. Resolve multilingual names separately so ASCII
        // word boundaries don't truncate e.g. İhlâs, Âl-i İmrân or an Arabic alias.
        Regex::new(
            r"\b([0-9]{1,4})[ \t]*([:/])[ \t]*([0-9]{1,4})(?:[ \t]*[-–][ \t]*([0-9]{1,4}))?\b",
        )
        .expect("valid numeric quran regex")
    })
}

/// Returns the start of a recognized prefix and its optional surah number.
/// Only absorb known words, never arbitrary prose immediately before a citation.
fn numeric_prefix(s: &str, number_start: usize, corpus: &Corpus) -> (usize, Option<u16>) {
    let before = s[..number_start].trim_end_matches([' ', '\t', ',', '،', ':']);
    if before.len() == number_start {
        return (number_start, None);
    }
    let mut best = (number_start, None);
    let mut cursor = before;
    // Allow one prefix, a two-word name, and a Turkish suffix. Work within a
    // single line and preserve offsets into the digit-folded copy of the text.
    for _ in 0..4 {
        let word = cursor.rsplit(char::is_whitespace).next().unwrap_or("");
        if word.is_empty() {
            break;
        }
        let word_end = cursor.len();
        cursor = cursor[..word_end - word.len()].trim_end_matches([' ', '\t']);
        let word = word.trim_start_matches(['(', '[', '"', '«', '“', '*']);
        if word.is_empty() {
            break;
        }
        let start = word_end - word.len();
        let raw = &before[start..];
        if !raw.chars().all(|c| {
            c.is_alphabetic()
                || is_arabic_char(c)
                || matches!(c, ' ' | '\t' | '’' | '\'' | '-' | '(' | ')' | '.')
        }) {
            break;
        }
        let arabic = raw.chars().any(is_arabic_char);
        let norm = if arabic {
            if raw.chars().any(|c| c.is_alphabetic() && !is_arabic_char(c)) {
                break;
            }
            normalize_arabic(raw)
        } else {
            normalize_latin(raw)
        };
        let (first, rest) = norm.split_once(' ').unwrap_or((&norm, ""));
        let marker = matches!(
            first,
            "quran" | "kuran" | "surah" | "sure" | "q" | "القران" | "قران" | "سوره" | "ايه"
        ) || (first == "sura" && !raw.starts_with(['Ş', 'ş']));
        let name = if marker { rest } else { norm.as_str() };
        if marker && name.is_empty() {
            if first != "sure" || !preceded_by_english_sure_idiom(s, start) {
                best = (start, None);
            }
            continue;
        }
        let bare_name = name.strip_suffix(" suresi").unwrap_or(name);
        if !marker
            && name == bare_name
            && (is_ambiguous_english_surah_word(name) || is_bible_book(name))
        {
            continue;
        }
        if let Some(&id) = corpus.surah_alias_map.get(bare_name) {
            best = (start, Some(id));
        }
    }
    best
}

fn re_named_quran() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // Note: regex-lite `\b` is ASCII-only, so use explicit boundary class to handle Unicode
        // Turkish surah initials like `İhlas 7`, `Âl-i İmrân 200`, `Ü...` cleanly!
        Regex::new(
            r"(?i)(?:^|[\s(\[\x22'«,:;])(?:(surah|sura|sûre|sure)\s+)?([A-Za-zÇçĞğİıÖöŞşÜüÂâÎîÛû'\-]{2,24}(?:\s+[A-Za-zÇçĞğİıÖöŞşÜüÂâÎîÛû'\-]{2,18})?)(?:\s+(suresi|sûresi|sura|surah))?[,\s]+(?:(ayet|ayah|verse)\s+)?([0-9]{1,4})(?:\s*[-–]\s*([0-9]{1,4}))?(?:\.\s*(ayet|ayah))?\b",
        )
        .expect("valid named quran regex")
    })
}

fn re_named_quran_arabic() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"سورة\s+([\u{0621}-\u{064A}\u{0671}]{2,20}(?:\s+[\u{0621}-\u{064A}\u{0671}]{2,16})?)\s+(?:آية\s+)?([0-9]{1,4})(?:\s*[-–]\s*([0-9]{1,4}))?",
        )
        .expect("valid arabic named quran regex")
    })
}

/// Extracts and validates all Quran and Hadith citations in `input`.
/// Returns diagnostics, valid Quran citations, AND valid Hadith citations (for cross-checking & coverage).
pub fn inspect_citations(
    input: &str,
    corpus: &Corpus,
    line_index: &LineIndex,
) -> (
    Vec<Diagnostic>,
    Vec<ExtractedQuranCitation>,
    Vec<ExtractedHadithCitation>,
) {
    let (norm_digits, byte_map) = convert_arabic_indic_digits(input);
    let mut diagnostics = Vec::new();
    let mut quran_refs = Vec::new();
    let mut hadith_refs = Vec::new();
    let mut seen_spans: Vec<(usize, usize)> = Vec::new();

    // 1a. Canonical hadith source IDs & explicit V2 scheme labels FIRST (preserve exact scheme!)
    for caps in re_hadith_canonical_id().captures_iter(&norm_digits) {
        let full = caps.get(0).unwrap();
        let orig_start = byte_map[full.start()];
        let orig_end = byte_map[full.end()];
        if overlaps_any(orig_start, orig_end, &seen_spans) {
            continue;
        }
        let coll_raw = caps.get(1).unwrap().as_str();
        let scheme = match caps.get(2).unwrap().as_str().to_ascii_lowercase().as_str() {
            "seq" => Some(HadithNumberScheme::Sequential),
            "arabic" => Some(HadithNumberScheme::Arabic),
            _ => None,
        };
        let num_raw = caps.get(3).unwrap().as_str();
        handle_hadith_citation(
            input,
            corpus,
            line_index,
            coll_raw,
            num_raw,
            scheme,
            orig_start,
            orig_end,
            &mut seen_spans,
            &mut diagnostics,
            &mut hadith_refs,
        );
    }

    for caps in re_hadith_scheme_latin().captures_iter(&norm_digits) {
        let full = caps.get(0).unwrap();
        let orig_start = byte_map[full.start()];
        let orig_end = byte_map[full.end()];
        if overlaps_any(orig_start, orig_end, &seen_spans) {
            continue;
        }
        let coll_raw = caps.get(1).unwrap().as_str();
        let scheme_lbl = normalize_latin(caps.get(2).unwrap().as_str());
        let scheme = if scheme_lbl.starts_with("sira") || scheme_lbl.starts_with("seq") {
            Some(HadithNumberScheme::Sequential)
        } else {
            Some(HadithNumberScheme::Arabic)
        };
        let num_raw = caps.get(3).unwrap().as_str();
        handle_hadith_citation(
            input,
            corpus,
            line_index,
            coll_raw,
            num_raw,
            scheme,
            orig_start,
            orig_end,
            &mut seen_spans,
            &mut diagnostics,
            &mut hadith_refs,
        );
    }

    for caps in re_hadith_scheme_arabic().captures_iter(&norm_digits) {
        let full = caps.get(0).unwrap();
        let orig_start = byte_map[full.start()];
        let orig_end = byte_map[full.end()];
        if overlaps_any(orig_start, orig_end, &seen_spans) {
            continue;
        }
        let coll_raw = caps.get(1).unwrap().as_str();
        let scheme_lbl = normalize_arabic(caps.get(2).unwrap().as_str());
        let scheme = if scheme_lbl.contains("تسلسلي") {
            Some(HadithNumberScheme::Sequential)
        } else {
            Some(HadithNumberScheme::Arabic)
        };
        let num_raw = caps.get(3).unwrap().as_str();
        handle_hadith_citation(
            input,
            corpus,
            line_index,
            coll_raw,
            num_raw,
            scheme,
            orig_start,
            orig_end,
            &mut seen_spans,
            &mut diagnostics,
            &mut hadith_refs,
        );
    }

    // 1b. Standard Hadith citation bounds validation (Latin & Arabic) — retained for cross-checking!
    for caps in re_hadith_latin().captures_iter(&norm_digits) {
        let full = caps.get(0).unwrap();
        let orig_start = byte_map[full.start()];
        let orig_end = byte_map[full.end()];
        if overlaps_any(orig_start, orig_end, &seen_spans) {
            continue;
        }
        let coll_raw = caps.get(1).unwrap().as_str();
        let num_raw = caps.get(2).unwrap().as_str();
        handle_hadith_citation(
            input,
            corpus,
            line_index,
            coll_raw,
            num_raw,
            None,
            orig_start,
            orig_end,
            &mut seen_spans,
            &mut diagnostics,
            &mut hadith_refs,
        );
    }

    for caps in re_hadith_arabic().captures_iter(&norm_digits) {
        let full = caps.get(0).unwrap();
        let orig_start = byte_map[full.start()];
        let orig_end = byte_map[full.end()];
        if overlaps_any(orig_start, orig_end, &seen_spans) {
            continue;
        }
        let coll_raw = caps.get(1).unwrap().as_str();
        let num_raw = caps.get(2).unwrap().as_str();
        handle_hadith_citation(
            input,
            corpus,
            line_index,
            coll_raw,
            num_raw,
            None,
            orig_start,
            orig_end,
            &mut seen_spans,
            &mut diagnostics,
            &mut hadith_refs,
        );
    }

    // Parse paired numbers before name-only references. Never read the first
    // number of e.g. "Bakara, 2/255" as a named reference to ayah 2.
    for caps in re_numeric_quran().captures_iter(&norm_digits) {
        let full = caps.get(0).unwrap();
        let (start, named_surah) = numeric_prefix(&norm_digits, full.start(), corpus);
        let orig_start = byte_map[start];
        let orig_end = byte_map[full.end()];
        if overlaps_any(orig_start, orig_end, &seen_spans)
            || has_numeric_continuation(&norm_digits, full.end())
            || is_preceded_by_path_or_url(&norm_digits, full.start())
            || preceded_by_bible_or_code_token(&norm_digits, start)
        {
            continue;
        }

        if caps.get(2).unwrap().as_str() == "/" {
            // Bare fractions need stronger evidence than a nearby topic word.
            if norm_digits[full.end()..]
                .strip_prefix('.')
                .is_some_and(|tail| tail.starts_with(char::is_alphanumeric))
                || (start == full.start() && !next_to_arabic_quote(&norm_digits, start, full.end()))
            {
                continue;
            }
        } else if start == full.start()
            && !has_local_quranic_context(&norm_digits, start, full.end())
        {
            continue;
        }

        let surah = caps.get(1).unwrap().as_str().parse::<u16>().unwrap();
        let ayah_start = caps.get(3).unwrap().as_str().parse::<u16>().unwrap();
        let ayah_end = caps.get(4).and_then(|m| m.as_str().parse::<u16>().ok());
        seen_spans.push((orig_start, orig_end));
        let raw = &input[orig_start..orig_end];
        if let Some(named) = named_surah.filter(|&id| id != surah) {
            diagnostics.push(Diagnostic {
                code: DiagnosticCode::QurRefMismatch,
                severity: Severity::Error,
                span: line_index.make_span(input, orig_start, orig_end),
                matched_text: raw.to_string(),
                title: "Surah name and number disagree".to_string(),
                title_tr: "Sure adı ile numarası uyuşmuyor".to_string(),
                message_en: format!(
                    "The name in “{raw}” denotes surah {named}, but the citation gives {surah}."
                ),
                message_tr: format!(
                    "“{raw}” atfındaki sure adının numarası {named} iken metinde {surah} yazıyor."
                ),
                reference: Some(format!("Surah {named} ≠ {surah}")),
                advisory_id: None,
                canonical_arabic: None,
                translation_en: None,
                translation_tr: None,
                suggestion_en: Some(
                    "Check both the surah name and number against the intended verse.".to_string(),
                ),
                suggestion_tr: Some(
                    "Alıntının kaynağından sure adını ve numarasını kontrol edin.".to_string(),
                ),
                citations: vec!["Tanzil Quran Metadata".to_string()],
                word_diffs: Vec::new(),
                match_kind: None,
                alternative_references: Vec::new(),
                edition: None,
                confidence: 1.0,
            });
        }
        validate_quran_ref(
            input,
            corpus,
            line_index,
            surah,
            ayah_start,
            ayah_end,
            orig_start,
            orig_end,
            raw,
            &mut diagnostics,
            &mut quran_refs,
        );
    }

    // 3. Named-Only Surah + Ayah citations ("Bakara 255", "Bakara suresi 295", "Al-Mulk 45", "سورة البقرة ٢٩٥")
    for caps in re_named_quran_arabic().captures_iter(&norm_digits) {
        let full = caps.get(0).unwrap();
        let orig_start = byte_map[full.start()];
        let orig_end = byte_map[full.end()];
        if overlaps_any(orig_start, orig_end, &seen_spans) {
            continue;
        }
        if has_numeric_continuation(&norm_digits, full.end()) {
            continue;
        }
        let s_raw = caps.get(1).unwrap().as_str();
        let Some(surah_num) = resolve_arabic_surah_name(corpus, s_raw) else {
            continue;
        };
        let Ok(ayah_start) = caps.get(2).unwrap().as_str().parse::<u16>() else {
            continue;
        };
        let ayah_end = caps.get(3).and_then(|m| m.as_str().parse::<u16>().ok());
        seen_spans.push((orig_start, orig_end));
        validate_quran_ref(
            input,
            corpus,
            line_index,
            surah_num,
            ayah_start,
            ayah_end,
            orig_start,
            orig_end,
            &input[orig_start..orig_end],
            &mut diagnostics,
            &mut quran_refs,
        );
    }

    for caps in re_named_quran().captures_iter(&norm_digits) {
        let full = caps.get(0).unwrap();
        // Trim any leading delimiter captured by `(?:^|[\s(\["'«,:;])`
        let leading_trim = full
            .as_str()
            .chars()
            .next()
            .filter(|c| {
                c.is_whitespace() || matches!(c, '(' | '[' | '"' | '\'' | '«' | ',' | ':' | ';')
            })
            .map_or(0, char::len_utf8);
        let match_start_nd = full.start() + leading_trim;
        let mut orig_start = byte_map[match_start_nd];
        let orig_end = byte_map[full.end()];
        if overlaps_any(orig_start, orig_end, &seen_spans) {
            continue;
        }
        // Never misparse the surah number of `Surah Al-Mulk 67:16`!
        if has_numeric_continuation(&norm_digits, full.end()) {
            continue;
        }
        let mut has_surah_marker = caps.get(1).is_some()
            || caps.get(3).is_some()
            || caps.get(4).is_some()
            || caps.get(7).is_some();
        let name_match = caps.get(2).unwrap();
        let surah_raw = name_match.as_str();
        let norm_s = normalize_latin(surah_raw);

        // Try full captured surah name first; handle greedy second word swallowing `suresi|sura|surah`
        let (surah_num, resolved_key) = if let Some(&n) = corpus.surah_alias_map.get(&norm_s) {
            (n, norm_s.as_str())
        } else if let Some((first, second)) = norm_s.split_once(' ') {
            if matches!(second, "suresi" | "sura" | "surah" | "sure") {
                has_surah_marker = true;
                if let Some(&n) = corpus.surah_alias_map.get(first) {
                    (n, first)
                } else {
                    continue;
                }
            } else if let Some(&n) = corpus.surah_alias_map.get(second) {
                // The two-word capture may begin in prose, as in "Yalan Bakara 255".
                // Locate the accepted alias in the original spelling, not the folded string.
                let separator = |c: char| c.is_whitespace() || c == '-';
                let Some((_, suffix)) = surah_raw.split_once(separator) else {
                    continue;
                };
                orig_start =
                    byte_map[name_match.end() - suffix.trim_start_matches(separator).len()];
                (n, second)
            } else {
                continue;
            }
        } else {
            continue;
        };

        // Guard against generic English words like "Opening 9 files", "Light 5", "Time 10"
        if !has_surah_marker && is_ambiguous_english_surah_word(resolved_key) {
            continue;
        }

        // Guard against non-ayah following unit words like "files", "people", "days", "pm", "am", "minutes"
        if !has_surah_marker && followed_by_non_ayah_noun(&norm_digits, full.end()) {
            continue;
        }

        let Ok(ayah_start) = caps.get(5).unwrap().as_str().parse::<u16>() else {
            continue;
        };
        let ayah_end = caps.get(6).and_then(|m| m.as_str().parse::<u16>().ok());

        seen_spans.push((orig_start, orig_end));
        validate_quran_ref(
            input,
            corpus,
            line_index,
            surah_num,
            ayah_start,
            ayah_end,
            orig_start,
            orig_end,
            &input[orig_start..orig_end],
            &mut diagnostics,
            &mut quran_refs,
        );
    }

    (diagnostics, quran_refs, hadith_refs)
}

#[allow(clippy::too_many_arguments)]
fn handle_hadith_citation(
    input: &str,
    corpus: &Corpus,
    line_index: &LineIndex,
    coll_raw: &str,
    num_raw: &str,
    scheme: Option<HadithNumberScheme>,
    orig_start: usize,
    orig_end: usize,
    seen_spans: &mut Vec<(usize, usize)>,
    diagnostics: &mut Vec<Diagnostic>,
    hadith_refs: &mut Vec<ExtractedHadithCitation>,
) {
    let norm_lat = normalize_latin(coll_raw);
    let norm_ar = normalize_arabic(coll_raw);
    let cidx = corpus
        .collection_alias_map
        .get(&norm_lat)
        .or_else(|| corpus.collection_alias_map.get(&norm_ar))
        .copied();
    let Some(cidx) = cidx else {
        return;
    };
    let coll = &corpus.collections[cidx];

    // Parse leading integer stem from e.g. "9999a", "2699.01", "7842"
    let stem_str: String = num_raw.chars().take_while(|c| c.is_ascii_digit()).collect();
    let Ok(num) = stem_str.parse::<u32>() else {
        return;
    };

    seen_spans.push((orig_start, orig_end));
    let raw_slice = &input[orig_start..orig_end];

    let explicit_seq_confirmed = scheme == Some(HadithNumberScheme::Sequential)
        && corpus
            .hadith_seq_lookup
            .contains_key(&(coll.id.clone(), num_raw.to_string()));

    if num == 0 || num > coll.hard_max {
        diagnostics.push(Diagnostic {
            code: DiagnosticCode::HadFakeRef,
            severity: Severity::Error,
            span: line_index.make_span(input, orig_start, orig_end),
            matched_text: raw_slice.to_string(),
            title: format!("Impossible Hadith citation: {} #{num_raw}", coll.name),
            title_tr: format!("İmkânsız Hadis Atfı: {} #{num_raw}", coll.name_tr),
            message_en: format!(
                "\"{raw_slice}\" cites hadith #{num_raw}, which is outside the canonical numbering range of {} (1..={}; upper edition bound {}).",
                coll.name, coll.soft_max, coll.hard_max
            ),
            message_tr: format!(
                "\"{raw_slice}\" atfı #{num_raw} numarasını gösteriyor; ancak {} koleksiyonunun standart hadis aralığı 1..={} (baskı üst sınırı {}).",
                coll.name_tr, coll.soft_max, coll.hard_max
            ),
            reference: Some(format!("{} (valid range: 1..={})", coll.name, coll.soft_max)),
            advisory_id: None,
            canonical_arabic: None,
            translation_en: None,
            translation_tr: None,
            suggestion_en: Some(format!(
                "Verify the exact hadith text and number against a canonical edition of {} (1..={}).",
                coll.name, coll.soft_max
            )),
            suggestion_tr: Some(format!(
                "Hadis metnini ve numarasını {} muteber baskısından (1..={}) kontrol edin.",
                coll.name_tr, coll.soft_max
            )),
            citations: vec![format!("{} — {}", coll.name, coll.author)],
            word_diffs: Vec::new(),
            match_kind: None,
            alternative_references: Vec::new(),
            edition: None,
            confidence: 0.99,
        });
    } else if num > coll.soft_max && !explicit_seq_confirmed {
        diagnostics.push(Diagnostic {
            code: DiagnosticCode::HadEditionWarn,
            severity: Severity::Warning,
            span: line_index.make_span(input, orig_start, orig_end),
            matched_text: raw_slice.to_string(),
            title: format!("Edition-dependent Hadith number: {} #{num_raw}", coll.name),
            title_tr: format!("Baskıya Bağlı Hadis Numarası: {} #{num_raw}", coll.name_tr),
            message_en: format!(
                "Hadith #{num_raw} in {} exceeds standard core numbering ({}) and relies on an alternate sequential print/digital edition (up to {}). Verify the exact edition.",
                coll.name, coll.soft_max, coll.hard_max
            ),
            message_tr: format!(
                "{} #{num_raw} numarası standart çekirdek numaralandırmanın ({}) üzerindedir; farklı bir matbu/dijital baskıya (üst sınır {}) dayanıyor olabilir. Baskıyı teyit edin.",
                coll.name_tr, coll.soft_max, coll.hard_max
            ),
            reference: Some(format!("{} #{num_raw}", coll.name)),
            advisory_id: None,
            canonical_arabic: None,
            translation_en: None,
            translation_tr: None,
            suggestion_en: None,
            suggestion_tr: None,
            citations: vec![format!("{} — {}", coll.name, coll.author)],
            word_diffs: Vec::new(),
            match_kind: None,
            alternative_references: Vec::new(),
            edition: Some("alternate_sequential".to_string()),
            confidence: 0.85,
        });
        hadith_refs.push(ExtractedHadithCitation {
            collection_id: coll.id.clone(),
            collection_name: coll.name.clone(),
            number_raw: num_raw.to_string(),
            number_stem: num,
            scheme,
            start: orig_start,
            end: orig_end,
            raw: raw_slice.to_string(),
        });
    } else {
        // Retain valid hadith citation for Stage 4c cross-check & Stage 7 coverage tracking!
        hadith_refs.push(ExtractedHadithCitation {
            collection_id: coll.id.clone(),
            collection_name: coll.name.clone(),
            number_raw: num_raw.to_string(),
            number_stem: num,
            scheme,
            start: orig_start,
            end: orig_end,
            raw: raw_slice.to_string(),
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn validate_quran_ref(
    input: &str,
    corpus: &Corpus,
    line_index: &LineIndex,
    surah: u16,
    ayah_start: u16,
    ayah_end: Option<u16>,
    start: usize,
    end: usize,
    raw: &str,
    diagnostics: &mut Vec<Diagnostic>,
    quran_refs: &mut Vec<ExtractedQuranCitation>,
) {
    let Some(meta) = corpus.get_surah(surah) else {
        diagnostics.push(Diagnostic {
            code: DiagnosticCode::QurInvalidRef,
            severity: Severity::Error,
            span: line_index.make_span(input, start, end),
            matched_text: raw.to_string(),
            title: format!("Invalid Quran Surah number: {surah}"),
            title_tr: format!("Geçersiz Sure Numarası: {surah}"),
            message_en: format!(
                "Citation \"{raw}\" references Surah #{surah}, but the Quran has exactly 114 surahs (1..=114)."
            ),
            message_tr: format!(
                "\"{raw}\" atfı #{surah}. sureyi gösteriyor; ancak Kur'an-ı Kerim'de toplam 114 sure vardır (1..=114)."
            ),
            reference: Some(format!("{surah}:{ayah_start}")),
            advisory_id: None,
            canonical_arabic: None,
            translation_en: None,
            translation_tr: None,
            suggestion_en: Some("Check the surah number (1..=114).".to_string()),
            suggestion_tr: Some("Sure numarasını kontrol edin (1..=114).".to_string()),
            citations: vec!["Tanzil Quran Metadata (114 Surahs, 6,236 Verses)".to_string()],
            word_diffs: Vec::new(),
            match_kind: None,
            alternative_references: Vec::new(),
            edition: None,
            confidence: 1.0,
        });
        return;
    };

    // Handle reversed ranges explicitly (e.g. Quran 2:5-4)
    if let Some(ae) = ayah_end {
        if ae < ayah_start {
            diagnostics.push(Diagnostic {
                code: DiagnosticCode::QurInvalidRef,
                severity: Severity::Error,
                span: line_index.make_span(input, start, end),
                matched_text: raw.to_string(),
                title: format!(
                    "Reversed Ayah range in {} ({surah}:{ayah_start}-{ae})",
                    meta.name_en
                ),
                title_tr: format!(
                    "{} Suresinde Ters Ayet Aralığı ({surah}:{ayah_start}-{ae})",
                    meta.name_tr
                ),
                message_en: format!(
                    "Citation \"{raw}\" specifies a reversed verse range ({ayah_start}..{ae}) in Surah {} (1..={}).",
                    meta.name_en, meta.ayas
                ),
                message_tr: format!(
                    "\"{raw}\" atfı {} suresi için ters ayet aralığı ({ayah_start}..{ae}) belirtiyor (geçerli aralık 1..={}).",
                    meta.name_tr, meta.ayas
                ),
                reference: Some(format!("{} (1..={})", meta.name_en, meta.ayas)),
                advisory_id: None,
                canonical_arabic: None,
                translation_en: None,
                translation_tr: None,
                suggestion_en: Some(format!("Use ascending order, e.g. {surah}:{ae}-{ayah_start}.")),
                suggestion_tr: Some(format!("Artan sıra kullanın, örn. {surah}:{ae}-{ayah_start}.")),
                citations: vec!["Tanzil Quran Metadata".to_string()],
                word_diffs: Vec::new(),
                match_kind: None,
                alternative_references: Vec::new(),
                edition: None,
                confidence: 1.0,
            });
            return;
        }
    }

    if ayah_start == 0 {
        diagnostics.push(Diagnostic {
            code: DiagnosticCode::QurInvalidRef,
            severity: Severity::Error,
            span: line_index.make_span(input, start, end),
            matched_text: raw.to_string(),
            title: format!("Invalid Ayah 0 in {} ({surah}:0)", meta.name_en),
            title_tr: format!("{} Suresinde Geçersiz 0. Ayet ({surah}:0)", meta.name_tr),
            message_en: format!(
                "Citation \"{raw}\" references verse 0 of Surah {}, whose verses are numbered 1 through {}.",
                meta.name_en, meta.ayas
            ),
            message_tr: format!(
                "\"{raw}\" atfı {} suresinin 0. ayetini gösteriyor; ayet numaraları 1'den {}'a kadar başlar.",
                meta.name_tr, meta.ayas
            ),
            reference: Some(format!("{} (1..={})", meta.name_en, meta.ayas)),
            advisory_id: None,
            canonical_arabic: None,
            translation_en: None,
            translation_tr: None,
            suggestion_en: Some(format!("Surah {} verses start at 1 (1..={}).", meta.name_en, meta.ayas)),
            suggestion_tr: Some(format!("{} suresi 1. ayetten başlar (1..={}).", meta.name_tr, meta.ayas)),
            citations: vec!["Tanzil Quran Metadata".to_string()],
            word_diffs: Vec::new(),
            match_kind: None,
            alternative_references: Vec::new(),
            edition: None,
            confidence: 1.0,
        });
        return;
    }

    let check_ayah = ayah_end.unwrap_or(ayah_start);
    if ayah_start > meta.ayas || check_ayah > meta.ayas {
        let bad_ayah = ayah_start.max(check_ayah);
        diagnostics.push(Diagnostic {
            code: DiagnosticCode::QurInvalidRef,
            severity: Severity::Error,
            span: line_index.make_span(input, start, end),
            matched_text: raw.to_string(),
            title: format!(
                "Out-of-bounds Ayah in {} ({surah}:{bad_ayah} > {})",
                meta.name_en, meta.ayas
            ),
            title_tr: format!(
                "{} Suresinde Sınır Dışı Ayet ({surah}:{bad_ayah} > {})",
                meta.name_tr, meta.ayas
            ),
            message_en: format!(
                "Citation \"{raw}\" references verse {bad_ayah} of Surah {} ({}), which has only {} verses.",
                meta.name_en, meta.name_ar, meta.ayas
            ),
            message_tr: format!(
                "\"{raw}\" atfı {} suresinin ({}) {bad_ayah}. ayetini gösteriyor; ancak bu sure toplam {} ayettir.",
                meta.name_tr, meta.name_ar, meta.ayas
            ),
            reference: Some(format!("{} (1..={})", meta.name_en, meta.ayas)),
            advisory_id: None,
            canonical_arabic: None,
            translation_en: None,
            translation_tr: None,
            suggestion_en: Some(format!(
                "Surah {} contains verses 1 through {}.",
                meta.name_en, meta.ayas
            )),
            suggestion_tr: Some(format!(
                "{} suresi 1 ile {} arasındaki ayetlerden oluşur.",
                meta.name_tr, meta.ayas
            )),
            citations: vec!["Tanzil Quran Metadata".to_string()],
            word_diffs: Vec::new(),
            match_kind: None,
            alternative_references: Vec::new(),
            edition: None,
            confidence: 1.0,
        });
        return;
    }

    quran_refs.push(ExtractedQuranCitation {
        surah,
        ayah_start,
        ayah_end,
        start,
        end,
        raw: raw.to_string(),
    });
}

fn resolve_arabic_surah_name(corpus: &Corpus, raw: &str) -> Option<u16> {
    let norm = normalize_arabic(raw);
    if let Some(&s) = corpus.surah_alias_map.get(&norm) {
        return Some(s);
    }
    if let Some(stripped) = norm.strip_prefix("ال") {
        if let Some(&s) = corpus.surah_alias_map.get(stripped) {
            return Some(s);
        }
    }
    // Only an explicit "ayah" marker may follow a recognized Arabic name.
    corpus
        .surah_alias_map
        .get(norm.strip_suffix(" ايه")?)
        .copied()
}

fn has_numeric_continuation(s: &str, end: usize) -> bool {
    let tail = s[end..].trim_start_matches([' ', '\t']);
    tail.starts_with('/')
        || tail
            .strip_prefix(':')
            .is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
}

fn next_to_arabic_quote(s: &str, start: usize, end: usize) -> bool {
    let after = s[end..].trim_start_matches([' ', '\t', ':', '﴿', '«', '"']);
    let before = s[..start].trim_end_matches([' ', '\t', '(', '[', '﴾', '»', '"']);
    after.starts_with(crate::normalize::is_arabic_letter)
        || before.ends_with(crate::normalize::is_arabic_letter)
}

fn is_preceded_by_path_or_url(s: &str, num_start: usize) -> bool {
    if num_start == 0 {
        return false;
    }
    let before = &s[..num_start];
    if before.ends_with("://")
        || before.ends_with(':')
        || before.ends_with('/')
        || before.ends_with('\\')
    {
        return true;
    }
    // Check last token before number for file extension (e.g. `src/lib.rs:123:45` or `http://host:8080`)
    let last_tok = before
        .trim_end()
        .rsplit(|c: char| c.is_whitespace() || matches!(c, '(' | '[' | '"' | '\''))
        .next()
        .unwrap_or("");
    last_tok.contains("://")
        || last_tok.contains('/')
        || last_tok.contains('\\')
        || last_tok.ends_with(".rs")
        || last_tok.ends_with(".py")
        || last_tok.ends_with(".js")
        || last_tok.ends_with(".ts")
        || last_tok.ends_with(".go")
        || last_tok.ends_with(".c")
        || last_tok.ends_with(".h")
        || last_tok.ends_with(".toml")
        || last_tok.ends_with(".json")
        || last_tok.ends_with(".md")
}

fn preceded_by_bible_or_code_token(s: &str, start: usize) -> bool {
    let before = s[..start].trim_end_matches(|c: char| c.is_whitespace() || c == '(');
    let last_word = before
        .rsplit(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    is_bible_book(&last_word)
        || matches!(
            last_word.as_str(),
            "port"
                | "ports"
                | "tcp"
                | "udp"
                | "http"
                | "https"
                | "localhost"
                | "ratio"
                | "pressure"
                | "bp"
        )
}

fn preceded_by_english_sure_idiom(s: &str, start: usize) -> bool {
    let before = s[..start].trim_end();
    let prev = before
        .rsplit(|c: char| !c.is_alphanumeric() && c != '\'')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        prev.as_str(),
        "make"
            | "made"
            | "making"
            | "be"
            | "being"
            | "for"
            | "pretty"
            | "not"
            | "are"
            | "am"
            | "im"
            | "i'm"
            | "very"
            | "quite"
    )
}

fn has_local_quranic_context(s: &str, start: usize, end: usize) -> bool {
    let win_start = floor_utf8(s, start.saturating_sub(100));
    let win_end = ceil_utf8(s, (end + 100).min(s.len()));
    let window = &s[win_start..win_end];
    if window.chars().any(is_arabic_char) {
        return true;
    }
    let norm = normalize_latin(window);
    let toks: Vec<&str> = norm.split_whitespace().collect();
    toks.iter().any(|&t| {
        matches!(
            t,
            "quran"
                | "kuran"
                | "surah"
                | "sura"
                | "suresi"
                | "ayah"
                | "ayet"
                | "ayeti"
                | "ayetinde"
                | "ayetler"
                | "verse"
                | "verses"
                | "tanzil"
                | "mushaf"
                | "tilavet"
                | "rabbena"
                | "fatiha"
                | "bakara"
                | "baqarah"
                | "ihlas"
                | "ikhlas"
                | "mulk"
                | "yasin"
                | "kehf"
                | "kahf"
                | "kursi"
        )
    })
}

fn followed_by_non_ayah_noun(s: &str, end: usize) -> bool {
    let after = s[end..].trim_start();
    let next = after
        .split(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        next.as_str(),
        "file"
            | "files"
            | "tab"
            | "tabs"
            | "window"
            | "windows"
            | "item"
            | "items"
            | "people"
            | "users"
            | "days"
            | "hours"
            | "minutes"
            | "seconds"
            | "years"
            | "am"
            | "pm"
            | "percent"
            | "px"
            | "mb"
            | "gb"
    )
}

fn is_bible_book(w: &str) -> bool {
    matches!(
        w,
        "psalm"
            | "psalms"
            | "genesis"
            | "exodus"
            | "leviticus"
            | "numbers"
            | "deuteronomy"
            | "joshua"
            | "judges"
            | "ruth"
            | "samuel"
            | "kings"
            | "chronicles"
            | "ezra"
            | "nehemiah"
            | "esther"
            | "job"
            | "proverbs"
            | "ecclesiastes"
            | "isaiah"
            | "jeremiah"
            | "ezekiel"
            | "daniel"
            | "hosea"
            | "joel"
            | "amos"
            | "obadiah"
            | "jonah"
            | "micah"
            | "nahum"
            | "habakkuk"
            | "zephaniah"
            | "haggai"
            | "zechariah"
            | "malachi"
            | "matthew"
            | "mark"
            | "luke"
            | "john"
            | "acts"
            | "romans"
            | "corinthians"
            | "galatians"
            | "ephesians"
            | "philippians"
            | "colossians"
            | "thessalonians"
            | "timothy"
            | "titus"
            | "philemon"
            | "hebrews"
            | "james"
            | "peter"
            | "jude"
            | "revelation"
            | "bible"
            | "incil"
            | "tevrat"
            | "zebur"
    )
}

fn is_ambiguous_english_surah_word(w: &str) -> bool {
    matches!(
        w,
        "opening"
            | "the opening"
            | "cow"
            | "the cow"
            | "women"
            | "the women"
            | "table"
            | "the table"
            | "cattle"
            | "heights"
            | "spoils"
            | "repentance"
            | "thunder"
            | "rock"
            | "bee"
            | "cave"
            | "mary"
            | "prophets"
            | "pilgrimage"
            | "believers"
            | "light"
            | "the light"
            | "criterion"
            | "poets"
            | "ant"
            | "stories"
            | "spider"
            | "romans"
            | "prostration"
            | "confederates"
            | "originator"
            | "ranks"
            | "groups"
            | "forgiver"
            | "consultation"
            | "gold"
            | "smoke"
            | "kneeling"
            | "sand"
            | "victory"
            | "chambers"
            | "wind"
            | "mount"
            | "star"
            | "the star"
            | "moon"
            | "the moon"
            | "mercy"
            | "event"
            | "iron"
            | "the iron"
            | "exile"
            | "row"
            | "friday"
            | "hypocrites"
            | "divorce"
            | "prohibition"
            | "dominion"
            | "pen"
            | "reality"
            | "noah"
            | "jinn"
            | "resurrection"
            | "man"
            | "human"
            | "news"
            | "frowned"
            | "cleaving"
            | "constellations"
            | "dawn"
            | "the dawn"
            | "city"
            | "the city"
            | "sun"
            | "the sun"
            | "night"
            | "the night"
            | "morning"
            | "fig"
            | "clot"
            | "power"
            | "evidence"
            | "earthquake"
            | "calamity"
            | "rivalry"
            | "time"
            | "the time"
            | "afternoon"
            | "elephant"
            | "help"
            | "the help"
            | "sincerity"
            | "daybreak"
            | "mankind"
    )
}

fn floor_utf8(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn ceil_utf8(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx < s.len() && !s.is_char_boundary(idx) {
        idx += 1;
    }
    idx
}

fn overlaps_any(start: usize, end: usize, spans: &[(usize, usize)]) -> bool {
    spans.iter().any(|&(s, e)| start < e && end > s)
}
