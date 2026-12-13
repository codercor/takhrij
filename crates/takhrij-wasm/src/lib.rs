use serde::Serialize;
use takhrij_core::TakhrijEngine;
use takhrij_core::phonetic::{arabic_to_skeleton, latin_to_skeleton};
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
