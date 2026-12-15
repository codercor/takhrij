//! Minimal copy-pasteable Rust SDK guardrail using `takhrij-core = "2.5"`.
//!
//! 1. Ground LLM prompts with verbatim Quranic & edition-aware Hadith records.
//! 2. Gate generated prose with deterministic verification (`OverallVerdict`).
//! 3. Audit V2 reference reports against pinned `request_sha256` & `bundle_sha256`.

use takhrij_core::questions::{AskRequestV2, Locale};
use takhrij_core::types::{HadithNumberScheme, OverallVerdict};
use takhrij_core::TakhrijEngine;

fn main() {
    let engine = TakhrijEngine::global();

    // 1. Pre-generation grounding: fetch verbatim text before prompting or rendering.
    let kursi = engine
        .lookup_quran(2, 255)
        .expect("Quran 2:255 must exist in embedded Tanzil corpus");
    println!("Grounded 2:255 Arabic: {}", kursi.text_ar);

    // Sahih Muslim 2699 carries sub-numbered Arabic records (2699.01 & 2699.02).
    let muslim_2699 = engine.lookup_hadith_records("muslim", "2699", HadithNumberScheme::Default);
    assert_eq!(muslim_2699.len(), 2);

    // 2. Post-LLM verification guardrail: reject fabricated citations, allow exact quotes.
    let hallucinated_llm_output = "Sahih al-Bukhari 7842: قُلْ هُوَ ٱللَّهُ أَحَدٌ";
    let bad_report = engine.verify(hallucinated_llm_output);
    assert_eq!(bad_report.verdict, OverallVerdict::Flagged);

    let verified_llm_output = "Quran 112:1: قُلْ هُوَ ٱللَّهُ أَحَدٌ";
    let good_report = engine.verify(verified_llm_output);
    assert_eq!(good_report.verdict, OverallVerdict::Verified);

    // 3. Auditable V2 reference lookup + deterministic replay verification.
    let req = AskRequestV2 {
        schema_version: 2,
        question: "Surah Al-Baqarah 2:183".to_string(),
        input_locale: Locale::En,
        output_locale: Locale::En,
        previous_topic: None,
    };
    let report = engine.ask_v2(&req).expect("valid V2 reference request");
    let replay = engine
        .verify_answer_v2(&req, &report)
        .expect("replay check should succeed");
    assert!(replay.verified);

    println!(
        "V2 bundle: {} (rules_version={})",
        report.bundle_sha256, report.rules_version
    );
}
