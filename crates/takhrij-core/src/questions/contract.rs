//! V2 multilingual question-answering contract types, canonical hashing,
//! schema invariants, and structured verification results (04 §1-§3).

use serde::Serialize;
use std::collections::BTreeSet;
use std::fmt;

use super::{AnswerMode, AnswerStatus, Kind};
use crate::sha256::sha256_hex;

/// Supported V2 languages: strictly Turkish, English, and Modern Standard Arabic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Locale {
    Tr,
    En,
    Ar,
}

impl Locale {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tr => "tr",
            Self::En => "en",
            Self::Ar => "ar",
        }
    }

    pub fn parse_strict(s: &str) -> Option<Self> {
        match s {
            "tr" => Some(Self::Tr),
            "en" => Some(Self::En),
            "ar" => Some(Self::Ar),
            _ => None,
        }
    }
}

/// Supported Quran translation locales in V2 (`tr` or `en` — never copying Arabic).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TranslationLocale {
    Tr,
    En,
}

impl TranslationLocale {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tr => "tr",
            Self::En => "en",
        }
    }

    pub fn parse_strict(s: &str) -> Option<Self> {
        match s {
            "tr" => Some(Self::Tr),
            "en" => Some(Self::En),
            _ => None,
        }
    }
}

/// Exact V2 abstention reason vocabulary matching `contracts/report.schema.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReasonV2 {
    Unsupported,
    Ambiguous,
    Personal,
    UnclearPremise,
    InvalidReference,
    Unavailable,
    TranslationUnavailable,
    SourceUnavailable,
    UnsupportedRelation,
    MissingContext,
    NoPassage,
    TooLong,
    ReviewPending,
    Conflict,
}

impl ReasonV2 {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unsupported => "unsupported",
            Self::Ambiguous => "ambiguous",
            Self::Personal => "personal",
            Self::UnclearPremise => "unclear_premise",
            Self::InvalidReference => "invalid_reference",
            Self::Unavailable => "unavailable",
            Self::TranslationUnavailable => "translation_unavailable",
            Self::SourceUnavailable => "source_unavailable",
            Self::UnsupportedRelation => "unsupported_relation",
            Self::MissingContext => "missing_context",
            Self::NoPassage => "no_passage",
            Self::TooLong => "too_long",
            Self::ReviewPending => "review_pending",
            Self::Conflict => "conflict",
        }
    }

    pub fn parse_strict(s: &str) -> Option<Self> {
        match s {
            "unsupported" => Some(Self::Unsupported),
            "ambiguous" => Some(Self::Ambiguous),
            "personal" => Some(Self::Personal),
            "unclear_premise" => Some(Self::UnclearPremise),
            "invalid_reference" => Some(Self::InvalidReference),
            "unavailable" => Some(Self::Unavailable),
            "translation_unavailable" => Some(Self::TranslationUnavailable),
            "source_unavailable" => Some(Self::SourceUnavailable),
            "unsupported_relation" => Some(Self::UnsupportedRelation),
            "missing_context" => Some(Self::MissingContext),
            "no_passage" => Some(Self::NoPassage),
            "too_long" => Some(Self::TooLong),
            "review_pending" => Some(Self::ReviewPending),
            "conflict" => Some(Self::Conflict),
            _ => None,
        }
    }
}

/// V2 request payload matching `contracts/request.schema.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AskRequestV2 {
    pub schema_version: u8,
    pub question: String,
    pub input_locale: Locale,
    pub output_locale: Locale,
    pub previous_topic: Option<String>,
}

impl AskRequestV2 {
    /// Canonical SHA-256 digest per `04 §3`.
    /// Independent of JSON key ordering, whitespace, or escaping.
    pub fn request_sha256(&self) -> String {
        let mut payload = Vec::with_capacity(64 + self.question.len());
        payload.extend_from_slice(b"takhrij/ask/v2\0");
        let fields: [&str; 4] = [
            self.question.as_str(),
            self.input_locale.as_str(),
            self.output_locale.as_str(),
            self.previous_topic.as_deref().unwrap_or(""),
        ];
        for f in fields {
            let bytes = f.as_bytes();
            payload.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
            payload.extend_from_slice(bytes);
        }
        sha256_hex(&payload)
    }

