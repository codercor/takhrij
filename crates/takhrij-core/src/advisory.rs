use crate::normalize::{LineIndex, floor_char_boundary, normalize_arabic, normalize_latin};
use crate::types::{Advisory, Diagnostic, DiagnosticCode, Severity};

#[derive(Debug, Clone)]
struct Segment {
    start: usize,
    end: usize,
    para_id: usize,
    norm_ar: String,
    norm_lat: String,
    lat_tokens: Vec<String>,
}

/// Scans `input` (Arabic, Turkish, English, or mixed text) against all compiled
/// Open Mawdu'at CVE-style advisories, segmented by sentence/line before normalization
/// with polarity awareness for genuine refutations vs endorsements/rebuttals.
pub fn match_advisories(
    input: &str,
    advisories: &[Advisory],
    line_index: &LineIndex,
) -> Vec<Diagnostic> {
    let segments = segment_input(input);
    if segments.is_empty() {
        return Vec::new();
    }

    let mut out = Vec::new();

    for adv in advisories {
        let mut best_actionable: Option<(usize, usize, MatchTrigger, f32)> = None;
        let mut best_mention: Option<(usize, usize, MatchTrigger, f32)> = None;

        // 1. Single-sentence / single-line matching (prevents cross-paragraph leakage!)
        for seg in &segments {
            if let Some((trigger, conf)) = match_segment(adv, seg) {
                let is_ref = is_genuine_refutation(&seg.norm_lat, &seg.norm_ar);
                if is_ref {
                    if best_mention.is_none() {
                        let (s, e) = locate_in_slice(input, seg.start, seg.end, &trigger);
                        best_mention = Some((s, e, trigger, conf));
                    }
                } else {
                    let (s, e) = locate_in_slice(input, seg.start, seg.end, &trigger);
                    best_actionable = Some((s, e, trigger, conf));
                    break; // Actionable endorsement takes priority and can never be suppressed by a mention elsewhere
                }
            }
        }

        // 2. Narrowly connected adjacent-sentence matching ONLY for chain_hoax advisories
        //    (e.g. "Forward this to 10 people. Allah will send a miracle.")
        if best_actionable.is_none() && adv.category == "chain_hoax" && segments.len() >= 2 {
            for pair in segments.windows(2) {
                let a = &pair[0];
                let b = &pair[1];
                if a.para_id != b.para_id {
                    continue;
                }
                let combined_raw = &input[a.start..b.end];
                let combined_seg = build_segment(a.start, b.end, a.para_id, combined_raw);
                if let Some((trigger, conf)) = match_segment(adv, &combined_seg) {
                    if !is_genuine_refutation(&combined_seg.norm_lat, &combined_seg.norm_ar) {
                        best_actionable = Some((a.start, b.end, trigger, conf));
                        break;
                    }
                }
            }
        }

        if let Some((start, end, _trigger, confidence)) = best_actionable {
            let (code, severity) = map_verdict(&adv.verdict, &adv.severity);
            let matched_text = input[start..end].trim().to_string();
            out.push(Diagnostic {
                code,
                severity,
                span: line_index.make_span(input, start, end),
                matched_text,
                title: format!("[{}] {}", adv.id, adv.title),
                title_tr: format!("[{}] {}", adv.id, adv.title_tr),
                message_en: adv.summary_en.clone(),
                message_tr: adv.summary_tr.clone(),
                reference: if adv.authentic_ref.is_empty() {
                    None
                } else {
                    Some(adv.authentic_ref.clone())
                },
                advisory_id: Some(adv.id.clone()),
                // NEVER place fabricated/advisory patterns into `canonical_arabic`!
                canonical_arabic: None,
                translation_en: None,
                translation_tr: None,
                suggestion_en: if adv.authentic_alternative_en.is_empty() {
                    None
                } else {
                    Some(adv.authentic_alternative_en.clone())
                },
                suggestion_tr: if adv.authentic_alternative_tr.is_empty() {
                    None
                } else {
                    Some(adv.authentic_alternative_tr.clone())
                },
                citations: adv.citations.clone(),
                word_diffs: Vec::new(),
                match_kind: None,
                alternative_references: Vec::new(),
                edition: None,
                confidence,
            });
        } else if let Some((start, end, _trigger, confidence)) = best_mention {
            let matched_text = input[start..end].trim().to_string();
            out.push(Diagnostic {
                code: DiagnosticCode::MwdMention,
                severity: Severity::Info,
                span: line_index.make_span(input, start, end),
                matched_text,
                title: format!("[{}] Referenced in refutation: {}", adv.id, adv.title),
                title_tr: format!("[{}] Reddiye / Bilgi Atfı: {}", adv.id, adv.title_tr),
                message_en: format!(
                    "This sentence appears to refute or critically discuss catalogued item {} ({}). Advisory summary: {}",
                    adv.id, adv.title, adv.summary_en
                ),
                message_tr: format!(
                    "Bu cümle {} ({}) kaydını reddediyor veya eleştirel olarak anıyor. Kayıt özeti: {}",
                    adv.id, adv.title_tr, adv.summary_tr
                ),
                reference: if adv.authentic_ref.is_empty() {
                    None
                } else {
                    Some(adv.authentic_ref.clone())
                },
                advisory_id: Some(adv.id.clone()),
                canonical_arabic: None,
                translation_en: None,
                translation_tr: None,
                suggestion_en: if adv.authentic_alternative_en.is_empty() {
                    None
                } else {
                    Some(adv.authentic_alternative_en.clone())
                },
                suggestion_tr: if adv.authentic_alternative_tr.is_empty() {
                    None
                } else {
                    Some(adv.authentic_alternative_tr.clone())
                },
                citations: adv.citations.clone(),
                word_diffs: Vec::new(),
                match_kind: None,
                alternative_references: Vec::new(),
                edition: None,
                confidence: (confidence * 0.9).min(0.95),
            });
        }
    }

    out
}

