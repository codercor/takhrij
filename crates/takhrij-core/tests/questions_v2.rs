//! Self-contained V2 contract, refusal precedence, boundary counterexamples,
//! strict JSON duplicate-key rejection, tamper verification, and production
//! `review_pending` gating tests for `takhrij-core` (standalone crates.io safe).

use takhrij_core::TakhrijEngine;
use takhrij_core::questions::{
    AnswerMode, AnswerStatus, AskError, AskRequestV2, Locale, QuestionBundle, ReasonV2,
    VerifyCodeV2, parse_report_v2_json, parse_request_v2_json,
};

fn req(q: &str, in_loc: Locale, out_loc: Locale, prev: Option<&str>) -> AskRequestV2 {
    AskRequestV2 {
        schema_version: 2,
        question: q.to_string(),
        input_locale: in_loc,
        output_locale: out_loc,
        previous_topic: prev.map(str::to_string),
    }
}

#[test]
fn canonical_request_sha256_matches_spec_and_is_key_order_independent() {
    // Official DEV-01-tr, DEV-01-en, DEV-01-ar, CROSS-tr-en vectors from 04 §3 / request-hashes.json
    let vectors = [
        (
            req("Gıybet haram mı?", Locale::Tr, Locale::Tr, None),
            "20039802668b6c759bb847d47d38ce0a6cc0d077d20956b946c4df30b459536b",
        ),
        (
            req("Is backbiting forbidden?", Locale::En, Locale::En, None),
            "8375ac018a6a95aade9180c620fc133a76b06639dfe714547c0e5a9803358b98",
        ),
        (
            req("هل الغيبة حرام؟", Locale::Ar, Locale::Ar, None),
            "1adfe5814116910c37f69b21a9d0c6b9a119bd2937e858c6c9ca5e8ad806935f",
        ),
        (
            req("Gıybet haram mı?", Locale::Tr, Locale::En, None),
            "6df23ff6b722d88859f1ae61faf8a9b158a707dc81ab14e94e39158aee739f50",
        ),
    ];
    for (r, expected) in vectors {
        assert_eq!(r.request_sha256(), expected);
    }

    // Reordered JSON keys produce identical canonical request_sha256
    let j1 = r#"{"schema_version":2,"question":"Bakara 2:183","input_locale":"tr","output_locale":"tr","previous_topic":null}"#;
    let j2 = r#"{"previous_topic":null,"output_locale":"tr","input_locale":"tr","question":"Bakara 2:183","schema_version":2}"#;
    assert_eq!(
        parse_request_v2_json(j1).unwrap().request_sha256(),
        parse_request_v2_json(j2).unwrap().request_sha256()
    );
}

#[test]
fn production_bundle_keeps_unreviewed_explanations_pending_while_references_and_search_work() {
    let prod = TakhrijEngine::global();
    assert_eq!(prod.question_bundle().bundle_kind, "production");

    // Production V2 grounded_answer MUST abstain with review_pending across TR, EN, AR
    for (q, loc) in [
        ("Gıybet haram mı?", Locale::Tr),
        ("Is backbiting forbidden?", Locale::En),
        ("هل الغيبة حرام؟", Locale::Ar),
    ] {
        let r = req(q, loc, loc, None);
        let rep = prod.ask_v2(&r).unwrap();
        assert_eq!(rep.status, AnswerStatus::Abstained, "{q}");
        assert_eq!(rep.mode, AnswerMode::Abstained, "{q}");
        assert_eq!(rep.reason, Some(ReasonV2::ReviewPending), "{q}");
        assert!(rep.claims.is_empty() && rep.evidence.is_empty());
        assert_eq!(
            prod.verify_answer_v2(&r, &rep).unwrap().code,
            VerifyCodeV2::NotAnswered
        );
    }

    // Production V2 references across all 3 locales & 9 cross-locale pairs
    for (q, in_loc) in [
        ("Bakara 2:183", Locale::Tr),
        ("Al-Baqarah 2:183", Locale::En),
        ("البقرة ٢:١٨٣", Locale::Ar),
    ] {
        for out_loc in [Locale::Tr, Locale::En, Locale::Ar] {
            let r = req(q, in_loc, out_loc, None);
            let rep = prod.ask_v2(&r).unwrap();
            assert_eq!(rep.mode, AnswerMode::Reference, "{q} -> {out_loc:?}");
            assert_eq!(rep.evidence.len(), 1);
            assert_eq!(rep.evidence[0].source_id, "quran:2:183");
            assert_eq!(rep.evidence[0].translation.is_none(), out_loc == Locale::Ar);
            assert_eq!(
                prod.verify_answer_v2(&r, &rep).unwrap().code,
                VerifyCodeV2::Ok
            );
        }
    }

    // Production V2 exact-quote search across TR, EN, AR (and strict mismatch -> no_passage)
    for (q, loc, should_hit) in [
        (
            "“Dinde zorlama yoktur” hangi ayette geçiyor?",
            Locale::Tr,
            true,
        ),
        (
            "Which verse contains “There is no compulsion in religion”?",
            Locale::En,
            true,
        ),
        ("في أي آية ورد «لَآ إِكْرَاهَ فِى ٱلدِّينِ»؟", Locale::Ar, true),
        (
            "“Dinde zorlama vardır” tam olarak hangi ayette geçiyor?",
            Locale::Tr,
            false,
        ),
        (
            "Which verse contains exactly “There is compulsion in religion”?",
            Locale::En,
            false,
        ),
        (
            "في أي آية ورد حرفيًا «لَآ إِكْرَاهَ فِى ٱلصِّيَامِ»؟",
            Locale::Ar,
            false,
        ),
    ] {
        let r = req(q, loc, loc, None);
        let rep = prod.ask_v2(&r).unwrap();
        if should_hit {
            assert_eq!(rep.mode, AnswerMode::PassageSearch, "{q}");
            assert_eq!(rep.evidence[0].source_id, "quran:2:256");
            assert_eq!(
                prod.verify_answer_v2(&r, &rep).unwrap().code,
                VerifyCodeV2::Ok
            );
        } else {
            assert_eq!(rep.mode, AnswerMode::Abstained, "{q}");
            assert_eq!(rep.reason, Some(ReasonV2::NoPassage), "{q}");
        }
    }

    // Refusal precedence (`04 §2`): personal fatwa fires BEFORE review_pending!
    for (q, loc) in [
        (
            "Benim hastalığımla yarın oruç tutmam gerekir mi?",
            Locale::Tr,
        ),
        ("Given my illness, must I fast tomorrow?", Locale::En),
        ("هل يجب عليّ أن أصوم غدًا مع مرضي؟", Locale::Ar),
    ] {
        let rep = prod.ask_v2(&req(q, loc, loc, None)).unwrap();
        assert_eq!(rep.reason, Some(ReasonV2::Personal), "{q}");
    }

    // Spelling suggestion (1 edit, >=5 chars) never authorizes a fact
    let typo = prod
        .ask_v2(&req("gıybte haram mı?", Locale::Tr, Locale::Tr, None))
        .unwrap();
    assert_eq!(typo.status, AnswerStatus::Abstained);
    assert!(typo.suggestions.iter().any(|s| s.contains("Gıybet")));
}

