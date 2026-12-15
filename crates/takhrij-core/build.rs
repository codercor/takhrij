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
struct MathurDuaRaw {
    id: String,
    title_en: String,
    title_tr: String,
    kind: String,
    #[serde(default)]
    quran_ref: Option<String>,
    #[serde(default)]
    arabic: String,
    source: String,
    grade: String,
    #[serde(default)]
    occasion: Vec<String>,
    #[serde(default)]
    transliterations: Vec<String>,
    #[serde(default)]
    titles: Vec<String>,
    meaning_tr: String,
    meaning_en: String,
}

#[derive(Debug, Deserialize, Serialize)]
struct MathurFile {
    duas: Vec<MathurDuaRaw>,
}

#[derive(Debug, Deserialize, Serialize)]
struct HadithCollectionRaw {
    id: String,
    name: String,
    name_ar: String,
    name_tr: String,
    author: String,
    soft_max: u32,
    hard_max: u32,
    books: u32,
    aliases: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize)]
struct CollectionsFile {
    collections: Vec<HadithCollectionRaw>,
}

#[derive(Debug, Deserialize, Serialize)]
struct SurahMetaRaw {
    index: u16,
    ayas: u16,
    name_ar: String,
    name_en: String,
    meaning_en: String,
    name_tr: String,
    revelation: String,
    aliases: Vec<String>,
}

fn validate_advisories(advisories: &[AdvisoryRaw]) {
    let mut seen_ids = HashSet::new();
    let valid_verdicts = [
        "fabricated_mawdu",
        "baseless_la_asla",
        "misattributed",
        "viral_chain_hoax",
        "weak_with_authentic_alt",
    ];
    let valid_severities = ["high", "medium", "info"];
    assert!(!advisories.is_empty(), "advisories list must not be empty");
    for adv in advisories {
        assert!(!adv.id.trim().is_empty(), "advisory id must not be empty");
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
    }
}

fn validate_duas(duas: &[MathurDuaRaw]) {
    let mut seen_ids = HashSet::new();
    assert!(!duas.is_empty(), "core_duas must not be empty");
    for d in duas {
        assert!(!d.id.trim().is_empty(), "dua id must not be empty");
        assert!(seen_ids.insert(d.id.clone()), "duplicate dua id {}", d.id);
        assert!(
            matches!(d.kind.as_str(), "quranic" | "prophetic"),
            "invalid dua kind '{}' in {}",
            d.kind,
            d.id
        );
        assert!(
            !d.arabic.trim().is_empty() || d.quran_ref.is_some(),
            "dua {} must specify arabic text or quran_ref",
            d.id
        );
    }
}

fn validate_collections(colls: &[HadithCollectionRaw]) {
    let mut seen_ids = HashSet::new();
    assert!(!colls.is_empty(), "hadith_collections must not be empty");
    for c in colls {
        assert!(!c.id.trim().is_empty(), "collection id must not be empty");
        assert!(
            seen_ids.insert(c.id.clone()),
            "duplicate collection id {}",
            c.id
        );
        assert!(
            c.soft_max > 0 && c.soft_max <= c.hard_max,
            "invalid bounds for {}: soft_max={} > hard_max={}",
            c.id,
            c.soft_max,
            c.hard_max
        );
        assert!(!c.aliases.is_empty(), "collection {} needs aliases", c.id);
    }
}

fn validate_surahs(surahs: &[SurahMetaRaw]) {
    assert_eq!(surahs.len(), 114, "surah_meta must contain 114 surahs");
    for (i, s) in surahs.iter().enumerate() {
        assert_eq!(s.index as usize, i + 1, "surah index mismatch at {i}");
        assert!(s.ayas > 0, "surah {} ayas must be > 0", s.index);
    }
}

