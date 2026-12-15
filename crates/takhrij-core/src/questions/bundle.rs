//! Verified, immutable V2 question bundle loader.
//!
//! Production binaries embed ONLY `crates/takhrij-core/assets/questions/`,
//! where unreviewed claims remain in `draft` status (`review_pending`).
//! Tests and the dev-only `acceptance_fixture` Cargo example can supply an
//! explicit bundle via `QuestionBundle::from_raw_files` (which verifies SHA-256
//! manifest integrity and produces a strictly distinct `bundle_sha256`).

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use super::Kind;
use super::contract::{AskError, Locale};
use super::strict_json::validate_no_duplicate_keys;
use super::v2_engine::{LexEntry, build_lexicon_from_pack};
use super::v2_ir::{
    ActionTarget, ActorKind, ByteSpan, ConditionKind, ExceptionKind, PolarityKind, QuantifierKind,
    RelationKind,
};
use crate::corpus::{QURAN_TSV_ZLIB, SAHIH_HADITH_ZLIB};
use crate::sha256::sha256_hex;

const PROD_MANIFEST: &[u8] = include_bytes!("../../assets/questions/manifest.json");
const PROD_BUNDLE: &[u8] = include_bytes!("../../assets/questions/bundle.json");
const PROD_EDITIONS: &[u8] = include_bytes!("../../assets/questions/editions.json");
const PROD_GRAPH: &[u8] = include_bytes!("../../assets/questions/graph.json");

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManifestFileEntry {
    pub bytes: usize,
    pub path: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BundleManifest {
    pub active_claim_counts: BTreeMap<String, usize>,
    pub bundle_kind: String,
    pub bundle_version: String,
    pub files: Vec<ManifestFileEntry>,
    pub locales: Vec<String>,
    pub rules_version: String,
    pub schema_version: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GraphTopicEntry {
    pub order: usize,
    pub topic_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GraphScopeEntry {
    pub claim_ids: Vec<String>,
    pub kinds: Vec<String>,
    pub order: usize,
    pub parent: String,
    pub sources: Vec<String>,
    pub topic_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GraphClaimEntry {
    pub claim_id: String,
    pub kind: Kind,
    pub order: usize,
    pub source_id: String,
    pub topic_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GraphEdgeEntry {
    pub from: String,
    pub order: usize,
    pub relation: String,
    pub to: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditionEntry {
    pub collection: String,
    pub column: usize,
    pub distribution_targets: Vec<String>,
    pub edition_id: String,
    pub kind: String,
    pub license: String,
    pub locale: String,
    pub numbering: String,
    pub packed_asset: String,
    pub packed_sha256: String,
    pub provider: String,
    pub raw_file: String,
    pub raw_sha256: String,
    pub rights_review: String,
    pub version: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrimaryArabicAnchor {
    pub anchor: String,
    pub edition_id: String,
    pub end_byte: usize,
    pub evidence_id: String,
    pub record_sha256: String,
    pub source_id: String,
    pub start_byte: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalizedTopicInfo {
    pub aliases: Vec<String>,
    pub example: String,
    pub label: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompiledLocalePack {
    pub approved_claims: BTreeMap<String, String>,
    pub draft_claim_ids: Vec<String>,
    pub topics: BTreeMap<String, LocalizedTopicInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TranslationLink {
    pub edition_id: String,
    pub end_byte: usize,
    pub locale: String,
    pub record_sha256: String,
    pub start_byte: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClaimSupportScope {
    pub allowed_actors: Vec<ActorKind>,
    pub allowed_conditions: Vec<ConditionKind>,
    pub allowed_edition_ids: Vec<String>,
    pub allowed_exceptions: Vec<ExceptionKind>,
    pub allowed_polarities: Vec<PolarityKind>,
    pub allowed_quantifiers: Vec<QuantifierKind>,
    pub allowed_relations: Vec<RelationKind>,
    pub allowed_targets: Vec<ActionTarget>,
    pub claim_id: String,
    pub companion_exception_ids: Vec<String>,
    pub kind: Kind,
    pub primary_arabic_edition_id: String,
    pub primary_arabic_record_sha256: String,
    pub primary_arabic_span: ByteSpan,
    pub rejected_request_kinds: Vec<String>,
    pub required_claim_ids: Vec<String>,
    pub review_locales: Vec<String>,
    pub scope_version: String,
    pub source_id: String,
    pub sub_scopes: Vec<String>,
    pub supported_source_collections: Vec<String>,
    pub topic_id: String,
    pub translation_links: Vec<TranslationLink>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawBundle {
    bundle_kind: String,
    claim_scopes: Vec<ClaimSupportScope>,
    claims: Vec<GraphClaimEntry>,
    edges: Vec<GraphEdgeEntry>,
    editions: Vec<EditionEntry>,
    locales: BTreeMap<String, CompiledLocalePack>,
    pilot_topics: Vec<String>,
    primary_arabic_evidence: BTreeMap<String, PrimaryArabicAnchor>,
    rules_version: String,
    schema_version: u8,
    scopes: Vec<GraphScopeEntry>,
    topics: Vec<GraphTopicEntry>,
}

/// Verified, immutable runtime snapshot of all V2 question graph, editions,
/// evidence anchors, and locale packs.
#[derive(Debug, Clone)]
pub struct QuestionBundle {
    pub bundle_sha256: String,
    pub bundle_kind: String,
    pub rules_version: String,
    pub manifest: BundleManifest,
    pub topics: Vec<GraphTopicEntry>,
    pub scopes: Vec<GraphScopeEntry>,
    pub claims: Vec<GraphClaimEntry>,
    pub claim_scopes: BTreeMap<String, ClaimSupportScope>,
    pub edges: Vec<GraphEdgeEntry>,
    pub editions: Vec<EditionEntry>,
    pub pilot_topics: Vec<String>,
    pub primary_arabic_evidence: BTreeMap<String, PrimaryArabicAnchor>,
    pub locales: BTreeMap<Locale, CompiledLocalePack>,
    pub lexicons: BTreeMap<Locale, Vec<LexEntry>>,
    pub lex_word_sets: BTreeMap<Locale, BTreeSet<String>>,
    // Fast deterministic lookup indexes derived authoritatively from graph edges (BTreeMap = deterministic order)
    pub valid_topic_ids: BTreeSet<String>,
    pub scope_by_id: BTreeMap<String, GraphScopeEntry>,
    pub scopes_by_parent: BTreeMap<String, Vec<String>>,
    pub claim_by_id: BTreeMap<String, GraphClaimEntry>,
    pub claims_by_topic: BTreeMap<String, Vec<String>>,
    pub allows_by_node: BTreeMap<String, Vec<String>>,
    pub supports_by_claim: BTreeMap<String, BTreeSet<String>>,
    pub requires_by_claim: BTreeMap<String, Vec<String>>,
    pub conflicts_by_claim: BTreeMap<String, Vec<String>>,
    pub exception_to_by_claim: BTreeMap<String, Vec<String>>,
}

impl QuestionBundle {
    /// Returns the shared embedded production bundle (verified once via manifest SHA-256).
    pub fn embedded_arc() -> Arc<Self> {
        static PROD: OnceLock<Arc<QuestionBundle>> = OnceLock::new();
        PROD.get_or_init(|| {
            Arc::new(
                Self::from_raw_files(PROD_MANIFEST, PROD_BUNDLE, PROD_EDITIONS, PROD_GRAPH)
                    .expect("embedded production question bundle must verify cleanly"),
            )
        })
        .clone()
    }

    /// Loads and cryptographically verifies a bundle from its 4 canonical JSON files.
    pub fn from_raw_files(
        manifest_bytes: &[u8],
        bundle_bytes: &[u8],
        editions_bytes: &[u8],
        graph_bytes: &[u8],
    ) -> Result<Self, AskError> {
        let manifest_str = std::str::from_utf8(manifest_bytes)
            .map_err(|e| AskError::CorruptBundle(format!("manifest non-UTF-8: {e}")))?;
        validate_no_duplicate_keys(manifest_str)
            .map_err(|e| AskError::CorruptBundle(format!("manifest duplicate/bad JSON: {e}")))?;
        let manifest: BundleManifest = serde_json::from_str(manifest_str)
            .map_err(|e| AskError::CorruptBundle(format!("manifest schema error: {e}")))?;

        if manifest.schema_version != 2 {
            return Err(AskError::CorruptBundle(
                "manifest schema_version != 2".into(),
            ));
        }

        // Verify manifest lists exact expected payload files sorted by UTF-8 byte order
        let expected_map: BTreeMap<&str, &[u8]> = BTreeMap::from([
            ("bundle.json", bundle_bytes),
            ("editions.json", editions_bytes),
            ("graph.json", graph_bytes),
        ]);
        if manifest.files.len() != expected_map.len() {
            return Err(AskError::CorruptBundle(
                "manifest file list count mismatch".into(),
            ));
        }
        let mut prev_path: Option<&str> = None;
        for entry in &manifest.files {
            if entry.path == "manifest.json" {
                return Err(AskError::CorruptBundle(
                    "manifest must not list itself".into(),
                ));
            }
            if let Some(prev) = prev_path {
                if prev.as_bytes() >= entry.path.as_bytes() {
                    return Err(AskError::CorruptBundle(
                        "manifest files not strictly sorted by UTF-8 byte order".into(),
                    ));
                }
            }
            prev_path = Some(&entry.path);
            let Some(&raw) = expected_map.get(entry.path.as_str()) else {
                return Err(AskError::CorruptBundle(format!(
                    "unexpected manifest file entry: {}",
                    entry.path
                )));
            };
            if raw.len() != entry.bytes {
                return Err(AskError::CorruptBundle(format!(
                    "byte length mismatch for {}",
                    entry.path
                )));
            }
            let actual_sha = sha256_hex(raw);
            if actual_sha != entry.sha256 {
                return Err(AskError::CorruptBundle(format!(
                    "SHA-256 mismatch for {}: expected {}, got {}",
                    entry.path, entry.sha256, actual_sha
                )));
            }
        }

        let bundle_sha256 = sha256_hex(manifest_bytes);

        let bundle_str = std::str::from_utf8(bundle_bytes)
            .map_err(|e| AskError::CorruptBundle(format!("bundle.json non-UTF-8: {e}")))?;
        validate_no_duplicate_keys(bundle_str)
            .map_err(|e| AskError::CorruptBundle(format!("bundle.json bad JSON: {e}")))?;
        let raw: RawBundle = serde_json::from_str(bundle_str)
            .map_err(|e| AskError::CorruptBundle(format!("bundle.json schema error: {e}")))?;

        let editions_str = std::str::from_utf8(editions_bytes)
            .map_err(|e| AskError::CorruptBundle(format!("editions.json non-UTF-8: {e}")))?;
        validate_no_duplicate_keys(editions_str)
            .map_err(|e| AskError::CorruptBundle(format!("editions.json bad JSON: {e}")))?;
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawEditionsFile {
            schema_version: u8,
            editions: Vec<EditionEntry>,
        }
        let editions_file: RawEditionsFile = serde_json::from_str(editions_str)
            .map_err(|e| AskError::CorruptBundle(format!("editions.json schema error: {e}")))?;
        if editions_file.schema_version != 2 || editions_file.editions != raw.editions {
            return Err(AskError::CorruptBundle(
                "editions.json does not match bundle.json editions".into(),
            ));
        }

        // Parse and cross-validate graph.json against bundle.json (never trust SHA-256 alone!)
        let graph_str = std::str::from_utf8(graph_bytes)
            .map_err(|e| AskError::CorruptBundle(format!("graph.json non-UTF-8: {e}")))?;
        validate_no_duplicate_keys(graph_str)
            .map_err(|e| AskError::CorruptBundle(format!("graph.json bad JSON: {e}")))?;
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct RawGraphFile {
            schema_version: u8,
            topics: Vec<GraphTopicEntry>,
            scopes: Vec<GraphScopeEntry>,
            claims: Vec<GraphClaimEntry>,
            claim_scopes: Vec<ClaimSupportScope>,
            edges: Vec<GraphEdgeEntry>,
            pilot_topics: Vec<String>,
        }
        let graph_file: RawGraphFile = serde_json::from_str(graph_str)
            .map_err(|e| AskError::CorruptBundle(format!("graph.json schema error: {e}")))?;
        if graph_file.schema_version != 2
            || graph_file.topics != raw.topics
            || graph_file.scopes != raw.scopes
            || graph_file.claims != raw.claims
            || graph_file.claim_scopes != raw.claim_scopes
            || graph_file.edges != raw.edges
            || graph_file.pilot_topics != raw.pilot_topics
        {
            return Err(AskError::CorruptBundle(
                "graph.json does not match bundle.json graph payload".into(),
            ));
        }

        if raw.schema_version != 2
            || raw.rules_version != manifest.rules_version
            || raw.bundle_kind != manifest.bundle_kind
            || !matches!(manifest.bundle_kind.as_str(), "production" | "dev_fixture")
        {
            return Err(AskError::CorruptBundle(
                "bundle metadata does not match manifest".into(),
            ));
        }

        let mut locales = BTreeMap::new();
        for (k, pack) in raw.locales {
            let Some(loc) = Locale::parse_strict(&k) else {
                return Err(AskError::CorruptBundle(format!(
                    "unsupported locale in bundle: {k}"
                )));
            };
            locales.insert(loc, pack);
        }
        for required in [Locale::Tr, Locale::En, Locale::Ar] {
            if !locales.contains_key(&required) {
                return Err(AskError::CorruptBundle(format!(
                    "missing locale pack: {}",
                    required.as_str()
                )));
            }
        }

        // Verify manifest.active_claim_counts matches actual compiled approved_claims per locale
        if manifest.active_claim_counts.len() != 3 {
            return Err(AskError::CorruptBundle(
                "manifest active_claim_counts must cover exact 3 locales".into(),
            ));
        }
        for required in [Locale::Tr, Locale::En, Locale::Ar] {
            let actual_cnt = locales[&required].approved_claims.len();
            if manifest.active_claim_counts.get(required.as_str()) != Some(&actual_cnt) {
                return Err(AskError::CorruptBundle(format!(
                    "manifest active_claim_counts mismatch for {}: manifest={:?}, actual={actual_cnt}",
                    required.as_str(),
                    manifest.active_claim_counts.get(required.as_str())
                )));
            }
        }

        let mut valid_topic_ids = BTreeSet::new();
        for t in &raw.topics {
            valid_topic_ids.insert(t.topic_id.clone());
        }
        let mut scope_by_id = BTreeMap::new();
        let mut scopes_by_parent: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for sc in &raw.scopes {
            if !valid_topic_ids.contains(&sc.parent) {
                return Err(AskError::CorruptBundle(format!(
                    "scope {} has unknown parent {}",
                    sc.topic_id, sc.parent
                )));
            }
            valid_topic_ids.insert(sc.topic_id.clone());
            scope_by_id.insert(sc.topic_id.clone(), sc.clone());
            scopes_by_parent
                .entry(sc.parent.clone())
                .or_default()
                .push(sc.topic_id.clone());
        }

        let mut claim_by_id = BTreeMap::new();
        let mut claims_by_topic: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for c in &raw.claims {
            claim_by_id.insert(c.claim_id.clone(), c.clone());
            claims_by_topic
                .entry(c.topic_id.clone())
                .or_default()
                .push(c.claim_id.clone());
        }

        // Validate mandatory canonical edition set, work/locale/kind/column/asset/raw_file,
        // pinned raw_sha256, actual embedded packed_sha256, rights_review, and distribution_targets
        // (1:1 parity with scripts/build_question_data.py::validate_editions).
        static EMBEDDED_QURAN_SHA: OnceLock<String> = OnceLock::new();
        static EMBEDDED_HADITH_SHA: OnceLock<String> = OnceLock::new();
        let quran_packed_sha = EMBEDDED_QURAN_SHA.get_or_init(|| sha256_hex(QURAN_TSV_ZLIB));
        let hadith_packed_sha = EMBEDDED_HADITH_SHA.get_or_init(|| sha256_hex(SAHIH_HADITH_ZLIB));

        let mut seen_edition_ids: BTreeSet<&str> = BTreeSet::new();
        let mut seen_edition_slots: BTreeSet<(&str, &str)> = BTreeSet::new();
        for ed in &raw.editions {
            if !seen_edition_ids.insert(ed.edition_id.as_str()) {
                return Err(AskError::CorruptBundle(format!(
                    "duplicate edition_id: {}",
                    ed.edition_id
                )));
            }
            let slot = (ed.collection.as_str(), ed.locale.as_str());
            if !seen_edition_slots.insert(slot) {
                return Err(AskError::CorruptBundle(format!(
                    "duplicate edition slot ({}, {})",
                    ed.collection, ed.locale
                )));
            }
            let expected = match slot {
                ("quran", "ar") => Some((
                    "quran.ar.tanzil.1.1",
                    "primary_arabic",
                    2usize,
                    "crates/takhrij-core/assets/quran.tsv.zlib",
                    quran_packed_sha.as_str(),
                    "data/quran/quran-uthmani.txt",
                    "bf4f57b968d03f4131c070b1e285da9be0e0a108a21c910e872801ca273312c8",
                )),
                ("quran", "en") => Some((
                    "quran.en.pickthall.1",
                    "translation",
                    3usize,
                    "crates/takhrij-core/assets/quran.tsv.zlib",
                    quran_packed_sha.as_str(),
                    "data/quran/en.pickthall.txt",
                    "4aabbfa9d96796f5a6b0217d2c39dce1a3084f772bf6f2650e37082a774e3cc7",
                )),
                ("quran", "tr") => Some((
                    "quran.tr.yazir.1",
                    "translation",
                    4usize,
                    "crates/takhrij-core/assets/quran.tsv.zlib",
                    quran_packed_sha.as_str(),
                    "data/quran/tr.yazir.txt",
                    "4c9a6bea6a1a093dde296c60fe22b7c5c06cdaedf808fb052c0589bd9910f926",
                )),
                ("bukhari", "ar") => Some((
                    "hadith.bukhari.ar.fawaz.1",
                    "primary_arabic",
                    3usize,
                    "crates/takhrij-core/assets/sahih_hadith.tsv.zlib",
                    hadith_packed_sha.as_str(),
                    "data/hadith/ara-bukhari.min.json",
                    "f887d8724f75fb6e1d5d29342a173af5346ad9b933173c85e6e3cb570063ea33",
                )),
                ("muslim", "ar") => Some((
                    "hadith.muslim.ar.fawaz.1",
                    "primary_arabic",
                    3usize,
                    "crates/takhrij-core/assets/sahih_hadith.tsv.zlib",
                    hadith_packed_sha.as_str(),
                    "data/hadith/ara-muslim.min.json",
                    "2cb296f3455ff8a3da9f6a0ca3de75da675788b2fb446ad316df297838e48217",
                )),
                ("nawawi40", "ar") => Some((
                    "hadith.nawawi40.ar.fawaz.1",
                    "primary_arabic",
                    3usize,
                    "crates/takhrij-core/assets/sahih_hadith.tsv.zlib",
                    hadith_packed_sha.as_str(),
                    "data/hadith/ara-nawawi.min.json",
                    "862c35fbc6af4bc8c1e50e776d37b67a7f6720ee540b30d2747987ec22047b6b",
                )),
                _ => None,
            };
            let Some((
                exp_eid,
                exp_kind,
                exp_col,
                exp_packed,
                exp_packed_sha,
                exp_raw,
                exp_raw_sha,
            )) = expected
            else {
                return Err(AskError::CorruptBundle(format!(
                    "unsupported edition ({}, {}) for {}",
                    ed.collection, ed.locale, ed.edition_id
                )));
            };
            if ed.edition_id != exp_eid {
                return Err(AskError::CorruptBundle(format!(
                    "edition {} canonical edition_id mismatch for ({}, {}): expected {exp_eid}",
                    ed.edition_id, ed.collection, ed.locale
                )));
            }
            if ed.kind != exp_kind
                || ed.column != exp_col
                || ed.packed_asset != exp_packed
                || ed.raw_file != exp_raw
            {
                return Err(AskError::CorruptBundle(format!(
                    "edition {} layout mismatch (kind={}, col={}, asset={}, raw={})",
                    ed.edition_id, ed.kind, ed.column, ed.packed_asset, ed.raw_file
                )));
            }
            if ed.packed_sha256 != exp_packed_sha {
                return Err(AskError::CorruptBundle(format!(
                    "edition {} packed_sha256 mismatch: expected {exp_packed_sha}, got {}",
                    ed.edition_id, ed.packed_sha256
                )));
            }
            if ed.raw_sha256 != exp_raw_sha {
                return Err(AskError::CorruptBundle(format!(
                    "edition {} raw_sha256 mismatch: expected {exp_raw_sha}, got {}",
                    ed.edition_id, ed.raw_sha256
                )));
            }
            if !matches!(
                ed.rights_review.as_str(),
                "APPROVED_VERBATIM_CC_BY_3_0"
                    | "APPROVED_PUBLIC_DOMAIN"
                    | "PENDING_COMMERCIAL_CLEARANCE"
            ) {
                return Err(AskError::CorruptBundle(format!(
                    "edition {} disallowed rights_review: {}",
                    ed.edition_id, ed.rights_review
                )));
            }
            if ed.kind == "primary_arabic" && !ed.rights_review.starts_with("APPROVED_") {
                return Err(AskError::CorruptBundle(format!(
                    "primary_arabic edition {} must have APPROVED_* rights_review, got {}",
                    ed.edition_id, ed.rights_review
                )));
            }
            let targets: BTreeSet<&str> =
                ed.distribution_targets.iter().map(String::as_str).collect();
            if targets.is_empty()
                || !targets
                    .iter()
                    .all(|t| matches!(*t, "cli" | "mcp" | "wasm" | "offline-html" | "extension"))
                || !["cli", "mcp", "wasm", "offline-html"]
                    .iter()
                    .all(|req_t| targets.contains(req_t))
            {
                return Err(AskError::CorruptBundle(format!(
                    "edition {} invalid or incomplete distribution_targets: {:?}",
                    ed.edition_id, ed.distribution_targets
                )));
            }
        }
        const REQUIRED_EDITION_SLOTS: &[(&str, &str)] = &[
            ("quran", "ar"),
            ("quran", "en"),
            ("quran", "tr"),
            ("bukhari", "ar"),
            ("muslim", "ar"),
            ("nawawi40", "ar"),
        ];
        for &(req_coll, req_loc) in REQUIRED_EDITION_SLOTS {
            if !seen_edition_slots.contains(&(req_coll, req_loc)) {
                return Err(AskError::CorruptBundle(format!(
                    "editions.json missing mandatory canonical edition ({req_coll}, {req_loc})"
                )));
            }
        }

        let mut primary_ev_owner: BTreeMap<&str, &str> = BTreeMap::new();
        for (cid, anchor) in &raw.primary_arabic_evidence {
            primary_ev_owner.insert(anchor.evidence_id.as_str(), cid.as_str());
        }

        // Authoritative edge indexing & integrity enforcement (`P0-3`)
        let mut seen_edges: BTreeSet<(&str, &str, &str)> = BTreeSet::new();
        let mut parent_by_scope: BTreeMap<String, String> = BTreeMap::new();
        let mut allows_by_node: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut supports_by_claim: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut requires_by_claim: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut conflicts_by_claim: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut exception_to_by_claim: BTreeMap<String, Vec<String>> = BTreeMap::new();

        for e in &raw.edges {
            if !seen_edges.insert((e.relation.as_str(), e.from.as_str(), e.to.as_str())) {
                return Err(AskError::CorruptBundle(format!(
                    "duplicate graph edge: {} {} -> {}",
                    e.relation, e.from, e.to
                )));
            }
            match e.relation.as_str() {
                "parent" => {
                    if !scope_by_id.contains_key(&e.from) || !valid_topic_ids.contains(&e.to) {
                        return Err(AskError::CorruptBundle(format!(
                            "invalid parent edge {} -> {}",
                            e.from, e.to
                        )));
                    }
                    if parent_by_scope
                        .insert(e.from.clone(), e.to.clone())
                        .is_some()
                    {
                        return Err(AskError::CorruptBundle(format!(
                            "scope {} has multiple parent edges",
                            e.from
                        )));
                    }
                }
                "allows" => {
                    let Some(target_claim) = claim_by_id.get(&e.to) else {
                        return Err(AskError::CorruptBundle(format!(
                            "invalid allows edge {} -> {}",
                            e.from, e.to
                        )));
                    };
                    if let Some(sc) = scope_by_id.get(&e.from) {
                        if sc.parent != target_claim.topic_id
                            || !sc.claim_ids.iter().any(|c| c == &e.to)
                        {
                            return Err(AskError::CorruptBundle(format!(
                                "unrelated scope allows edge {} -> {}",
                                e.from, e.to
                            )));
                        }
                    } else if valid_topic_ids.contains(&e.from) {
                        if target_claim.topic_id != e.from {
                            return Err(AskError::CorruptBundle(format!(
                                "unrelated topic allows edge {} -> {} (belongs to {})",
                                e.from, e.to, target_claim.topic_id
                            )));
                        }
                    } else {
                        return Err(AskError::CorruptBundle(format!(
                            "invalid allows edge {} -> {}",
                            e.from, e.to
                        )));
                    }
                    allows_by_node
                        .entry(e.from.clone())
                        .or_default()
                        .push(e.to.clone());
                }
                "supports" => {
                    if !claim_by_id.contains_key(&e.to) {
                        return Err(AskError::CorruptBundle(format!(
                            "invalid supports edge {} -> {}",
                            e.from, e.to
                        )));
                    }
                    let Some(&owner_cid) = primary_ev_owner.get(e.from.as_str()) else {
                        return Err(AskError::CorruptBundle(format!(
                            "supports edge {} -> {} references unknown evidence record",
                            e.from, e.to
                        )));
                    };
                    if owner_cid != e.to {
                        return Err(AskError::CorruptBundle(format!(
                            "unrelated supports edge {} (owner={owner_cid}) -> {}",
                            e.from, e.to
                        )));
                    }
                    supports_by_claim
                        .entry(e.to.clone())
                        .or_default()
                        .insert(e.from.clone());
                }
                "requires" => {
                    if !claim_by_id.contains_key(&e.from)
                        || !claim_by_id.contains_key(&e.to)
                        || e.from == e.to
                    {
                        return Err(AskError::CorruptBundle(format!(
                            "invalid requires edge {} -> {}",
                            e.from, e.to
                        )));
                    }
                    requires_by_claim
                        .entry(e.from.clone())
                        .or_default()
                        .push(e.to.clone());
                }
                "exception_to" => {
                    let Some(src_claim) = claim_by_id.get(&e.from) else {
                        return Err(AskError::CorruptBundle(format!(
                            "invalid exception_to source {}",
                            e.from
                        )));
                    };
                    let Some(dst_claim) = claim_by_id.get(&e.to) else {
                        return Err(AskError::CorruptBundle(format!(
                            "invalid exception_to target {}",
                            e.to
                        )));
                    };
                    let src_fam = src_claim
                        .topic_id
                        .split('.')
                        .next()
                        .unwrap_or(&src_claim.topic_id);
                    let dst_fam = dst_claim
                        .topic_id
                        .split('.')
                        .next()
                        .unwrap_or(&dst_claim.topic_id);
                    if e.from == e.to
                        || src_claim.kind != Kind::Exception
                        || !matches!(dst_claim.kind, Kind::Duty | Kind::Prohibition)
                        || src_fam != dst_fam
                    {
                        return Err(AskError::CorruptBundle(format!(
                            "invalid or cross-topic exception_to edge {} -> {}",
                            e.from, e.to
                        )));
                    }
                    exception_to_by_claim
                        .entry(e.from.clone())
                        .or_default()
                        .push(e.to.clone());
                }
                "conflicts_with" => {
                    if !claim_by_id.contains_key(&e.from)
                        || !claim_by_id.contains_key(&e.to)
                        || e.from >= e.to
                    {
                        return Err(AskError::CorruptBundle(format!(
                            "invalid conflicts_with edge {} -> {}",
                            e.from, e.to
                        )));
                    }
                    conflicts_by_claim
                        .entry(e.from.clone())
                        .or_default()
                        .push(e.to.clone());
                    conflicts_by_claim
                        .entry(e.to.clone())
                        .or_default()
                        .push(e.from.clone());
                }
                other => {
                    return Err(AskError::CorruptBundle(format!(
                        "unknown edge relation: {other}"
                    )));
                }
            }
        }

        // Enforce cycle-free `requires` graph & no `requires`+`conflicts_with` contradiction
        for (frm, reqs) in &requires_by_claim {
            if let Some(confs) = conflicts_by_claim.get(frm) {
                if reqs.iter().any(|r| confs.contains(r)) {
                    return Err(AskError::CorruptBundle(format!(
                        "claim {frm} both requires and conflicts_with the same claim"
                    )));
                }
            }
        }
        {
            let mut visiting: BTreeSet<&str> = BTreeSet::new();
            let mut visited: BTreeSet<&str> = BTreeSet::new();
            fn dfs<'a>(
                node: &'a str,
                adj: &'a BTreeMap<String, Vec<String>>,
                visiting: &mut BTreeSet<&'a str>,
                visited: &mut BTreeSet<&'a str>,
            ) -> Result<(), AskError> {
                if visiting.contains(node) {
                    return Err(AskError::CorruptBundle(format!(
                        "cycle in requires graph at {node}"
                    )));
                }
                if visited.contains(node) {
                    return Ok(());
                }
                visiting.insert(node);
                if let Some(nexts) = adj.get(node) {
                    for nxt in nexts {
                        dfs(nxt.as_str(), adj, visiting, visited)?;
                    }
                }
                visiting.remove(node);
                visited.insert(node);
                Ok(())
            }
            for node in requires_by_claim.keys() {
                dfs(
                    node.as_str(),
                    &requires_by_claim,
                    &mut visiting,
                    &mut visited,
                )?;
            }
        }

        // Enforce mandatory `parent` and `allows` edges for every scope
        for sc in &raw.scopes {
            if parent_by_scope.get(&sc.topic_id) != Some(&sc.parent) {
                return Err(AskError::CorruptBundle(format!(
                    "scope {} missing authoritative parent edge -> {}",
                    sc.topic_id, sc.parent
                )));
            }
            let expected: BTreeSet<&str> = sc.claim_ids.iter().map(String::as_str).collect();
            let actual: BTreeSet<&str> = allows_by_node
                .get(&sc.topic_id)
                .map(|v| v.iter().map(String::as_str).collect())
                .unwrap_or_default();
            if actual != expected {
                return Err(AskError::CorruptBundle(format!(
                    "scope {} allows edges do not match scope.claim_ids",
                    sc.topic_id
                )));
            }
        }

        // Enforce mandatory `allows` edge for every claim, and `supports` edge for every primary Arabic anchor & approved claim
        for c in &raw.claims {
            let topic_allowed = allows_by_node
                .get(&c.topic_id)
                .is_some_and(|v| v.iter().any(|cid| cid == &c.claim_id));
            if !topic_allowed {
                return Err(AskError::CorruptBundle(format!(
                    "claim {} missing authoritative allows edge from topic {}",
                    c.claim_id, c.topic_id
                )));
            }
            if let Some(ar_anchor) = raw.primary_arabic_evidence.get(&c.claim_id) {
                let supported = supports_by_claim
                    .get(&c.claim_id)
                    .is_some_and(|evs| evs.contains(&ar_anchor.evidence_id));
                if !supported {
                    return Err(AskError::CorruptBundle(format!(
                        "claim {} missing authoritative supports edge from {}",
                        c.claim_id, ar_anchor.evidence_id
                    )));
                }
            }
            if c.kind == Kind::Exception {
                let has_sibling_rule = claims_by_topic.get(&c.topic_id).is_some_and(|cids| {
                    cids.iter().any(|sib| {
                        claim_by_id
                            .get(sib)
                            .is_some_and(|sc| matches!(sc.kind, Kind::Duty | Kind::Prohibition))
                    })
                });
                if has_sibling_rule
                    && exception_to_by_claim
                        .get(&c.claim_id)
                        .is_none_or(Vec::is_empty)
                {
                    return Err(AskError::CorruptBundle(format!(
                        "exception claim {} missing mandatory exception_to edge",
                        c.claim_id
                    )));
                }
            }
        }
        for (loc, pack) in &locales {
            for cid in pack.approved_claims.keys() {
                let Some(c) = claim_by_id.get(cid) else {
                    return Err(AskError::CorruptBundle(format!(
                        "approved claim {cid} ({}) not in graph.claims",
                        loc.as_str()
                    )));
                };
                let Some(ar_anchor) = raw.primary_arabic_evidence.get(cid) else {
                    return Err(AskError::CorruptBundle(format!(
                        "approved claim {cid} ({}) missing primary_arabic_evidence",
                        loc.as_str()
                    )));
                };
                if ar_anchor.source_id != c.source_id {
                    return Err(AskError::CorruptBundle(format!(
                        "approved claim {cid} source_id mismatch vs primary_arabic_evidence"
                    )));
                }
                let supported = supports_by_claim
                    .get(cid)
                    .is_some_and(|evs| evs.contains(&ar_anchor.evidence_id));
                if !supported {
                    return Err(AskError::CorruptBundle(format!(
                        "approved claim {cid} missing supports edge from {}",
                        ar_anchor.evidence_id
                    )));
                }
            }
        }

        let valid_edition_ids: BTreeSet<&str> =
            raw.editions.iter().map(|e| e.edition_id.as_str()).collect();
        let pilot_topic_set: BTreeSet<&str> = raw.pilot_topics.iter().map(String::as_str).collect();
        let mut claim_scopes = BTreeMap::new();
        let mut prev_scope_cid = String::new();
        for cs in raw.claim_scopes {
            if cs.claim_id <= prev_scope_cid {
                return Err(AskError::CorruptBundle(format!(
                    "claim_scopes must be strictly sorted with unique claim_id ({})",
                    cs.claim_id
                )));
            }
            prev_scope_cid = cs.claim_id.clone();
            let Some(claim) = claim_by_id.get(&cs.claim_id) else {
                return Err(AskError::CorruptBundle(format!(
                    "claim_scope references unknown claim_id {}",
                    cs.claim_id
                )));
            };
            if cs.topic_id != claim.topic_id
                || cs.kind != claim.kind
                || cs.source_id != claim.source_id
                || cs.scope_version != raw.rules_version
            {
                return Err(AskError::CorruptBundle(format!(
                    "claim_scope {} field mismatch vs graph claim or rules_version",
                    cs.claim_id
                )));
            }
            let Some(ar_anchor) = raw.primary_arabic_evidence.get(&cs.claim_id) else {
                return Err(AskError::CorruptBundle(format!(
                    "claim_scope {} missing primary_arabic_evidence",
                    cs.claim_id
                )));
            };
            if cs.primary_arabic_edition_id != ar_anchor.edition_id
                || cs.primary_arabic_record_sha256 != ar_anchor.record_sha256
                || cs.primary_arabic_span.start_byte != ar_anchor.start_byte
                || cs.primary_arabic_span.end_byte != ar_anchor.end_byte
            {
                return Err(AskError::CorruptBundle(format!(
                    "claim_scope {} primary_arabic span/edition/sha mismatch",
                    cs.claim_id
                )));
            }
            if cs.allowed_edition_ids.is_empty()
                || !cs
                    .allowed_edition_ids
                    .iter()
                    .any(|e| e == &cs.primary_arabic_edition_id)
                || cs
                    .allowed_edition_ids
                    .iter()
                    .any(|e| !valid_edition_ids.contains(e.as_str()))
            {
                return Err(AskError::CorruptBundle(format!(
                    "claim_scope {} invalid allowed_edition_ids",
                    cs.claim_id
                )));
            }
            if !cs.required_claim_ids.iter().any(|r| r == &cs.claim_id)
                || cs
                    .required_claim_ids
                    .iter()
                    .any(|r| !claim_by_id.contains_key(r))
            {
                return Err(AskError::CorruptBundle(format!(
                    "claim_scope {} invalid required_claim_ids",
                    cs.claim_id
                )));
            }
            for ce in &cs.companion_exception_ids {
                let Some(ex_c) = claim_by_id.get(ce) else {
                    return Err(AskError::CorruptBundle(format!(
                        "claim_scope {} unknown companion_exception_id {ce}",
                        cs.claim_id
                    )));
                };
                if ex_c.kind != Kind::Exception {
                    return Err(AskError::CorruptBundle(format!(
                        "claim_scope {} companion_exception_id {ce} is not Kind::Exception",
                        cs.claim_id
                    )));
                }
            }
            if cs.allowed_relations.is_empty() || cs.allowed_targets.is_empty() {
                return Err(AskError::CorruptBundle(format!(
                    "claim_scope {} empty allowed_relations or allowed_targets",
                    cs.claim_id
                )));
            }
            if cs.allowed_actors.iter().any(|a| {
                matches!(
                    a,
                    ActorKind::Speaker | ActorKind::InterrogativeWho | ActorKind::Unresolved
                )
            }) || cs.allowed_quantifiers.iter().any(|q| {
                matches!(
                    q,
                    QuantifierKind::UnconditionalUniversal
                        | QuantifierKind::Interrogative
                        | QuantifierKind::Unresolved
                )
            }) || cs.allowed_conditions.iter().any(|c| {
                matches!(
                    c,
                    ConditionKind::UnderAllCircumstances | ConditionKind::Unresolved
                )
            }) || cs
                .allowed_exceptions
                .iter()
                .any(|e| matches!(e, ExceptionKind::Unresolved))
            {
                return Err(AskError::CorruptBundle(format!(
                    "claim_scope {} contains forbidden unrestricted role/quantifier/condition",
                    cs.claim_id
                )));
            }
            if !cs.allowed_targets.iter().all(|t| {
                matches!(
                    t,
                    ActionTarget::BaseTopicAction { .. } | ActionTarget::JointTopicActions { .. }
                )
            }) {
                return Err(AskError::CorruptBundle(format!(
                    "claim_scope {} contains unsupported target variant",
                    cs.claim_id
                )));
            }
            for must_reject in ["personal_ruling", "meta_speech_act", "nominalized_ruling"] {
                if !cs.rejected_request_kinds.iter().any(|r| r == must_reject) {
                    return Err(AskError::CorruptBundle(format!(
                        "claim_scope {} must reject {must_reject}",
                        cs.claim_id
                    )));
                }
            }
            claim_scopes.insert(cs.claim_id.clone(), cs);
        }
        for c in &raw.claims {
            if pilot_topic_set.contains(c.topic_id.as_str())
                && !claim_scopes.contains_key(&c.claim_id)
            {
                return Err(AskError::CorruptBundle(format!(
                    "pilot claim {} missing ClaimSupportScope",
                    c.claim_id
                )));
            }
        }

        let mut lexicons = BTreeMap::new();
        let mut lex_word_sets = BTreeMap::new();
        for (&loc, pack) in &locales {
            let entries = build_lexicon_from_pack(pack, loc);
            lex_word_sets.insert(loc, super::v2_morphology::build_lex_word_set(loc, &entries));
            lexicons.insert(loc, entries);
        }

        Ok(Self {
            bundle_sha256,
            bundle_kind: raw.bundle_kind,
            rules_version: raw.rules_version,
            manifest,
            topics: raw.topics,
            scopes: raw.scopes,
            claims: raw.claims,
            claim_scopes,
            edges: raw.edges,
            editions: raw.editions,
            pilot_topics: raw.pilot_topics,
            primary_arabic_evidence: raw.primary_arabic_evidence,
            locales,
            lexicons,
            lex_word_sets,
            valid_topic_ids,
            scope_by_id,
            scopes_by_parent,
            claim_by_id,
            claims_by_topic,
            allows_by_node,
            supports_by_claim,
            requires_by_claim,
            conflicts_by_claim,
            exception_to_by_claim,
        })
    }

    pub fn is_known_topic(&self, id: &str) -> bool {
        self.valid_topic_ids.contains(id)
    }

    pub fn topic_label(&self, id: &str, locale: Locale) -> Option<&str> {
        self.locales
            .get(&locale)
            .and_then(|pack| pack.topics.get(id))
            .map(|t| t.label.as_str())
    }

    pub fn topic_example(&self, id: &str, locale: Locale) -> Option<&str> {
        self.locales
            .get(&locale)
            .and_then(|pack| pack.topics.get(id))
            .map(|t| t.example.as_str())
    }

    /// Resolves the canonical `edition_id` for `(collection, locale)` strictly from the loaded
    /// bundle's validated `editions` catalog (never fabricating hardcoded edition IDs).
    pub fn edition_id_for(&self, collection: &str, locale: &str) -> Option<&str> {
        self.editions
            .iter()
            .find(|e| e.collection == collection && e.locale == locale)
            .map(|e| e.edition_id.as_str())
    }

    /// Authoritatively derives allowed claims from graph `allows` edges (`P0-3`).
    pub fn allowed_claims(&self, topic_or_scope: &str) -> Vec<&GraphClaimEntry> {
        self.allows_by_node
            .get(topic_or_scope)
            .map(|cids| {
                cids.iter()
                    .filter_map(|cid| self.claim_by_id.get(cid))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn has_support_edge(&self, claim_id: &str, evidence_id: &str) -> bool {
        self.supports_by_claim
            .get(claim_id)
            .is_some_and(|evs| evs.contains(evidence_id))
    }

    pub fn approved_claim_text(&self, claim_id: &str, locale: Locale) -> Option<&str> {
        self.locales
            .get(&locale)
            .and_then(|pack| pack.approved_claims.get(claim_id))
            .map(String::as_str)
    }

    pub fn lex_word_set_for(&self, locale: Locale) -> &BTreeSet<String> {
        static EMPTY: OnceLock<BTreeSet<String>> = OnceLock::new();
        self.lex_word_sets
            .get(&locale)
            .unwrap_or_else(|| EMPTY.get_or_init(BTreeSet::new))
    }
}