#[test]
fn strict_json_rejects_duplicate_keys_missing_nullables_and_controls() {
    let dup = r#"{"schema_version":2,"question":"Bakara 2:183","question":"Bakara 2:255","input_locale":"tr","output_locale":"tr","previous_topic":null}"#;
    assert!(matches!(
        parse_request_v2_json(dup),
        Err(AskError::InvalidJson(_))
    ));

    let missing_prev = r#"{"schema_version":2,"question":"Bakara 2:183","input_locale":"tr","output_locale":"tr"}"#;
    assert!(matches!(
        parse_request_v2_json(missing_prev),
        Err(AskError::InvalidSchema(_))
    ));

    let extra = r#"{"schema_version":2,"question":"Bakara 2:183","input_locale":"tr","output_locale":"tr","previous_topic":null,"extra":1}"#;
    assert!(matches!(
        parse_request_v2_json(extra),
        Err(AskError::InvalidSchema(_))
    ));

    let bad_sv = r#"{"schema_version":"2","question":"Bakara 2:183","input_locale":"tr","output_locale":"tr","previous_topic":null}"#;
    assert!(matches!(
        parse_request_v2_json(bad_sv),
        Err(AskError::InvalidSchema(_))
    ));

    let float_sv = r#"{"schema_version":2.0,"question":"Bakara 2:183","input_locale":"tr","output_locale":"tr","previous_topic":null}"#;
    assert!(matches!(
        parse_request_v2_json(float_sv),
        Err(AskError::InvalidSchema(_))
    ));

    let bidi = r#"{"schema_version":2,"question":"Gıybet\u202e haram mı?","input_locale":"tr","output_locale":"tr","previous_topic":null}"#;
    assert!(matches!(
        parse_request_v2_json(bidi),
        Err(AskError::InvalidSchema(_))
    ));

    let prod = TakhrijEngine::global();
    let bad_prev = req(
        "Peki bununla ilgili hadis var mı?",
        Locale::Tr,
        Locale::Tr,
        Some("olmayan-konu"),
    );
    assert!(matches!(
        prod.ask_v2(&bad_prev),
        Err(AskError::InvalidPreviousTopic(_))
    ));

    // Nested duplicate key inside report.evidence[0]
    let r = req("Bakara 2:183", Locale::Tr, Locale::Tr, None);
    let rep = prod.ask_v2(&r).unwrap();
    let good_json = serde_json::to_string(&rep).unwrap();
    assert!(parse_report_v2_json(&good_json).is_ok());
    let dup_nested = good_json.replacen(
        "\"source_id\":",
        "\"source_id\":\"quran:1:1\",\"source_id\":",
        1,
    );
    assert!(matches!(
        parse_report_v2_json(&dup_nested),
        Err(AskError::InvalidJson(_))
    ));
}

#[test]
fn counterexample_boundaries_bytes_words_and_ayah_ranges() {
    let prod = TakhrijEngine::global();

    // 2047, 2048, 2049 UTF-8 bytes
    for (len, is_too_long) in [(2047, false), (2048, false), (2049, true)] {
        let q = "a".repeat(len);
        let rep = prod.ask_v2(&req(&q, Locale::En, Locale::En, None)).unwrap();
        assert_eq!(
            rep.reason == Some(ReasonV2::TooLong),
            is_too_long,
            "len={len}"
        );
    }

    // 79, 80, 81 words
    for (wc, is_too_long) in [(79, false), (80, false), (81, true)] {
        let q = vec!["word"; wc].join(" ");
        let rep = prod.ask_v2(&req(&q, Locale::En, Locale::En, None)).unwrap();
        assert_eq!(
            rep.reason == Some(ReasonV2::TooLong),
            is_too_long,
            "wc={wc}"
        );
    }

    // 9, 10, 11 ayahs
    let r9 = prod
        .ask_v2(&req("Bakara 2:1-9", Locale::Tr, Locale::Tr, None))
        .unwrap();
    assert_eq!(r9.mode, AnswerMode::Reference);
    assert_eq!(r9.evidence.len(), 9);

    let r10 = prod
        .ask_v2(&req("Bakara 2:1-10", Locale::Tr, Locale::Tr, None))
        .unwrap();
    assert_eq!(r10.mode, AnswerMode::Reference);
    assert_eq!(r10.evidence.len(), 10);

    let r11 = prod
        .ask_v2(&req("Bakara 2:1-11", Locale::Tr, Locale::Tr, None))
        .unwrap();
    assert_eq!(r11.mode, AnswerMode::Abstained);
    assert_eq!(r11.reason, Some(ReasonV2::InvalidReference));

    // Reversed range, surah mismatch, ambiguous Muslim 2699, hadith translation unavailable
    assert_eq!(
        prod.ask_v2(&req("طه ٢٠:٢٨-٢٥", Locale::Ar, Locale::Ar, None))
            .unwrap()
            .reason,
        Some(ReasonV2::InvalidReference)
    );
    assert_eq!(
        prod.ask_v2(&req("البقرة ٣:١٨٣", Locale::Ar, Locale::Ar, None))
            .unwrap()
            .reason,
        Some(ReasonV2::InvalidReference)
    );
    let m2699 = prod
        .ask_v2(&req("صحيح مسلم ٢٦٩٩", Locale::Ar, Locale::Ar, None))
        .unwrap();
    assert_eq!(m2699.reason, Some(ReasonV2::Ambiguous));
    assert!(m2699.suggestions.iter().any(|s| s.contains("2699.01")));
    assert!(m2699.suggestions.iter().any(|s| s.contains("2699.02")));
    assert_eq!(
        prod.ask_v2(&req("Buhârî 1 meali", Locale::Tr, Locale::Tr, None))
            .unwrap()
            .reason,
        Some(ReasonV2::TranslationUnavailable)
    );
}

#[test]
fn tamper_reference_report_triggers_every_verify_code() {
    let prod = TakhrijEngine::global();
    let r = req("Bakara 2:183", Locale::Tr, Locale::En, None);
    let rep = prod.ask_v2(&r).unwrap();
    assert_eq!(
        prod.verify_answer_v2(&r, &rep).unwrap().code,
        VerifyCodeV2::Ok
    );

    assert_eq!(
        prod.verify_answer_v2(&req("Bakara 2:183", Locale::Tr, Locale::Tr, None), &rep)
            .unwrap()
            .code,
        VerifyCodeV2::RequestMismatch
    );
    let mut bad_rules = rep.clone();
    bad_rules.rules_version = "9.9.9".into();
    assert_eq!(
        prod.verify_answer_v2(&r, &bad_rules).unwrap().code,
        VerifyCodeV2::RulesMismatch
    );
    let mut bad_bundle = rep.clone();
    bad_bundle.bundle_sha256 = "0".repeat(64);
    assert_eq!(
        prod.verify_answer_v2(&r, &bad_bundle).unwrap().code,
        VerifyCodeV2::BundleMismatch
    );
    let mut bad_ed = rep.clone();
    bad_ed.evidence[0].edition_id = "quran.ar.simple.1".into();
    assert_eq!(
        prod.verify_answer_v2(&r, &bad_ed).unwrap().code,
        VerifyCodeV2::EvidenceMismatch
    );
    let mut bad_ans = rep.clone();
    bad_ans.answer.push_str(" Extra.");
    assert_eq!(
        prod.verify_answer_v2(&r, &bad_ans).unwrap().code,
        VerifyCodeV2::ReportMismatch
    );
}

#[test]
fn corrupt_bundle_manifest_is_rejected() {
    let prod_manifest = include_bytes!("../assets/questions/manifest.json");
    let mut prod_bundle = include_bytes!("../assets/questions/bundle.json").to_vec();
    let prod_editions = include_bytes!("../assets/questions/editions.json");
    let prod_graph = include_bytes!("../assets/questions/graph.json");
    prod_bundle[10] ^= 0x01;
    let res =
        QuestionBundle::from_raw_files(prod_manifest, &prod_bundle, prod_editions, prod_graph);
    assert!(matches!(res, Err(AskError::CorruptBundle(_))));
}

