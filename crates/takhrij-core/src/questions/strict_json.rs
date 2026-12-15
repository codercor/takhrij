//! Strict single-pass JSON validation and deserialization for V2 requests and reports.
//!
//! Enforces:
//!   - Duplicate-key rejection at EVERY nesting level
//!   - Rejection of unknown fields AND missing nullable required fields
//!   - Strict integer parsing (no floats, booleans, or stringified integers)
//!   - Rejection of trailing tokens after a single top-level JSON value

use serde::de::{self, DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use std::collections::BTreeSet;
use std::fmt;

use super::contract::{
    AnchorV2, AnswerReportV2, AskError, AskRequestV2, ClaimV2, EvidenceV2, Locale, ReasonV2,
    TranslationLocale, TranslationV2,
};
use super::{AnswerMode, AnswerStatus, Kind};

const MAX_JSON_DEPTH: usize = 16;
pub const MAX_REQUEST_JSON_BYTES: usize = 256 * 1024;
pub const MAX_REPORT_JSON_BYTES: usize = 8 * 1024 * 1024;

struct StrictDepthCheck(usize);

impl<'de> DeserializeSeed<'de> for StrictDepthCheck {
    type Value = ();

    fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
    where
        D: Deserializer<'de>,
    {
        if self.0 > MAX_JSON_DEPTH {
            return Err(de::Error::custom("JSON nesting depth exceeded"));
        }
        deserializer.deserialize_any(StrictJsonVisitor(self.0))
    }
}

struct StrictJsonVisitor(usize);

impl<'de> Visitor<'de> for StrictJsonVisitor {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("strict JSON value without duplicate object keys")
    }

    fn visit_bool<E>(self, _v: bool) -> Result<(), E> {
        Ok(())
    }
    fn visit_i64<E>(self, _v: i64) -> Result<(), E> {
        Ok(())
    }
    fn visit_u64<E>(self, _v: u64) -> Result<(), E> {
        Ok(())
    }
    fn visit_f64<E>(self, v: f64) -> Result<(), E>
    where
        E: de::Error,
    {
        if !v.is_finite() {
            return Err(E::custom("non-finite JSON number"));
        }
        Ok(())
    }
    fn visit_str<E>(self, _v: &str) -> Result<(), E> {
        Ok(())
    }
    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }
    fn visit_none<E>(self) -> Result<(), E> {
        Ok(())
    }
    fn visit_seq<A>(self, mut seq: A) -> Result<(), A::Error>
    where
        A: SeqAccess<'de>,
    {
        while seq
            .next_element_seed(StrictDepthCheck(self.0 + 1))?
            .is_some()
        {}
        Ok(())
    }
    fn visit_map<A>(self, mut map: A) -> Result<(), A::Error>
    where
        A: MapAccess<'de>,
    {
        let mut seen = BTreeSet::new();
        while let Some(key) = map.next_key::<String>()? {
            if !seen.insert(key.clone()) {
                return Err(de::Error::custom(format!("duplicate JSON key: {key:?}")));
            }
            map.next_value_seed(StrictDepthCheck(self.0 + 1))?;
        }
        Ok(())
    }
}

/// Validates that `raw` is a single well-formed JSON value with NO duplicate keys at any depth.
pub fn validate_no_duplicate_keys(raw: &str) -> Result<(), AskError> {
    let mut de = serde_json::Deserializer::from_str(raw);
    StrictDepthCheck(0)
        .deserialize(&mut de)
        .map_err(|e| AskError::InvalidJson(e.to_string()))?;
    de.end().map_err(|e| AskError::InvalidJson(e.to_string()))?;
    Ok(())
}

fn require_object<'a>(
    v: &'a serde_json::Value,
    ctx: &str,
) -> Result<&'a serde_json::Map<String, serde_json::Value>, AskError> {
    v.as_object()
        .ok_or_else(|| AskError::InvalidSchema(format!("{ctx} must be a JSON object")))
}