    /// Validates static request schema invariants before bundle/corpus lookup.
    pub fn validate_schema(&self) -> Result<(), AskError> {
        if self.schema_version != 2 {
            return Err(AskError::InvalidSchema(
                "schema_version must equal 2".into(),
            ));
        }
        if self.question.is_empty() || !self.question.chars().any(|c| !c.is_whitespace()) {
            return Err(AskError::InvalidSchema(
                "question must contain at least one non-whitespace character".into(),
            ));
        }
        if self.question.chars().count() > 65_536 {
            return Err(AskError::InvalidSchema(
                "question exceeds 65536 Unicode code points".into(),
            ));
        }
        if contains_forbidden_control(&self.question) {
            return Err(AskError::InvalidSchema(
                "question contains forbidden NUL or bidirectional override/isolate control character"
                    .into(),
            ));
        }
        if let Some(prev) = &self.previous_topic {
            if !is_valid_topic_id(prev) {
                return Err(AskError::InvalidSchema(format!(
                    "previous_topic has invalid format: {prev:?}"
                )));
            }
        }
        Ok(())
    }
}

/// Exact UTF-8 byte-span quote inside `evidence[evidence_index].arabic`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AnchorV2 {
    pub start_byte: usize,
    pub end_byte: usize,
    pub quote: String,
}

/// Grounded claim bound to a specific verified evidence item and Arabic anchor slice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ClaimV2 {
    pub claim_id: String,
    pub kind: Kind,
    pub text: String,
    pub evidence_index: usize,
    pub anchor: AnchorV2,
}

/// Labeled Quran translation attached to an evidence record when available.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TranslationV2 {
    pub locale: TranslationLocale,
    pub edition_id: String,
    pub text: String,
}

/// Verbatim primary Arabic evidence record with optional labeled translation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EvidenceV2 {
    pub source_id: String,
    pub edition_id: String,
    pub reference: String,
    pub arabic: String,
    pub translation: Option<TranslationV2>,
}

/// V2 answer report matching `contracts/report.schema.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AnswerReportV2 {
    pub schema_version: u8,
    pub input_locale: Locale,
    pub output_locale: Locale,
    pub request_sha256: String,
    pub bundle_sha256: String,
    pub rules_version: String,
    pub status: AnswerStatus,
    pub mode: AnswerMode,
    pub topic_id: Option<String>,
    pub topic_label: Option<String>,
    pub answer: String,
    pub claims: Vec<ClaimV2>,
    pub evidence: Vec<EvidenceV2>,
    pub reason: Option<ReasonV2>,
    pub suggestions: Vec<String>,
}

