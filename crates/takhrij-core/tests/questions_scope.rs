use takhrij_core::TakhrijEngine;
use takhrij_core::questions::{AnswerStatus, Locator};

#[test]
fn riba_direct_prohibition_vs_meta_proposition_shift() {
    let engine = TakhrijEngine::global();

    // Direct question about the action itself must stay answered with 2:275 and 2:278.
    let direct = engine.ask("Faiz haram mı?");
    assert_eq!(direct.status, AnswerStatus::Answered);
    assert_eq!(direct.topic_id.as_deref(), Some("faiz"));
    assert_eq!(
        direct
            .evidence
            .iter()
            .map(|e| &e.locator)
            .collect::<Vec<_>>(),
        vec![&Locator::Quran(2, 275), &Locator::Quran(2, 278)]
    );

    // Asking for evidence ABOUT the prohibition of riba is evidential, not a second normative ruling.
    let evidential = engine.ask("Faiz yasağı hakkında ayet var mı?");
    assert_eq!(evidential.status, AnswerStatus::Answered);
    assert_eq!(evidential.topic_id.as_deref(), Some("faiz"));

    // Asking whether the prohibition itself is a sin / forbidden shifts the target to prohibit(riba).
    for q in [
        "Faiz yasağı günah mı?",
        "Faizin haram olması haram mı?",
        "Faizin haramlığı günah mı?",
        "Faizden vazgeçmek günah mı?",
    ] {
        let r = engine.ask(q);
        assert_eq!(
            r.status,
            AnswerStatus::Abstained,
            "expected abstention for meta-proposition / target shift '{q}', got claims={:?} evidence={:?}",
            r.claims,
            r.evidence.iter().map(|e| &e.reference).collect::<Vec<_>>()
        );
        assert!(r.claims.is_empty() && r.evidence.is_empty());
    }
}

#[test]
fn mocking_turkish_pronoun_allomorphs_resolve_to_same_evidence() {
    let engine = TakhrijEngine::global();

    let base = engine.ask("Biriyle dalga geçmek günah mı?");
    assert_eq!(base.status, AnswerStatus::Answered);
    assert_eq!(base.topic_id.as_deref(), Some("alay"));
    assert!(
        base.evidence
            .iter()
            .any(|e| e.locator == Locator::Quran(49, 11))
    );

    for variant in [
        "Birisiyle dalga geçmek günah mı?",
        "Biriyle alay etmek günah mı?",
        "Birisiyle alay etmek günah mı?",
    ] {
        let r = engine.ask(variant);
        assert_eq!(
            r.status,
            AnswerStatus::Answered,
            "expected '{variant}' to resolve to alay (49:11), got reason={:?} answer={}",
            r.reason,
            r.answer_tr
        );
        assert_eq!(r.topic_id.as_deref(), Some("alay"), "{variant}");
        assert!(
            r.evidence
                .iter()
                .any(|e| e.locator == Locator::Quran(49, 11)),
            "{variant}"
        );
    }

    let giybet = engine.ask("Birisinin arkasından konuşmak günah mı?");
    assert_eq!(giybet.status, AnswerStatus::Answered);
    assert_eq!(giybet.topic_id.as_deref(), Some("giybet"));
    assert!(
        giybet
            .evidence
            .iter()
            .any(|e| e.locator == Locator::Quran(49, 12))
    );
}

#[test]
fn target_and_meta_proposition_shifts_abstain_across_ten_actions() {
    let engine = TakhrijEngine::global();

    let shifts = [
        // 1. Gıybet
        ("giybet", "Gıybet yasağı günah mı?"),
        ("giybet", "Gıybetin haram olması haram mı?"),
        ("giybet", "Gıybetten sakınmak günah mı?"),
        // 2. İftira
        ("iftira", "İftira yasağı günah mı?"),
        ("iftira", "İftiranın haram olması günah mı?"),
        ("iftira", "İftiradan kaçınmak haram mı?"),
        // 3. Alay
        ("alay", "Alay yasağı günah mı?"),
        ("alay", "Kötü lakap takma yasağı günah mı?"),
        // 4. Oruç
        ("oruc", "Orucun farz kılınması farz mı?"),
        ("oruc", "Oruç emri günah mı?"),
        ("oruc", "Oruç tutmamak farz mı?"),
        // 5. Namaz
        ("namaz", "Namazın farz olması farz mı?"),
        ("namaz", "Namazın farz oluşu farz mı?"),
        ("namaz", "Namaz kılmanın hükmü farz mı?"),
        ("namaz", "Namaz kılmamak farz mı?"),
        // 6. Zekât
        ("zekat", "Zekâtın farz oluşu farz mı?"),
        ("zekat", "Zekât emri günah mı?"),
        // 7. Sadaka
        ("sadaka", "Sadaka haram mı?"),
        ("sadaka", "Sadaka vermek yasak mı?"),
        ("sadaka", "Sadakayı başa kakma yasağı günah mı?"),
        // 8. Borç
        ("borc", "Borç almak farz mı?"),
        ("borc", "Borç yazma emri haram mı?"),
        ("borc", "Borçluya süre tanımak haram mı?"),
        // 9. Anne-baba
        ("anne-baba", "Anne babaya iyilik etmek haram mı?"),
        ("anne-baba", "Anne babaya öf demek farz mı?"),
        ("anne-baba", "Anne babaya öf deme yasağı günah mı?"),
        // 10. Kardeşlik
        ("kardeslik", "Kardeşlerin arasını düzeltmek haram mı?"),
        ("kardeslik", "Kardeşlik emri günah mı?"),
        // Extra real normative aliases from facts.tr.json
        ("rusvet", "Rüşvet yasağı günah mı?"),
        ("domuz-eti", "Domuz etinin haram olması haram mı?"),
        ("yalan", "Yalan söylemenin hükmü günah mı?"),
        ("hac", "Haccın farz olması farz mı?"),
    ];

    let mut failures = Vec::new();
    for (family, q) in shifts {
        let r = engine.ask(q);
        if r.status != AnswerStatus::Abstained {
            let refs: Vec<_> = r.evidence.iter().map(|e| e.reference.clone()).collect();
            failures.push(format!(
                "[{family}] '{q}' -> WRONG {:?} topic={:?} refs={refs:?}",
                r.mode, r.topic_id
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "false accepts on target/meta-proposition shifts:\n{}",
        failures.join("\n")
    );
}
