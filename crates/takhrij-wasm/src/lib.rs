use takhrij_core::TakhrijEngine;
use takhrij_core::phonetic::{arabic_to_skeleton, latin_to_skeleton};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn verify_text(input: &str) -> Result<JsValue, JsValue> {
    let report = TakhrijEngine::global().verify(input);
    serde_wasm_bindgen::to_value(&report).map_err(|e| JsValue::from_str(&e.to_string()))
}

#[wasm_bindgen]
pub fn lookup_quran(surah: u16, ayah: u16) -> Result<JsValue, JsValue> {
    let engine = TakhrijEngine::global();
    let Some(verse) = engine.lookup_quran(surah, ayah) else {
        return Ok(JsValue::NULL);
    };
    let meta = engine.lookup_surah(&surah.to_string());
    let payload = serde_json::json!({
        "verse": verse,
        "surah": meta,
    });
    serde_wasm_bindgen::to_value(&payload).map_err(|e| JsValue::from_str(&e.to_string()))
}

#[wasm_bindgen]
pub fn lookup_hadith(collection: &str, number: u32) -> Result<JsValue, JsValue> {
    let Some(h) = TakhrijEngine::global().lookup_hadith(collection, number) else {
        return Ok(JsValue::NULL);
    };
    serde_wasm_bindgen::to_value(h).map_err(|e| JsValue::from_str(&e.to_string()))
}

#[wasm_bindgen]
pub fn search_mathur(query: &str) -> Result<JsValue, JsValue> {
    let results = TakhrijEngine::global().search_mathur(query);
    serde_wasm_bindgen::to_value(&results).map_err(|e| JsValue::from_str(&e.to_string()))
}

#[wasm_bindgen]
pub fn list_advisories() -> Result<JsValue, JsValue> {
    let advs = TakhrijEngine::global().advisories();
    serde_wasm_bindgen::to_value(advs).map_err(|e| JsValue::from_str(&e.to_string()))
}

#[wasm_bindgen]
pub fn corpus_stats() -> Result<JsValue, JsValue> {
    let stats = TakhrijEngine::global().stats();
    serde_wasm_bindgen::to_value(&stats).map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Exposes the live cross-lingual consonantal skeleton transformer so users and developers
/// can inspect how Arabic and Turkish/English transliterations map to the same phonetic space!
#[wasm_bindgen]
pub fn phonetic_skeleton(input: &str, is_arabic: bool) -> String {
    if is_arabic {
        arabic_to_skeleton(input)
    } else {
        latin_to_skeleton(input)
    }
}