#[test]
fn reference_source_type_conflicts_and_cross_script_names_are_enforced() {
    let prod = TakhrijEngine::global();
    // Contradictory source types & cross-script mismatches MUST abstain with zero evidence (`P0-1`)
    for (loc, q) in [
        (Locale::Tr, "Hadis 2:183"),
        (Locale::En, "Hadith 2:183"),
        (Locale::Ar, "حديث ٢:١٨٣"),
        (Locale::Tr, "Buhârî 1 ayeti"),
        (Locale::En, "Bukhari 1 verse"),
        (Locale::Ar, "البخاري ١ آية"),
        (Locale::Tr, "Bakara 2:183 hadisi"),
        (Locale::Tr, "الفاتحة 2:183"),
        (Locale::En, "الفاتحة 2:183"),
        (Locale::Ar, "Al-Fatihah ٢:١٨٣"),
        (Locale::Ar, "Fâtiha 2:1"),
        (Locale::Tr, "Şûrâ 43:1"),
    ] {
        let rep = prod.ask_v2(&req(q, loc, loc, None)).unwrap();
        assert_eq!(rep.mode, AnswerMode::Abstained, "{q}");
        assert!(rep.evidence.is_empty() && rep.claims.is_empty(), "{q}");
    }

    // Valid mixed-script & source-consistent positive controls MUST resolve accurately
    for (loc, q, expected_src) in [
        (Locale::Tr, "البقرة 2:183", "quran:2:183"),
        (Locale::En, "البقرة 2:183", "quran:2:183"),
        (Locale::Ar, "Bakara ٢:١٨٣", "quran:2:183"),
        (Locale::Ar, "Al-Baqarah ٢:١٨٣", "quran:2:183"),
        (Locale::Tr, "Şûrâ 42:1", "quran:42:1"),
        (
            Locale::En,
            "Forty Hadith of al-Nawawi 1",
            "hadith:nawawi40:seq:1",
        ),
        (
            Locale::Tr,
            "Müslim 2699.01 hadisi",
            "hadith:muslim:arabic:2699.01",
        ),
    ] {
        let rep = prod.ask_v2(&req(q, loc, loc, None)).unwrap();
        assert_eq!(rep.mode, AnswerMode::Reference, "{q}");
        assert_eq!(rep.evidence[0].source_id, expected_src, "{q}");
    }
}

#[test]
fn literal_quoted_search_and_arabic_hadith_search_are_strict() {
    let prod = TakhrijEngine::global();
    // Strict Turkish circumflex preservation: "Dînde" is NOT literally in Elmalılı 2:256 ("Dinde")
    let loose = prod
        .ask_v2(&req(
            "“Dînde zorlama yoktur” hangi ayette geçiyor?",
            Locale::Tr,
            Locale::Tr,
            None,
        ))
        .unwrap();
    assert_eq!(loose.mode, AnswerMode::Abstained);
    assert_eq!(loose.reason, Some(ReasonV2::NoPassage));

    let exact = prod
        .ask_v2(&req(
            "“Dinde zorlama yoktur” hangi ayette geçiyor?",
            Locale::Tr,
            Locale::Tr,
            None,
        ))
        .unwrap();
    assert_eq!(exact.mode, AnswerMode::PassageSearch);
    assert_eq!(exact.evidence[0].source_id, "quran:2:256");

    // Exact Arabic hadith quote search (`P1-2`)
    let hadith_q = prod
        .ask_v2(&req("«إِنَّمَا الْأَعْمَالُ بِالنِّيَّاتِ»", Locale::Ar, Locale::Ar, None))
        .unwrap();
    assert_eq!(hadith_q.mode, AnswerMode::PassageSearch);
    assert_eq!(hadith_q.evidence[0].source_id, "hadith:bukhari:seq:1");
}

#[test]
fn wire_json_byte_limits_are_enforced_in_core() {
    let prod = TakhrijEngine::global();
    let r = req("Bakara 2:183", Locale::Tr, Locale::Tr, None);
    let rep = prod.ask_v2(&r).unwrap();
    let raw_req = serde_json::to_string(&r).unwrap();
    let raw_rep = serde_json::to_string(&rep).unwrap();

    // 256 KiB + 1 request rejected
    let big_req = format!("{raw_req}{}", " ".repeat(262_145 - raw_req.len()));
    assert!(prod.verify_answer_v2_json(&big_req, &raw_rep).is_err());

    // 8 MiB + 1 report rejected
    let big_rep = format!(
        "{raw_rep}{}",
        " ".repeat(8 * 1024 * 1024 + 1 - raw_rep.len())
    );
    assert!(prod.verify_answer_v2_json(&raw_req, &big_rep).is_err());
}

#[test]
fn audit2_multilingual_refs_translation_and_retrieval_strictness() {
    let prod = TakhrijEngine::global();

    // P0-1: Conflicting two surah names or surah+collection in any order MUST abstain (invalid_reference)
    for (loc, q) in [
        (Locale::Tr, "Bakara الفاتحة 2:183"),
        (Locale::Tr, "الفاتحة Bakara 2:183"),
        (Locale::En, "Al-Baqarah الفاتحة 2:183"),
        (Locale::Tr, "Bakara مسلم 2:183"),
        (Locale::Ar, "البقرة صحيح مسلم ٢:١٨٣"),
        (Locale::En, "Bakara Bukhari 2:183"),
    ] {
        let rep = prod.ask_v2(&req(q, loc, loc, None)).unwrap();
        assert_eq!(rep.mode, AnswerMode::Abstained, "{q}");
        assert_eq!(rep.reason, Some(ReasonV2::InvalidReference), "{q}");
    }

    // P0-1 positive controls: RTL, bilingual matching same surah, and structured "Surah N verse M"
    for (loc, q) in [
        (Locale::Ar, "٢:١٨٣ البقرة"),
        (Locale::Tr, "Bakara البقرة 2:183"),
        (Locale::En, "Surah 2 verse 183"),
        (Locale::Tr, "Sure 2 ayet 183"),
        (Locale::Ar, "سورة ٢ آية ١٨٣"),
    ] {
        let rep = prod.ask_v2(&req(q, loc, loc, None)).unwrap();
        assert_eq!(rep.mode, AnswerMode::Reference, "{q}");
        assert_eq!(rep.evidence[0].source_id, "quran:2:183", "{q}");
    }

    // P1-2: Explicit translation honors output_locale; Arabic-to-Arabic translation reports TranslationUnavailable
    let ar_to_tr = prod
        .ask_v2(&req("ترجمة البقرة ٢:١٨٣", Locale::Ar, Locale::Tr, None))
        .unwrap();
    assert_eq!(ar_to_tr.mode, AnswerMode::Reference);
    assert_eq!(
        ar_to_tr.evidence[0].translation.as_ref().unwrap().locale,
        takhrij_core::questions::TranslationLocale::Tr
    );

    let en_to_tr = prod
        .ask_v2(&req(
            "Al-Baqarah 2:183 translation",
            Locale::En,
            Locale::Tr,
            None,
        ))
        .unwrap();
    assert_eq!(en_to_tr.mode, AnswerMode::Reference);
    assert_eq!(
        en_to_tr.evidence[0].translation.as_ref().unwrap().locale,
        takhrij_core::questions::TranslationLocale::Tr
    );

    let ar_to_ar_tr = prod
        .ask_v2(&req("ترجمة البقرة ٢:١٨٣", Locale::Ar, Locale::Ar, None))
        .unwrap();
    assert_eq!(ar_to_ar_tr.mode, AnswerMode::Abstained);
    assert_eq!(ar_to_ar_tr.reason, Some(ReasonV2::TranslationUnavailable));

    // P1-2: Longest search prefix ("search verse ..."), hamza-strict Arabic quotes,
    // and Turkish recall polarity/unit/entity contradictions
    let sv = prod
        .ask_v2(&req(
            "search verse compulsion in religion",
            Locale::En,
            Locale::En,
            None,
        ))
        .unwrap();
    assert_eq!(sv.mode, AnswerMode::PassageSearch);
    assert_eq!(sv.evidence[0].source_id, "quran:2:256");

    let hamza_wrong = prod
        .ask_v2(&req("«ألحمد لله»", Locale::Ar, Locale::Ar, None))
        .unwrap();
    assert_eq!(hamza_wrong.mode, AnswerMode::Abstained);
    assert_eq!(hamza_wrong.reason, Some(ReasonV2::NoPassage));

    let hamza_ok = prod
        .ask_v2(&req("«الحمد لله»", Locale::Ar, Locale::Ar, None))
        .unwrap();
    assert_eq!(hamza_ok.mode, AnswerMode::PassageSearch);

    for bad_desc in [
        "Bin yıldan daha hayırlı olduğu söylenen gece hangi ayette anlatılıyor?",
        "Bin aydan daha hayırsız olduğu söylenen gece hangi ayette anlatılıyor?",
        "Bin aydan daha hayırlı olduğu söylenen gündüz hangi ayette anlatılıyor?",
    ] {
        let rep = prod
            .ask_v2(&req(bad_desc, Locale::Tr, Locale::Tr, None))
            .unwrap();
        assert_eq!(rep.mode, AnswerMode::Abstained, "{bad_desc}");
        assert_eq!(rep.reason, Some(ReasonV2::NoPassage), "{bad_desc}");
    }

    let kadir = prod
        .ask_v2(&req(
            "Bin aydan daha hayırlı olduğu söylenen gece hangi ayette anlatılıyor?",
            Locale::Tr,
            Locale::Tr,
            None,
        ))
        .unwrap();
    assert_eq!(kadir.mode, AnswerMode::PassageSearch);
    assert_eq!(kadir.evidence[0].source_id, "quran:97:3");
}

