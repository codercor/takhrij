use crate::normalize::{make_span, normalize_arabic, normalize_latin};
use crate::types::{Advisory, Diagnostic, DiagnosticCode, Severity};

/// Scans `input` (Arabic, Turkish, English, or mixed text) against all compiled
/// Open Mawdu'at CVE-style advisories.
pub fn match_advisories(input: &str, advisories: &[Advisory]) -> Vec<Diagnostic> {
    let norm_ar = normalize_arabic(input);
    let norm_lat = normalize_latin(input);
    let lat_tokens: Vec<&str> = norm_lat.split_whitespace().collect();

    let mut out = Vec::new();

    for adv in advisories {
        let mut matched_kind: Option<MatchTrigger> = None;
        let mut confidence = 0.0f32;

        // 1. Normalized Arabic pattern match (highest confidence)
        if !norm_ar.is_empty() {
            for pat in &adv.arabic_patterns {
                let np = normalize_arabic(pat);
                if !np.is_empty() && norm_ar.contains(&np) {
                    matched_kind = Some(MatchTrigger::Arabic(np));
                    confidence = 0.99;
                    break;
                }
            }
        }

        // 2. Normalized Latin/TR/EN phrase match
        if matched_kind.is_none() && !norm_lat.is_empty() {
            for pat in &adv.latin_patterns {
                let np = normalize_latin(pat);
                if !np.is_empty() && contains_phrase(&norm_lat, &np) {
                    matched_kind = Some(MatchTrigger::LatinPhrase(np));
                    confidence = 0.96;
                    break;
                }
            }
        }

        // 3. Co-occurring keyword groups (handles paraphrased viral WhatsApp/LLM claims!)
        if matched_kind.is_none() && !lat_tokens.is_empty() {
            for group in &adv.keyword_groups {
                if group.is_empty() {
                    continue;
                }
                let all_hit = group.iter().all(|kw| {
                    let nkw = normalize_latin(kw);
                    if nkw.is_empty() {
                        return false;
                    }
                    lat_tokens.iter().any(|&tok| token_matches(tok, &nkw))
                });
                if all_hit {
                    let norm_group: Vec<String> =
                        group.iter().map(|k| normalize_latin(k)).collect();
                    matched_kind = Some(MatchTrigger::KeywordGroup(norm_group));
                    confidence = 0.88;
                    break;
                }
            }
        }

        if let Some(trigger) = matched_kind {
            let (code, severity) = map_verdict(&adv.verdict, &adv.severity);
            let (start, end) = locate_best_span(input, &trigger);
            let matched_text = input[start..end].to_string();

            out.push(Diagnostic {
                code,
                severity,
                span: make_span(input, start, end),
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
                canonical_arabic: adv.arabic_patterns.first().cloned(),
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
                confidence,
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

/// UTF-8 and Turkish-diacritic aware line + token span locator so CLI carets
/// pinpoint the exact line and phrase where an advisory fired.
fn locate_best_span(source: &str, trigger: &MatchTrigger) -> (usize, usize) {
    let mut line_offset = 0usize;
    for raw_line in source.split('\n') {
        let line_len = raw_line.len();
        let line_end = line_offset + line_len;
        let matched = match trigger {
            MatchTrigger::Arabic(pat) => normalize_arabic(raw_line).contains(pat.as_str()),
            MatchTrigger::LatinPhrase(pat) => contains_phrase(&normalize_latin(raw_line), pat),
            MatchTrigger::KeywordGroup(kws) => {
                let nl = normalize_latin(raw_line);
                let toks: Vec<&str> = nl.split_whitespace().collect();
                kws.iter()
                    .all(|kw| toks.iter().any(|&t| token_matches(t, kw)))
            }
        };

        if matched {
            // Try to pinpoint the first matching token inside this exact line
            let anchor_tok: Option<&str> = match trigger {
                MatchTrigger::Arabic(pat) => pat.split_whitespace().next(),
                MatchTrigger::LatinPhrase(pat) => pat.split_whitespace().next(),
                MatchTrigger::KeywordGroup(kws) => kws.first().map(String::as_str),
            };
            if let Some(anchor) = anchor_tok {
                if let Some((rel_start, rel_end)) = find_normalized_token_in_line(
                    raw_line,
                    anchor,
                    matches!(trigger, MatchTrigger::Arabic(_)),
                ) {
                    let span_start = line_offset + rel_start;
                    let span_end = (line_offset + rel_end.max(rel_start + 32)).min(line_end);
                    return (span_start, clamp_char_boundary(source, span_end));
                }
            }
            let trimmed_lead = raw_line.len() - raw_line.trim_start().len();
            let s = line_offset + trimmed_lead;
            let e = line_offset + raw_line.trim_end().len();
            return (s, e.max(s));
        }
        line_offset = line_end + 1;
    }

    let first_line_end = source.find('\n').unwrap_or(source.len()).min(120);
    (0, clamp_char_boundary(source, first_line_end))
}

/// Finds the byte range of the first word in `line` whose normalized form matches `anchor`.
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

fn clamp_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}
