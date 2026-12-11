use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverallVerdict {
    /// Verified verbatim Quranic verse or authentic Ma'thur prophetic dua
    Verified,
    /// Contains corrupted/spliced scripture, fabricated citation, or known Mawdu'/hoax
    Flagged,
    /// Contains a weak wording (with authentic alternative) or minor edition warning
    Caution,
    /// Unattributed personal prayer or general text — no fabrication detected
    PersonalOrUnattributed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
    Info,
    Verified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING-KEBAB-CASE")]
pub enum DiagnosticCode {
    QurExact,
    QurCorrupt,
    QurSpliced,
    QurInvalidRef,
    QurRefMismatch,
    DuaVerified,
    HadVerified,
    HadFakeRef,
    HadEditionWarn,
    HadRefValid,
    MwdFabricated,
    MwdBaseless,
    MwdChainHoax,
    MwdMisattributed,
    MwdWeakAlt,
    DuaPersonal,
}

impl DiagnosticCode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::QurExact => "QUR-EXACT",
            Self::QurCorrupt => "QUR-CORRUPT",
            Self::QurSpliced => "QUR-SPLICED",
            Self::QurInvalidRef => "QUR-INVALID-REF",
            Self::QurRefMismatch => "QUR-REF-MISMATCH",
            Self::DuaVerified => "DUA-VERIFIED",
            Self::HadVerified => "HAD-VERIFIED",
            Self::HadFakeRef => "HAD-FAKE-REF",
            Self::HadEditionWarn => "HAD-EDITION-WARN",
            Self::HadRefValid => "HAD-REF-VALID",
            Self::MwdFabricated => "MWD-FABRICATED",
            Self::MwdBaseless => "MWD-BASELESS",
            Self::MwdChainHoax => "MWD-CHAIN-HOAX",
            Self::MwdMisattributed => "MWD-MISATTRIBUTED",
            Self::MwdWeakAlt => "MWD-WEAK-ALT",
            Self::DuaPersonal => "DUA-PERSONAL",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    /// UTF-8 byte start offset in the original input
    pub start: usize,
    /// UTF-8 byte end offset in the original input
    pub end: usize,
    /// 1-based line number
    pub line: usize,
    /// 1-based column (char offset in line)
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffOp {
    Equal,
    Missing,
    Extra,
    Substituted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordDiff {
    pub op: DiffOp,
    pub expected: Option<String>,
    pub actual: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Diagnostic {
    pub code: DiagnosticCode,
    pub severity: Severity,
    pub span: Span,
    pub matched_text: String,
    pub title: String,
    #[serde(default)]
    pub title_tr: String,
    pub message_en: String,
    pub message_tr: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub advisory_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub canonical_arabic: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translation_en: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translation_tr: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion_en: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suggestion_tr: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub citations: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub word_diffs: Vec<WordDiff>,
    pub confidence: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifyReport {
    pub verdict: OverallVerdict,
    pub error_count: usize,
    pub warning_count: usize,
    pub verified_count: usize,
    pub diagnostics: Vec<Diagnostic>,
    pub elapsed_us: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SurahMeta {
    pub index: u16,
    pub ayas: u16,
    pub name_ar: String,
    pub name_en: String,
    pub meaning_en: String,
    pub name_tr: String,
    pub revelation: String,
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuranVerse {
    pub surah: u16,
    pub ayah: u16,
    pub text_ar: String,
    pub text_en: String,
    pub text_tr: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MathurDua {
    pub id: String,
    pub title_en: String,
    pub title_tr: String,
    pub kind: String,
    #[serde(default)]
    pub quran_ref: Option<String>,
    #[serde(default)]
    pub arabic: String,
    pub source: String,
    pub grade: String,
    #[serde(default)]
    pub occasion: Vec<String>,
    #[serde(default)]
    pub transliterations: Vec<String>,
    pub meaning_tr: String,
    pub meaning_en: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HadithCollection {
    pub id: String,
    pub name: String,
    pub name_ar: String,
    pub name_tr: String,
    pub author: String,
    pub soft_max: u32,
    pub hard_max: u32,
    pub books: u32,
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Advisory {
    pub id: String,
    pub title: String,
    pub title_tr: String,
    pub verdict: String,
    pub category: String,
    pub severity: String,
    pub summary_en: String,
    pub summary_tr: String,
    #[serde(default)]
    pub arabic_patterns: Vec<String>,
    #[serde(default)]
    pub latin_patterns: Vec<String>,
    #[serde(default)]
    pub keyword_groups: Vec<Vec<String>>,
    pub citations: Vec<String>,
    #[serde(default)]
    pub authentic_alternative_en: String,
    #[serde(default)]
    pub authentic_alternative_tr: String,
    #[serde(default)]
    pub authentic_ref: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SahihHadith {
    pub collection: String,
    pub number: u32,
    pub text_ar: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorpusStats {
    pub quran_verses: usize,
    pub surahs: usize,
    pub sahih_hadiths: usize,
    pub mathur_duas: usize,
    pub hadith_collections: usize,
    pub mawdu_advisories: usize,
    pub engine_version: String,
}
