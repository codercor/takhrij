use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize, Serialize)]
struct AdvisoryRaw {
    id: String,
    title: String,
    title_tr: String,
    verdict: String,
    category: String,
    severity: String,
    summary_en: String,
    summary_tr: String,
    #[serde(default)]
    arabic_patterns: Vec<String>,
    #[serde(default)]
    latin_patterns: Vec<String>,
    #[serde(default)]
    keyword_groups: Vec<Vec<String>>,
    citations: Vec<String>,
    #[serde(default)]
    authentic_alternative_en: String,
    #[serde(default)]
    authentic_alternative_tr: String,
    #[serde(default)]
    authentic_ref: String,
}

#[derive(Debug, Deserialize, Serialize)]
struct MathurFile {
    duas: Vec<serde_json::Value>,
}

#[derive(Debug, Deserialize, Serialize)]
struct CollectionsFile {
    collections: Vec<serde_json::Value>,
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("workspace root");
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));

    // 1. Validate & bundle Open Mawdu'at Advisory DB (data/advisories/MWD-*.toml)
    let adv_dir = workspace_root.join("data").join("advisories");
    println!("cargo:rerun-if-changed={}", adv_dir.display());
    let mut adv_files: Vec<PathBuf> = fs::read_dir(&adv_dir)
        .expect("read data/advisories")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("toml"))
        .collect();
    adv_files.sort();

    let mut advisories = Vec::new();
    let mut seen_ids = HashSet::new();
    let valid_verdicts = [
        "fabricated_mawdu",
        "baseless_la_asla",
        "misattributed",
        "viral_chain_hoax",
        "weak_with_authentic_alt",
    ];
    let valid_severities = ["high", "medium", "info"];

    for path in &adv_files {
        println!("cargo:rerun-if-changed={}", path.display());
        let text = fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("failed reading {}: {e}", path.display()));
        let adv: AdvisoryRaw = toml::from_str(&text)
            .unwrap_or_else(|e| panic!("invalid TOML in {}: {e}", path.display()));

        assert!(
            !adv.id.trim().is_empty(),
            "advisory id must not be empty in {}",
            path.display()
        );
        assert!(
            seen_ids.insert(adv.id.clone()),
            "duplicate advisory id {}",
            adv.id
        );
        assert!(
            valid_verdicts.contains(&adv.verdict.as_str()),
            "invalid verdict '{}' in {}",
            adv.verdict,
            adv.id
        );
        assert!(
            valid_severities.contains(&adv.severity.as_str()),
            "invalid severity '{}' in {}",
            adv.severity,
            adv.id
        );
        assert!(
            !adv.citations.is_empty(),
            "advisory {} must have at least one scholarly citation",
            adv.id
        );
        assert!(
            !adv.arabic_patterns.is_empty()
                || !adv.latin_patterns.is_empty()
                || !adv.keyword_groups.is_empty(),
            "advisory {} must have at least one detection pattern",
            adv.id
        );

        advisories.push(adv);
    }

    fs::write(
        out_dir.join("advisories.json"),
        serde_json::to_string(&advisories).expect("serialize advisories"),
    )
    .expect("write advisories.json");

    // 2. Validate & bundle Core Ma'thur Duas
    let mathur_path = workspace_root.join("data/mathur/core_duas.toml");
    println!("cargo:rerun-if-changed={}", mathur_path.display());
    let mathur_text = fs::read_to_string(&mathur_path).expect("read core_duas.toml");
    let mathur: MathurFile = toml::from_str(&mathur_text).expect("parse core_duas.toml");
    fs::write(
        out_dir.join("core_duas.json"),
        serde_json::to_string(&mathur.duas).expect("serialize core_duas"),
    )
    .expect("write core_duas.json");

    // 3. Validate & bundle Hadith Collection Bounds
    let coll_path = workspace_root.join("data/citations/hadith_collections.toml");
    println!("cargo:rerun-if-changed={}", coll_path.display());
    let coll_text = fs::read_to_string(&coll_path).expect("read hadith_collections.toml");
    let colls: CollectionsFile = toml::from_str(&coll_text).expect("parse hadith_collections.toml");
    fs::write(
        out_dir.join("hadith_collections.json"),
        serde_json::to_string(&colls.collections).expect("serialize hadith_collections"),
    )
    .expect("write hadith_collections.json");

    // 4. Copy Surah metadata
    let surah_path = workspace_root.join("data/quran/surah_meta.json");
    println!("cargo:rerun-if-changed={}", surah_path.display());
    let surah_text = fs::read_to_string(&surah_path).expect("read surah_meta.json");
    fs::write(out_dir.join("surah_meta.json"), surah_text).expect("write surah_meta.json");
}
