mod mcp;
mod render;
mod v2_cmd;

use clap::{Parser, Subcommand};
use std::collections::HashSet;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use takhrij_core::TakhrijEngine;
use takhrij_core::questions::AnswerReport;
use takhrij_core::types::{Advisory, HadithNumberScheme, OverallVerdict};

#[derive(Parser)]
#[command(
    name = "takhrij",
    version,
    about = "Offline, deterministic Rust linter and reference engine for Quran & hadith quotations, citation errors, and Open Mawdu'at advisories"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(clap::Args)]
struct Question {
    /// Turkish question, e.g. "Gıybet haram mı?"
    #[arg(value_parser = nonblank)]
    question: String,
    /// Use the preceding answer's topic_id for this follow-up only
    #[arg(long, value_name = "TOPIC_ID", value_parser = nonblank)]
    topic: Option<String>,
}

fn nonblank(text: &str) -> Result<String, &'static str> {
    if text.trim().is_empty() {
        Err("expected a nonempty value")
    } else {
        Ok(text.to_owned())
    }
}

#[derive(Subcommand)]
enum Commands {
    /// Verify or lint text (Arabic, Turkish, English, transliteration, WhatsApp forward, or LLM output)
    Check {
        /// Literal text to inspect (use `-` for stdin; use `--file PATH` for files; use `--text` to force literal text)
        positional: Option<String>,
        /// Force literal text interpretation (even if it matches a filename on disk)
        #[arg(short = 't', long = "text")]
        literal_text: Option<String>,
        /// Read input from a file path
        #[arg(short, long)]
        file: Option<PathBuf>,
        /// Output machine-readable JSON
        #[arg(long)]
        json: bool,
        /// Output SARIF 2.1.0 JSON for GitHub Code Scanning & CI integration (requires `--file`, `--text`, or `-`)
        #[arg(long)]
        sarif: bool,
        /// Language for diagnostic messages (en or tr)
        #[arg(short, long, default_value = "en")]
        lang: String,
        /// Disable ANSI colors
        #[arg(long)]
        no_color: bool,
        /// Exit with non-zero code (1) if any Error diagnostic is detected (CI / LLM guardrail mode)
        #[arg(long)]
        fail_on_error: bool,
        /// Exit 1 for every verdict except verified, including incomplete coverage
        #[arg(long)]
        require_verified: bool,
    },
    /// Answer a supported Turkish question from the offline corpus or explicitly abstain
    Ask {
        #[command(flatten)]
        query: Question,
        /// Include the answer status and structured evidence
        #[arg(long)]
        json: bool,
    },
    /// Replay a question against a complete ask JSON report. Prints {"valid":true|false}
    VerifyAnswer {
        #[command(flatten)]
        query: Question,
        /// Read the answer from stdin (the default)
        #[arg(value_name = "-", value_parser = ["-"], conflicts_with = "file")]
        stdin: Option<String>,
        /// Read the answer JSON from a file
        #[arg(short, long, value_name = "PATH")]
        file: Option<PathBuf>,
    },
    /// Answer a V2 multilingual (TR/EN/AR) request JSON (or `-` for stdin) from offline sources
    AskV2 {
        /// Path to AskRequestV2 JSON file, or `-` to read from stdin (max 256 KiB)
        #[arg(long, value_name = "PATH|-")]
        request: String,
    },
    /// Replay and cryptographically verify a V2 answer report against its original request
    VerifyAnswerV2 {
        /// Path to AskRequestV2 JSON file, or `-` to read from stdin (max 256 KiB)
        #[arg(long, value_name = "PATH|-")]
        request: String,
        /// Path to AnswerReportV2 JSON file, or `-` to read from stdin (max 8 MiB)
        #[arg(short, long, value_name = "PATH|-")]
        file: String,
    },
    /// Look up a verbatim Tanzil Quran verse (`2:255`) or classical Arabic Hadith (`bukhari:6306`, `muslim:2699`, `muslim:seq:6853`, `nawawi40:1`)
    Lookup {
        /// Reference in `surah:ayah`, `collection:number`, or `collection:seq:number` format
        reference: String,
        #[arg(long)]
        json: bool,
    },
    /// Search verified canonical Ma'thur duas by topic, occasion, or transliteration
    Dua {
        /// Search query (e.g. "anxiety", "debt", "rabbena", "seyyidul istigfar")
        #[arg(default_value = "")]
        query: String,
        #[arg(long)]
        json: bool,
    },
    /// Browse or validate the Open Mawdu'at (CVE-style) Advisory Database
    Advisory {
        #[command(subcommand)]
        action: AdvisoryAction,
    },
    /// Run a standards-compliant Model Context Protocol (MCP) server over stdio
    Mcp,
    /// Show embedded corpus and advisory database statistics
    Stats {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum AdvisoryAction {
    /// List advisories (optionally filtered by verdict or category)
    List {
        #[arg(long)]
        verdict: Option<String>,
        #[arg(long)]
        category: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Show full scholarly details for a specific advisory ID (e.g. MWD-2026-0006)
    Show {
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Validate all MWD-*.toml files in a directory (for contributor PRs & CI)
    Validate {
        #[arg(default_value = "data/advisories")]
        dir: PathBuf,
    },
}

fn read_answer(path: Option<&Path>) -> Result<AnswerReport, String> {
    let reader: Box<dyn Read> = match path {
        Some(path) => Box::new(
            fs::File::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?,
        ),
        None => Box::new(io::stdin().lock()),
    };
    // Bound the amount of externally supplied data buffered for a single report.
    const MAX_BYTES: u64 = 8 * 1024 * 1024;
    let mut bytes = Vec::new();
    reader
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("cannot read answer: {e}"))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("answer exceeds 8 MiB".into());
    }
    // Parse the struct first so duplicate keys are rejected before conversion to Value.
    serde_json::from_slice::<AnswerReport>(&bytes)
        .map_err(|e| format!("invalid answer JSON: {e}"))?;
    let value = serde_json::from_slice(&bytes).map_err(|e| format!("invalid JSON: {e}"))?;
    AnswerReport::from_wire(&value).ok_or_else(|| "expected a complete ask JSON report".into())
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    match cli.command {
        Commands::Check {
            positional,
            literal_text,
            file,
            json,
            sarif,
            lang,
            no_color,
            fail_on_error,
            require_verified,
        } => {
            if json && sarif {
                eprintln!("error: `--json` and `--sarif` cannot be combined");
                return ExitCode::from(2);
            }

            let mode_count = usize::from(file.is_some())
                + usize::from(literal_text.is_some())
                + usize::from(positional.is_some());
            if mode_count > 1 {
                eprintln!(
                    "error: conflicting input modes; specify only one of `--file`, `--text`, or a positional argument"
                );
                return ExitCode::from(2);
            }

            // Require explicit input mode for SARIF CI runs so a missing filename never silently passes as literal text
            if sarif
                && file.is_none()
                && literal_text.is_none()
                && positional.as_deref() != Some("-")
            {
                eprintln!(
                    "error: `--sarif` requires an explicit input mode (`--file PATH`, `--text TEXT`, or `-` for stdin)"
                );
                return ExitCode::from(2);
            }

            let (input, label) = if let Some(path) = file {
                match fs::read_to_string(&path) {
                    Ok(s) => (s, path.display().to_string()),
                    Err(e) => {
                        eprintln!("error: could not read {}: {e}", path.display());
                        return ExitCode::from(2);
                    }
                }
            } else if let Some(t) = literal_text {
                (t, "<input>".to_string())
            } else if let Some(t) = positional {
                if t == "-" {
                    let mut buf = String::new();
                    if let Err(e) = io::stdin().read_to_string(&mut buf) {
                        eprintln!("error reading stdin: {e}");
                        return ExitCode::from(2);
                    }
                    (buf, "<stdin>".to_string())
                } else {
                    // Option A guard: never implicitly open a positional path, and never silently
                    // lint an existing filename as literal text!
                    if Path::new(&t).is_file() {
                        eprintln!(
                            "error: '{t}' is an existing file on disk. Pass `--file \"{t}\"` to scan the file, or `--text \"{t}\"` to scan it as literal text."
                        );
                        return ExitCode::from(2);
                    }
                    (t, "<input>".to_string())
                }
            } else {
                let mut buf = String::new();
                if let Err(e) = io::stdin().read_to_string(&mut buf) {
                    eprintln!("error reading stdin: {e}");
                    return ExitCode::from(2);
                }
                (buf, "<stdin>".to_string())
            };

            let engine = TakhrijEngine::global();
            let report = engine.verify(&input);

            if sarif {
                let sarif_val = render::render_sarif(&label, &report, &lang);
                println!(
                    "{}",
                    serde_json::to_string_pretty(&sarif_val).unwrap_or_default()
                );
            } else if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).unwrap_or_default()
                );
            } else {
                print!(
                    "{}",
                    render::render_report(&input, &label, &report, &lang, !no_color)
                );
            }

            if (require_verified && report.verdict != OverallVerdict::Verified)
                || (fail_on_error && report.verdict == OverallVerdict::Flagged)
            {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            }
        }
        Commands::VerifyAnswer { query, file, .. } => {
            let report = match read_answer(file.as_deref()) {
                Ok(report) => report,
                Err(error) => {
                    eprintln!("error: {error}");
                    return ExitCode::from(2);
                }
            };
            let valid = TakhrijEngine::global().verify_answer(
                &query.question,
                query.topic.as_deref().map(str::trim),
                &report,
            );
            println!("{}", serde_json::json!({ "valid": valid }));
            ExitCode::from(u8::from(!valid))
        }
        Commands::AskV2 { request } => v2_cmd::run_ask_v2(TakhrijEngine::global(), &request),
        Commands::VerifyAnswerV2 { request, file } => {
            v2_cmd::run_verify_answer_v2(TakhrijEngine::global(), &request, &file)
        }
        Commands::Ask { query, json } => {
            let engine = TakhrijEngine::global();
            let report = match query.topic {
                Some(id) => engine.ask_followup(&query.question, id.trim()),
                None => engine.ask(&query.question),
            };
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).expect("serialize answer")
                );
            } else {
                println!("{}", report.answer_tr);
                for (index, evidence) in report.evidence.iter().enumerate() {
                    println!(
                        "\n[{}] {}\n{}",
                        index + 1,
                        evidence.reference,
                        evidence.arabic
                    );
                    if let Some(meal) = &evidence.translation_tr {
                        println!("{meal}");
                    }
                    println!("Kaynak · {}", evidence.source);
                }
                if let Some(id) = &report.topic_id {
                    println!("\nTakip sorusu için --topic {id} kullanın.");
                }
                if !report.suggestions.is_empty() {
                    println!("\nÖnerilen sorular");
                    for suggestion in &report.suggestions {
                        println!("  • {suggestion}");
                    }
                }
            }
            ExitCode::SUCCESS
        }
        Commands::Lookup { reference, json } => handle_lookup(&reference, json),
        Commands::Dua { query, json } => {
            let engine = TakhrijEngine::global();
            let matches = engine.search_mathur(&query);
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&matches).unwrap_or_default()
                );
            } else if matches.is_empty() {
                println!("No canonical Ma'thur duas matched '{query}'.");
            } else {
                for d in matches.iter().take(10) {
                    println!("[{}] {} / {} ({})", d.id, d.title_en, d.title_tr, d.grade);
                    println!("  AR: {}", d.arabic);
                    println!("  TR: {}", d.meaning_tr);
                    println!("  EN: {}", d.meaning_en);
                    println!("  Source: {}\n", d.source);
                }
            }
            ExitCode::SUCCESS
        }
        Commands::Advisory { action } => match action {
            AdvisoryAction::List {
                verdict,
                category,
                json,
            } => {
                let engine = TakhrijEngine::global();
                let filtered: Vec<&Advisory> = engine
                    .advisories()
                    .iter()
                    .filter(|a| verdict.as_deref().is_none_or(|v| a.verdict == v))
                    .filter(|a| category.as_deref().is_none_or(|c| a.category == c))
                    .collect();
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&filtered).unwrap_or_default()
                    );
                } else {
                    for a in &filtered {
                        println!(
                            "{:<14} [{:<23}] ({:<10}) {}",
                            a.id, a.verdict, a.category, a.title
                        );
                    }
                    println!("\nTotal: {} advisory(ies)", filtered.len());
                }
                ExitCode::SUCCESS
            }
            AdvisoryAction::Show { id, json } => {
                let engine = TakhrijEngine::global();
                let Some(a) = engine.get_advisory(&id) else {
                    eprintln!("error: advisory '{id}' not found");
                    return ExitCode::from(1);
                };
                if json {
                    println!("{}", serde_json::to_string_pretty(a).unwrap_or_default());
                } else {
                    println!("{} — {}", a.id, a.title);
                    println!("TR Title : {}", a.title_tr);
                    println!(
                        "Verdict  : {} (severity: {}, category: {})",
                        a.verdict, a.severity, a.category
                    );
                    println!("\nEN: {}", a.summary_en);
                    println!("TR: {}", a.summary_tr);
                    if !a.citations.is_empty() {
                        println!("\nCitations:");
                        for c in &a.citations {
                            println!("  - {c}");
                        }
                    }
                    if !a.authentic_alternative_en.is_empty() {
                        println!(
                            "\nAuthentic Alternative (EN): {}",
                            a.authentic_alternative_en
                        );
                        println!("Authentic Alternative (TR): {}", a.authentic_alternative_tr);
                    }
                }
                ExitCode::SUCCESS
            }
            AdvisoryAction::Validate { dir } => validate_advisory_dir(&dir),
        },
        Commands::Mcp => {
            if let Err(e) = mcp::run_mcp_stdio() {
                eprintln!("MCP server error: {e}");
                return ExitCode::from(1);
            }
            ExitCode::SUCCESS
        }
        Commands::Stats { json } => {
            let engine = TakhrijEngine::global();
            let stats = engine.stats();
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&stats).unwrap_or_default()
                );
            } else {
                println!("takhrij v{}", stats.engine_version);
                println!(
                    "  Quran verses (Tanzil) : {} ({} surahs)",
                    stats.quran_verses, stats.surahs
                );
                println!(
                    "  Classical Hadiths (AR): {} (Bukhari / Muslim / Nawawi 40, lossless)",
                    stats.sahih_hadiths
                );
                println!("  Canonical Ma'thur duas: {}", stats.mathur_duas);
                println!("  Hadith collections    : {}", stats.hadith_collections);
                println!(
                    "  Open Mawdu'at DB      : {} advisories",
                    stats.mawdu_advisories
                );
            }
            ExitCode::SUCCESS
        }
    }
}

