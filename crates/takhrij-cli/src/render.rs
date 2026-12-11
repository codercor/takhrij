use takhrij_core::types::{Diagnostic, DiffOp, OverallVerdict, Severity, VerifyReport};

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

        if let Some(ar) = &diag.canonical_arabic {
            out.push_str(&format!("  {blue}={reset} {bold}canonical{reset}: {ar}\n"));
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
        OverallVerdict::Flagged => (red, "FLAGGED"),
        OverallVerdict::Caution => (yellow, "CAUTION"),
        OverallVerdict::PersonalOrUnattributed => (cyan, "PERSONAL / UNATTRIBUTED"),
    };

    let ms = (report.elapsed_us as f64) / 1000.0;
    out.push_str(&format!(
        "{bold}{v_color}{v_label}{reset}: {} error(s), {} warning(s), {} verified  {dim}(finished in {ms:.2}ms){reset}\n",
        report.error_count, report.warning_count, report.verified_count
    ));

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

/// Formats verification diagnostics as SARIF 2.1.0 for GitHub Code Scanning & CI pipelines.
pub fn render_sarif(source_label: &str, report: &VerifyReport, lang: &str) -> serde_json::Value {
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
            let msg = if lang == "tr" {
                &d.message_tr
            } else {
                &d.message_en
            };
            serde_json::json!({
                "ruleId": d.code.as_str(),
                "level": level,
                "message": { "text": format!("{}: {}", d.title, msg) },
                "locations": [{
                    "physicalLocation": {
                        "artifactLocation": { "uri": source_label },
                        "region": {
                            "startLine": d.span.line,
                            "startColumn": d.span.column,
                        }
                    }
                }]
            })
        })
        .collect();

    serde_json::json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": {
                "driver": {
                    "name": "takhrij",
                    "version": env!("CARGO_PKG_VERSION"),
                    "informationUri": "https://github.com/codercor/takhrij"
                }
            },
            "results": results
        }]
    })
}