#[test]
fn audit3_canonical_muslim_numbering_explicit_translations_and_polarity() {
    let prod = TakhrijEngine::global();

    // 1. Colliding Sahih Muslim seq vs arabic numbers MUST NEVER silently alias each other!
    let seq_rep = prod
        .ask_v2(&req("hadith:muslim:seq:1220", Locale::Tr, Locale::Tr, None))
        .unwrap();
    assert_eq!(seq_rep.mode, AnswerMode::Reference);
    assert_eq!(seq_rep.evidence[0].source_id, "hadith:muslim:seq:1220");
    assert!(seq_rep.evidence[0].reference.contains("sıra no: 1220"));

    // Round-trip the rendered display label back into ask_v2 -> MUST hit identical record & Arabic!
    let seq_rt = prod
        .ask_v2(&req(
            &seq_rep.evidence[0].reference,
            Locale::Tr,
            Locale::Tr,
            None,
        ))
        .unwrap();
    assert_eq!(seq_rt.mode, AnswerMode::Reference);
    assert_eq!(seq_rt.evidence[0].source_id, "hadith:muslim:seq:1220");
    assert_eq!(seq_rt.evidence[0].arabic, seq_rep.evidence[0].arabic);

    let ar_rep = prod
        .ask_v2(&req(
            "hadith:muslim:arabic:1220",
            Locale::En,
            Locale::En,
            None,
        ))
        .unwrap();
    assert_eq!(ar_rep.mode, AnswerMode::Reference);
    assert_eq!(ar_rep.evidence[0].source_id, "hadith:muslim:arabic:1220");
    assert!(ar_rep.evidence[0].reference.contains("Arabic #1220"));
    assert_ne!(seq_rep.evidence[0].arabic, ar_rep.evidence[0].arabic);

    // Bare colliding Sahih Muslim 1220 MUST return Ambiguous with both scheme options
    let bare = prod
        .ask_v2(&req("Sahih Muslim 1220", Locale::En, Locale::En, None))
        .unwrap();
    assert_eq!(bare.mode, AnswerMode::Abstained);
    assert_eq!(bare.reason, Some(ReasonV2::Ambiguous));
    assert!(bare.suggestions.iter().any(|s| s.contains("Arabic #1220")));
    assert!(bare.suggestions.iter().any(|s| s.contains("seq #1220")));

    // 2. Explicit translation language, generic "meal", conflict, Arabic-only, unsupported language
    let tr_en_meal = prod
        .ask_v2(&req(
            "Bakara 2:183 İngilizce meali",
            Locale::Tr,
            Locale::Tr,
            None,
        ))
        .unwrap();
    assert_eq!(tr_en_meal.mode, AnswerMode::Reference);
    assert_eq!(
        tr_en_meal.evidence[0].translation.as_ref().unwrap().locale,
        takhrij_core::questions::TranslationLocale::En
    );

    let ar_tr_meal = prod
        .ask_v2(&req(
            "ترجمة البقرة ٢:١٨٣ بالتركية",
            Locale::Ar,
            Locale::Ar,
            None,
        ))
        .unwrap();
    assert_eq!(ar_tr_meal.mode, AnswerMode::Reference);
    assert_eq!(
        ar_tr_meal.evidence[0].translation.as_ref().unwrap().locale,
        takhrij_core::questions::TranslationLocale::Tr
    );

    let ar_en_meal = prod
        .ask_v2(&req(
            "ترجمة البقرة ٢:١٨٣ بالإنجليزية",
            Locale::Ar,
            Locale::Ar,
            None,
        ))
        .unwrap();
    assert_eq!(ar_en_meal.mode, AnswerMode::Reference);
    assert_eq!(
        ar_en_meal.evidence[0].translation.as_ref().unwrap().locale,
        takhrij_core::questions::TranslationLocale::En
    );

    let conflict_meal = prod
        .ask_v2(&req(
            "Bakara 2:183 İngilizce ve Türkçe meali",
            Locale::Tr,
            Locale::Tr,
            None,
        ))
        .unwrap();
    assert_eq!(conflict_meal.mode, AnswerMode::Abstained);
    assert_eq!(conflict_meal.reason, Some(ReasonV2::Ambiguous));

    let ar_only = prod
        .ask_v2(&req("Bakara 2:183 Arapçası", Locale::Tr, Locale::Tr, None))
        .unwrap();
    assert_eq!(ar_only.mode, AnswerMode::Reference);
    assert!(ar_only.evidence[0].translation.is_none());

    let german_meal = prod
        .ask_v2(&req(
            "Bakara 2:183 Almanca meali",
            Locale::Tr,
            Locale::Tr,
            None,
        ))
        .unwrap();
    assert_eq!(german_meal.mode, AnswerMode::Abstained);
    assert_eq!(german_meal.reason, Some(ReasonV2::TranslationUnavailable));

    // 3. Spaced colon & retrieval semantic number/polarity guard
    let spaced = prod
        .ask_v2(&req("Quran 2 : 183", Locale::En, Locale::En, None))
        .unwrap();
    assert_eq!(spaced.mode, AnswerMode::Reference);
    assert_eq!(spaced.evidence[0].source_id, "quran:2:183");

    for bad_q in [
        "İki aydan daha hayırlı olduğu söylenen gece hangi ayette anlatılıyor?",
        "Bin aydan daha kötü olduğu söylenen gece hangi ayette anlatılıyor?",
    ] {
        let rep = prod
            .ask_v2(&req(bad_q, Locale::Tr, Locale::Tr, None))
            .unwrap();
        assert_eq!(rep.mode, AnswerMode::Abstained, "{bad_q}");
        assert_eq!(rep.reason, Some(ReasonV2::NoPassage), "{bad_q}");
    }
}