fn handle_lookup(reference: &str, json: bool) -> ExitCode {
    let engine = TakhrijEngine::global();
    let parts: Vec<&str> = reference.split(':').map(str::trim).collect();

    if parts.len() == 2 {
        let (left, right) = (parts[0], parts[1]);
        if let (Ok(s), Ok(a)) = (left.parse::<u16>(), right.parse::<u16>()) {
            let Some(v) = engine.lookup_quran(s, a) else {
                eprintln!("error: verse {s}:{a} is out of bounds");
                return ExitCode::from(1);
            };
            let meta = engine.lookup_surah(&s.to_string()).unwrap();

            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&serde_json::json!({
                        "verse": v,
                        "surah": meta,
                    }))
                    .unwrap_or_default()
                );
            } else {
                println!(
                    "Quran {}:{} — {} / {} ({})",
                    s, a, meta.name_en, meta.name_tr, meta.name_ar
                );
                println!("AR: {}", v.text_ar);
                println!("TR: {}", v.text_tr);
                println!("EN: {}", v.text_en);
                println!("Source: Tanzil Project (tanzil.net) — verbatim Uthmani text");
            }
            return ExitCode::SUCCESS;
        }

        if is_valid_hadith_num_token(right) {
            return print_hadith_lookup(engine, left, right, HadithNumberScheme::Default, json);
        }
    } else if parts.len() == 3 {
        let (coll, scheme_str, num) = (parts[0], parts[1].to_ascii_lowercase(), parts[2]);
        let scheme = match scheme_str.as_str() {
            "seq" | "sequential" => HadithNumberScheme::Sequential,
            "ar" | "arabic" => HadithNumberScheme::Arabic,
            _ => {
                eprintln!(
                    "error: unknown numbering scheme '{scheme_str}'. Use `collection:number`, `collection:arabic:number`, or `collection:seq:number`."
                );
                return ExitCode::from(2);
            }
        };
        if is_valid_hadith_num_token(num) {
            return print_hadith_lookup(engine, coll, num, scheme, json);
        }
    }

    eprintln!(
        "error: expected `surah:ayah` (e.g. `2:255`), `collection:number` (e.g. `bukhari:6306`, `muslim:2699`), or `collection:seq:number` (e.g. `muslim:seq:6853`)"
    );
    ExitCode::from(2)
}

