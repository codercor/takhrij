use takhrij_core::TakhrijEngine;
use takhrij_core::types::{DiagnosticCode, OverallVerdict};

const MATN: &str = "إنما الأعمال بالنيات وإنما لكل امرئ ما نوى";
const IKHLAS: &str = "قل هو الله أحد";

#[test]
fn text_found_elsewhere_does_not_evidence_an_unavailable_source() {
    let engine = TakhrijEngine::global();
    for collection in [
        "Tirmidhi",
        "Abu Dawud",
        "Nasai",
        "Ibn Majah",
        "Muwatta",
        "Musnad Ahmad",
        "Riyad as-Salihin",
        "Hisn al-Muslim",
        "Al-Adab al-Mufrad",
    ] {
        let citation = format!("{collection} 42");
        let r = engine.verify(&format!("{citation}: {MATN}"));
        assert_eq!(r.verdict, OverallVerdict::PartiallyVerified, "{citation}");
        assert_eq!(r.coverage.unresolved_citations, 1);
        assert!(
            r.diagnostics
                .iter()
                .any(|d| d.code == DiagnosticCode::HadVerified)
        );
        assert!(
            r.diagnostics
                .iter()
                .any(|d| d.code.as_str() == "HAD-REF-UNVERIFIED" && d.matched_text == citation)
        );
    }
    assert_eq!(
        engine.verify(&format!("Bukhari 1: {MATN}")).verdict,
        OverallVerdict::Verified
    );
    assert_eq!(
        engine.verify(&format!("Bukhari 42: {MATN}")).verdict,
        OverallVerdict::Flagged
    );
    assert_eq!(
        engine.verify(&format!("Tirmidhi 9999: {MATN}")).verdict,
        OverallVerdict::Flagged
    );
    let mixed = engine.verify(&format!("{MATN} (Bukhari 1, Tirmidhi 42)"));
    assert_eq!(mixed.verdict, OverallVerdict::PartiallyVerified);
    assert_eq!(mixed.coverage.unresolved_citations, 1);
}

#[test]
fn only_a_recognized_title_is_framing() {
    let engine = TakhrijEngine::global();
    let verse = &engine.lookup_quran(2, 255).unwrap().text_ar;
    for title in ["Ayetel Kürsi", "Ayat al-Kursi", "Ayatul Kursi"] {
        let labeled = format!("{title}: {verse}");
        assert_eq!(engine.verify(&labeled).verdict, OverallVerdict::Verified);
        for extra in [
            "Bunu okuyanın tüm borçları kesin silinir.",
            "This guarantees wealth.",
            "هذا ادعاء إضافي",
        ] {
            let r = engine.verify(&format!("{extra} {labeled}"));
            assert_eq!(r.verdict, OverallVerdict::PartiallyVerified, "{extra}");
            assert!(r.coverage.uncovered_non_trivial_text);
        }
        assert_eq!(
            engine.verify(&format!("{title}: {IKHLAS}")).verdict,
            OverallVerdict::Flagged
        );
    }
}

#[test]
fn phonetics_and_mentions_cannot_hide_unchecked_prose() {
    let engine = TakhrijEngine::global();
    for line in [
        "Kul huvallahu ehad",
        "Hasbinallah ve nimel vekil. Bu dua kesin zenginlik getirir.",
        "Kenzül Arş duası uydurmadır.",
    ] {
        let r = engine.verify(&format!("{IKHLAS}\n{line}"));
        assert_eq!(r.verdict, OverallVerdict::PartiallyVerified, "{line}");
        assert!(r.coverage.uncovered_non_trivial_text);
    }
}

#[test]
fn source_labels_and_other_writing_systems_are_not_ignored() {
    let engine = TakhrijEngine::global();
    for text in [
        format!("Hadis: {IKHLAS}"),
        format!("Ayet: {MATN}"),
        format!("Это гарантирует богатство. {IKHLAS}"),
        format!("财富 {IKHLAS}"),
        format!("Hadis: {IKHLAS}\nAyet: {MATN}"),
    ] {
        assert_eq!(
            engine.verify(&text).verdict,
            OverallVerdict::PartiallyVerified,
            "{text}"
        );
    }
    for text in [
        format!("Ayet: {IKHLAS}"),
        format!("Hadis: {MATN}"),
        format!("Ayet: {IKHLAS}\nHadis: {MATN}"),
    ] {
        assert_eq!(
            engine.verify(&text).verdict,
            OverallVerdict::Verified,
            "{text}"
        );
    }
}

#[test]
fn a_title_resolves_repeated_text_and_never_leaks_to_another_quote() {
    let engine = TakhrijEngine::global();
    let r = engine.verify("Ayetel Kürsi: الله لا إله إلا هو الحي القيوم");
    assert_eq!(r.verdict, OverallVerdict::Verified);
    assert!(
        r.diagnostics[0]
            .reference
            .as_deref()
            .unwrap()
            .starts_with("Quran 2:255 ")
    );
    let r = engine.verify("Ayetel Kürsi: لا تأخذه سنة ولا نوم\n112:1 قل هو الله أحد");
    assert_eq!(r.verdict, OverallVerdict::Verified);
    assert_eq!(r.verified_count, 2);
}

#[test]
fn muslim_sequential_number_does_not_override_the_default_edition() {
    let engine = TakhrijEngine::global();
    let matn = "جاءت امرأة إلى النبي صلى الله عليه وسلم فذكر بمثله وقال صوم شهر";
    let r = engine.verify(&format!("Müslim 2699: {matn}"));
    assert_eq!(r.verdict, OverallVerdict::Caution);
    assert_eq!(r.coverage.unresolved_citations, 1);
    assert_eq!(
        r.diagnostics
            .iter()
            .filter(|d| d.code == DiagnosticCode::HadEditionWarn)
            .count(),
        1
    );
    assert_eq!(
        engine.verify(&format!("Müslim 1149.03: {matn}")).verdict,
        OverallVerdict::Verified
    );
    assert_eq!(
        engine.verify(&format!("Müslim 2698: {matn}")).verdict,
        OverallVerdict::Flagged
    );
    let knowledge = "من سلك طريقا يلتمس فيه علما سهل الله له به طريقا إلى الجنة";
    assert_eq!(
        engine.verify(&format!("Müslim 2699: {knowledge}")).verdict,
        OverallVerdict::Verified
    );
    let alt = engine.verify(&format!("Müslim 6853: {knowledge}"));
    assert_eq!(alt.warning_count, 1);
}