impl AnswerReportV2 {
    /// Validates every structural and mode-specific invariant from `contracts/report.schema.json`.
    pub fn validate_schema(&self) -> Result<(), AskError> {
        if self.schema_version != 2 {
            return Err(AskError::InvalidSchema(
                "report.schema_version must be 2".into(),
            ));
        }
        if !is_sha256_hex(&self.request_sha256) {
            return Err(AskError::InvalidSchema("invalid request_sha256".into()));
        }
        if !is_sha256_hex(&self.bundle_sha256) {
            return Err(AskError::InvalidSchema("invalid bundle_sha256".into()));
        }
        if !is_valid_edition_or_version(&self.rules_version) {
            return Err(AskError::InvalidSchema("invalid rules_version".into()));
        }
        if !is_non_empty_bounded(&self.answer, 32_768) {
            return Err(AskError::InvalidSchema("invalid answer".into()));
        }
        match (&self.topic_id, &self.topic_label) {
            (None, None) => {}
            (Some(tid), Some(label)) => {
                if !is_valid_topic_id(tid) {
                    return Err(AskError::InvalidSchema(format!("invalid topic_id: {tid}")));
                }
                if !is_non_empty_bounded(label, 256) {
                    return Err(AskError::InvalidSchema("invalid topic_label".into()));
                }
            }
            _ => {
                return Err(AskError::InvalidSchema(
                    "topic_id and topic_label must both be null or both be set".into(),
                ));
            }
        }
        if self.claims.len() > 16 {
            return Err(AskError::InvalidSchema("claims exceeds maxItems 16".into()));
        }
        if self.evidence.len() > 10 {
            return Err(AskError::InvalidSchema(
                "evidence exceeds maxItems 10".into(),
            ));
        }
        if self.suggestions.len() > 3 {
            return Err(AskError::InvalidSchema(
                "suggestions exceeds maxItems 3".into(),
            ));
        }

        let mut seen_sugg = BTreeSet::new();
        for s in &self.suggestions {
            if !is_non_empty_bounded(s, 512) || !seen_sugg.insert(s.as_str()) {
                return Err(AskError::InvalidSchema(
                    "invalid or duplicate suggestion".into(),
                ));
            }
        }

        let mut seen_claims = BTreeSet::new();
        for c in &self.claims {
            if !is_valid_claim_id(&c.claim_id) || !seen_claims.insert(c.claim_id.as_str()) {
                return Err(AskError::InvalidSchema(
                    "invalid or duplicate claim_id".into(),
                ));
            }
            if !is_non_empty_bounded(&c.text, 4_096) {
                return Err(AskError::InvalidSchema("invalid claim text".into()));
            }
            if c.evidence_index > 9 {
                return Err(AskError::InvalidSchema("claim evidence_index > 9".into()));
            }
            if c.anchor.start_byte > 1_048_576
                || c.anchor.end_byte == 0
                || c.anchor.end_byte > 1_048_576
                || c.anchor.start_byte >= c.anchor.end_byte
            {
                return Err(AskError::InvalidSchema(
                    "invalid claim anchor byte range".into(),
                ));
            }
            if !is_non_empty_bounded(&c.anchor.quote, 131_072) {
                return Err(AskError::InvalidSchema("invalid claim anchor quote".into()));
            }
        }

        let mut seen_ev = BTreeSet::new();
        for ev in &self.evidence {
            if !is_valid_source_id(&ev.source_id) {
                return Err(AskError::InvalidSchema(format!(
                    "invalid evidence source_id: {}",
                    ev.source_id
                )));
            }
            if !is_valid_edition_or_version(&ev.edition_id) {
                return Err(AskError::InvalidSchema(
                    "invalid evidence edition_id".into(),
                ));
            }
            if !seen_ev.insert((ev.source_id.as_str(), ev.edition_id.as_str())) {
                return Err(AskError::InvalidSchema("duplicate evidence entry".into()));
            }
            if !is_non_empty_bounded(&ev.reference, 512) {
                return Err(AskError::InvalidSchema("invalid evidence reference".into()));
            }
            if !is_non_empty_bounded(&ev.arabic, 131_072) {
                return Err(AskError::InvalidSchema("invalid evidence arabic".into()));
            }
            if let Some(tr) = &ev.translation {
                if !is_valid_edition_or_version(&tr.edition_id) {
                    return Err(AskError::InvalidSchema(
                        "invalid translation edition_id".into(),
                    ));
                }
                if !is_non_empty_bounded(&tr.text, 131_072) {
                    return Err(AskError::InvalidSchema("invalid translation text".into()));
                }
            }
        }

        match self.mode {
            AnswerMode::GroundedAnswer => {
                if self.status != AnswerStatus::Answered
                    || self.reason.is_some()
                    || self.claims.is_empty()
                    || self.evidence.is_empty()
                    || !self.suggestions.is_empty()
                {
                    return Err(AskError::InvalidSchema(
                        "grounded_answer mode invariant violated".into(),
                    ));
                }
            }
            AnswerMode::Reference => {
                if self.status != AnswerStatus::Answered
                    || self.reason.is_some()
                    || !self.claims.is_empty()
                    || self.evidence.is_empty()
                    || !self.suggestions.is_empty()
                    || self.topic_id.is_some()
                    || self.topic_label.is_some()
                {
                    return Err(AskError::InvalidSchema(
                        "reference mode invariant violated".into(),
                    ));
                }
            }
            AnswerMode::PassageSearch => {
                if self.status != AnswerStatus::Answered
                    || self.reason.is_some()
                    || !self.claims.is_empty()
                    || self.evidence.is_empty()
                    || self.evidence.len() > 5
                    || !self.suggestions.is_empty()
                    || self.topic_id.is_some()
                    || self.topic_label.is_some()
                {
                    return Err(AskError::InvalidSchema(
                        "passage_search mode invariant violated".into(),
                    ));
                }
            }
            AnswerMode::Abstained => {
                if self.status != AnswerStatus::Abstained
                    || self.reason.is_none()
                    || !self.claims.is_empty()
                    || !self.evidence.is_empty()
                    || self.topic_id.is_some()
                    || self.topic_label.is_some()
                {
                    return Err(AskError::InvalidSchema(
                        "abstained mode invariant violated".into(),
                    ));
                }
            }
        }
        Ok(())
    }
}