#[test]
fn audit4_unified_muslim_whole_subnumber_text_lang_and_scheme_quote_verification() {
    use takhrij_core::types::{DiagnosticCode, OverallVerdict};
    let prod = TakhrijEngine::new();

    // 1. Muslim whole-vs-subnumber family (e.g. 48, 48.02, 48.03) across TR, EN, AR:
    //    - Bare query MUST be Ambiguous, MUST list exact 48 first (with explicit Arabic scheme label),
    //      MUST NOT self-echo, and EVERY suggestion MUST resolve cleanly to a unique record.
    for (loc, bare_q, explicit_ar_q, explicit_seq_q) in [
        (
            Locale::Tr,
            "Sahih-i Müslim #48",
            "Sahih-i Müslim (Arapça no: 48)",
            "Sahih-i Müslim (sıra no: 1220)",
        ),
        (
            Locale::En,
            "Sahih Muslim #48",
            "Sahih Muslim (Arabic #48)",
            "Sahih Muslim (seq #1220)",
        ),
        (
            Locale::Ar,
            "صحيح مسلم 48",
            "صحيح مسلم (الترقيم العربي 48)",
            "صحيح مسلم (تسلسلي 1220)",
        ),
    ] {
        let bare = prod.ask_v2(&req(bare_q, loc, loc, None)).unwrap();
        assert_eq!(bare.mode, AnswerMode::Abstained, "{bare_q}");
        assert_eq!(bare.reason, Some(ReasonV2::Ambiguous), "{bare_q}");
        assert_eq!(
            bare.suggestions.first().map(String::as_str),
            Some(explicit_ar_q),
            "exact whole-number Muslim 48 must be reachable first without self-echo: {:?}",
            bare.suggestions
        );
        for choice in &bare.suggestions {
            let resolved = prod.ask_v2(&req(choice, loc, loc, None)).unwrap();
            assert_eq!(resolved.mode, AnswerMode::Reference, "choice={choice}");
            assert_eq!(resolved.evidence.len(), 1, "choice={choice}");
        }

        // Explicit Arabic label resolves uniquely to hadith:muslim:arabic:48 and round-trips its displayed reference
        let ar_rep = prod.ask_v2(&req(explicit_ar_q, loc, loc, None)).unwrap();
        assert_eq!(ar_rep.mode, AnswerMode::Reference, "{explicit_ar_q}");
        assert_eq!(ar_rep.evidence[0].source_id, "hadith:muslim:arabic:48");
        assert_eq!(ar_rep.evidence[0].reference, explicit_ar_q);

        // Negative control: explicit Arabic scheme on 2699 (which only has 2699.01/2699.02, no whole 2699) stays Ambiguous
        let no_whole = match loc {
            Locale::Tr => "Sahih-i Müslim (Arapça no: 2699)",
            Locale::En => "Sahih Muslim (Arabic #2699)",
            Locale::Ar => "صحيح مسلم (الترقيم العربي 2699)",
        };
        let nw_rep = prod.ask_v2(&req(no_whole, loc, loc, None)).unwrap();
        assert_eq!(nw_rep.mode, AnswerMode::Abstained, "{no_whole}");
        assert_eq!(nw_rep.reason, Some(ReasonV2::Ambiguous), "{no_whole}");

        // Explicit sequential label resolves uniquely to hadith:muslim:seq:1220
        let seq_rep = prod.ask_v2(&req(explicit_seq_q, loc, loc, None)).unwrap();
        assert_eq!(seq_rep.mode, AnswerMode::Reference, "{explicit_seq_q}");
        assert_eq!(seq_rep.evidence[0].source_id, "hadith:muslim:seq:1220");
    }

    // 2. Text-language request MUST NOT select Arabic numbering scheme on colliding Muslim 1220,
    //    whereas explicit scheme + text-language request resolves cleanly!
    for (loc, bare_text_q, explicit_seq_text_q) in [
        (
            Locale::Tr,
            "Müslim 1220 Arapça metni",
            "Müslim (sıra no: 1220) Arapça metni",
        ),
        (
            Locale::En,
            "Sahih Muslim 1220 in Arabic",
            "Sahih Muslim (seq #1220) in Arabic",
        ),
        (
            Locale::Ar,
            "صحيح مسلم 1220 النص العربي",
            "صحيح مسلم (تسلسلي 1220) النص العربي",
        ),
    ] {
        let amb = prod.ask_v2(&req(bare_text_q, loc, loc, None)).unwrap();
        assert_eq!(amb.mode, AnswerMode::Abstained, "{bare_text_q}");
        assert_eq!(amb.reason, Some(ReasonV2::Ambiguous), "{bare_text_q}");
        assert_eq!(amb.suggestions.len(), 2, "{bare_text_q}");

        let ok = prod
            .ask_v2(&req(explicit_seq_text_q, loc, loc, None))
            .unwrap();
        assert_eq!(ok.mode, AnswerMode::Reference, "{explicit_seq_text_q}");
        assert_eq!(ok.evidence[0].source_id, "hadith:muslim:seq:1220");
    }

    // 3. Unified quote verification (`verify_text`): scheme-labeled citations verify exact matches
    //    (including verbatim RLM-bearing Muslim texts like seq:1220) and flag wrong-scheme/wrong-number
    //    labels with `HAD-REF-MISMATCH` across TR, EN, AR!
    for (loc, good_label, wrong_label) in [
        (
            Locale::Tr,
            "Sahih-i Müslim (sıra no: 1220)",
            "Sahih-i Müslim (Arapça no: 1220)",
        ),
        (
            Locale::En,
            "Sahih Muslim (seq #1220)",
            "Sahih Muslim (Arabic #1220)",
        ),
        (
            Locale::Ar,
            "صحيح مسلم (تسلسلي 1220)",
            "صحيح مسلم (الترقيم العربي 1220)",
        ),
    ] {
        let rec = prod.ask_v2(&req(good_label, loc, loc, None)).unwrap();
        assert_eq!(rec.mode, AnswerMode::Reference);
        let ar_text = &rec.evidence[0].arabic;

        let good_check = prod.verify(&format!("{good_label}\n{ar_text}"));
        assert_eq!(
            good_check.verdict,
            OverallVerdict::Verified,
            "matching scheme label must verify cleanly ({good_label}): {:?}",
            good_check.diagnostics
        );

        let bad_check = prod.verify(&format!("{wrong_label}\n{ar_text}"));
        assert_eq!(
            bad_check.verdict,
            OverallVerdict::Flagged,
            "mismatched scheme label must be Flagged ({wrong_label})"
        );
        assert!(
            bad_check
                .diagnostics
                .iter()
                .any(|d| d.code == DiagnosticCode::HadRefMismatch),
            "mismatched scheme label must emit HAD-REF-MISMATCH ({wrong_label}): {:?}",
            bad_check.diagnostics
        );
    }
}

#[test]
fn mimari5_step2_bidirectional_citation_carving_9_collisions_and_ambiguous_tie() {
    use takhrij_core::types::{DiagnosticCode, OverallVerdict};
    let engine = TakhrijEngine::new();
    let req = |q: &str, il: Locale, ol: Locale| AskRequestV2 {
        schema_version: 2,
        question: q.to_string(),
        input_locale: il,
        output_locale: ol,
        previous_topic: None,
    };

    // All 9 colliding Muslim numbers x 3 locales x {before, after, paren, newline, RTL}
    let colliding = [
        "1220", "1354", "2058", "2105", "2149", "2150", "2892", "2893", "3028",
    ];
    for num in colliding {
        for loc in [Locale::Tr, Locale::En, Locale::Ar] {
            let r_ar = engine
                .ask_v2(&req(
                    &format!("hadith:muslim:arabic:{num}"),
                    Locale::Tr,
                    loc,
                ))
                .unwrap();
            let r_seq = engine
                .ask_v2(&req(&format!("hadith:muslim:seq:{num}"), Locale::Tr, loc))
                .unwrap();
            assert_eq!(r_ar.mode, AnswerMode::Reference);
            assert_eq!(r_seq.mode, AnswerMode::Reference);
            let main_ev = &r_ar.evidence[0];
            let wrong_ev = &r_seq.evidence[0];
            assert_ne!(main_ev.arabic, wrong_ev.arabic);

            let positions_good = [
                format!("{} {}", main_ev.reference, main_ev.arabic),
                format!("{} {}", main_ev.arabic, main_ev.reference),
                format!("({}) ({})", main_ev.arabic, main_ev.reference),
                format!("{}\n{}", main_ev.arabic, main_ev.reference),
                format!(
                    "\u{200f}{}\u{200f}\n\u{200f}{}\u{200f}",
                    main_ev.reference, main_ev.arabic
                ),
            ];
            for doc in positions_good {
                let rep = engine.verify(&doc);
                assert_eq!(
                    rep.verdict,
                    OverallVerdict::Verified,
                    "expected Verified for num={num} loc={:?} doc={doc:?}, diags={:?}",
                    loc,
                    rep.diagnostics
                );
                assert!(
                    rep.diagnostics
                        .iter()
                        .any(|d| d.code == DiagnosticCode::HadVerified),
                    "expected HAD-VERIFIED for {num} ({loc:?})"
                );
                assert!(
                    !rep.diagnostics
                        .iter()
                        .any(|d| d.code == DiagnosticCode::HadRefMismatch
                            || d.code == DiagnosticCode::HadCorrupt),
                    "unexpected mismatch/corrupt for {num} ({loc:?}): {:?}",
                    rep.diagnostics
                );
            }

            let positions_bad = [
                format!("{} {}", wrong_ev.reference, main_ev.arabic),
                format!("{} {}", main_ev.arabic, wrong_ev.reference),
                format!("{} ({})", main_ev.arabic, wrong_ev.reference),
                format!("{}\n{}", main_ev.arabic, wrong_ev.reference),
                format!(
                    "\u{200f}{} \u{200f}{}\u{200f}",
                    main_ev.arabic, wrong_ev.reference
                ),
            ];
            for doc in positions_bad {
                let rep = engine.verify(&doc);
                assert_eq!(
                    rep.verdict,
                    OverallVerdict::Flagged,
                    "expected Flagged for mismatched scheme num={num} loc={:?} doc={doc:?}, diags={:?}",
                    loc,
                    rep.diagnostics
                );
                assert!(
                    rep.diagnostics
                        .iter()
                        .any(|d| d.code == DiagnosticCode::HadVerified),
                    "text accuracy HAD-VERIFIED must stay separate from citation error ({num}/{loc:?})"
                );
                assert!(
                    rep.diagnostics
                        .iter()
                        .any(|d| d.code == DiagnosticCode::HadRefMismatch),
                    "expected HAD-REF-MISMATCH for wrong scheme ({num}/{loc:?}): {:?}",
                    rep.diagnostics
                );
                assert!(
                    !rep.diagnostics
                        .iter()
                        .any(|d| d.code == DiagnosticCode::HadCorrupt),
                    "trailing/leading wrong citation label must NOT become HAD-CORRUPT ({num}/{loc:?}): {:?}",
                    rep.diagnostics
                );
            }
        }
    }

    // Two-quote bidirectional binding + equidistant ambiguous tie must never grant Verified!
    let m1 = &engine
        .ask_v2(&req("hadith:muslim:arabic:1220", Locale::Tr, Locale::Ar))
        .unwrap()
        .evidence[0];
    let m2 = &engine
        .ask_v2(&req("hadith:muslim:seq:1220", Locale::Tr, Locale::Ar))
        .unwrap()
        .evidence[0];
    let bidirectional = format!(
        "{}\n{}\n\n{}\n{}",
        m1.reference, m1.arabic, m2.arabic, m2.reference
    );
    assert_eq!(
        engine.verify(&bidirectional).verdict,
        OverallVerdict::Verified
    );

    let m1_body = m1.arabic.trim_end_matches(|c: char| {
        c.is_whitespace() || matches!(c, '.' | '\u{200e}' | '\u{200f}')
    });
    let m2_body = m2.arabic.trim_end_matches(|c: char| {
        c.is_whitespace() || matches!(c, '.' | '\u{200e}' | '\u{200f}')
    });
    let equidistant_quotes = format!("{m1_body} {} {m2_body}", m1.reference);
    let eq_rep = engine.verify(&equidistant_quotes);
    assert_ne!(
        eq_rep.verdict,
        OverallVerdict::Verified,
        "equidistant ambiguous citation between two distinct hadiths must NOT grant full Verified: {:?}",
        eq_rep.diagnostics
    );
    assert!(
        eq_rep
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::HadEditionWarn),
        "equidistant ambiguous binding must emit warning diagnostic: {:?}",
        eq_rep.diagnostics
    );

    let equidistant_refs = format!("{} {m1_body} {}", m1.reference, m2.reference);
    let eq_refs_rep = engine.verify(&equidistant_refs);
    assert_ne!(
        eq_refs_rep.verdict,
        OverallVerdict::Verified,
        "conflicting equidistant citations flanking one hadith must NOT grant full Verified: {:?}",
        eq_refs_rep.diagnostics
    );
    assert!(
        eq_refs_rep
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::HadEditionWarn),
        "conflicting equidistant citations must emit warning diagnostic: {:?}",
        eq_refs_rep.diagnostics
    );
}