enum MatchTrigger {
    Arabic(String),
    LatinPhrase(String),
    KeywordGroup(Vec<String>),
}

fn match_segment(adv: &Advisory, seg: &Segment) -> Option<(MatchTrigger, f32)> {
    // 1. Normalized Arabic pattern match
    if !seg.norm_ar.is_empty() {
        for pat in &adv.arabic_patterns {
            let np = normalize_arabic(pat);
            if !np.is_empty() && contains_arabic_phrase(&seg.norm_ar, &np) {
                return Some((MatchTrigger::Arabic(np), 0.99));
            }
        }
    }

    // 2. Normalized Latin/TR/EN phrase match
    if !seg.norm_lat.is_empty() {
        for pat in &adv.latin_patterns {
            let np = normalize_latin(pat);
            if !np.is_empty() && contains_phrase(&seg.norm_lat, &np) {
                return Some((MatchTrigger::LatinPhrase(np), 0.96));
            }
        }
    }

    // 3. Co-occurring keyword groups (supports BOTH single-token and multi-word keywords!)
    if !seg.lat_tokens.is_empty() {
        for group in &adv.keyword_groups {
            if group.is_empty() {
                continue;
            }
            let all_hit = group.iter().all(|kw| {
                let nkw = normalize_latin(kw);
                if nkw.is_empty() {
                    return false;
                }
                if nkw.contains(' ') {
                    contains_phrase(&seg.norm_lat, &nkw)
                } else {
                    seg.lat_tokens.iter().any(|tok| token_matches(tok, &nkw))
                }
            });
            if all_hit {
                let norm_group: Vec<String> = group.iter().map(|k| normalize_latin(k)).collect();
                return Some((MatchTrigger::KeywordGroup(norm_group), 0.88));
            }
        }
    }

    None
}

