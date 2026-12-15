use serde::{Deserialize, Serialize};

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverallVerdict {
    /// Matched quotations and references cover the input under the framing rules. This does not certify interpretations.
    Verified,
    /// At least one quotation was verified, but additional unchecked prose or unresolved citations remain
    PartiallyVerified,
    /// Contains corrupted/spliced scripture, invalid/mismatched citation, or known Mawdu'/hoax claim
    Flagged,
    /// Contains vocalization discrepancy, omitted context, approximate hadith/dua alteration, or weak wording
    Caution,
    /// Phonetic transliteration suggested match only (requires checking against canonical Arabic)
    SuggestedMatch,
    /// Unattributed personal prayer or general text — no known fabrication or citation error detected
    PersonalOrUnattributed,
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
    Info,
    Verified,
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING-KEBAB-CASE")]
pub enum DiagnosticCode {
    QurExact,
    QurCorrupt,
    QurSpliced,
    QurInvalidRef,
    QurRefMismatch,
    QurHarakatDiff,
    DuaVerified,
    DuaCorrupt,
    HadVerified,
    HadCorrupt,
    HadFakeRef,
    HadEditionWarn,
    HadRefValid,
    HadRefMismatch,
    HadRefUnverified,
    ContextOmitted,
    PhoneticMatch,
    MwdFabricated,
    MwdBaseless,
    MwdChainHoax,
    MwdMisattributed,
    MwdWeakAlt,
    MwdMention,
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
            Self::QurHarakatDiff => "QUR-HARAKAT-DIFF",
            Self::DuaVerified => "DUA-VERIFIED",
            Self::DuaCorrupt => "DUA-CORRUPT",
            Self::HadVerified => "HAD-VERIFIED",
            Self::HadCorrupt => "HAD-CORRUPT",
            Self::HadFakeRef => "HAD-FAKE-REF",
            Self::HadEditionWarn => "HAD-EDITION-WARN",
            Self::HadRefValid => "HAD-REF-VALID",
            Self::HadRefMismatch => "HAD-REF-MISMATCH",
            Self::HadRefUnverified => "HAD-REF-UNVERIFIED",
            Self::ContextOmitted => "CONTEXT-OMITTED",
            Self::PhoneticMatch => "PHONETIC-MATCH",
            Self::MwdFabricated => "MWD-FABRICATED",
            Self::MwdBaseless => "MWD-BASELESS",
            Self::MwdChainHoax => "MWD-CHAIN-HOAX",
            Self::MwdMisattributed => "MWD-MISATTRIBUTED",
            Self::MwdWeakAlt => "MWD-WEAK-ALT",
            Self::MwdMention => "MWD-MENTION",
            Self::DuaPersonal => "DUA-PERSONAL",
        }
    }

    pub fn description_en(&self) -> &'static str {
        match self {
            Self::QurExact => "Exact match against bundled Tanzil Uthmani Quran text.",
            Self::QurCorrupt => "Corrupted or altered Arabic quotation resembling a Quranic verse.",
            Self::QurSpliced => "Non-consecutive Quranic verses fused into one quotation.",
            Self::QurInvalidRef => "Out-of-bounds or malformed Quran surah/ayah citation.",
            Self::QurRefMismatch => {
                "Cited Quran surah/ayah or title conflicts with the adjacent quoted verse."
            }
            Self::QurHarakatDiff => {
                "Explicit vocalization differs from the bundled Tanzil Uthmani text."
            }
            Self::DuaVerified => "Exact match against a curated Ma'thur prophetic supplication.",
            Self::DuaCorrupt => {
                "Approximate match against a curated Ma'thur dua with textual differences."
            }
            Self::HadVerified => "Exact match against an embedded classical Arabic hadith record.",
            Self::HadCorrupt => {
                "Approximate match against an embedded hadith record with textual differences."
            }
            Self::HadFakeRef => "Hadith citation number exceeds canonical collection bounds.",
            Self::HadEditionWarn => {
                "Hadith citation number depends on an alternate sequential print edition."
            }
            Self::HadRefValid => "Hadith citation falls within canonical collection bounds.",
            Self::HadRefUnverified => "The cited hadith text is unavailable for comparison.",
            Self::HadRefMismatch => {
                "Cited hadith number does not match the adjacent quoted Arabic hadith."
            }
            Self::ContextOmitted => {
                "Exact excerpt omits preceding negation or qualifying clause from the source text."
            }
            Self::PhoneticMatch => {
                "Suggested match via cross-lingual phonetic alignment from Latin transliteration."
            }
            Self::MwdFabricated => {
                "Matched a known fabricated (Mawdu') report or dua in the Open Mawdu'at DB."
            }
            Self::MwdBaseless => {
                "Matched a known baseless (La Asla Lahu) claim in the Open Mawdu'at DB."
            }
            Self::MwdChainHoax => {
                "Matched a viral chain-message hoax pattern in the Open Mawdu'at DB."
            }
            Self::MwdMisattributed => {
                "Matched a commonly misattributed quote or narration in the Open Mawdu'at DB."
            }
            Self::MwdWeakAlt => "Matched a weak wording with a stronger authenticated alternative.",
            Self::MwdMention => "Refutation or neutral mention of a catalogued Mawdu'at advisory.",
            Self::DuaPersonal => {
                "Unattributed text without a detected fabrication or citation error."
            }
        }
    }
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchKind {
    /// Identical verbatim Arabic text
    RawExact,
    /// Identical after orthographic normalization (diacritics / Imlai / Uthmani folding)
    NormalizedExact,
    /// Exact contiguous word-boundary excerpt inside a longer verse or hadith
    ExactExcerpt,
    /// Approximate alignment with identifiable word discrepancies
    Approximate,
    /// Cross-lingual phonetic suggestion from Latin transliteration (never verbatim verification)
    PhoneticSuggested,
}