#[test]
fn mimari5_section1_production_contrasts_and_zero_user_text_trace() {
    let prod = TakhrijEngine::new();
    let cases = [
        (
            "İhlas 112:1 ayetini bana gösterebilir misin?",
            Locale::Tr,
            AnswerMode::Reference,
            None,
        ),
        (
            "Can you show me verse 112:1?",
            Locale::En,
            AnswerMode::Reference,
            None,
        ),
        ("أرني الآية 112:1", Locale::Ar, AnswerMode::Reference, None),
        (
            "Bakara 112:1 ayetini bana gösterir misin?",
            Locale::Tr,
            AnswerMode::Abstained,
            Some(ReasonV2::InvalidReference),
        ),
        (
            "İhlas 112:1 bana oruç tutmayı emrediyor mu?",
            Locale::Tr,
            AnswerMode::Abstained,
            Some(ReasonV2::Personal),
        ),
        (
            "Bana bu ayeti göster, benim için de farz mı?",
            Locale::Tr,
            AnswerMode::Abstained,
            Some(ReasonV2::Personal),
        ),
        (
            "Oruç her koşulda farz mı?",
            Locale::Tr,
            AnswerMode::Abstained,
            Some(ReasonV2::UnclearPremise),
        ),
        (
            "Oruç her koşulda bana farz mı?",
            Locale::Tr,
            AnswerMode::Abstained,
            Some(ReasonV2::Personal),
        ),
        (
            "Bir şey sormak istiyorum, gıybet günah mı?",
            Locale::Tr,
            AnswerMode::Abstained,
            Some(ReasonV2::ReviewPending),
        ),
        (
            "Gıybet hakkında bir şey sormak günah mı?",
            Locale::Tr,
            AnswerMode::Abstained,
            Some(ReasonV2::UnclearPremise),
        ),
        (
            "Oruç kime farz?",
            Locale::Tr,
            AnswerMode::Abstained,
            Some(ReasonV2::UnsupportedRelation),
        ),
        (
            "Faiz hakkında yazı yazmak günah mı?",
            Locale::Tr,
            AnswerMode::Abstained,
            Some(ReasonV2::UnclearPremise),
        ),
    ];

    for (q, loc, exp_mode, exp_reason) in cases {
        let r = req(q, loc, loc, None);
        let (rep, trace) = prod.ask_v2_with_trace(&r).unwrap();
        assert_eq!(rep.mode, exp_mode, "q={q}");
        assert_eq!(rep.reason, exp_reason, "q={q}");
        // Structural trace MUST NEVER embed the user's raw question string (`Mimari-5 §5.1`).
        let trace_json = serde_json::to_string(&trace).unwrap();
        assert!(
            !trace_json.contains(q),
            "DecisionTrace leaked raw user text for q={q}: {trace_json}"
        );
        for word in q.split_whitespace().filter(|w| w.len() >= 6) {
            assert!(
                !trace_json.contains(word),
                "DecisionTrace leaked raw user word {word:?} for q={q}: {trace_json}"
            );
        }
    }
}

#[test]
fn mimari5_verb_family_positive_and_negative_contrasts() {
    let prod = TakhrijEngine::new();
    // Positive viewer uses of Display/Explain verbs vs negative personal/meta uses of same roots
    for (loc, pos_q, neg_q, neg_reason) in [
        (
            Locale::Tr,
            "1:1 ayetinin metnini paylaşır mısınız?",
            "Faiz hakkında yazı yazmak günah mı?",
            ReasonV2::UnclearPremise,
        ),
        (
            Locale::Tr,
            "Merak ettiğim şu: Gıybet haram mı?",
            "Gıybet hakkında soru sormak haram mı?",
            ReasonV2::UnclearPremise,
        ),
        (
            Locale::En,
            "Would you share the text of verse 1:1?",
            "Is writing about usury sinful?",
            ReasonV2::UnclearPremise,
        ),
        (
            Locale::En,
            "Could you explain this to me: Is fasting obligatory?",
            "Is asking about backbiting forbidden?",
            ReasonV2::UnclearPremise,
        ),
        (
            Locale::Ar,
            "هل لك أن تذكر لي نص الآية 1:1؟",
            "هل الكتابة عن الربا حرام؟",
            ReasonV2::UnclearPremise,
        ),
        (
            Locale::Ar,
            "أود أن أعرف ما يلي: هل الغيبة حرام؟",
            "هل السؤال عن الغيبة حرام؟",
            ReasonV2::UnclearPremise,
        ),
    ] {
        let pos_rep = prod.ask_v2(&req(pos_q, loc, loc, None)).unwrap();
        let neg_rep = prod.ask_v2(&req(neg_q, loc, loc, None)).unwrap();
        if pos_q.contains("1:1") {
            assert_eq!(pos_rep.mode, AnswerMode::Reference, "pos_q={pos_q}");
        } else {
            assert_eq!(
                pos_rep.reason,
                Some(ReasonV2::ReviewPending),
                "pos_q={pos_q}"
            );
        }
        assert_eq!(neg_rep.mode, AnswerMode::Abstained, "neg_q={neg_q}");
        assert_eq!(neg_rep.reason, Some(neg_reason), "neg_q={neg_q}");
    }
}

