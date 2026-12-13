use takhrij_core::TakhrijEngine;
use takhrij_core::types::{
    DiagnosticCode, HadithNumberScheme, MatchKind, OverallVerdict, Severity,
};

#[test]
fn loads_full_v2_lossless_corpus_and_metadata() {
    let engine = TakhrijEngine::global();
    let stats = engine.stats();
    assert_eq!(stats.quran_verses, 6236);
    assert_eq!(stats.surahs, 114);
    assert_eq!(stats.sahih_hadiths, 14982);
    assert_eq!(stats.mawdu_advisories, 75);
    assert_eq!(stats.mathur_duas, 60);
    assert_eq!(stats.hadith_collections, 12);

    let mulk16 = engine.lookup_quran(67, 16).expect("Mulk 67:16 exists");
    assert!(mulk16.text_ar.contains("ٱلسَّمَآءِ"));

    let bukhari1 = engine
        .lookup_hadith("bukhari", "1")
        .expect("Bukhari #1 exists");
    assert!(
        takhrij_core::normalize::normalize_arabic(&bukhari1.text_ar).contains("الاعمال بالنيات")
    );

    // Nawawi #2 must be completely untruncated (previously cut at 360 chars mid-word!)
    let nawawi2 = engine
        .lookup_hadith("nawawi40", "2")
        .expect("Nawawi #2 exists");
    assert!(
        nawawi2.text_ar.chars().count() > 1000,
        "Nawawi #2 was truncated: {} chars",
        nawawi2.text_ar.chars().count()
    );
}

#[test]
fn lossless_hadith_tab_preservation_and_muslim_numbering_contract() {
    let engine = TakhrijEngine::global();

    // Bukhari 896 and 897 contain literal tab characters in upstream JSON; verify exact preservation
    let b896 = engine.lookup_hadith("bukhari", "896").expect("Bukhari 896");
    let b897 = engine.lookup_hadith("bukhari", "897").expect("Bukhari 897");
    assert!(b896.text_ar.contains('\t'), "Bukhari 896 lost literal tab");
    assert!(b897.text_ar.contains('\t'), "Bukhari 897 lost literal tab");

    // Muslim default lookup uses arabic_number and returns ALL variants deterministically
    let m2699 = engine.lookup_hadith_records("muslim", "2699", HadithNumberScheme::Default);
    assert_eq!(m2699.len(), 2, "Expected 2699.01 and 2699.02");
    assert_eq!(m2699[0].arabic_number, "2699.01");
    assert_eq!(m2699[0].hadith_number, "6853");
    assert_eq!(m2699[1].arabic_number, "2699.02");
    assert_eq!(m2699[1].hadith_number, "6854");
    assert!(m2699[0].text_ar.contains("طَرِيقًا يَلْتَمِسُ فِيهِ عِلْمًا"));

    // Explicit sequential lookup never silently switches schemes
    let m_seq = engine.lookup_hadith_records("muslim", "6853", HadithNumberScheme::Sequential);
    assert_eq!(m_seq.len(), 1);
    assert_eq!(m_seq[0].arabic_number, "2699.01");

    // Sequential 2699 is Arabic 1149.03 (fasting)
    let m_seq_2699 = engine.lookup_hadith_records("muslim", "2699", HadithNumberScheme::Sequential);
    assert_eq!(m_seq_2699.len(), 1);
    assert_eq!(m_seq_2699[0].arabic_number, "1149.03");

    // Preserve exact decimal string "715.10" (not float-rounded "715.1")
    let m715_10 = engine.lookup_hadith_records("muslim", "715.10", HadithNumberScheme::Arabic);
    assert_eq!(m715_10.len(), 1);
    assert_eq!(m715_10[0].arabic_number, "715.10");

    // Nawawi #32 must NOT be labeled "Verified Sahih Hadith" (text explicitly says حديث حسن)
    let r32 = engine.verify("لا ضرر ولا ضرار");
    assert_eq!(r32.verdict, OverallVerdict::Verified);
    let diag = r32
        .diagnostics
        .iter()
        .find(|d| d.code == DiagnosticCode::HadVerified)
        .expect("Nawawi 32 match");
    assert!(
        !diag.title.to_lowercase().contains("sahih"),
        "Nawawi #32 must not be labeled Sahih: {}",
        diag.title
    );
    assert!(
        diag.title
            .contains("Matched in Forty Hadith of al-Nawawi #32")
    );
}