fn is_valid_hadith_num_token(s: &str) -> bool {
    !s.is_empty()
        && s.chars().next().is_some_and(|c| c.is_ascii_digit())
        && s.chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c.is_ascii_alphabetic())
}

fn print_hadith_lookup(
    engine: &TakhrijEngine,
    coll: &str,
    num: &str,
    scheme: HadithNumberScheme,
    json: bool,
) -> ExitCode {
    let records = engine.lookup_hadith_records(coll, num, scheme);
    if records.is_empty() {
        eprintln!(
            "error: hadith '{coll}:{num}' not found under {:?} numbering (offline collections: bukhari, muslim, nawawi40; for Muslim sequential numbering use `muslim:seq:<N>`)",
            scheme
        );
        return ExitCode::from(1);
    }

    if json {
        if records.len() == 1 {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "collection": records[0].collection,
                    "hadith_number": records[0].hadith_number,
                    "arabic_number": records[0].arabic_number,
                    "text_ar": records[0].text_ar,
                    "records": records,
                }))
                .unwrap_or_default()
            );
        } else {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "count": records.len(),
                    "records": records,
                }))
                .unwrap_or_default()
            );
        }
    } else {
        for (i, h) in records.iter().enumerate() {
            if i > 0 {
                println!("---");
            }
            if !h.arabic_number.is_empty() && h.arabic_number != h.hadith_number {
                println!(
                    "{} #{} (seq #{})",
                    h.collection, h.arabic_number, h.hadith_number
                );
            } else {
                println!("{} #{}", h.collection, h.display_number());
            }
            println!("AR: {}", h.text_ar);
        }
        println!(
            "Source: Classical Arabic Matn via fawazahmed0/hadith-api@1 (public domain / Unlicense)"
        );
    }
    ExitCode::SUCCESS
}