fn check_exact_keys(
    obj: &serde_json::Map<String, serde_json::Value>,
    expected: &[&str],
    ctx: &str,
) -> Result<(), AskError> {
    for &k in expected {
        if !obj.contains_key(k) {
            return Err(AskError::InvalidSchema(format!(
                "{ctx} missing required key {k:?}"
            )));
        }
    }
    for k in obj.keys() {
        if !expected.contains(&k.as_str()) {
            return Err(AskError::InvalidSchema(format!(
                "{ctx} contains unknown key {k:?}"
            )));
        }
    }
    Ok(())
}

fn get_strict_u64(v: &serde_json::Value, ctx: &str) -> Result<u64, AskError> {
    match v {
        serde_json::Value::Number(n) => {
            if n.is_f64() && !n.is_u64() && !n.is_i64() {
                return Err(AskError::InvalidSchema(format!("{ctx} must be an integer")));
            }
            n.as_u64().ok_or_else(|| {
                AskError::InvalidSchema(format!("{ctx} must be a non-negative integer"))
            })
        }
        _ => Err(AskError::InvalidSchema(format!("{ctx} must be an integer"))),
    }
}

fn get_str<'a>(v: &'a serde_json::Value, ctx: &str) -> Result<&'a str, AskError> {
    v.as_str()
        .ok_or_else(|| AskError::InvalidSchema(format!("{ctx} must be a string")))
}

fn get_opt_str(v: &serde_json::Value, ctx: &str) -> Result<Option<String>, AskError> {
    match v {
        serde_json::Value::Null => Ok(None),
        serde_json::Value::String(s) => Ok(Some(s.clone())),
        _ => Err(AskError::InvalidSchema(format!(
            "{ctx} must be a string or null"
        ))),
    }
}

/// Strictly parses a `serde_json::Value` into `AskRequestV2` (used by MCP/WASM after transport checks).
pub fn parse_request_value(val: &serde_json::Value) -> Result<AskRequestV2, AskError> {
    let obj = require_object(val, "request")?;
    check_exact_keys(
        obj,
        &[
            "schema_version",
            "question",
            "input_locale",
            "output_locale",
            "previous_topic",
        ],
        "request",
    )?;
    let sv = get_strict_u64(&obj["schema_version"], "request.schema_version")?;
    if sv != 2 {
        return Err(AskError::InvalidSchema(
            "request.schema_version must be 2".into(),
        ));
    }
    let question = get_str(&obj["question"], "request.question")?.to_string();
    let input_locale = Locale::parse_strict(get_str(&obj["input_locale"], "request.input_locale")?)
        .ok_or_else(|| AskError::InvalidSchema("invalid request.input_locale".into()))?;
    let output_locale =
        Locale::parse_strict(get_str(&obj["output_locale"], "request.output_locale")?)
            .ok_or_else(|| AskError::InvalidSchema("invalid request.output_locale".into()))?;
    let previous_topic = get_opt_str(&obj["previous_topic"], "request.previous_topic")?;

    let req = AskRequestV2 {
        schema_version: 2,
        question,
        input_locale,
        output_locale,
        previous_topic,
    };
    req.validate_schema()?;
    Ok(req)
}

/// Strictly parses raw JSON text into `AskRequestV2`, enforcing byte limit and rejecting duplicate keys at every depth.
pub fn parse_request_v2_json(raw: &str) -> Result<AskRequestV2, AskError> {
    if raw.len() > MAX_REQUEST_JSON_BYTES {
        return Err(AskError::InvalidJson(format!(
            "request exceeds limit of {MAX_REQUEST_JSON_BYTES} bytes"
        )));
    }
    validate_no_duplicate_keys(raw)?;
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| AskError::InvalidJson(e.to_string()))?;
    parse_request_value(&val)
}

fn parse_kind_strict(s: &str) -> Option<Kind> {
    match s {
        "advice" => Some(Kind::Advice),
        "definition" => Some(Kind::Definition),
        "description" => Some(Kind::Description),
        "duty" => Some(Kind::Duty),
        "exception" => Some(Kind::Exception),
        "location" => Some(Kind::Location),
        "prayer" => Some(Kind::Prayer),
        "prohibition" => Some(Kind::Prohibition),
        "purpose" => Some(Kind::Purpose),
        _ => None,
    }
}