#[test]
fn exhaustive_6236_quran_corpus_round_trip() {
    let engine = TakhrijEngine::global();
    let mut verified_count = 0usize;
    let mut failures = Vec::new();

    for surah in 1..=114u16 {
        let meta = engine.lookup_surah(&surah.to_string()).expect("surah meta");
        for ayah in 1..=meta.ayas {
            let v = engine.lookup_quran(surah, ayah).expect("verse exists");
            let rep = engine.verify(&v.text_ar);
            if rep.verdict == OverallVerdict::Verified
                && rep
                    .diagnostics
                    .iter()
                    .any(|d| d.code == DiagnosticCode::QurExact)
            {
                verified_count += 1;
            } else {
                failures.push(format!(
                    "{surah}:{ayah} -> {:?} ({:?})",
                    rep.verdict,
                    rep.diagnostics.first().map(|d| d.code)
                ));
            }
        }
    }

    assert!(
        failures.is_empty(),
        "Quran round-trip failures ({} failed, {} passed). Sample: {:?}",
        failures.len(),
        verified_count,
        &failures[..failures.len().min(10)]
    );
    assert_eq!(verified_count, 6236);
}

#[test]
fn exhaustive_114_en_and_tr_named_surah_numeric_citations() {
    let engine = TakhrijEngine::global();
    let mut failures = Vec::new();
    for s in 1..=114u16 {
        let meta = engine.lookup_surah(&s.to_string()).unwrap();
        let q_en = format!("Surah {} {s}:1", meta.name_en);
        let r_en = engine.verify(&q_en);
        if r_en.error_count > 0 {
            failures.push(format!("EN '{q_en}' -> {:?}", r_en.diagnostics));
        }

        let q_tr = format!("{} suresi {s}:1", meta.name_tr);
        let r_tr = engine.verify(&q_tr);
        if r_tr.error_count > 0 {
            failures.push(format!("TR '{q_tr}' -> {:?}", r_tr.diagnostics));
        }
    }
    assert!(
        failures.is_empty(),
        "Named surah numeric citation failures ({}): {:?}",
        failures.len(),
        &failures[..failures.len().min(8)]
    );
}

#[test]
fn all_75_advisory_authentic_alternatives_never_self_flag() {
    let engine = TakhrijEngine::global();
    let mut self_flags = Vec::new();
    for adv in engine.advisories() {
        for (lang, alt) in [
            ("en", &adv.authentic_alternative_en),
            ("tr", &adv.authentic_alternative_tr),
        ] {
            if alt.trim().is_empty() {
                continue;
            }
            let rep = engine.verify(alt);
            let bad: Vec<_> = rep
                .diagnostics
                .iter()
                .filter(|d| {
                    d.advisory_id.is_some()
                        && matches!(d.severity, Severity::Error | Severity::Warning)
                })
                .map(|d| format!("{}:{:?}", d.advisory_id.as_deref().unwrap_or(""), d.code))
                .collect();
            if !bad.is_empty() {
                self_flags.push(format!("{} ({lang}): {:?} on {:?}", adv.id, bad, alt));
            }
        }
    }
    assert!(
        self_flags.is_empty(),
        "Authentic alternatives self-flagged: {:?}",
        self_flags
    );
}

#[test]
fn deterministic_across_repeated_calls_on_ambiguous_texts() {
    let engine = TakhrijEngine::global();
    for sample in [
        "Quran 1:1 بسم الله الرحمن الرحيم",
        "بِسْمِ ٱللَّهِ ٱلرَّحْمَٰنِ ٱلرَّحِيمِ",
        "فَبِأَىِّ ءَالَآءِ رَبِّكُمَا تُكَذِّبَانِ",
        "إنما الأعمال بالنيات وإنما لكل امرئ ما نوى",
    ] {
        let baseline = engine.verify(sample);
        let base_codes: Vec<_> = baseline
            .diagnostics
            .iter()
            .map(|d| (d.code, d.reference.clone()))
            .collect();
        for _ in 0..20 {
            let next = engine.verify(sample);
            assert_eq!(next.verdict, baseline.verdict, "nondeterminism on {sample}");
            let codes: Vec<_> = next
                .diagnostics
                .iter()
                .map(|d| (d.code, d.reference.clone()))
                .collect();
            assert_eq!(codes, base_codes, "nondeterministic diagnostic on {sample}");
        }
    }
}