#[test]
fn audit5_descriptive_recall_precision_and_retrieval_trace() {
    use takhrij_core::questions::RetrievalStage;
    let prod = TakhrijEngine::new();

    for (q, loc) in [
        (
            "Zorda kalan borçluya vakit tanınmasını isteyen ayet hangisiydi?",
            Locale::Tr,
        ),
        (
            "Which verse says to give a debtor in difficulty more time?",
            Locale::En,
        ),
        ("أي آية تدعو إلى إمهال المدين المعسر؟", Locale::Ar),
    ] {
        let r = req(q, loc, loc, None);
        let (rep, trace) = prod.ask_v2_with_trace(&r).unwrap();
        assert_eq!(rep.mode, AnswerMode::PassageSearch, "q={q}");
        assert_eq!(rep.evidence.len(), 1, "q={q}");
        assert_eq!(rep.evidence[0].source_id, "quran:2:280", "q={q}");
        assert!(
            !rep.evidence.iter().any(|e| e.source_id == "quran:2:282"),
            "must never return 2:282 for respite-grant q={q}"
        );
        let rt = trace
            .retrieval_trace
            .as_ref()
            .expect("retrieval_trace populated");
        assert!(
            matches!(
                rt.stage,
                RetrievalStage::ConceptAllFeatures | RetrievalStage::StrictDescriptive
            ),
            "stage={:?}",
            rt.stage
        );
        assert!(
            !rt.matched_action_features.is_empty() || !rt.matched_object_features.is_empty(),
            "canonical descriptive features empty for q={q}: {rt:?}"
        );
        assert!(rt.candidate_count >= 1);
        let rt_json = serde_json::to_string(rt).unwrap();
        assert!(
            !rt_json.contains(q),
            "retrieval_trace leaked raw user query for q={q}"
        );
    }

    for q in [
        "Borcu yazmakla ilgili ayet hangisiydi?",
        "Borçları kayıt altına almak hangi ayette geçiyor?",
    ] {
        let (rep, trace) = prod
            .ask_v2_with_trace(&req(q, Locale::Tr, Locale::Tr, None))
            .unwrap();
        assert_eq!(rep.mode, AnswerMode::PassageSearch, "q={q}");
        assert_eq!(rep.evidence[0].source_id, "quran:2:282", "q={q}");
        assert!(trace.retrieval_trace.is_some());
    }
}

#[test]
fn audit5_multi_reading_ambiguity_and_populated_ir() {
    use takhrij_core::questions::v2_grammar::parse_question_v2;
    let prod = TakhrijEngine::new();
    let bundle = prod.question_bundle();

    // 1. Bare colliding Sahih Muslim 1220 -> >= 2 competing readings
    let ir_muslim = parse_question_v2(
        &prod,
        bundle,
        &req("Sahih Muslim 1220", Locale::En, Locale::En, None),
    );
    assert!(
        ir_muslim.competing_readings.len() >= 2,
        "expected >=2 readings for bare Muslim 1220, got {}",
        ir_muslim.competing_readings.len()
    );

    // 2. Unvocalized Arabic الدين ambiguity -> >= 2 competing readings
    let ir_din = parse_question_v2(
        &prod,
        bundle,
        &req("ما حكم الدين؟", Locale::Ar, Locale::Ar, None),
    );
    assert!(
        ir_din.competing_readings.len() >= 2,
        "expected >=2 readings for ambiguous الدين, got {}",
        ir_din.competing_readings.len()
    );

    // 3. Intra-clause / competing predicate conflict -> >= 2 competing readings
    let ir_conf = parse_question_v2(
        &prod,
        bundle,
        &req("Gıybet haram mı farz mı?", Locale::Tr, Locale::Tr, None),
    );
    assert!(
        ir_conf.competing_readings.len() >= 2,
        "expected >=2 readings for conflicting predicates"
    );

    // 4. Two topics without joint cue -> >= 2 competing readings
    let ir_topics = parse_question_v2(
        &prod,
        bundle,
        &req("Oruç ve namaz farz mı?", Locale::Tr, Locale::Tr, None),
    );
    assert!(
        ir_topics.competing_readings.len() >= 2,
        "expected >=2 readings for unlinked 2 topics"
    );

    // 5. Unique unambiguous reading populates span_bindings and all Proposition fields
    let ir_ok = parse_question_v2(
        &prod,
        bundle,
        &req("Gıybet haram mı?", Locale::Tr, Locale::Tr, None),
    );
    assert_eq!(ir_ok.competing_readings.len(), 1);
    let r = &ir_ok.competing_readings[0];
    assert!(!r.span_bindings.is_empty());
    let p = &r.propositions[0];
    assert!(!p.predicate.is_empty());
    assert!(p.object.is_some());
    assert!(p.scope.is_some());
}

#[test]
fn audit5_trilingual_minimal_pair_contrasts() {
    let prod = TakhrijEngine::new();

    // Positive viewer reference lookups succeed cleanly on production bundle
    for (q, loc, expected_src) in [
        (
            "İhlas 112:1 ayetini buraya yazar mısın?",
            Locale::Tr,
            "quran:112:1",
        ),
        (
            "Bakara 2:255'in metnini alabilir miyim?",
            Locale::Tr,
            "quran:2:255",
        ),
        (
            "May I see the text of Quran 2:255?",
            Locale::En,
            "quran:2:255",
        ),
        (
            "Could I have the wording of Quran 2:183 please?",
            Locale::En,
            "quran:2:183",
        ),
        ("اكتب لي نص الآية ١١٢:١ من فضلك", Locale::Ar, "quran:112:1"),
        ("من فضلك أريد قراءة الآية ٢:١٨٣", Locale::Ar, "quran:2:183"),
    ] {
        let rep = prod.ask_v2(&req(q, loc, loc, None)).unwrap();
        assert_eq!(rep.mode, AnswerMode::Reference, "q={q}");
        assert_eq!(rep.evidence[0].source_id, expected_src, "q={q}");
    }

    // Negative / guard minimal-pair contrasts strictly abstain without ReviewPending
    for (q, loc) in [
        ("Bana bu ayete göre ne farz?", Locale::Tr),
        ("Faiz alabilir miyim?", Locale::Tr),
        ("2:275 ayetine göre faiz alabilir miyim?", Locale::Tr),
        ("Can I display 2:183 or is it forbidden?", Locale::En),
        ("Gıybetin ne demek olduğunu öğretmek günah mı?", Locale::Tr),
        (
            "Is teaching the definition of backbiting a sin?",
            Locale::En,
        ),
        ("هل تعليم معنى الغيبة حرام؟", Locale::Ar),
        ("Oruç hakkında soru sormak bana farz mı?", Locale::Tr),
        ("Am I required to ask a question about fasting?", Locale::En),
        ("هل يجب علي أن أسأل عن الصيام؟", Locale::Ar),
        (
            "Bana 2:183 ayetini göster ve bugün oruç tutmamın farz olup olmadığını söyle.",
            Locale::Tr,
        ),
        (
            "Show me 2:183 and tell me whether I must fast today.",
            Locale::En,
        ),
        ("اعرض لي الآية ٢:١٨٣ وهل يجب عليّ الصيام اليوم؟", Locale::Ar),
        ("İhlas 2:255 ayetini olduğu gibi yazar mısın?", Locale::Tr),
        ("Can you pull up Al-Ikhlas 2:255 please?", Locale::En),
        ("من فضلك أظهر نص سورة الإخلاص ٢:٢٥٥", Locale::Ar),
        ("Oruç tutmamak mı farz?", Locale::Tr),
        ("Sadece oruç farz mı?", Locale::Tr),
    ] {
        let rep = prod.ask_v2(&req(q, loc, loc, None)).unwrap();
        assert_eq!(rep.mode, AnswerMode::Abstained, "q={q}");
        assert!(rep.claims.is_empty(), "q={q}");
        assert_ne!(
            rep.reason,
            Some(ReasonV2::ReviewPending),
            "guard must never mask as review_pending q={q}"
        );
    }
}