/// Determines whether a matched sentence is a genuine refutation/debunking of the advisory,
/// strictly rejecting denials of fabrication (e.g. "uydurma değildir", "uydurma olduğu yalandır")
/// and adversative rebuttals that pivot into endorsement ("is fabricated, but it guarantees wealth").
fn is_genuine_refutation(norm_lat: &str, norm_ar: &str) -> bool {
    // Step 1: Reject explicit denials of debunking / claims of authenticity or guaranteed benefit
    let denial_or_endorsement_lat = [
        "uydurma degil",
        "uydurma olmadig",
        "uydurma oldugu yalan",
        "uydurma oldugunu soyleyen",
        "uydurma diyenler yalan",
        "uydurma diyen yalan",
        "mevzu degil",
        "mevzu olmadig",
        "asilsiz degil",
        "hurafe degil",
        "uydurma degildir",
        "not fabricated",
        "isnt fabricated",
        "not a fabrication",
        "not fake",
        "not a hoax",
        "not baseless",
        "not mawdu",
        "falsely called fabricated",
        "wrongly called fabricated",
        "actually authentic",
        "definitely authentic",
        "guarantees wealth",
        "guaranteed to",
        "kesinlikle sahih",
        "kesin kabul",
        "garanti gelir",
    ];
    if denial_or_endorsement_lat
        .iter()
        .any(|p| contains_phrase(norm_lat, p))
    {
        return false;
    }

    let denial_ar = [
        "ليس موضوعا",
        "ليست موضوعه",
        "ليس بموضوع",
        "غير موضوع",
        "صحيح ثابت",
        "ليس مكذوبا",
    ];
    if !norm_ar.is_empty() && denial_ar.iter().any(|p| contains_arabic_phrase(norm_ar, p)) {
        return false;
    }

    // Step 2: Check for adversative pivot ("but / however / ama / fakat / لكن") followed by endorsement
    let pivots = [
        " but ",
        " however ",
        " yet ",
        " ama ",
        " fakat ",
        " lakin ",
        " ancak ",
    ];
    for piv in pivots {
        if let Some(pos) = norm_lat.find(piv) {
            let tail = &norm_lat[pos + piv.len()..];
            let tail_endorses = [
                "guarantees",
                "guarantee",
                "wealth",
                "miracle",
                "recite",
                "works",
                "blessing",
                "blessings",
                "erases",
                "forgiven",
                "kabul olur",
                "bereket",
                "zengin",
                "oku",
                "okuyun",
                "okunursa",
                "fayda",
                "mucize",
                "gercek",
                "dogru",
            ]
            .iter()
            .any(|k| contains_phrase(tail, k));
            if tail_endorses {
                return false;
            }
        }
    }
    if let Some(pos) = norm_ar.find(" لكن ") {
        let tail = &norm_ar[pos + " لكن ".len()..];
        let ar_endorses = ["رزق", "مغفره", "الجنه", "اقرا", "ثواب", "بركه"]
            .iter()
            .any(|k| contains_arabic_phrase(tail, k));
        if ar_endorses {
            return false;
        }
    }

    // Step 3: Check for explicit same-sentence refutation/debunking predicate
    let refutation_lat = [
        "is fabricated",
        "are fabricated",
        "is a fabrication",
        "is forged",
        "is fake",
        "is a hoax",
        "is mawdu",
        "is baseless",
        "has no basis",
        "no authentic basis",
        "has no foundation",
        "not authentic",
        "not a hadith",
        "not an authentic hadith",
        "false attribution",
        "misattributed",
        "is a superstition",
        "is superstition",
        "is a myth",
        "debunk",
        "do not forward",
        "dont forward",
        "is permitted",
        "is permissible",
        "is allowed",
        "is halal",
        "no prohibition",
        "uydurmadir",
        "uydurma bir",
        "uydurma dua",
        "uydurma hadis",
        "uydurma oldugu",
        "mevzudur",
        "mevzu bir",
        "asilsizdir",
        "asli yoktur",
        "asli astari yoktur",
        "hurafedir",
        "batil inanc",
        "hadis degildir",
        "sahih degildir",
        "dayanagi yoktur",
        "caizdir",
        "sakinca yoktur",
        "sakincasi yoktur",
        "haram degildir",
        "gunah degildir",
        "yasak degildir",
        "itibar edilmemeli",
        "paylasmayin",
    ];
    if refutation_lat.iter().any(|p| contains_phrase(norm_lat, p)) {
        return true;
    }

    let refutation_ar = [
        "موضوع",
        "موضوعه",
        "لا اصل له",
        "باطل",
        "مكذوب",
        "مكذوبه",
        "خرافه",
        "بدعه",
        "ليس بحديث",
        "لا يصح",
        "لا تصح",
        "لا يثبت",
        "جائز",
        "مباح",
        "لا حرج",
    ];
    !norm_ar.is_empty()
        && refutation_ar
            .iter()
            .any(|p| contains_arabic_phrase(norm_ar, p))
}