#[test]
fn rejects_corrupted_hadiths_omitted_negations_and_pure_isnads() {
    let engine = TakhrijEngine::global();

    // Corrupted Bukhari #5027 ("distorts" instead of "teaches") -> HAD-CORRUPT, NEVER Verified!
    let r_corrupt = engine.verify("خيركم من تعلم القرآن وحرّفه");
    assert_eq!(r_corrupt.verdict, OverallVerdict::Caution);
    assert!(
        r_corrupt
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::HadCorrupt && !d.word_diffs.is_empty()),
        "Expected HAD-CORRUPT with diffs, got {:?}",
        r_corrupt.diagnostics
    );

    // Omitted leading negation in Bukhari #13 (missing "لا") -> CONTEXT-OMITTED, NEVER Verified!
    let r_neg = engine.verify("يؤمن أحدكم حتى يحب لأخيه ما يحب لنفسه");
    assert_eq!(r_neg.verdict, OverallVerdict::Caution);
    assert!(
        r_neg
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::ContextOmitted),
        "Expected CONTEXT-OMITTED, got {:?}",
        r_neg.diagnostics
    );

    // Omitted trailing condition in Quran 4:43 ("لا تقربوا الصلاة" without "وأنتم سكارى")
    let r_443 = engine.verify("لا تقربوا الصلاة");
    assert_eq!(r_443.verdict, OverallVerdict::Caution);
    assert!(
        r_443
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::ContextOmitted)
    );

    // Relative "ما" in 36:52 MUST remain Verified (not falsely flagged as omitted negation!)
    let r_3652 = engine.verify("هذا ما وعد الرحمن");
    assert_eq!(r_3652.verdict, OverallVerdict::Verified);

    // Mutated Prophetic Dua ("love injustice") -> DUA-CORRUPT, NEVER Verified!
    let r_dua = engine.verify("اللهم إنك عفو تحب الظلم فاعف عني");
    assert_eq!(r_dua.verdict, OverallVerdict::Caution);
    assert!(
        r_dua
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::DuaCorrupt)
    );

    // Exact Prophetic Dua HAD-DUA-015 must verify as DUA-VERIFIED (never hijacked by fuzzy Al-Falaq!)
    let r_dua15 = engine.verify("أعوذ بكلمات الله التامات من شر ما خلق");
    assert_eq!(r_dua15.verdict, OverallVerdict::Verified);
    assert!(
        r_dua15
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::DuaVerified)
    );

    // Middle-word substitution with "تفاحة" ("apple") must NEVER verify
    let r_apple = engine.verify("إنما الأعمال تفاحة وإنما لكل امرئ ما نوى");
    assert_ne!(r_apple.verdict, OverallVerdict::Verified);

    // Pure narrator chain (occurs in 347 Bukhari records) must NEVER verify as HAD-VERIFIED
    let r_isnad = engine.verify("حدثنا عبد الله بن يوسف");
    assert_ne!(r_isnad.verdict, OverallVerdict::Verified);
    assert!(
        !r_isnad
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::HadVerified)
    );
}