#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HadithNumberScheme {
    /// Collection default (Arabic edition numbering for Sahih Muslim; primary number for Bukhari/Nawawi)
    Default,
    /// Explicit Arabic edition numbering (`arabic_number`)
    Arabic,
    /// Explicit sequential upstream numbering (`hadith_number`)
    Sequential,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    /// UTF-8 byte start offset in the original input
    pub start: usize,
    /// UTF-8 byte end offset in the original input
    pub end: usize,
    /// 1-based start line number
    pub line: usize,
    /// 1-based start column (Unicode code points)
    pub column: usize,
    /// 1-based end line number
    #[serde(default)]
    pub end_line: usize,
    /// 1-based exclusive end column (Unicode code points)
    #[serde(default)]
    pub end_column: usize,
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

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageSummary {
    pub verified_spans: usize,
    pub uncovered_non_trivial_text: bool,
    pub unresolved_citations: usize,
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
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub match_kind: Option<MatchKind>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub alternative_references: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub edition: Option<String>,
    pub confidence: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifyReport {
    pub verdict: OverallVerdict,
    pub error_count: usize,
    pub warning_count: usize,
    pub verified_count: usize,
    pub coverage: CoverageSummary,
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
    #[serde(default)]
    pub titles: Vec<String>,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SahihHadith {
    pub collection: String,
    /// Sequential upstream record identifier (from `fawazahmed0/hadith-api@1` `hadithnumber`)
    pub hadith_number: String,
    /// Arabic edition identifier (from `fawazahmed0/hadith-api@1` `arabicnumber`, e.g. `"2699.01"`, `"715.10"`)
    pub arabic_number: String,
    /// Lossless, untruncated classical Arabic matn
    pub text_ar: String,
}

impl SahihHadith {
    /// Returns the preferred human-readable reference number (`arabic_number` if present, else `hadith_number`).
    pub fn display_number(&self) -> &str {
        if !self.arabic_number.is_empty() {
            &self.arabic_number
        } else {
            &self.hadith_number
        }
    }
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