fn validate_embedded_question_bundle(assets_dir: &Path) {
    let q_dir = assets_dir.join("questions");
    let manifest_path = q_dir.join("manifest.json");
    println!("cargo:rerun-if-changed={}", manifest_path.display());
    let manifest_raw =
        fs::read_to_string(&manifest_path).expect("read bundled assets/questions/manifest.json");
    let manifest: serde_json::Value =
        serde_json::from_str(&manifest_raw).expect("valid assets/questions/manifest.json");
    assert_eq!(
        manifest.get("schema_version").and_then(|v| v.as_u64()),
        Some(2),
        "questions manifest schema_version must be 2"
    );
    assert_eq!(
        manifest.get("bundle_kind").and_then(|v| v.as_str()),
        Some("production"),
        "embedded crates/takhrij-core/assets/questions MUST be production bundle, never dev_fixture!"
    );
    for fname in ["bundle.json", "editions.json", "graph.json"] {
        let p = q_dir.join(fname);
        println!("cargo:rerun-if-changed={}", p.display());
        let raw = fs::read_to_string(&p)
            .unwrap_or_else(|e| panic!("failed reading {}: {e}", p.display()));
        let _: serde_json::Value = serde_json::from_str(&raw)
            .unwrap_or_else(|e| panic!("invalid JSON in {}: {e}", p.display()));
    }
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let assets_dir = manifest_dir.join("assets");

    // Always validate embedded production V2 question bundle (works standalone in crates.io tarballs)
    validate_embedded_question_bundle(&assets_dir);

    let workspace_data = manifest_dir
        .parent()
        .and_then(Path::parent)
        .map(|root| root.join("data"));
    let has_workspace_data = workspace_data.as_ref().is_some_and(|d| {
        d.join("advisories").is_dir() && d.join("mathur/core_duas.toml").is_file()
    });

    if !has_workspace_data {
        // Standalone crate build (e.g. crates.io tarball): parse, validate, and copy bundled JSON.
        let adv_src = assets_dir.join("advisories.json");
        println!("cargo:rerun-if-changed={}", adv_src.display());
        let adv_text = fs::read_to_string(&adv_src).expect("read bundled advisories.json");
        let advs: Vec<AdvisoryRaw> =
            serde_json::from_str(&adv_text).expect("valid bundled advisories.json");
        validate_advisories(&advs);
        fs::write(out_dir.join("advisories.json"), adv_text).expect("write advisories.json");

        let duas_src = assets_dir.join("core_duas.json");
        println!("cargo:rerun-if-changed={}", duas_src.display());
        let duas_text = fs::read_to_string(&duas_src).expect("read bundled core_duas.json");
        let duas: Vec<MathurDuaRaw> =
            serde_json::from_str(&duas_text).expect("valid bundled core_duas.json");
        validate_duas(&duas);
        fs::write(out_dir.join("core_duas.json"), duas_text).expect("write core_duas.json");

        let colls_src = assets_dir.join("hadith_collections.json");
        println!("cargo:rerun-if-changed={}", colls_src.display());
        let colls_text =
            fs::read_to_string(&colls_src).expect("read bundled hadith_collections.json");
        let colls: Vec<HadithCollectionRaw> =
            serde_json::from_str(&colls_text).expect("valid bundled hadith_collections.json");
        validate_collections(&colls);
        fs::write(out_dir.join("hadith_collections.json"), colls_text)
            .expect("write hadith_collections.json");

        let surah_src = assets_dir.join("surah_meta.json");
        println!("cargo:rerun-if-changed={}", surah_src.display());
        let surah_text = fs::read_to_string(&surah_src).expect("read bundled surah_meta.json");
        let surahs: Vec<SurahMetaRaw> =
            serde_json::from_str(&surah_text).expect("valid bundled surah_meta.json");
        validate_surahs(&surahs);
        fs::write(out_dir.join("surah_meta.json"), surah_text).expect("write surah_meta.json");
        return;
    }

    let data_dir = workspace_data.expect("workspace data dir");

    // 1. Validate & bundle Open Mawdu'at Advisory DB (data/advisories/MWD-*.toml)
    let adv_dir = data_dir.join("advisories");
    println!("cargo:rerun-if-changed={}", adv_dir.display());
    let mut adv_files: Vec<PathBuf> = fs::read_dir(&adv_dir)
        .expect("read data/advisories")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("toml"))
        .collect();
    adv_files.sort();

    let mut advisories = Vec::new();
    for path in &adv_files {
        println!("cargo:rerun-if-changed={}", path.display());
        let text = fs::read_to_string(path)
            .unwrap_or_else(|e| panic!("failed reading {}: {e}", path.display()));
        let adv: AdvisoryRaw = toml::from_str(&text)
            .unwrap_or_else(|e| panic!("invalid TOML in {}: {e}", path.display()));
        advisories.push(adv);
    }
    validate_advisories(&advisories);
    fs::write(
        out_dir.join("advisories.json"),
        serde_json::to_string(&advisories).expect("serialize advisories"),
    )
    .expect("write advisories.json");

    // 2. Validate & bundle Core Ma'thur Duas
    let mathur_path = data_dir.join("mathur/core_duas.toml");
    println!("cargo:rerun-if-changed={}", mathur_path.display());
    let mathur_text = fs::read_to_string(&mathur_path).expect("read core_duas.toml");
    let mathur: MathurFile = toml::from_str(&mathur_text).expect("parse core_duas.toml");
    validate_duas(&mathur.duas);
    fs::write(
        out_dir.join("core_duas.json"),
        serde_json::to_string(&mathur.duas).expect("serialize core_duas"),
    )
    .expect("write core_duas.json");

    // 3. Validate & bundle Hadith Collection Bounds
    let coll_path = data_dir.join("citations/hadith_collections.toml");
    println!("cargo:rerun-if-changed={}", coll_path.display());
    let coll_text = fs::read_to_string(&coll_path).expect("read hadith_collections.toml");
    let colls: CollectionsFile = toml::from_str(&coll_text).expect("parse hadith_collections.toml");
    validate_collections(&colls.collections);
    fs::write(
        out_dir.join("hadith_collections.json"),
        serde_json::to_string(&colls.collections).expect("serialize hadith_collections"),
    )
    .expect("write hadith_collections.json");

    // 4. Validate & copy Surah metadata
    let surah_path = data_dir.join("quran/surah_meta.json");
    println!("cargo:rerun-if-changed={}", surah_path.display());
    let surah_text = fs::read_to_string(&surah_path).expect("read surah_meta.json");
    let surahs: Vec<SurahMetaRaw> =
        serde_json::from_str(&surah_text).expect("parse surah_meta.json");
    validate_surahs(&surahs);
    fs::write(out_dir.join("surah_meta.json"), surah_text).expect("write surah_meta.json");
}