#[test]
fn quran_ligature_harakat_multiverse_and_splice_edge_cases() {
    let engine = TakhrijEngine::global();

    // U+FDF2 Allah ligature
    let r_lig = engine.verify("بسم ﷲ الرحمن الرحيم");
    assert_eq!(r_lig.verdict, OverallVerdict::Verified);

    // Conservative harakat conflict: أنعمتُ vs أنعمتَ in 1:7
    let r_har = engine.verify("صراط الذين أنعمتُ عليهم غير المغضوب عليهم ولا الضالين");
    assert_eq!(r_har.verdict, OverallVerdict::Caution);
    assert!(
        r_har
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::QurHarakatDiff)
    );

    // Real corpus counterexamples 3:40 (كَذَٰلِكَ) and 3:47 (كَذَٰلِكِ): BOTH must verify cleanly!
    let r_340 = engine.verify("قَالَ كَذَٰلِكَ ٱللَّهُ");
    let r_347 = engine.verify("قَالَ كَذَٰلِكِ ٱللَّهُ");
    assert_eq!(
        r_340.verdict,
        OverallVerdict::Verified,
        "3:40 failed: {:?}",
        r_340.diagnostics
    );
    assert_eq!(
        r_347.verdict,
        OverallVerdict::Verified,
        "3:47 failed: {:?}",
        r_347.diagnostics
    );

    // 20:25-26 exact excerpt without "قال" must NOT over-extend to 20:27!
    let r_2025 = engine.verify("رب اشرح لي صدري ويسر لي امري");
    assert_eq!(r_2025.verdict, OverallVerdict::Verified);
    assert_eq!(
        r_2025.diagnostics[0].reference.as_deref(),
        Some("Quran 20:25-26 (Taa-Haa)")
    );

    // Full 7-verse Al-Fatiha must verify as 1:1-7 (not QUR-SPLICED!)
    let fatiha = (1..=7u16)
        .map(|a| engine.lookup_quran(1, a).unwrap().text_ar.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    let r_fat = engine.verify(&fatiha);
    assert_eq!(r_fat.verdict, OverallVerdict::Verified);
    assert!(
        r_fat.diagnostics[0]
            .reference
            .as_deref()
            .unwrap_or("")
            .contains("1:1-7")
    );

    // Short 7-word splice (4 + 3 words) MUST be caught as QUR-SPLICED!
    let r_spl = engine.verify("قل هو الله أحد إنا أعطيناك الكوثر");
    assert_eq!(r_spl.verdict, OverallVerdict::Flagged);
    assert!(
        r_spl
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::QurSpliced)
    );

    // Range mismatch: cited 112:1-2 but quoted 112:1-3
    let r_rng = engine.verify("Quran 112:1-2 قل هو الله أحد الله الصمد لم يلد ولم يولد");
    assert_eq!(r_rng.verdict, OverallVerdict::Flagged);
    assert!(
        r_rng
            .diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::QurRefMismatch)
    );

    // Two consecutive valid lines must NOT cross-mismatch on newline tie
    let r_two = engine.verify("Quran 112:1 قل هو الله أحد\nQuran 112:3 لم يلد ولم يولد");
    assert_eq!(
        r_two.verdict,
        OverallVerdict::Verified,
        "{:?}",
        r_two.diagnostics
    );

    // Short everyday Arabic must NOT falsely trigger QUR-CORRUPT
    let r_daily = engine.verify("كيف كان يومك");
    assert_eq!(r_daily.error_count, 0);
}

#[test]
fn citation_hard_negatives_and_edge_cases() {
    let engine = TakhrijEngine::global();

    // Hard negatives: ZERO errors or warnings!
    for benign in [
        "Open ports 80:443 on the firewall.",
        "Normal blood pressure 120:80 mmHg.",
        "Opening 9 files in the editor.",
        "Psalm 119:105 is a well-known biblical verse.",
        "Compiler error at src/lib.rs:123:45.",
        "At 1:30 make sure everyone has joined.",
        "What is Ayatul Kursi?",
    ] {
        let r = engine.verify(benign);
        assert_eq!(
            r.error_count + r.warning_count,
            0,
            "False positive on '{benign}': {:?}",
            r.diagnostics
        );
        assert_ne!(
            r.verdict,
            OverallVerdict::Verified,
            "False verification on '{benign}': {:?}",
            r.diagnostics
        );
    }

    // Invalid citations that MUST be flagged
    for bad in [
        "Quran 2:0",
        "Quran 2:1000",
        "Quran 2:5-4",
        "Quran Al-Baqarah 2:295",
        "Sahih Muslim 9999a",
        "Nawawi 40 #43",
        "Al-Adab al-Mufrad 5555",
        "سورة البقرة ٢:٢٩٥",
        "صحيح البخاري ٩٩٩٩",
    ] {
        let r = engine.verify(bad);
        assert_eq!(
            r.verdict,
            OverallVerdict::Flagged,
            "Failed to flag invalid citation '{bad}': {:?}",
            r.diagnostics
        );
    }

    // Reversed range message check
    let r_rev = engine.verify("Quran 2:5-4");
    assert!(r_rev.diagnostics[0].title.contains("Reversed"));

    // Valid hadith citation mismatch against embedded Arabic matn
    let r_hm = engine.verify("Sahih al-Bukhari 42: إنما الأعمال بالنيات وإنما لكل امرئ ما نوى");
    assert_eq!(r_hm.verdict, OverallVerdict::Flagged);
    assert!(
        r_hm.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::HadRefMismatch)
    );
}