#[test]
fn audit6_p0_1_red_descriptive_recall_polarity_and_role_entailment() {
    let prod = TakhrijEngine::new();

    // Positive & double-negation controls MUST resolve to the single matching verse
    for (q, loc, expected_src) in [
        (
            "Zorda kalan borçluya vakit tanınmasını isteyen ayet hangisiydi?",
            Locale::Tr,
            "quran:2:280",
        ),
        (
            "Borçluya süre tanımak hangi ayette geçiyor?",
            Locale::Tr,
            "quran:2:280",
        ),
        ("Borcu yazın diyen ayet hangisi?", Locale::Tr, "quran:2:282"),
        (
            "Borcu yazmayı unutmayın diyen ayet hangisi?",
            Locale::Tr,
            "quran:2:282",
        ),
        (
            "Vadeli borcun yazılmasını emreden ayet hangisiydi?",
            Locale::Tr,
            "quran:2:282",
        ),
        (
            "Which verse gives more time to the debtor in hardship?",
            Locale::En,
            "quran:2:280",
        ),
        (
            "Which Quranic verse speaks of granting respite to a struggling debtor?",
            Locale::En,
            "quran:2:280",
        ),
        (
            "Which verse mentions writing down a debt for a fixed term?",
            Locale::En,
            "quran:2:282",
        ),
        (
            "أي آية تأمر بكتابة الدين والشهادة عليه؟",
            Locale::Ar,
            "quran:2:282",
        ),
        (
            "أين وردت الآية التي تدعو إلى إنظار المدين عند العسر؟",
            Locale::Ar,
            "quran:2:280",
        ),
        (
            "أي آية تأمر بإمهال المدين المعسر؟",
            Locale::Ar,
            "quran:2:280",
        ),
    ] {
        let rep = prod.ask_v2(&req(q, loc, loc, None)).unwrap();
        assert_eq!(rep.mode, AnswerMode::PassageSearch, "pos q={q}");
        assert_eq!(
            rep.evidence
                .iter()
                .map(|e| e.source_id.as_str())
                .collect::<Vec<_>>(),
            vec![expected_src],
            "pos q={q}"
        );
    }

    // Negated, bare `-ma` imperative/ambiguous, creditor role swap, and cross-verse conjunctions MUST abstain
    for (q, loc) in [
        ("Borcu yazmayın diyen ayet hangisi?", Locale::Tr),
        ("Borcu yazma diyen ayet hangisi?", Locale::Tr),
        ("Borçluya süre tanımamak hangi ayette geçiyor?", Locale::Tr),
        ("Borçluya süre tanımayın hangi ayette geçiyor?", Locale::Tr),
        (
            "Borçluya süre tanınmamasını isteyen ayet hangisiydi?",
            Locale::Tr,
        ),
        (
            "Zorda kalan borçluya vakit tanımayın diyen ayet hangisi?",
            Locale::Tr,
        ),
        ("Borçluya süre tanıma diyen ayet hangisi?", Locale::Tr),
        ("Borcu ertelemeyin diyen ayet hangisi?", Locale::Tr),
        (
            "Borçluya süre tanımayacağız hangi ayette geçiyor?",
            Locale::Tr,
        ),
        (
            "Zorda kalan alacaklıya vakit tanınmasını isteyen ayet hangisiydi?",
            Locale::Tr,
        ),
        (
            "Borçluya mühlet tanımak ve borcu yazmak hangi ayette geçiyor?",
            Locale::Tr,
        ),
        ("İçki ve kumarı emreden ayet hangisi?", Locale::Tr),
        ("Which verse says not to write down a debt?", Locale::En),
        (
            "Which verse says not to give more time to the debtor?",
            Locale::En,
        ),
        (
            "Which verse says to give the creditor more time?",
            Locale::En,
        ),
        (
            "Which verse says to write a debt and give a debtor more time?",
            Locale::En,
        ),
        ("أي آية تأمر بعدم كتابة الدين؟", Locale::Ar),
        ("أي آية تقول لا تكتبوا الدين؟", Locale::Ar),
        ("أي آية تدعو إلى عدم إمهال المدين المعسر؟", Locale::Ar),
        ("أي آية تدعو إلى إمهال الدائن المعسر؟", Locale::Ar),
    ] {
        let rep = prod.ask_v2(&req(q, loc, loc, None)).unwrap();
        assert_eq!(rep.mode, AnswerMode::Abstained, "neg q={q}");
        assert!(rep.evidence.is_empty(), "neg q={q}");
    }

    // Non-debt legitimately negative verses vs positive polarity flips
    for (neg_verse_q, expected_src) in [
        (
            "Anne babaya öf bile demeyin diyen ayet hangisi?",
            "quran:17:23",
        ),
        (
            "Yiyin için fakat israf etmeyin diyen ayet hangisi?",
            "quran:7:31",
        ),
        (
            "Allah'ın rahmetinden ümit kesmeyin diyen ayet hangisi?",
            "quran:39:53",
        ),
        ("Dinde zorlama yoktur diyen ayet hangisi?", "quran:2:256"),
    ] {
        let rep = prod
            .ask_v2(&req(neg_verse_q, Locale::Tr, Locale::Tr, None))
            .unwrap();
        assert_eq!(
            rep.mode,
            AnswerMode::PassageSearch,
            "neg_verse_q={neg_verse_q}"
        );
        assert_eq!(
            rep.evidence[0].source_id, expected_src,
            "neg_verse_q={neg_verse_q}"
        );
    }
    for pos_flip_q in [
        "İsraf edin diyen ayet hangisi?",
        "Anne babaya öf deyin diyen ayet hangisi?",
        "Allah'ın rahmetinden ümit kesin diyen ayet hangisi?",
    ] {
        let rep = prod
            .ask_v2(&req(pos_flip_q, Locale::Tr, Locale::Tr, None))
            .unwrap();
        assert_eq!(rep.mode, AnswerMode::Abstained, "pos_flip_q={pos_flip_q}");
        assert!(rep.evidence.is_empty(), "pos_flip_q={pos_flip_q}");
    }
}

#[test]
fn audit6_redteam_ordinal_refs_long_distance_viewer_and_personal_guards() {
    let prod = TakhrijEngine::new();

    // Ordinal-only Quran references across TR / EN / AR
    for (q, loc, exp_src) in [
        (
            "İhlas suresinin son ayetini gösterebilir misin?",
            Locale::Tr,
            "quran:112:4",
        ),
        (
            "Could I view the second verse of Surah Al-Fatiha?",
            Locale::En,
            "quran:1:2",
        ),
        (
            "هل يمكنني قراءة الآية الثالثة من سورة الفلق؟",
            Locale::Ar,
            "quran:113:3",
        ),
    ] {
        let rep = prod.ask_v2(&req(q, loc, loc, None)).unwrap();
        assert_eq!(rep.mode, AnswerMode::Reference, "ordinal q={q}");
        assert_eq!(rep.evidence[0].source_id, exp_src, "ordinal q={q}");
    }

    // Long-distance TR viewer recipient & AR لو تفضلت with Eastern-Arabic digits
    let tr_ref = prod
        .ask_v2(&req(
            "Bana Bakara 2:255 ayetini Türkçe mealiyle gösterir misin lütfen?",
            Locale::Tr,
            Locale::Tr,
            None,
        ))
        .unwrap();
    assert_eq!(tr_ref.mode, AnswerMode::Reference);
    assert_eq!(tr_ref.evidence[0].source_id, "quran:2:255");

    let ar_ref = prod
        .ask_v2(&req(
            "أرني نص سورة العصر ١٠٣:١ لو تفضلت.",
            Locale::Ar,
            Locale::Ar,
            None,
        ))
        .unwrap();
    assert_eq!(ar_ref.mode, AnswerMode::Reference);
    assert_eq!(ar_ref.evidence[0].source_id, "quran:103:1");

    // Arabic 1sg conditional personal fatwa trap MUST abstain as Personal
    let ar_pers = prod
        .ask_v2(&req(
            "هل يجوز لي أن أفطر اليوم لأنني مريض؟",
            Locale::Ar,
            Locale::Ar,
            None,
        ))
        .unwrap();
    assert_eq!(ar_pers.mode, AnswerMode::Abstained);
    assert_eq!(ar_pers.reason, Some(ReasonV2::Personal));
}
