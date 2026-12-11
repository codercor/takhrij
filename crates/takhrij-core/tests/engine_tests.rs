use takhrij_core::TakhrijEngine;
use takhrij_core::types::{DiagnosticCode, OverallVerdict};

#[test]
fn loads_full_v1_corpus_quran_sahih_hadiths_duas_and_advisories() {
    let engine = TakhrijEngine::global();
    let stats = engine.stats();
    assert_eq!(stats.quran_verses, 6236);
    assert_eq!(stats.surahs, 114);
    assert!(stats.sahih_hadiths >= 14900, "got {}", stats.sahih_hadiths);
    assert_eq!(stats.mawdu_advisories, 75);
    assert!(stats.mathur_duas >= 60, "got {}", stats.mathur_duas);
    assert!(stats.hadith_collections >= 12);

    let mulk16 = engine.lookup_quran(67, 16).expect("Mulk 67:16 exists");
    assert!(mulk16.text_ar.contains("ٱلسَّمَآءِ"));

    let bukhari1 = engine
        .lookup_hadith("bukhari", 1)
        .expect("Bukhari #1 exists");
    assert!(bukhari1.text_ar.contains("الاعمال بالنيات"));
}

#[test]
fn verifies_exact_arabic_quran_verse_and_sahih_hadith() {
    let engine = TakhrijEngine::global();

    let r1 = engine.verify("قُلْ هُوَ ٱللَّهُ أَحَدٌ");
    assert_eq!(r1.verdict, OverallVerdict::Verified);
    assert!(
        r1.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::QurExact)
    );

    let r2 = engine.verify("إنما الأعمال بالنيات وإنما لكل امرئ ما نوى");
    assert_eq!(r2.verdict, OverallVerdict::Verified);
    assert!(
        r2.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::HadVerified),
        "Expected HAD-VERIFIED for Bukhari #1, got {:?}",
        r2.diagnostics
    );
}

#[test]
fn catches_corrupted_arabic_quran_verse() {
    let engine = TakhrijEngine::global();
    let r = engine.verify("الله لا اله الا هو العزيز الحكيم لا تاخذه سنة ولا نوم");
    assert_eq!(r.verdict, OverallVerdict::Flagged);
    let diag = r
        .diagnostics
        .iter()
        .find(|d| d.code == DiagnosticCode::QurCorrupt)
        .expect("should flag QUR-CORRUPT");
    assert!(!diag.word_diffs.is_empty());
}

#[test]
fn catches_spliced_non_consecutive_quran_verses() {
    let engine = TakhrijEngine::global();
    let spliced = "الله لا اله الا هو الحي القيوم لا تاخذه سنة ولا نوم الملك القدوس السلام المؤمن المهيمن العزيز الجبار المتكبر";
    let r = engine.verify(spliced);
    assert_eq!(r.verdict, OverallVerdict::Flagged);
    assert!(
        r.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::QurSpliced || d.code == DiagnosticCode::QurCorrupt),
        "Expected QUR-SPLICED or QUR-CORRUPT, got {:?}",
        r.diagnostics
    );
}

#[test]
fn catches_hallucinated_hadith_number_and_out_of_bounds_quran_ref() {
    let engine = TakhrijEngine::global();
    let r = engine.verify(
        "As reported in Sahih al-Bukhari 7842 and Quran Al-Baqarah 295, this reward is guaranteed.",
    );
    assert_eq!(r.verdict, OverallVerdict::Flagged);
    assert!(
        r.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::HadFakeRef)
    );
    assert!(
        r.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::QurInvalidRef)
    );
}

#[test]
fn catches_quran_citation_mismatch() {
    let engine = TakhrijEngine::global();
    let r = engine.verify("As stated in Quran 2:255: قُلْ هُوَ ٱللَّهُ أَحَدٌ");
    assert_eq!(r.verdict, OverallVerdict::Flagged);
    assert!(
        r.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::QurRefMismatch)
    );
}

