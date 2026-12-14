use serde::Serialize;
use takhrij_core::TakhrijEngine;
use takhrij_core::phonetic::{arabic_to_skeleton, latin_to_skeleton};
use takhrij_core::questions::AnswerReport;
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
    #[wasm_bindgen(catch, js_namespace = Object, js_name = entries)]
    fn entries(value: &JsValue) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_namespace = Array, js_name = isArray)]
    fn is_array(value: &JsValue) -> Result<bool, JsValue>;
    #[wasm_bindgen(catch, js_namespace = Reflect, js_name = get)]
    fn get(value: &JsValue, key: &str) -> Result<JsValue, JsValue>;
}

#[derive(serde::Deserialize)]
struct RawJs(#[serde(with = "serde_wasm_bindgen::preserve")] JsValue);

fn invalid_report() -> JsValue {
    JsValue::from_str("Expected a complete ask JSON report")
}

// JSON.stringify would run a supplied toJSON method and coerce NaN to null.
// A direct struct conversion would discard unknown keys. Copy only plain JSON
// values with bounded nesting, preserving every enumerable field for from_wire.
fn wire_value(value: JsValue, depth: usize) -> Result<serde_json::Value, JsValue> {
    use serde_json::Value;
    // The deepest field is evidence[i].locator.quran[j]. Also reject cycles.
    if depth > 5 {
        return Err(invalid_report());
    }
    if value.is_null() {
        return Ok(Value::Null);
    }
    if let Some(s) = value.as_string() {
        return Ok(Value::String(s));
    }
    if let Some(n) = value.as_f64() {
        // All numeric fields in this wire format are unsigned reference or array indexes.
        if n.fract() != 0.0 || !(0.0..=u32::MAX as f64).contains(&n) {
            return Err(invalid_report());
        }
        return Ok(Value::from(n as u32));
    }
    if !value.is_object() {
        return Err(invalid_report());
    }
    let fields: Vec<(String, RawJs)> =
        serde_wasm_bindgen::from_value(entries(&value)?).map_err(|_| invalid_report())?;
    if is_array(&value)? {
        if get(&value, "length")?.as_f64() != Some(fields.len() as f64) {
            return Err(invalid_report());
        }
        let mut items = Vec::with_capacity(fields.len());
        for (key, item) in fields {
            if key != items.len().to_string() {
                return Err(invalid_report());
            }
            items.push(wire_value(item.0, depth + 1)?);
        }
        Ok(Value::Array(items))
    } else {
        let mut object = serde_json::Map::new();
        for (key, item) in fields {
            object.insert(key, wire_value(item.0, depth + 1)?);
        }
        Ok(Value::Object(object))
    }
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
