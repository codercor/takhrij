use takhrij_core::TakhrijEngine;
use takhrij_core::types::{DiagnosticCode, OverallVerdict};

#[test]
fn every_surah_name_binds_to_the_matching_numeric_reference() {
    let engine = TakhrijEngine::global();
    for number in 1..=114 {
        let meta = engine.lookup_surah(&number.to_string()).unwrap();
        let verse = &engine.lookup_quran(number, 1).unwrap().text_ar;
        for prefix in [
            format!("Surah {} {number}:1", meta.name_en),
            format!("{} suresi {number}:1", meta.name_tr),
            format!("{}, {number}/1", meta.name_tr),
            format!("{}, {number}:1", meta.name_tr),
        ] {
            let report = engine.verify(&format!("{prefix}: {verse}"));
            assert_eq!(report.verdict, OverallVerdict::Verified, "{prefix}");
            assert_eq!(report.coverage.unresolved_citations, 0, "{prefix}");
            assert!(
                report
                    .diagnostics
                    .iter()
                    .any(|d| d.code == DiagnosticCode::QurExact
                        && d.reference
                            .as_deref()
                            .is_some_and(|r| r.starts_with(&format!("Quran {number}:1 ")))),
                "{prefix}"
            );
        }
    }
}

#[test]
fn all_contradictory_names_are_flagged_even_with_a_matching_verse() {
    let engine = TakhrijEngine::global();
    for number in (1..=114).filter(|&n| n != 112) {
        let meta = engine.lookup_surah(&number.to_string()).unwrap();
        for prefix in [
            format!("Surah {} 112:1", meta.name_en),
            format!("{} suresi 112:1", meta.name_tr),
            format!("سورة {} ١١٢:١", meta.name_ar),
        ] {
            let report = engine.verify(&format!("{prefix} قل هو الله أحد"));
            assert_eq!(report.verdict, OverallVerdict::Flagged, "{prefix}");
            assert!(
                report
                    .diagnostics
                    .iter()
                    .any(|d| d.code == DiagnosticCode::QurRefMismatch && d.matched_text == prefix),
                "{prefix}"
            );
        }
    }
}

#[test]
fn mismatch_is_intrinsic_to_the_reference_and_retains_original_offsets() {
    let engine = TakhrijEngine::global();
    for citation in [
        "Bakara, 112/1",
        "İhlâs 2:255",
        "Kur’an Al-Baqarah 112:1",
        "Bakara: 112:1",
        "Âl-i İmrân sûresi, ٢/١–٢",
        "Beni İsrail 2:1",
        "سورة آل عمران ٢:١",
        "البقرة ۱۱۲/۱",
    ] {
        let input = format!("Örnek\n🔎 ({citation})");
        let report = engine.verify(&input);
        let errors: Vec<_> = report
            .diagnostics
            .iter()
            .filter(|d| d.code == DiagnosticCode::QurRefMismatch)
            .collect();
        assert_eq!(errors.len(), 1, "{citation}");
        let d = errors[0];
        assert_eq!(d.matched_text, citation);
        assert_eq!(&input[d.span.start..d.span.end], citation);
        assert_eq!((d.span.line, d.span.column), (2, 4));
    }
}

#[test]
fn slash_ranges_participate_in_bounds_and_quote_checks() {
    let engine = TakhrijEngine::global();
    for text in [
        "İhlas, 112/1–2: قل هو الله أحد الله الصمد",
        "Bakara 2 / 255: الله لا إله إلا هو الحي القيوم",
        "Bakara,2/255: الله لا إله إلا هو الحي القيوم",
        "Kur'an 112/1: قل هو الله أحد",
        "112/1: قل هو الله أحد",
        "قل هو الله أحد (112/1)",
        "İhlâs ١١٢/١: قل هو الله أحد",
        "سورة الإخلاص ١١٢:١: قل هو الله أحد",
        "سورة البقرة ٢/٢٥٥: الله لا إله إلا هو الحي القيوم",
        "الإخلاص ١١٢/١: قل هو الله أحد",
    ] {
        assert_eq!(
            engine.verify(text).verdict,
            OverallVerdict::Verified,
            "{text}"
        );
    }
    for text in [
        "Bakara, 2/295",
        "Bakara 2/0",
        "İhlâs 112/3-1",
        "Bakara 2/285-287",
    ] {
        let report = engine.verify(text);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == DiagnosticCode::QurInvalidRef && d.matched_text == text),
            "{text}"
        );
    }
    let report = engine.verify("Bakara, 2/255: قل هو الله أحد");
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::QurRefMismatch)
    );
}

#[test]
fn named_reference_cannot_cover_preceding_claims() {
    let engine = TakhrijEngine::global();
    let verse = &engine.lookup_quran(2, 255).unwrap().text_ar;
    for citation in [
        "Bakara 255",
        "Al-Baqarah 255",
        "Bakara, 2/255",
        "Bakara 2:255",
    ] {
        let report = engine.verify(&format!("Yalan {citation}: {verse}"));
        assert_eq!(
            report.verdict,
            OverallVerdict::PartiallyVerified,
            "{citation}"
        );
        assert!(report.coverage.uncovered_non_trivial_text);
        assert_eq!(report.coverage.unresolved_citations, 0);
    }
    let report = engine.verify("Çelişki Bakara ٢٩٥");
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::QurInvalidRef && d.matched_text == "Bakara ٢٩٥")
    );
}

#[test]
fn slash_dates_paths_and_fractions_do_not_become_citations() {
    let engine = TakhrijEngine::global();
    for text in [
        "12/12/2026",
        "Cuma 12/12/2026 toplantı var.",
        "Kur'an çalışması 12/12/2026 tarihinde.",
        "Bakara 2026/12/31",
        "1/2 cup of water",
        "https://example.org/2/295",
        "Bakara 2/295/index.html",
        "Bakara 2/295.md",
        "سورة البقرة ٢٠٢٦/١٢/٣١",
        "Kur'an için 3/4 sayfa yazdım.",
        "Quran docs/2/295.md",
        "Opening 12/15 files",
        "Psalm 119:105",
    ] {
        let report = engine.verify(text);
        assert_eq!(report.coverage.unresolved_citations, 0, "{text}");
        assert_eq!(report.error_count, 0, "{text}");
    }
}
