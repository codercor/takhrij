use takhrij_core::TakhrijEngine;
use takhrij_core::types::{DiagnosticCode, OverallVerdict};

#[test]
fn second_verse_of_every_surah_survives_arabic_intro() {
    let engine = TakhrijEngine::global();
    for s in 1..=114 {
        let verse = &engine.lookup_quran(s, 2).unwrap().text_ar;
        let text = format!("قال الله تعالى: ﴿{verse}﴾");
        let report = engine.verify(&text);
        assert_eq!(report.verdict, OverallVerdict::Verified, "{s}:2 {report:?}");
        assert_eq!(report.diagnostics.len(), 1, "{s}:2");
        let d = &report.diagnostics[0];
        assert_eq!(d.code, DiagnosticCode::QurExact);
        assert_eq!(d.matched_text, *verse);
        assert_eq!(&text[d.span.start..d.span.end], verse);
    }
}

#[test]
fn framing_is_separate_from_quote_and_preserves_original_offsets() {
    let engine = TakhrijEngine::global();
    let quote = "قُلْ هُوَ ٱللَّهُ أَحَدٌ";
    for (before, after) in [
        ("قال الله تعالى: ", ""),
        ("قَالَ ٱللَّهُ تَعَالَىٰ: ﴿", "﴾"),
        ("قال تعالى «", "»"),
        ("يقول الله عز وجل: “", "”"),
        ("قال تعالى:\n", ""),
        ("قال الله سبحانه وتعالى، ", "."),
        ("قال ﷲ تعالى: \"", "\""),
        ("﴿", "﴾"),
    ] {
        let text = format!("{before}{quote}{after}");
        let report = engine.verify(&text);
        assert_eq!(
            report.verdict,
            OverallVerdict::Verified,
            "{text}: {report:?}"
        );
        let d = &report.diagnostics[0];
        assert_eq!(d.code, DiagnosticCode::QurExact);
        assert_eq!(d.span.start, before.len());
        assert_eq!(d.span.end, before.len() + quote.len());
        assert_eq!(d.span.line, before.matches('\n').count() + 1);
        assert_eq!(
            d.span.column,
            before.rsplit('\n').next().unwrap().chars().count() + 1
        );
        assert_eq!(d.matched_text, quote);
    }
}

#[test]
fn separate_quotations_are_not_fused_into_a_splice() {
    let text = "قال تعالى: ﴿قل هو الله أحد﴾ وقال تعالى: ﴿إنا أعطيناك الكوثر﴾";
    let report = TakhrijEngine::global().verify(text);
    assert_eq!(report.verdict, OverallVerdict::Verified);
    assert_eq!(report.verified_count, 2);
    assert_eq!(report.diagnostics[0].matched_text, "قل هو الله أحد");
    assert_eq!(report.diagnostics[1].matched_text, "إنا أعطيناك الكوثر");
}

#[test]
fn wrapper_does_not_hide_other_claims_or_errors() {
    let engine = TakhrijEngine::global();
    for text in [
        "قال تعالى: ﴿قل هو الله أحد﴾ وهذا يضمن الغنى",
        "هذا مضمون. قال الله تعالى: ﴿قل هو الله أحد﴾",
        "Bu kesin zenginlik getirir. قال تعالى: ﴿قل هو الله أحد﴾",
    ] {
        let report = engine.verify(text);
        assert_eq!(
            report.verdict,
            OverallVerdict::PartiallyVerified,
            "{text} {report:?}"
        );
        assert!(report.coverage.uncovered_non_trivial_text);
        assert!(
            report
                .diagnostics
                .iter()
                .any(|d| d.code == DiagnosticCode::QurExact)
        );
    }
    let report = engine.verify("قال تعالى: ﴿قل هو الله أحد إنا أعطيناك الكوثر﴾");
    assert_eq!(report.verdict, OverallVerdict::Flagged);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::QurSpliced)
    );
    let hadith = engine.verify("قال الله تعالى: ﴿إنما الأعمال بالنيات وإنما لكل امرئ ما نوى﴾");
    assert_ne!(hadith.verdict, OverallVerdict::Verified);
}

#[test]
fn audit5_arabic_neutral_source_label_and_intro_guard() {
    use takhrij_core::questions::{AskRequestV2, Locale};

    let engine = TakhrijEngine::global();
    let seq_1220 = engine
        .ask_v2(&AskRequestV2 {
            schema_version: 2,
            question: "hadith:muslim:seq:1220".to_string(),
            input_locale: Locale::Tr,
            output_locale: Locale::Ar,
            previous_topic: None,
        })
        .unwrap();
    let seq_1354 = engine
        .ask_v2(&AskRequestV2 {
            schema_version: 2,
            question: "hadith:muslim:seq:1354".to_string(),
            input_locale: Locale::Tr,
            output_locale: Locale::Ar,
            previous_topic: None,
        })
        .unwrap();
    let ar_1220 = engine
        .ask_v2(&AskRequestV2 {
            schema_version: 2,
            question: "hadith:muslim:arabic:1220".to_string(),
            input_locale: Locale::Tr,
            output_locale: Locale::Ar,
            previous_topic: None,
        })
        .unwrap();

    // 1. Neutral Arabic source label `المصدر:` after a verified hadith -> Verified
    let ok_seq = format!(
        "{}\nالمصدر: {}",
        seq_1220.evidence[0].arabic, seq_1220.evidence[0].reference
    );
    let rep_ok = engine.verify(&ok_seq);
    assert_eq!(rep_ok.verdict, OverallVerdict::Verified, "{rep_ok:?}");
    assert!(
        !rep_ok
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::HadRefMismatch)
    );

    // 2. Neutral Arabic source label `المصدر:` with mismatched number/scheme -> Flagged (HAD-REF-MISMATCH)
    let bad_seq = format!(
        "{}\nالمصدر: {}",
        seq_1220.evidence[0].arabic, seq_1354.evidence[0].reference
    );
    let rep_bad = engine.verify(&bad_seq);
    assert_eq!(rep_bad.verdict, OverallVerdict::Flagged, "{rep_bad:?}");
    assert!(
        rep_bad
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::HadRefMismatch),
        "{rep_bad:?}"
    );
    let bad_cross = format!(
        "{}\nالمصدر: {}",
        seq_1220.evidence[0].arabic, ar_1220.evidence[0].reference
    );
    let rep_cross = engine.verify(&bad_cross);
    assert_eq!(rep_cross.verdict, OverallVerdict::Flagged, "{rep_cross:?}");
    assert!(
        rep_cross
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::HadRefMismatch),
        "{rep_cross:?}"
    );

    // 3. Quran-only intro (`قال الله تعالى:`) still NEVER verifies a hadith!
    let fake_intro = format!("قال الله تعالى: «{}»", seq_1354.evidence[0].arabic);
    let rep_intro = engine.verify(&fake_intro);
    assert_ne!(rep_intro.verdict, OverallVerdict::Verified, "{rep_intro:?}");
}