/// Strictly parses a `serde_json::Value` into `AnswerReportV2`.
pub fn parse_report_value(val: &serde_json::Value) -> Result<AnswerReportV2, AskError> {
    let obj = require_object(val, "report")?;
    check_exact_keys(
        obj,
        &[
            "schema_version",
            "input_locale",
            "output_locale",
            "request_sha256",
            "bundle_sha256",
            "rules_version",
            "status",
            "mode",
            "topic_id",
            "topic_label",
            "answer",
            "claims",
            "evidence",
            "reason",
            "suggestions",
        ],
        "report",
    )?;
    let sv = get_strict_u64(&obj["schema_version"], "report.schema_version")?;
    if sv != 2 {
        return Err(AskError::InvalidSchema(
            "report.schema_version must be 2".into(),
        ));
    }
    let input_locale = Locale::parse_strict(get_str(&obj["input_locale"], "report.input_locale")?)
        .ok_or_else(|| AskError::InvalidSchema("invalid report.input_locale".into()))?;
    let output_locale =
        Locale::parse_strict(get_str(&obj["output_locale"], "report.output_locale")?)
            .ok_or_else(|| AskError::InvalidSchema("invalid report.output_locale".into()))?;
    let request_sha256 = get_str(&obj["request_sha256"], "report.request_sha256")?.to_string();
    let bundle_sha256 = get_str(&obj["bundle_sha256"], "report.bundle_sha256")?.to_string();
    let rules_version = get_str(&obj["rules_version"], "report.rules_version")?.to_string();
    let status = match get_str(&obj["status"], "report.status")? {
        "answered" => AnswerStatus::Answered,
        "abstained" => AnswerStatus::Abstained,
        other => {
            return Err(AskError::InvalidSchema(format!(
                "invalid report.status: {other:?}"
            )));
        }
    };
    let mode = match get_str(&obj["mode"], "report.mode")? {
        "grounded_answer" => AnswerMode::GroundedAnswer,
        "reference" => AnswerMode::Reference,
        "passage_search" => AnswerMode::PassageSearch,
        "abstained" => AnswerMode::Abstained,
        other => {
            return Err(AskError::InvalidSchema(format!(
                "invalid report.mode: {other:?}"
            )));
        }
    };
    let topic_id = get_opt_str(&obj["topic_id"], "report.topic_id")?;
    let topic_label = get_opt_str(&obj["topic_label"], "report.topic_label")?;
    let answer = get_str(&obj["answer"], "report.answer")?.to_string();

    let reason = match &obj["reason"] {
        serde_json::Value::Null => None,
        serde_json::Value::String(s) => Some(
            ReasonV2::parse_strict(s.as_str())
                .ok_or_else(|| AskError::InvalidSchema(format!("invalid report.reason: {s:?}")))?,
        ),
        _ => {
            return Err(AskError::InvalidSchema(
                "report.reason must be string or null".into(),
            ));
        }
    };

    let claims_arr = obj["claims"]
        .as_array()
        .ok_or_else(|| AskError::InvalidSchema("report.claims must be an array".into()))?;
    let mut claims = Vec::with_capacity(claims_arr.len());
    for (i, item) in claims_arr.iter().enumerate() {
        let cobj = require_object(item, &format!("report.claims[{i}]"))?;
        check_exact_keys(
            cobj,
            &["claim_id", "kind", "text", "evidence_index", "anchor"],
            &format!("report.claims[{i}]"),
        )?;
        let claim_id = get_str(&cobj["claim_id"], "claim.claim_id")?.to_string();
        let kind = parse_kind_strict(get_str(&cobj["kind"], "claim.kind")?)
            .ok_or_else(|| AskError::InvalidSchema("invalid claim.kind".into()))?;
        let text = get_str(&cobj["text"], "claim.text")?.to_string();
        let ev_idx_u64 = get_strict_u64(&cobj["evidence_index"], "claim.evidence_index")?;
        let evidence_index = usize::try_from(ev_idx_u64)
            .map_err(|_| AskError::InvalidSchema("claim.evidence_index overflow".into()))?;

        let aobj = require_object(&cobj["anchor"], &format!("report.claims[{i}].anchor"))?;
        check_exact_keys(
            aobj,
            &["start_byte", "end_byte", "quote"],
            &format!("report.claims[{i}].anchor"),
        )?;
        let start_byte = usize::try_from(get_strict_u64(&aobj["start_byte"], "anchor.start_byte")?)
            .map_err(|_| AskError::InvalidSchema("anchor.start_byte overflow".into()))?;
        let end_byte = usize::try_from(get_strict_u64(&aobj["end_byte"], "anchor.end_byte")?)
            .map_err(|_| AskError::InvalidSchema("anchor.end_byte overflow".into()))?;
        let quote = get_str(&aobj["quote"], "anchor.quote")?.to_string();

        claims.push(ClaimV2 {
            claim_id,
            kind,
            text,
            evidence_index,
            anchor: AnchorV2 {
                start_byte,
                end_byte,
                quote,
            },
        });
    }

    let ev_arr = obj["evidence"]
        .as_array()
        .ok_or_else(|| AskError::InvalidSchema("report.evidence must be an array".into()))?;
    let mut evidence = Vec::with_capacity(ev_arr.len());
    for (i, item) in ev_arr.iter().enumerate() {
        let eobj = require_object(item, &format!("report.evidence[{i}]"))?;
        check_exact_keys(
            eobj,
            &[
                "source_id",
                "edition_id",
                "reference",
                "arabic",
                "translation",
            ],
            &format!("report.evidence[{i}]"),
        )?;
        let source_id = get_str(&eobj["source_id"], "evidence.source_id")?.to_string();
        let edition_id = get_str(&eobj["edition_id"], "evidence.edition_id")?.to_string();
        let reference = get_str(&eobj["reference"], "evidence.reference")?.to_string();
        let arabic = get_str(&eobj["arabic"], "evidence.arabic")?.to_string();
        let translation = match &eobj["translation"] {
            serde_json::Value::Null => None,
            serde_json::Value::Object(_) => {
                let tobj = require_object(&eobj["translation"], "evidence.translation")?;
                check_exact_keys(
                    tobj,
                    &["locale", "edition_id", "text"],
                    "evidence.translation",
                )?;
                let locale = TranslationLocale::parse_strict(get_str(
                    &tobj["locale"],
                    "translation.locale",
                )?)
                .ok_or_else(|| AskError::InvalidSchema("invalid translation.locale".into()))?;
                let ted = get_str(&tobj["edition_id"], "translation.edition_id")?.to_string();
                let ttxt = get_str(&tobj["text"], "translation.text")?.to_string();
                Some(TranslationV2 {
                    locale,
                    edition_id: ted,
                    text: ttxt,
                })
            }
            _ => {
                return Err(AskError::InvalidSchema(
                    "evidence.translation must be object or null".into(),
                ));
            }
        };
        evidence.push(EvidenceV2 {
            source_id,
            edition_id,
            reference,
            arabic,
            translation,
        });
    }

    let sugg_arr = obj["suggestions"]
        .as_array()
        .ok_or_else(|| AskError::InvalidSchema("report.suggestions must be an array".into()))?;
    let mut suggestions = Vec::with_capacity(sugg_arr.len());
    for item in sugg_arr {
        suggestions.push(get_str(item, "report.suggestions[]")?.to_string());
    }

    let report = AnswerReportV2 {
        schema_version: 2,
        input_locale,
        output_locale,
        request_sha256,
        bundle_sha256,
        rules_version,
        status,
        mode,
        topic_id,
        topic_label,
        answer,
        claims,
        evidence,
        reason,
        suggestions,
    };
    report.validate_schema()?;
    Ok(report)
}

/// Strictly parses raw JSON text into `AnswerReportV2`, enforcing byte limit and rejecting duplicate keys at every depth.
pub fn parse_report_v2_json(raw: &str) -> Result<AnswerReportV2, AskError> {
    if raw.len() > MAX_REPORT_JSON_BYTES {
        return Err(AskError::InvalidJson(format!(
            "report exceeds limit of {MAX_REPORT_JSON_BYTES} bytes"
        )));
    }
    validate_no_duplicate_keys(raw)?;
    let val: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| AskError::InvalidJson(e.to_string()))?;
    parse_report_value(&val)
}