/// Splits `input` into sentences/lines while preserving exact original UTF-8 byte offsets
/// and paragraph IDs (incremented on blank lines).
fn segment_input(input: &str) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut para_id = 0usize;
    let mut line_offset = 0usize;

    for raw_line in input.split('\n') {
        let line_len = raw_line.len();
        if raw_line.trim().is_empty() {
            para_id += 1;
            line_offset += line_len + 1;
            continue;
        }

        // Split line on sentence punctuation (`.`, `!`, `?`, `؟`, `;`) unless inside digit/abbrev
        let mut seg_rel_start = 0usize;
        let bytes = raw_line.as_bytes();
        for (idx, c) in raw_line.char_indices() {
            let is_term = matches!(c, '.' | '!' | '?' | '؟' | ';');
            if !is_term {
                continue;
            }
            let next_byte_idx = idx + c.len_utf8();
            let at_end = next_byte_idx >= line_len;
            let followed_by_ws = bytes
                .get(next_byte_idx)
                .is_some_and(|&b| b == b' ' || b == b'\t' || b == b'\r');

            if c == '.' && !at_end && !followed_by_ws {
                continue; // decimal like 2.5 or URL/filename
            }
            if c == '.' && is_abbreviation_before(raw_line, idx) {
                continue;
            }
            if at_end || followed_by_ws {
                let slice = &raw_line[seg_rel_start..next_byte_idx];
                if !slice.trim().is_empty() {
                    let abs_s = line_offset + seg_rel_start;
                    let abs_e = line_offset + next_byte_idx;
                    out.push(build_segment(abs_s, abs_e, para_id, slice));
                }
                seg_rel_start = next_byte_idx;
                while seg_rel_start < line_len
                    && matches!(bytes[seg_rel_start], b' ' | b'\t' | b'\r')
                {
                    seg_rel_start += 1;
                }
            }
        }

        if seg_rel_start < line_len {
            let slice = &raw_line[seg_rel_start..];
            if !slice.trim().is_empty() {
                let abs_s = line_offset + seg_rel_start;
                let abs_e = line_offset + line_len;
                out.push(build_segment(abs_s, abs_e, para_id, slice));
            }
        }

        line_offset += line_len + 1;
    }

    out
}

fn is_abbreviation_before(line: &str, dot_idx: usize) -> bool {
    let prefix = line[..dot_idx].trim_end();
    let last_word = prefix
        .rsplit(|c: char| c.is_whitespace() || c == '(' || c == '"')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        last_word.as_str(),
        "hz" | "dr" | "prof" | "no" | "b" | "s.a.v" | "sav" | "r.a" | "ra" | "a.s" | "c.c" | "st"
    )
}

fn build_segment(start: usize, end: usize, para_id: usize, raw: &str) -> Segment {
    let norm_ar = normalize_arabic(raw);
    let norm_lat = normalize_latin(raw);
    let lat_tokens = norm_lat.split_whitespace().map(str::to_string).collect();
    Segment {
        start,
        end,
        para_id,
        norm_ar,
        norm_lat,
        lat_tokens,
    }
}

fn map_verdict(verdict: &str, severity: &str) -> (DiagnosticCode, Severity) {
    let code = match verdict {
        "fabricated_mawdu" => DiagnosticCode::MwdFabricated,
        "baseless_la_asla" => DiagnosticCode::MwdBaseless,
        "viral_chain_hoax" => DiagnosticCode::MwdChainHoax,
        "misattributed" => DiagnosticCode::MwdMisattributed,
        "weak_with_authentic_alt" => DiagnosticCode::MwdWeakAlt,
        _ => DiagnosticCode::MwdBaseless,
    };
    let sev = match (verdict, severity) {
        ("fabricated_mawdu" | "viral_chain_hoax", _) => Severity::Error,
        ("weak_with_authentic_alt", _) => Severity::Warning,
        (_, "high") => Severity::Error,
        (_, "medium") => Severity::Warning,
        _ => Severity::Info,
    };
    (code, sev)
}

