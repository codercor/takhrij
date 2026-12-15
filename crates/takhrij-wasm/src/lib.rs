use serde::Serialize;
use takhrij_core::TakhrijEngine;
use takhrij_core::phonetic::{arabic_to_skeleton, latin_to_skeleton};
use takhrij_core::questions::{AnswerReport, parse_report_value, parse_request_value};
use takhrij_core::types::{HadithNumberScheme, QuranVerse, SahihHadith, SurahMeta};
use wasm_bindgen::prelude::*;

fn to_js<T: Serialize + ?Sized>(val: &T) -> Result<JsValue, JsValue> {
    let serializer = serde_wasm_bindgen::Serializer::json_compatible();
    val.serialize(&serializer)
        .map_err(|e| JsValue::from_str(&e.to_string()))
}

#[derive(Serialize)]
struct QuranLookupPayload<'a> {
    verse: &'a QuranVerse,
    surah: Option<&'a SurahMeta>,
}

#[derive(Serialize)]
struct HadithLookupPayload<'a> {
    count: usize,
    records: Vec<&'a SahihHadith>,
}

#[wasm_bindgen]
pub fn verify_text(input: &str) -> Result<JsValue, JsValue> {
    let report = TakhrijEngine::global().verify(input);
    to_js(&report)
}

#[wasm_bindgen]
pub fn list_questions() -> Result<JsValue, JsValue> {
    to_js(&TakhrijEngine::global().list_questions())
}

#[wasm_bindgen]
pub fn ask_question(question: &str) -> Result<JsValue, JsValue> {
    if question.trim().is_empty() {
        return Err(JsValue::from_str("Question must not be blank"));
    }
    to_js(&TakhrijEngine::global().ask(question))
}

/// Use the prior answer's topic_id for this request only. No history is retained.
#[wasm_bindgen]
pub fn ask_followup(question: &str, previous_topic: &str) -> Result<JsValue, JsValue> {
    if question.trim().is_empty() {
        return Err(JsValue::from_str("Question must not be blank"));
    }
    let topic = previous_topic.trim();
    if topic.is_empty() {
        return Err(JsValue::from_str("Previous topic must not be blank"));
    }
    to_js(&TakhrijEngine::global().ask_followup(question, topic))
}

#[wasm_bindgen]
extern "C" {
    type JsStringLike;
    #[wasm_bindgen(catch, method, js_name = isWellFormed)]
    fn is_well_formed(this: &JsStringLike) -> Result<bool, JsValue>;
    #[wasm_bindgen(method, js_name = charCodeAt)]
    fn char_code_at(this: &JsStringLike, index: u32) -> f64;
    #[wasm_bindgen(method, getter, js_name = length)]
    fn js_len(this: &JsStringLike) -> u32;

    #[wasm_bindgen(catch, js_namespace = Object, js_name = keys)]
    fn object_keys(value: &JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_namespace = Object, js_name = getOwnPropertyDescriptor)]
    fn get_own_property_descriptor(value: &JsValue, key: &JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_namespace = Array, js_name = isArray)]
    fn is_array(value: &JsValue) -> Result<bool, JsValue>;
    #[wasm_bindgen(catch, js_namespace = Reflect, js_name = get)]
    fn get(value: &JsValue, key: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_namespace = Reflect, js_name = get)]
    fn get_index(value: &JsValue, index: u32) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_namespace = Reflect, js_name = has)]
    fn has_prop(value: &JsValue, key: &str) -> Result<bool, JsValue>;
}

fn invalid_report() -> JsValue {
    JsValue::from_str("Expected a complete ask JSON report")
}

/// Rejects unpaired UTF-16 surrogates BEFORE `wasm-bindgen` / `TextEncoder`
/// could silently coerce them to `U+FFFD` (keeps WASM consistent with CLI/MCP UTF-8).
fn ensure_well_formed_js_string(value: &JsValue) -> Result<String, JsValue> {
    if !value.is_string() {
        return Err(invalid_report());
    }
    let s: &JsStringLike = value.unchecked_ref();
    match s.is_well_formed() {
        Ok(true) => {}
        Ok(false) => {
            return Err(JsValue::from_str(
                "invalid string: unpaired UTF-16 surrogate",
            ));
        }
        Err(_) => {
            let len = s.js_len();
            let mut i = 0u32;
            while i < len {
                let cu = s.char_code_at(i) as u32;
                if (0xD800..=0xDBFF).contains(&cu) {
                    if i + 1 >= len {
                        return Err(JsValue::from_str(
                            "invalid string: unpaired UTF-16 surrogate",
                        ));
                    }
                    let low = s.char_code_at(i + 1) as u32;
                    if !(0xDC00..=0xDFFF).contains(&low) {
                        return Err(JsValue::from_str(
                            "invalid string: unpaired UTF-16 surrogate",
                        ));
                    }
                    i += 2;
                } else if (0xDC00..=0xDFFF).contains(&cu) {
                    return Err(JsValue::from_str(
                        "invalid string: unpaired UTF-16 surrogate",
                    ));
                } else {
                    i += 1;
                }
            }
        }
    }
    value.as_string().ok_or_else(invalid_report)
}

