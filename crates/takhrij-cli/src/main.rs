mod mcp;
mod render;

use clap::{Parser, Subcommand};
use std::collections::HashSet;
use std::fs;
use std::io::{self, Read};
use std::path::PathBuf;
use std::process::ExitCode;
use takhrij_core::TakhrijEngine;
use takhrij_core::types::{Advisory, OverallVerdict};

#[derive(Parser)]
#[command(
    name = "takhrij",
    version,
    about = "Cross-lingual Rust verification firewall for Quranic verses, Ma'thur duas, Hadith citations, and Open Mawdu'at advisories"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Verify or lint text (Arabic, Turkish, English, transliteration, WhatsApp forward, or LLM output)
    Check {
        /// Text to inspect (use `-` to read from stdin)
        text: Option<String>,
        /// Read input from a file path
        #[arg(short, long)]
        file: Option<PathBuf>,
        /// Output machine-readable JSON
        #[arg(long)]
        json: bool,
        /// Output SARIF 2.1.0 JSON for GitHub Code Scanning & CI integration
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
    },
    /// Look up a verbatim Tanzil Quran verse (`2:255`) or Sahih Hadith (`bukhari:6306`, `muslim:1`, `nawawi40:1`)
    Lookup {
        /// Reference in `surah:ayah` (e.g. `67:16`) or `collection:number` (e.g. `bukhari:1`) format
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

fn main() -> ExitCode {
    let cli = Cli::parse();

    match cli.command {
        Commands::Check {
            text,
            file,
            json,
            sarif,
            lang,
            no_color,
            fail_on_error,
        } => {
            let (input, label) = if let Some(path) = file {
                match fs::read_to_string(&path) {
                    Ok(s) => (s, path.display().to_string()),
                    Err(e) => {
                        eprintln!("error: could not read {}: {e}", path.display());
                        return ExitCode::from(2);
                    }
                }
            } else if let Some(t) = text {
                if t == "-" {
                    let mut buf = String::new();
                    if let Err(e) = io::stdin().read_to_string(&mut buf) {
                        eprintln!("error reading stdin: {e}");
                        return ExitCode::from(2);
                    }
                    (buf, "<stdin>".to_string())
                } else {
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

            if fail_on_error && report.verdict == OverallVerdict::Flagged {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            }
        }
        Commands::Lookup { reference, json } => {
            let engine = TakhrijEngine::global();
            let mut parts = reference.split(':');
            let left = parts.next().unwrap_or("").trim();
            let right = parts.next().unwrap_or("").trim();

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

            if let Ok(num) = right.parse::<u32>() {
                if let Some(h) = engine.lookup_hadith(left, num) {
                    if json {
                        println!("{}", serde_json::to_string_pretty(h).unwrap_or_default());
                    } else {
                        println!("{} #{}", h.collection, h.number);
                        println!("AR: {}", h.text_ar);
                        println!("Source: Classical Arabic Matn (public domain)");
                    }
                    return ExitCode::SUCCESS;
                }
                eprintln!(
                    "error: hadith '{left}:{num}' not found (supported offline collections: bukhari, muslim, nawawi40)"
                );
                return ExitCode::from(1);
            }

            eprintln!(
                "error: expected `surah:ayah` (e.g. `2:255`) or `collection:number` (e.g. `bukhari:6306`)"
            );
            ExitCode::from(2)
        }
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
                    "  Sahih Hadiths (AR)    : {} (Bukhari / Muslim / Nawawi 40)",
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
    let mut ids = HashSet::new();
    let mut count = 0usize;
    let mut errors = 0usize;

    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("toml") {
            continue;
        }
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
        if !ids.insert(adv.id.clone()) {
            eprintln!("FAIL {}: duplicate advisory ID {}", path.display(), adv.id);
            errors += 1;
        }
        if !valid_verdicts.contains(&adv.verdict.as_str()) {
            eprintln!("FAIL {}: invalid verdict '{}'", path.display(), adv.verdict);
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

    if errors == 0 {
        println!("OK: validated {count} Open Mawdu'at advisory file(s) with 0 errors.");
        ExitCode::SUCCESS
    } else {
        eprintln!("FAILED: {errors} error(s) across {count} advisory file(s).");
        ExitCode::from(1)
    }
}