/// Token-boundary-safe Arabic substring containment.
fn contains_arabic_phrase(haystack: &str, needle: &str) -> bool {
    if haystack == needle {
        return true;
    }
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(needle) {
        let abs = start + pos;
        let left_ok = abs == 0 || haystack.as_bytes()[abs - 1] == b' ';
        let end = abs + needle.len();
        let right_ok = end == haystack.len() || haystack.as_bytes()[end] == b' ';
        if left_ok && right_ok {
            return true;
        }
        start = abs + needle.chars().next().map_or(1, char::len_utf8);
        while start < haystack.len() && !haystack.is_char_boundary(start) {
            start += 1;
        }
    }
    false
}

/// Phrase containment respecting token boundaries so short tokens don't match inside unrelated words.
fn contains_phrase(haystack: &str, needle: &str) -> bool {
    if haystack == needle {
        return true;
    }
    let mut start = 0;
    while let Some(pos) = haystack[start..].find(needle) {
        let abs = start + pos;
        let left_ok = abs == 0 || haystack.as_bytes()[abs - 1] == b' ';
        let end = abs + needle.len();
        let right_ok =
            end == haystack.len() || haystack.as_bytes()[end] == b' ' || (needle.len() >= 12);
        if left_ok && right_ok {
            return true;
        }
        start = abs + 1;
    }
    false
}

/// Stem-friendly token match tailored for Turkish agglutinative suffixes.
fn token_matches(token: &str, keyword: &str) -> bool {
    if token == keyword {
        return true;
    }
    if keyword.bytes().all(|b| b.is_ascii_digit()) {
        return token == keyword;
    }
    if keyword.len() >= 4 && token.starts_with(keyword) {
        return true;
    }
    if token.len() >= 5 && keyword.len() >= 5 && keyword.starts_with(token) {
        return true;
    }
    false
}

fn locate_in_slice(
    source: &str,
    seg_start: usize,
    seg_end: usize,
    trigger: &MatchTrigger,
) -> (usize, usize) {
    let raw_slice = &source[seg_start..seg_end];
    let anchor_tok: Option<&str> = match trigger {
        MatchTrigger::Arabic(pat) => pat.split_whitespace().next(),
        MatchTrigger::LatinPhrase(pat) => pat.split_whitespace().next(),
        MatchTrigger::KeywordGroup(kws) => kws.first().and_then(|k| k.split_whitespace().next()),
    };
    if let Some(anchor) = anchor_tok {
        if let Some((rel_start, rel_end)) = find_normalized_token_in_line(
            raw_slice,
            anchor,
            matches!(trigger, MatchTrigger::Arabic(_)),
        ) {
            let span_start = seg_start + rel_start;
            let span_end = (seg_start + rel_end.max(rel_start + 32)).min(seg_end);
            return (span_start, floor_char_boundary(source, span_end));
        }
    }
    let trimmed_lead = raw_slice.len() - raw_slice.trim_start().len();
    let s = seg_start + trimmed_lead;
    let e = seg_start + raw_slice.trim_end().len();
    (s, e.max(s))
}

fn find_normalized_token_in_line(
    line: &str,
    anchor: &str,
    is_arabic: bool,
) -> Option<(usize, usize)> {
    let mut in_word = false;
    let mut word_start = 0usize;
    for (idx, c) in line.char_indices() {
        let is_sep =
            c.is_whitespace() || matches!(c, ',' | '.' | ';' | ':' | '!' | '?' | '"' | '(' | ')');
        if !is_sep && !in_word {
            word_start = idx;
            in_word = true;
        } else if is_sep && in_word {
            let word = &line[word_start..idx];
            let norm = if is_arabic {
                normalize_arabic(word)
            } else {
                normalize_latin(word)
            };
            if token_matches(&norm, anchor) || norm.contains(anchor) {
                return Some((word_start, idx));
            }
            in_word = false;
        }
    }
    if in_word {
        let word = &line[word_start..];
        let norm = if is_arabic {
            normalize_arabic(word)
        } else {
            normalize_latin(word)
        };
        if token_matches(&norm, anchor) || norm.contains(anchor) {
            return Some((word_start, line.len()));
        }
    }
    None
}