// JSON.stringify would run a supplied toJSON method and coerce NaN to null.
// A direct struct conversion would discard unknown keys. Copy only plain JSON
// values with bounded nesting, rejecting custom toJSON, accessor getters,
// unpaired UTF-16 surrogates, sparse arrays, cycles, non-finite numbers, and non-JSON JS types.
fn wire_value(value: JsValue, depth: usize) -> Result<serde_json::Value, JsValue> {
    use serde_json::Value;
    // Deepest V2 field is claims[i].anchor.start_byte (depth 3) and v1 evidence[i].locator.quran[j] (depth 4).
    // Bound at 5 to also reject cyclic JS objects deterministically.
    if depth > 5 {
        return Err(invalid_report());
    }
    if value.is_null() {
        return Ok(Value::Null);
    }
    if let Some(b) = value.as_bool() {
        return Ok(Value::Bool(b));
    }
    if value.is_string() {
        return Ok(Value::String(ensure_well_formed_js_string(&value)?));
    }
    if let Some(n) = value.as_f64() {
        // All numeric fields in this wire format are unsigned reference or array indexes.
        if !n.is_finite() || n.fract() != 0.0 || !(0.0..=u32::MAX as f64).contains(&n) {
            return Err(invalid_report());
        }
        return Ok(Value::from(n as u32));
    }
    if !value.is_object() || value.is_function() {
        return Err(invalid_report());
    }
    if has_prop(&value, "toJSON")? {
        return Err(invalid_report());
    }
    // Inspect own property descriptors BEFORE reading any value so accessor getters are NEVER invoked (`P1-3`)!
    // Also validate every JS property key for unpaired UTF-16 surrogates before converting to Rust String.
    let keys_arr = object_keys(&value)?;
    let key_count = keys_arr.unchecked_ref::<JsStringLike>().js_len();
    let mut fields: Vec<(String, JsValue)> = Vec::with_capacity(key_count as usize);
    for idx in 0..key_count {
        let key_js = get_index(&keys_arr, idx)?;
        let key = ensure_well_formed_js_string(&key_js)?;
        let desc = get_own_property_descriptor(&value, &key_js)?;
        if !desc.is_object() {
            return Err(invalid_report());
        }
        let getter = get(&desc, "get")?;
        let setter = get(&desc, "set")?;
        if !getter.is_undefined() || !setter.is_undefined() {
            return Err(invalid_report());
        }
        let prop_val = get(&desc, "value")?;
        fields.push((key, prop_val));
    }
    if is_array(&value)? {
        if get(&value, "length")?.as_f64() != Some(fields.len() as f64) {
            return Err(invalid_report());
        }
        let mut items = Vec::with_capacity(fields.len());
        for (key, item) in fields {
            if key != items.len().to_string() {
                return Err(invalid_report());
            }
            items.push(wire_value(item, depth + 1)?);
        }
        Ok(Value::Array(items))
    } else {
        let mut object = serde_json::Map::new();
        for (key, item) in fields {
            object.insert(key, wire_value(item, depth + 1)?);
        }
        Ok(Value::Object(object))
    }
}

/// V2 multilingual (TR/EN/AR) question-answering entry point.
#[wasm_bindgen]
pub fn ask_v2(request: JsValue) -> Result<JsValue, JsValue> {
    let val = wire_value(request, 0)?;
    let parsed = parse_request_value(&val).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let report = TakhrijEngine::global()
        .ask_v2(&parsed)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    to_js(&report)
}

/// V2 deterministic replay verifier taking plain JS objects `{request, report}`.
#[wasm_bindgen]
pub fn verify_answer_v2(request: JsValue, report: JsValue) -> Result<JsValue, JsValue> {
    let req_val = wire_value(request, 0)?;
    let rep_val = wire_value(report, 0)?;
    let parsed_req =
        parse_request_value(&req_val).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let parsed_rep = parse_report_value(&rep_val).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let result = TakhrijEngine::global()
        .verify_answer_v2(&parsed_req, &parsed_rep)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    to_js(&result)
}