/// Deterministic verification outcome code per `04 §3`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VerifyCodeV2 {
    Ok,
    RequestMismatch,
    RulesMismatch,
    BundleMismatch,
    NotAnswered,
    EvidenceMismatch,
    ReportMismatch,
}

/// Wire response of `verify_answer_v2`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VerifyResultV2 {
    pub verified: bool,
    pub code: VerifyCodeV2,
}

impl VerifyResultV2 {
    pub fn ok() -> Self {
        Self {
            verified: true,
            code: VerifyCodeV2::Ok,
        }
    }

    pub fn fail(code: VerifyCodeV2) -> Self {
        Self {
            verified: false,
            code,
        }
    }
}

/// Transport, schema, request-validity, or bundle integrity error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AskError {
    InvalidJson(String),
    InvalidSchema(String),
    InvalidPreviousTopic(String),
    PayloadTooLarge(String),
    CorruptBundle(String),
}

impl fmt::Display for AskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidJson(m) => write!(f, "invalid JSON: {m}"),
            Self::InvalidSchema(m) => write!(f, "invalid schema: {m}"),
            Self::InvalidPreviousTopic(m) => write!(f, "unknown previous_topic: {m}"),
            Self::PayloadTooLarge(m) => write!(f, "payload too large: {m}"),
            Self::CorruptBundle(m) => write!(f, "corrupt question bundle: {m}"),
        }
    }
}

impl std::error::Error for AskError {}

pub fn contains_forbidden_control(s: &str) -> bool {
    s.chars()
        .any(|c| c == '\0' || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'))
}

pub fn is_non_empty_bounded(s: &str, max_chars: usize) -> bool {
    let count = s.chars().count();
    count >= 1 && count <= max_chars && s.chars().any(|c| !c.is_whitespace())
}

pub fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn is_valid_edition_or_version(s: &str) -> bool {
    if s.is_empty() || s.len() > 128 {
        return false;
    }
    let bytes = s.as_bytes();
    matches!(bytes[0], b'a'..=b'z' | b'0'..=b'9')
        && bytes
            .iter()
            .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-'))
}

pub fn is_valid_topic_id(s: &str) -> bool {
    if s.is_empty() || s.len() > 128 {
        return false;
    }
    let mut parts = s.split('.');
    let Some(first) = parts.next() else {
        return false;
    };
    if !is_slug(first) {
        return false;
    }
    if let Some(second) = parts.next() {
        if !is_slug(second) || parts.next().is_some() {
            return false;
        }
    }
    true
}

fn is_slug(s: &str) -> bool {
    if s.is_empty() {
        return false;
    }
    let b = s.as_bytes();
    matches!(b[0], b'a'..=b'z' | b'0'..=b'9')
        && b.iter()
            .all(|c| matches!(c, b'a'..=b'z' | b'0'..=b'9' | b'-'))
}

pub fn is_valid_claim_id(s: &str) -> bool {
    if s.is_empty() || s.len() > 160 {
        return false;
    }
    let mut parts = s.split('.');
    let (Some(topic), Some(kind), Some(num), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    is_slug(topic)
        && !kind.is_empty()
        && kind.bytes().all(|b| matches!(b, b'a'..=b'z' | b'_'))
        && num.len() >= 2
        && num.bytes().all(|b| b.is_ascii_digit())
}

pub fn is_valid_source_id(s: &str) -> bool {
    if s.is_empty() || s.len() > 128 {
        return false;
    }
    if let Some(rest) = s.strip_prefix("quran:") {
        let mut parts = rest.split(':');
        let (Some(surah), Some(ayah), None) = (parts.next(), parts.next(), parts.next()) else {
            return false;
        };
        return is_pos_digits(surah, 3) && is_pos_digits(ayah, 3);
    }
    if let Some(rest) = s.strip_prefix("hadith:") {
        let mut parts = rest.split(':');
        let (Some(coll), Some(scheme), Some(num), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return false;
        };
        if coll.is_empty()
            || !coll
                .bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
        {
            return false;
        }
        if !matches!(scheme, "arabic" | "seq") {
            return false;
        }
        return if let Some((head, tail)) = num.split_once('.') {
            is_pos_digits(head, 12) && !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit())
        } else {
            is_pos_digits(num, 12)
        };
    }
    false
}

fn is_pos_digits(s: &str, max_len: usize) -> bool {
    !s.is_empty()
        && s.len() <= max_len
        && !s.starts_with('0')
        && s.bytes().all(|b| b.is_ascii_digit())
}