fn validate_advisory_dir(dir: &PathBuf) -> ExitCode {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("error: cannot read directory {}: {e}", dir.display());
            return ExitCode::from(2);
        }
    };
    let valid_verdicts = [
        "fabricated_mawdu",
        "baseless_la_asla",
        "misattributed",
        "viral_chain_hoax",
        "weak_with_authentic_alt",
    ];
    let valid_severities = ["high", "medium", "info"];
    let mut ids = HashSet::new();
    let mut count = 0usize;
    let mut errors = 0usize;

    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("toml"))
        .collect();
    paths.sort();

    for path in paths {
        count += 1;
        let text = match fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("FAIL {}: {e}", path.display());
                errors += 1;
                continue;
            }
        };
        let adv: Advisory = match toml::from_str(&text) {
            Ok(a) => a,
            Err(e) => {
                eprintln!("FAIL {}: invalid TOML: {e}", path.display());
                errors += 1;
                continue;
            }
        };
        if adv.id.trim().is_empty() {
            eprintln!("FAIL {}: empty advisory ID", path.display());
            errors += 1;
        } else if !ids.insert(adv.id.clone()) {
            eprintln!("FAIL {}: duplicate advisory ID {}", path.display(), adv.id);
            errors += 1;
        }
        if !valid_verdicts.contains(&adv.verdict.as_str()) {
            eprintln!("FAIL {}: invalid verdict '{}'", path.display(), adv.verdict);
            errors += 1;
        }
        if !valid_severities.contains(&adv.severity.as_str()) {
            eprintln!(
                "FAIL {}: invalid severity '{}'",
                path.display(),
                adv.severity
            );
            errors += 1;
        }
        if adv.citations.is_empty() {
            eprintln!("FAIL {}: missing scholarly citations", path.display());
            errors += 1;
        }
        if adv.arabic_patterns.is_empty()
            && adv.latin_patterns.is_empty()
            && adv.keyword_groups.is_empty()
        {
            eprintln!("FAIL {}: missing detection patterns", path.display());
            errors += 1;
        }
    }

    if count == 0 {
        eprintln!(
            "error: no `.toml` advisory files found in {}",
            dir.display()
        );
        return ExitCode::from(2);
    }

    if errors == 0 {
        println!("OK: validated {count} Open Mawdu'at advisory file(s) with 0 errors.");
        ExitCode::SUCCESS
    } else {
        eprintln!("FAILED: {errors} error(s) across {count} advisory file(s).");
        ExitCode::from(1)
    }
}
