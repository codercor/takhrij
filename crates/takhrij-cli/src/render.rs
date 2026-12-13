use std::collections::BTreeMap;
use takhrij_core::types::{
    Diagnostic, DiagnosticCode, DiffOp, OverallVerdict, Severity, VerifyReport,
};

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const RED: &str = "\x1b[31m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";
const CYAN: &str = "\x1b[36m";
const BLUE: &str = "\x1b[34m";

pub fn render_report(
    input: &str,
    source_label: &str,
    report: &VerifyReport,
    lang: &str,
    color: bool,
) -> String {
    let mut out = String::new();
    let (bold, dim, red, green, yellow, cyan, blue, reset) = if color {
        (BOLD, DIM, RED, GREEN, YELLOW, CYAN, BLUE, RESET)
    } else {
        ("", "", "", "", "", "", "", "")
    };

    let lines: Vec<&str> = input.lines().collect();

    for diag in &report.diagnostics {
        let (sev_color, sev_label) = match diag.severity {
            Severity::Error => (red, "error"),
            Severity::Warning => (yellow, "warning"),
            Severity::Verified => (green, "verified"),
            Severity::Info => (cyan, "info"),
            _ => (cyan, "info"),
        };

        let title = if lang == "tr" && !diag.title_tr.is_empty() {
            &diag.title_tr
        } else {
            &diag.title
        };
        out.push_str(&format!(
            "{bold}{sev_color}{sev_label}[{}]{reset}{bold}: {title}{reset}\n",
            diag.code.as_str(),
        ));
        out.push_str(&format!(
            "  {blue}-->{reset} {source_label}:{}:{}\n",
            diag.span.line, diag.span.column
        ));

        if let Some(src_line) = lines.get(diag.span.line.saturating_sub(1)) {
            let line_num = diag.span.line.to_string();
            let pad = " ".repeat(line_num.len());
            out.push_str(&format!("  {blue}{pad} |{reset}\n"));
            out.push_str(&format!("  {blue}{line_num} |{reset} {src_line}\n"));

            let caret_pad = " ".repeat(diag.span.column.saturating_sub(1).min(60));
            let caret_len = diag.matched_text.chars().count().clamp(3, 48);
            let carets = "^".repeat(caret_len);
            out.push_str(&format!(
                "  {blue}{pad} |{reset} {caret_pad}{bold}{sev_color}{carets}{reset}\n"
            ));
        }

        let msg = if lang == "tr" {
            &diag.message_tr
        } else {
            &diag.message_en
        };
        out.push_str(&format!("  {blue}={reset} {msg}\n"));

        if let Some(ref_str) = &diag.reference {
            out.push_str(&format!(
                "  {blue}={reset} {bold}source{reset}: {ref_str}\n"
            ));
        }

        if !diag.alternative_references.is_empty() {
            out.push_str(&format!(
                "  {blue}={reset} {bold}also in{reset}: {}\n",
                diag.alternative_references.join(", ")
            ));
        }

        if let Some(ar) = &diag.canonical_arabic {
            let preview: String = ar.chars().take(240).collect();
            let ellipsis = if ar.chars().count() > 240 { "…" } else { "" };
            out.push_str(&format!(
                "  {blue}={reset} {bold}canonical{reset}: {preview}{ellipsis}\n"
            ));
        }

        if !diag.word_diffs.is_empty() {
            let diff_str = format_word_diffs(diag, color);
            out.push_str(&format!("  {blue}={reset} {bold}diff{reset}: {diff_str}\n"));
        }

        let suggestion = if lang == "tr" {
            diag.suggestion_tr
                .as_deref()
                .or(diag.suggestion_en.as_deref())
        } else {
            diag.suggestion_en.as_deref()
        };
        if let Some(sug) = suggestion {
            out.push_str(&format!("  {green}{bold}help{reset}: {sug}\n"));
        }

        if !diag.citations.is_empty() {
            out.push_str(&format!(
                "  {dim}citations: {}{reset}\n",
                diag.citations.join(" | ")
            ));
        }
        out.push('\n');
    }

    let (v_color, v_label) = match report.verdict {
        OverallVerdict::Verified => (green, "VERIFIED"),
        OverallVerdict::PartiallyVerified => (yellow, "PARTIALLY VERIFIED"),
        OverallVerdict::Flagged => (red, "FLAGGED"),
        OverallVerdict::Caution => (yellow, "CAUTION"),
        OverallVerdict::SuggestedMatch => (cyan, "SUGGESTED MATCH"),
        OverallVerdict::PersonalOrUnattributed => (cyan, "PERSONAL / UNATTRIBUTED"),
        _ => (cyan, "UNATTRIBUTED"),
    };

    let ms = (report.elapsed_us as f64) / 1000.0;
    out.push_str(&format!(
        "{bold}{v_color}{v_label}{reset}: {} error(s), {} warning(s), {} verified  {dim}(finished in {ms:.2}ms){reset}\n",
        report.error_count, report.warning_count, report.verified_count
    ));
    if report.verdict == OverallVerdict::PartiallyVerified {
        let note = if lang == "tr" {
            "Not: En az bir alıntı doğrulandı ancak metinde doğrulanmamış ek ifadeler veya eşleşmemiş atıflar kaldı."
        } else {
            "Note: At least one quotation matched, but additional unchecked text or unresolved citations remain."
        };
        out.push_str(&format!("{dim}{note}{reset}\n"));
    }

    out
}