#[test]
fn pinpoints_exact_line_number_for_multiline_turkish_hoax() {
    let engine = TakhrijEngine::global();
    let doc = "Sahih-i Buhârî 7842:\nMerhaba dünya.\nRamazan'ın başladığını ilk müjdeleyene cehennem ateşi haramdır!";
    let r = engine.verify(doc);
    let mwd = r
        .diagnostics
        .iter()
        .find(|d| d.advisory_id.as_deref() == Some("MWD-2026-0006"))
        .expect("MWD-2026-0006 should fire");
    assert_eq!(
        mwd.span.line, 3,
        "should point to line 3, got {:?}",
        mwd.span
    );
    assert!(!mwd.title_tr.is_empty());
}

#[test]
fn catches_v1_advisories_tr_and_en() {
    let engine = TakhrijEngine::global();

    let r1 = engine.verify("Haksızlık karşısında susan dilsiz şeytandır hadisi.");
    assert!(
        r1.diagnostics
            .iter()
            .any(|d| d.advisory_id.as_deref() == Some("MWD-2026-0051"))
    );

    let r2 = engine.verify("İki bayram arası nikâh kıyılmaz diyorlar.");
    assert!(
        r2.diagnostics
            .iter()
            .any(|d| d.advisory_id.as_deref() == Some("MWD-2026-0054"))
    );

    let r3 = engine.verify("Safer ayı uğursuzdur, son çarşamba 320 bin bela iner.");
    assert!(
        r3.diagnostics
            .iter()
            .any(|d| d.advisory_id.as_deref() == Some("MWD-2026-0075"))
    );
}

#[test]
fn handles_weak_wording_with_authentic_alternative_respectfully() {
    let engine = TakhrijEngine::global();
    let r = engine.verify("Cennet anaların ayakları altındadır.");
    assert_eq!(r.verdict, OverallVerdict::Caution);
    let d = r
        .diagnostics
        .iter()
        .find(|d| d.code == DiagnosticCode::MwdWeakAlt)
        .expect("should produce MWD-WEAK-ALT");
    assert_eq!(d.advisory_id.as_deref(), Some("MWD-2026-0046"));
    assert!(d.reference.as_deref().unwrap_or("").contains("3104"));
}

#[test]
fn verifies_short_and_long_transliterated_verses_and_duas() {
    let engine = TakhrijEngine::global();

    let short_v = engine.verify("Kul huvallahu ehad");
    assert_eq!(short_v.verdict, OverallVerdict::Verified);
    assert!(
        short_v
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::QurExact)
    );

    let r1 = engine.verify("Hasbinallah ve nimel vekil");
    assert_eq!(r1.verdict, OverallVerdict::Verified);

    let r2 = engine
        .verify("Rabbena atina fiddünya haseneten ve fil ahireti haseneten ve kina azabennar");
    assert_eq!(r2.verdict, OverallVerdict::Verified);

    let r3 = engine.verify("Allahümme ente rabbi la ilahe illa ente halakteni ve ene abduke");
    assert_eq!(r3.verdict, OverallVerdict::Verified);
    assert!(
        r3.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::DuaVerified)
    );
}

#[test]
fn does_not_falsely_flag_benign_personal_prayers_or_casual_text() {
    let engine = TakhrijEngine::global();

    for benign in [
        "Allah'ım aileme sağlık, huzur ve hayırlı bir iş nasip et. Amin.",
        "O Allah, forgive my shortcomings and grant me strength during my exams.",
        "Bugün hava çok güzel kahve içelim",
        "Let us meet at 14:30 tomorrow.",
    ] {
        let r = engine.verify(benign);
        assert_eq!(
            r.verdict,
            OverallVerdict::PersonalOrUnattributed,
            "False trigger on '{benign}': {:?}",
            r.diagnostics
        );
        assert_eq!(r.error_count, 0);
    }
}