/// V2 strict raw-JSON verifier for file imports: rejects duplicate JSON keys and
/// unpaired UTF-16 surrogates in Rust BEFORE `JSON.parse` could collapse them (`04 §4`).
#[wasm_bindgen]
pub fn verify_answer_v2_json(
    request_json: JsValue,
    report_json: JsValue,
) -> Result<JsValue, JsValue> {
    let req_str = ensure_well_formed_js_string(&request_json)?;
    let rep_str = ensure_well_formed_js_string(&report_json)?;
    let result = TakhrijEngine::global()
        .verify_answer_v2_json(&req_str, &rep_str)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    to_js(&result)
}

/// Exposes active V2 bundle provenance and active approved claim counts per locale.
#[wasm_bindgen]
pub fn v2_bundle_info() -> Result<JsValue, JsValue> {
    let b = TakhrijEngine::global().question_bundle();
    #[derive(Serialize)]
    struct BundleInfo<'a> {
        bundle_sha256: &'a str,
        bundle_kind: &'a str,
        rules_version: &'a str,
        active_claim_counts: &'a std::collections::BTreeMap<String, usize>,
    }
    to_js(&BundleInfo {
        bundle_sha256: &b.bundle_sha256,
        bundle_kind: &b.bundle_kind,
        rules_version: &b.rules_version,
        active_claim_counts: &b.manifest.active_claim_counts,
    })
}

/// Replay an earlier answer. Pass its full JS object, the same question and
/// optional context. Throws for malformed input. Returns false for a mismatch.
#[wasm_bindgen]
pub fn verify_answer(
    question: &str,
    report: JsValue,
    previous_topic: Option<String>,
) -> Result<bool, JsValue> {
    if question.trim().is_empty() {
        return Err(JsValue::from_str("Question must not be blank"));
    }
    let previous = previous_topic.as_deref().map(str::trim);
    if previous == Some("") {
        return Err(JsValue::from_str("Previous topic must not be blank"));
    }
    let parsed = AnswerReport::from_wire(&wire_value(report, 0)?).ok_or_else(invalid_report)?;
    Ok(TakhrijEngine::global().verify_answer(question, previous, &parsed))
}

#[wasm_bindgen]
pub fn lookup_quran(surah: u16, ayah: u16) -> Result<JsValue, JsValue> {
    let engine = TakhrijEngine::global();
    let Some(verse) = engine.lookup_quran(surah, ayah) else {
        return Ok(JsValue::NULL);
    };
    let surah_meta = engine.lookup_surah(&surah.to_string());
    to_js(&QuranLookupPayload {
        verse,
        surah: surah_meta,
    })
}

/// Looks up lossless classical Arabic hadith record(s) using `scheme` (`"default"`, `"arabic"`, `"sequential"`).
/// Returns `{ count, records: [...] }` or `null` if not found.
#[wasm_bindgen]
pub fn lookup_hadith_all(collection: &str, number: &str, scheme: &str) -> Result<JsValue, JsValue> {
    let parsed_scheme = match scheme.trim().to_ascii_lowercase().as_str() {
        "arabic" | "ar" => HadithNumberScheme::Arabic,
        "sequential" | "seq" => HadithNumberScheme::Sequential,
        _ => HadithNumberScheme::Default,
    };
    let records = TakhrijEngine::global().lookup_hadith_records(collection, number, parsed_scheme);
    if records.is_empty() {
        return Ok(JsValue::NULL);
    }
    to_js(&HadithLookupPayload {
        count: records.len(),
        records,
    })
}

/// Convenience single-record lookup (accepts string identifier such as `"2699"`, `"2699.01"`, `"6306"`).
#[wasm_bindgen]
pub fn lookup_hadith(collection: &str, number: &str) -> Result<JsValue, JsValue> {
    let Some(h) = TakhrijEngine::global().lookup_hadith(collection, number) else {
        return Ok(JsValue::NULL);
    };
    to_js(h)
}

#[wasm_bindgen]
pub fn search_mathur(query: &str) -> Result<JsValue, JsValue> {
    let results = TakhrijEngine::global().search_mathur(query);
    to_js(&results)
}

#[wasm_bindgen]
pub fn list_advisories() -> Result<JsValue, JsValue> {
    let advs = TakhrijEngine::global().advisories();
    to_js(advs)
}

#[wasm_bindgen]
pub fn corpus_stats() -> Result<JsValue, JsValue> {
    let stats = TakhrijEngine::global().stats();
    to_js(&stats)
}

/// Exposes the live cross-lingual consonantal skeleton transformer.
#[wasm_bindgen]
pub fn phonetic_skeleton(input: &str, is_arabic: bool) -> String {
    if is_arabic {
        arabic_to_skeleton(input)
    } else {
        latin_to_skeleton(input)
    }
}