fn format_word_diffs(diag: &Diagnostic, color: bool) -> String {
    let (red, green, yellow, reset) = if color {
        (RED, GREEN, YELLOW, RESET)
    } else {
        ("", "", "", "")
    };
    diag.word_diffs
        .iter()
        .map(|d| match d.op {
            DiffOp::Equal => d.expected.clone().unwrap_or_default(),
            DiffOp::Missing => format!(
                "{red}[-missing:{}]{reset}",
                d.expected.as_deref().unwrap_or("")
            ),
            DiffOp::Extra => format!(
                "{yellow}[+extra:{}]{reset}",
                d.actual.as_deref().unwrap_or("")
            ),
            DiffOp::Substituted => format!(
                "{red}[{}]{reset}->{green}[{}]{reset}",
                d.actual.as_deref().unwrap_or(""),
                d.expected.as_deref().unwrap_or("")
            ),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Converts a CLI source label or file path into a valid RFC 3986 relative SARIF `uri-reference`.
fn sanitize_sarif_uri(source_label: &str) -> String {
    match source_label {
        "<input>" => return "inline-input.txt".to_string(),
        "<stdin>" => return "stdin.txt".to_string(),
        _ => {}
    }
    let normalized = source_label.replace('\\', "/");
    let stripped = normalized.strip_prefix("./").unwrap_or(&normalized);
    let mut out = String::with_capacity(stripped.len());
    for b in stripped.bytes() {
        let safe = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/');
        if safe {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    if out.is_empty() {
        "inline-input.txt".to_string()
    } else {
        out
    }
}

fn stable_fingerprint(uri: &str, rule_id: &str, line: usize, text: &str) -> String {
    // Deterministic FNV-1a 64-bit hash for SARIF partialFingerprints
    let mut hash: u64 = 0xcbf29ce484222325;
    for part in [uri, rule_id, &line.to_string(), text] {
        for b in part.as_bytes() {
            hash ^= u64::from(*b);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash ^= 0xff;
    }
    format!("{hash:016x}")
}

/// Formats verification diagnostics as OASIS SARIF 2.1.0 for GitHub Code Scanning & CI pipelines.
/// Emits valid RFC 3986 artifact URIs, `columnKind: "unicodeCodePoints"`, `driver.rules`,
/// localized titles/messages, full regions (`endLine`/`endColumn`), and `partialFingerprints`.
pub fn render_sarif(source_label: &str, report: &VerifyReport, lang: &str) -> serde_json::Value {
    let artifact_uri = sanitize_sarif_uri(source_label);
    let mut rules_map: BTreeMap<&'static str, (DiagnosticCode, &'static str)> = BTreeMap::new();

    let results: Vec<serde_json::Value> = report
        .diagnostics
        .iter()
        .filter(|d| matches!(d.severity, Severity::Error | Severity::Warning))
        .map(|d| {
            let level = match d.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
                _ => "note",
            };
            rules_map.entry(d.code.as_str()).or_insert((d.code, level));

            let title = if lang == "tr" && !d.title_tr.is_empty() {
                &d.title_tr
            } else {
                &d.title
            };
            let msg = if lang == "tr" {
                &d.message_tr
            } else {
                &d.message_en
            };
            let start_line = d.span.line.max(1);
            let start_col = d.span.column.max(1);
            let end_line = d.span.end_line.max(start_line);
            let end_col = if end_line == start_line {
                d.span.end_column.max(start_col + 1)
            } else {
                d.span.end_column.max(1)
            };

            let fp =
                stable_fingerprint(&artifact_uri, d.code.as_str(), start_line, &d.matched_text);

            serde_json::json!({
                "ruleId": d.code.as_str(),
                "level": level,
                "message": { "text": format!("{title}: {msg}") },
                "partialFingerprints": {
                    "primaryLocationLineHash": fp
                },
                "locations": [{
                    "physicalLocation": {
                        "artifactLocation": { "uri": artifact_uri },
                        "region": {
                            "startLine": start_line,
                            "startColumn": start_col,
                            "endLine": end_line,
                            "endColumn": end_col
                        }
                    }
                }]
            })
        })
        .collect();

    let rules: Vec<serde_json::Value> = rules_map
        .into_iter()
        .map(|(rule_id, (code, default_level))| {
            serde_json::json!({
                "id": rule_id,
                "shortDescription": { "text": code.description_en() },
                "defaultConfiguration": { "level": default_level },
                "helpUri": "https://github.com/codercor/takhrij"
            })
        })
        .collect();

    serde_json::json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "columnKind": "unicodeCodePoints",
            "tool": {
                "driver": {
                    "name": "takhrij",
                    "version": env!("CARGO_PKG_VERSION"),
                    "informationUri": "https://github.com/codercor/takhrij",
                    "rules": rules
                }
            },
            "results": results
        }]
    })
}