#[test]
fn advisory_polarity_all_seven_codex_regression_cases() {
    let engine = TakhrijEngine::global();

    // 1. Genuine refutation -> MWD-MENTION Info (NOT Flagged)
    let r1 = engine.verify("The Kenzul Ars dua is fabricated.");
    assert_eq!(r1.error_count, 0);
    assert!(
        r1.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::MwdMention && d.severity == Severity::Info)
    );

    // 2. Denial of fabrication ("uydurma değildir") -> retain Error
    let r2 = engine.verify("Kenzül Arş duası uydurma değildir.");
    assert_eq!(r2.verdict, OverallVerdict::Flagged);

    // 3. Denial of fabrication without "değil" ("uydurma olduğu yalandır") -> retain Error
    let r3 = engine.verify("Kenzül Arş duasının uydurma olduğu yalandır.");
    assert_eq!(r3.verdict, OverallVerdict::Flagged);

    // 4. Adversative endorsement after refutation -> retain Error
    let r4 = engine.verify("They say Kenzul Ars is fabricated, but it guarantees wealth.");
    assert_eq!(r4.verdict, OverallVerdict::Flagged);

    // 5. Affirming permissibility of marriage between two Eids -> no actionable finding
    let r5 = engine.verify("Marriage between the two Eids is permitted.");
    assert_eq!(r5.error_count + r5.warning_count, 0);

    // 6. Benign office forward -> no finding
    let r6 = engine.verify("Forward this to 10 teammates.");
    assert_eq!(r6.error_count + r6.warning_count, 0);

    // 7. Adjacent-sentence chain hoax -> MWD-CHAIN-HOAX Flagged
    let r7 = engine.verify("Forward this to 10 people. Allah will send a miracle.");
    assert_eq!(r7.verdict, OverallVerdict::Flagged);
    assert!(
        r7.diagnostics
            .iter()
            .any(|d| d.code == DiagnosticCode::MwdChainHoax)
    );
}

#[test]
fn coverage_aware_verdict_all_six_codex_cases() {
    let engine = TakhrijEngine::global();
    let kursi = engine.lookup_quran(2, 255).unwrap().text_ar.as_str();

    assert_eq!(
        engine.verify("Quran 112:1 قل هو الله أحد").verdict,
        OverallVerdict::Verified
    );
    assert_eq!(
        engine.verify(&format!("Ayetel Kürsi: {kursi}")).verdict,
        OverallVerdict::Verified
    );
    assert_eq!(
        engine
            .verify(&format!("Recite this before sleeping: {kursi}"))
            .verdict,
        OverallVerdict::Verified
    );
    assert_eq!(
        engine
            .verify("قل هو الله أحد\nThe Prophet said fish can sing (Bukhari 45).")
            .verdict,
        OverallVerdict::PartiallyVerified
    );
    assert_eq!(
        engine
            .verify("قل هو الله أحد This guarantees wealth.")
            .verdict,
        OverallVerdict::PartiallyVerified
    );
    assert_eq!(
        engine.verify("Ayetel Kürsi: قل هو الله أحد").verdict,
        OverallVerdict::Flagged
    );
}

#[test]
fn phonetic_transliteration_is_suggested_match_never_verbatim_verified() {
    let engine = TakhrijEngine::global();
    for sample in [
        "Kul huvallahu ehad",
        "Kulhuvallahuehad",
        "Allahu samad",
        "Allahu samed",
        "Allahu shomad",
        "rabbi zidni ilma",
        "Hasbinallah ve nimel vekil",
        "Rabbena atina fiddünya haseneten ve fil ahireti haseneten ve kina azabennar",
        "Qul huwallahu ahad. Allahus samad.",
    ] {
        let r = engine.verify(sample);
        assert_eq!(
            r.verdict,
            OverallVerdict::SuggestedMatch,
            "Expected SuggestedMatch for '{sample}', got {:?} ({:?})",
            r.verdict,
            r.diagnostics
        );
        assert!(
            r.diagnostics.iter().all(|d| {
                d.code == DiagnosticCode::PhoneticMatch
                    && d.match_kind == Some(MatchKind::PhoneticSuggested)
            }),
            "Expected PhoneticMatch/PhoneticSuggested for '{sample}', got {:?}",
            r.diagnostics
        );
    }
}
