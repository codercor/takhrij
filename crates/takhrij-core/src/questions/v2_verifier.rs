//! Independent data-only semantic evidence verifier (`Mimari-5 §3.1`).
//!
//! Never searches the corpus and never invokes candidate selection again.
//! Verifies ALL 5 conditions in strict deterministic order:
//! 1. Unique reading, exact target/relation parity, and explicit `ClaimSupportScope` permission
//!    for actor, polarity, quantifier, condition, and exception.
//! 2. Complete required claims and companion exceptions; zero conflicts or extraneous claims;
//!    abstains cleanly when a user source filter excludes a mandatory companion exception.
//! 3. Source constraints, approved editions, primary Arabic SHA-256 & UTF-8 byte spans verified.
//! 4. Production/dev review approvals for BOTH `input_locale` and `output_locale` checked ONLY AFTER 1–3
//!    so invalid, out-of-scope, or personal questions are never masked as `review_pending`.
//! 5. Emits `Vec<RequirementBinding>` linking every requirement to exact claim/source/edition/span.

use std::collections::BTreeSet;

use crate::TakhrijEngine;
use crate::sha256::sha256_hex;

use super::Kind;
use super::bundle::{ClaimSupportScope, GraphClaimEntry, QuestionBundle};
use super::contract::{AskRequestV2, ClaimV2, EvidenceV2, Locale, ReasonV2, TranslationV2};
use super::v2_engine::{materialize_evidence, parse_source_id_to_ref};
use super::v2_ir::{
    ActionTarget, ActorKind, ByteSpan, ConditionKind, DecisionStage, ExceptionKind, PolarityKind,
    QuantifierKind, QuestionIR, RelationKind, RequirementBinding, SourceConstraintIR,
};

/// Verified claim candidate set plus structured query requirements passed to the independent verifier.
pub struct VerificationInput<'a> {
    pub request: &'a AskRequestV2,
    pub ir: &'a QuestionIR,
    pub selected_claims: &'a [&'a GraphClaimEntry],
    pub matched_topics: &'a [String],
    pub queried_relation: RelationKind,
    pub queried_target: &'a ActionTarget,
    pub source_constraint: SourceConstraintIR,
}

fn target_matches_scope(
    queried_target: &ActionTarget,
    matched_topics: &[String],
    scope: &ClaimSupportScope,
) -> bool {
    match queried_target {
        ActionTarget::Unspecified => {
            // If caller didn't populate target explicitly, verify against matched_topics:
            // 1 topic -> BaseTopicAction; 2 topics -> JointTopicActions in scope.allowed_targets.
            if matched_topics.len() == 2 {
                scope.allowed_targets.iter().any(|t| {
                    matches!(
                        t,
                        ActionTarget::JointTopicActions { first_topic_id, second_topic_id }
                        if (first_topic_id == &matched_topics[0] && second_topic_id == &matched_topics[1])
                            || (first_topic_id == &matched_topics[1] && second_topic_id == &matched_topics[0])
                    )
                }) || matched_topics.contains(&scope.topic_id)
            } else {
                scope.allowed_targets.iter().any(|t| {
                    matches!(
                        t,
                        ActionTarget::BaseTopicAction { topic_id } if topic_id == &scope.topic_id
                    )
                })
            }
        }
        ActionTarget::BaseTopicAction { topic_id } => scope.allowed_targets.iter().any(|t| {
            matches!(
                t,
                ActionTarget::BaseTopicAction { topic_id: st }
                if st == topic_id || scope.sub_scopes.iter().any(|sub| sub == topic_id)
            )
        }),
        ActionTarget::JointTopicActions {
            first_topic_id,
            second_topic_id,
        } => scope.allowed_targets.iter().any(|t| {
            matches!(
                t,
                ActionTarget::JointTopicActions { first_topic_id: a, second_topic_id: b }
                if (a == first_topic_id && b == second_topic_id)
                    || (a == second_topic_id && b == first_topic_id)
            )
        }),
        _ => false,
    }
}

fn relation_matches_scope(
    queried_rel: RelationKind,
    claim_kind: Kind,
    scope: &ClaimSupportScope,
) -> bool {
    if !queried_rel.accepts_kind(claim_kind) {
        // Explicit `Purpose` / `Definition` / `Exception` / `Duty` / `Prohibition` must match accepts_kind,
        // unless `queried_rel` is `Advice` and claim is in `allowed_relations`.
        if !scope.allowed_relations.contains(&queried_rel) {
            return false;
        }
    }
    scope.allowed_relations.contains(&queried_rel)
        || (queried_rel == RelationKind::Unspecified
            && scope
                .allowed_relations
                .iter()
                .any(|r| r.accepts_kind(claim_kind)))
}

fn validate_auxiliary_display_translation(
    bundle: &QuestionBundle,
    source_id: &str,
    translation: Option<&TranslationV2>,
    arabic: &str,
) -> Result<Option<String>, (DecisionStage, ReasonV2)> {
    let Some(tr) = translation else {
        return Ok(None);
    };
    let Some(expected_coll) = source_id.strip_prefix("quran:").map(|_| "quran") else {
        return Err((DecisionStage::Verification, ReasonV2::Unavailable));
    };
    let Some(ed) = bundle
        .editions
        .iter()
        .find(|e| e.edition_id == tr.edition_id)
    else {
        return Err((DecisionStage::Verification, ReasonV2::Unavailable));
    };
    let rights_ok = matches!(
        ed.rights_review.as_str(),
        "APPROVED_VERBATIM_CC_BY_3_0" | "APPROVED_PUBLIC_DOMAIN" | "PENDING_COMMERCIAL_CLEARANCE"
    );
    if ed.kind != "translation"
        || ed.collection != expected_coll
        || ed.locale != tr.locale.as_str()
        || ed.raw_sha256.len() != 64
        || ed.packed_sha256.len() != 64
        || !rights_ok
        || tr.text.trim().is_empty()
        || tr.text == arabic
    {
        return Err((DecisionStage::Verification, ReasonV2::Unavailable));
    }
    Ok(Some(ed.edition_id.clone()))
}

/// Completely self-contained raw-text semantic audit (`Denetim-6 P0-2`).
///
/// Inspects `input.request.question`, `input.ir` byte spans, `input.selected_claims`, and
/// `bundle.claim_scopes` directly — NEVER trusting selector parameters (`queried_target`,
/// `queried_relation`) and NEVER invoking `v2_grammar` / `v2_engine` / `v2_morphology` helpers!
mod raw_audit {
    use super::*;
    use crate::questions::bundle::ClaimSupportScope;

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum RawDeonticPolarity {
        Prohibition,
        Duty,
        Permission,
    }

    fn fold_tr_simple(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for ch in s.chars() {
            match ch {
                'ç' | 'Ç' => out.push('c'),
                'ğ' | 'Ğ' => out.push('g'),
                'ı' | 'I' | 'İ' | 'i' | 'î' | 'Î' => out.push('i'),
                'ö' | 'Ö' => out.push('o'),
                'ş' | 'Ş' => out.push('s'),
                'ü' | 'Ü' | 'û' | 'Û' => out.push('u'),
                'â' | 'Â' => out.push('a'),
                _ => {
                    for lc in ch.to_lowercase() {
                        if lc != '\u{0307}' {
                            out.push(lc);
                        }
                    }
                }
            }
        }
        out
    }

    fn fold_ar_simple(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for ch in s.chars() {
            match ch {
                '\u{0610}'..='\u{061A}'
                | '\u{0640}'
                | '\u{064B}'..='\u{065F}'
                | '\u{0670}'
                | '\u{06D6}'..='\u{06ED}' => continue,
                'ٱ' | 'أ' | 'إ' | 'آ' => out.push('ا'),
                _ => out.push(ch),
            }
        }
        out
    }

    fn strip_ar_proclitics(w: &str) -> Vec<&str> {
        let mut out = vec![w];
        for p in ["و", "ف", "ب", "ل", "ك", "ال", "لل"] {
            if let Some(rest) = w.strip_prefix(p) {
                if rest.chars().count() >= 2 {
                    out.push(rest);
                }
            }
        }
        if let Some(after_p) = ["و", "ف", "ب", "ل", "ك"]
            .iter()
            .find_map(|p| w.strip_prefix(p))
        {
            if let Some(after_al) = after_p.strip_prefix("ال") {
                if after_al.chars().count() >= 2 {
                    out.push(after_al);
                }
            }
        }
        out
    }

    fn strip_quotes(raw: &str) -> String {
        let mut out = String::with_capacity(raw.len());
        let mut open_quote: Option<char> = None;
        for ch in raw.chars() {
            match (open_quote, ch) {
                (None, '"') => open_quote = Some('"'),
                (None, '“') => open_quote = Some('”'),
                (None, '«') => open_quote = Some('»'),
                (None, '﴿') => open_quote = Some('﴾'),
                (Some(close), c) if c == close => {
                    open_quote = None;
                    out.push(' ');
                }
                (Some(_), _) => continue,
                (None, c) => out.push(c),
            }
        }
        out
    }

    /// Split raw unquoted text into sentence/clause chunks so leading polite greetings/questions
    /// (e.g. `"I have a question. Is fasting obligatory?"` or `"Bir konuda danışacaktım, zekât..."`)
    /// are scoped independently from the deontic proposition clause.
    fn split_raw_clauses(raw: &str, locale: Locale) -> Vec<Vec<String>> {
        let unquoted = strip_quotes(raw);
        let mut clauses = Vec::new();
        for chunk in unquoted.split(['.', '!', '?', '؟', ';', ':', '\n', ',', '،']) {
            let folded = match locale {
                Locale::Tr => fold_tr_simple(chunk),
                Locale::En => chunk.to_ascii_lowercase(),
                Locale::Ar => fold_ar_simple(chunk),
            };
            let toks: Vec<String> = folded
                .replace(['\'', '’', '‘'], "")
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .map(str::to_string)
                .collect();
            if !toks.is_empty() {
                clauses.push(toks);
            }
        }
        clauses
    }

    fn is_en_deontic(w: &str) -> Option<RawDeonticPolarity> {
        match w {
            "forbidden" | "prohibited" | "haram" | "sin" | "sinful" | "unlawful" | "forbid"
            | "forbids" | "prohibit" | "prohibits" => Some(RawDeonticPolarity::Prohibition),
            "obligatory" | "mandatory" | "required" | "compulsory" | "duty" | "must" => {
                Some(RawDeonticPolarity::Duty)
            }
            "obligation" => Some(RawDeonticPolarity::Duty),
            "halal" | "permissible" | "allowed" | "lawful" => Some(RawDeonticPolarity::Permission),
            _ => None,
        }
    }

    fn is_tr_deontic(w: &str) -> Option<RawDeonticPolarity> {
        if matches!(
            w,
            "haram"
                | "haramdir"
                | "harammi"
                | "harammidir"
                | "gunah"
                | "gunahdir"
                | "gunahmi"
                | "gunahmidir"
                | "yasak"
                | "yasaktir"
                | "yasaklanmis"
                | "yasaklanmistir"
                | "yasaklanmismidir"
        ) {
            return Some(RawDeonticPolarity::Prohibition);
        }
        if matches!(
            w,
            "farz"
                | "farzdir"
                | "farzmi"
                | "farzmidir"
                | "vacip"
                | "vaciptir"
                | "mecburi"
                | "mecburidir"
                | "zorunlu"
                | "zorunludur"
                | "yukumlu"
                | "emredilmis"
                | "kilinmis"
        ) {
            return Some(RawDeonticPolarity::Duty);
        }
        if matches!(
            w,
            "halal" | "helal" | "caiz" | "caizdir" | "mubah" | "serbest"
        ) {
            return Some(RawDeonticPolarity::Permission);
        }
        None
    }

    fn is_ar_deontic(w: &str) -> Option<RawDeonticPolarity> {
        for c in strip_ar_proclitics(w) {
            if matches!(
                c,
                "حرام" | "محرم" | "محرمة" | "يحرم" | "تحرم" | "اثم" | "ذنب"
            ) {
                return Some(RawDeonticPolarity::Prohibition);
            }
            if matches!(
                c,
                "واجب" | "واجبة" | "تجب" | "يجب" | "فرض" | "فريضة" | "فرائض" | "يلزم"
            ) {
                return Some(RawDeonticPolarity::Duty);
            }
            if matches!(c, "حلال" | "مباح" | "يجوز" | "جائز" | "اباح") {
                return Some(RawDeonticPolarity::Permission);
            }
        }
        None
    }

    fn has_valid_ir_spans(raw: &str, ir: &QuestionIR) -> bool {
        let len = raw.len();
        let ok_span = |sp: ByteSpan| {
            sp.start_byte <= sp.end_byte
                && sp.end_byte <= len
                && raw.is_char_boundary(sp.start_byte)
                && raw.is_char_boundary(sp.end_byte)
        };
        let reading = &ir.competing_readings[0];
        if !reading.span_bindings.iter().all(|b| ok_span(b.span)) {
            return false;
        }
        reading.propositions.iter().all(|p| {
            p.supporting_token_spans.iter().all(|&s| ok_span(s))
                && p.predicate_span.is_none_or(ok_span)
                && p.action_span.is_none_or(ok_span)
        })
    }

    pub(super) fn audit_raw_request_and_claims(
        raw: &str,
        locale: Locale,
        ir: &QuestionIR,
        claims: &[&GraphClaimEntry],
        scopes: &std::collections::BTreeMap<String, ClaimSupportScope>,
    ) -> Result<(), (DecisionStage, ReasonV2)> {
        if !has_valid_ir_spans(raw, ir) {
            return Err((DecisionStage::Verification, ReasonV2::Unavailable));
        }

        let primary_claims: Vec<Kind> = {
            let non_ex: Vec<Kind> = claims
                .iter()
                .filter(|c| c.kind != Kind::Exception)
                .map(|c| c.kind)
                .collect();
            if non_ex.is_empty() {
                claims.iter().map(|c| c.kind).collect()
            } else {
                non_ex
            }
        };
        let clauses = split_raw_clauses(raw, locale);

        // 1. Clause-level deontic action-target, negation, reversal, personal, universal, avoidance checks
        for raw_toks in &clauses {
            let toks: Vec<&str> = raw_toks.iter().map(String::as_str).collect();
            match locale {
                Locale::En => {
                    let mut start = 0usize;
                    if let Some(ci) = toks
                        .iter()
                        .position(|&w| matches!(w, "whether" | "if" | "that"))
                    {
                        if !toks[..ci].iter().any(|w| is_en_deontic(w).is_some()) {
                            start = ci + 1;
                        }
                    }
                    let act = &toks[start..];
                    let deontics: Vec<RawDeonticPolarity> =
                        act.iter().filter_map(|w| is_en_deontic(w)).collect();
                    let has_deontic = !deontics.is_empty();

                    // Uncancelled negation on active clause (allowing open `whether ... or not`)
                    let is_open_or_not = act.windows(2).any(|p| p == ["or", "not"]);
                    if has_deontic
                        && !is_open_or_not
                        && act.iter().any(|&w| matches!(w, "not" | "never"))
                    {
                        return Err((DecisionStage::UnsupportedMeaning, ReasonV2::UnclearPremise));
                    }

                    // Shifted action-target check: infinitive/gerund/document-PP governed by deontic predicate
                    if has_deontic {
                        for (idx, &w) in act.iter().enumerate() {
                            let is_meta_verb = matches!(
                                w,
                                "share"
                                    | "sharing"
                                    | "show"
                                    | "showing"
                                    | "display"
                                    | "displaying"
                                    | "quote"
                                    | "quoting"
                                    | "cite"
                                    | "citing"
                                    | "publish"
                                    | "publishing"
                                    | "post"
                                    | "posting"
                                    | "send"
                                    | "sending"
                                    | "know"
                                    | "knowing"
                                    | "learn"
                                    | "learning"
                                    | "study"
                                    | "studying"
                                    | "research"
                                    | "researching"
                                    | "read"
                                    | "reading"
                                    | "write"
                                    | "writing"
                                    | "explain"
                                    | "explaining"
                                    | "clarify"
                                    | "clarifying"
                                    | "discuss"
                                    | "discussing"
                                    | "discussion"
                                    | "teach"
                                    | "teaching"
                                    | "memorize"
                                    | "memorizing"
                                    | "ask"
                                    | "asking"
                                    | "question"
                                    | "mention"
                                    | "mentioning"
                                    | "speak"
                                    | "speaking"
                                    | "talk"
                                    | "talking"
                                    | "define"
                                    | "defining"
                                    | "definition"
                                    | "word"
                                    | "phrase"
                                    | "term"
                            );
                            let source_attr = matches!(
                                w,
                                "teach" | "teaches" | "say" | "says" | "mention" | "mentions"
                            ) && idx > 0
                                && matches!(act[idx - 1], "quran" | "islam" | "bukhari" | "muslim");
                            let is_doc_pp = matches!(
                                w,
                                "article" | "book" | "subject" | "topic" | "concept" | "definition"
                            ) && act
                                .get(idx + 1)
                                .is_some_and(|&n| matches!(n, "about" | "of" | "on" | "regarding"));
                            if (!source_attr && is_meta_verb) || is_doc_pp {
                                return Err((
                                    DecisionStage::UnsupportedMeaning,
                                    ReasonV2::UnsupportedRelation,
                                ));
                            }
                        }
                    }

                    // Personal 1sg deontic check
                    let has_personal_subject = act.iter().enumerate().any(|(i, &w)| {
                        matches!(w, "my" | "im" | "myself" | "personal" | "fatwa")
                            || (w == "i"
                                && !act.get(i + 1).is_some_and(|&n| {
                                    matches!(n, "would" | "want" | "have" | "id")
                                }))
                    }) || (act.contains(&"me")
                        && has_deontic
                        && !act
                            .windows(2)
                            .any(|p| matches!(p, ["tell" | "show" | "inform", "me"])));
                    if has_personal_subject && has_deontic {
                        return Err((DecisionStage::UnsupportedMeaning, ReasonV2::Personal));
                    }

                    // Unconditional universal circumstance check
                    if act.windows(2).any(|p| {
                        matches!(
                            p,
                            ["any" | "all", "circumstance" | "circumstances"]
                                | ["without", "exception"]
                        )
                    }) {
                        for c in claims {
                            if let Some(sc) = scopes.get(&c.claim_id) {
                                if !sc
                                    .allowed_conditions
                                    .contains(&ConditionKind::UnderAllCircumstances)
                                {
                                    return Err((
                                        DecisionStage::UnsupportedMeaning,
                                        ReasonV2::UnclearPremise,
                                    ));
                                }
                            }
                        }
                    }

                    // Avoidance inversion check
                    if act.iter().any(|&w| {
                        matches!(
                            w,
                            "avoid"
                                | "avoiding"
                                | "refrain"
                                | "refraining"
                                | "abandon"
                                | "abandoning"
                        )
                    }) && !claims.iter().any(|c| c.topic_id.ends_with(".vazgecme"))
                    {
                        return Err((
                            DecisionStage::UnsupportedMeaning,
                            ReasonV2::UnsupportedRelation,
                        ));
                    }

                    // Reversed-deontic check against selected primary claim kinds
                    if has_deontic && !primary_claims.is_empty() && !is_open_or_not {
                        if primary_claims.iter().all(|k| *k == Kind::Prohibition)
                            && deontics.iter().any(|d| {
                                matches!(
                                    d,
                                    RawDeonticPolarity::Permission | RawDeonticPolarity::Duty
                                )
                            })
                        {
                            return Err((
                                DecisionStage::UnsupportedMeaning,
                                ReasonV2::UnsupportedRelation,
                            ));
                        }
                        if primary_claims.iter().all(|k| *k == Kind::Duty)
                            && deontics
                                .iter()
                                .any(|d| matches!(d, RawDeonticPolarity::Prohibition))
                        {
                            return Err((
                                DecisionStage::UnsupportedMeaning,
                                ReasonV2::UnsupportedRelation,
                            ));
                        }
                    }
                }
                Locale::Tr => {
                    let deontics: Vec<RawDeonticPolarity> =
                        toks.iter().filter_map(|w| is_tr_deontic(w)).collect();
                    let has_deontic = !deontics.is_empty();
                    let is_open_whether = toks
                        .windows(2)
                        .any(|p| p[0] == "olup" && p[1].starts_with("olmad"));
                    if has_deontic
                        && !is_open_whether
                        && toks.iter().enumerate().any(|(i, &w)| {
                            matches!(w, "degil" | "degildir")
                                && !toks
                                    .get(i + 1)
                                    .is_some_and(|&n| matches!(n, "mi" | "midir"))
                        })
                    {
                        return Err((DecisionStage::UnsupportedMeaning, ReasonV2::UnclearPremise));
                    }
                    if has_deontic {
                        for (idx, &w) in toks.iter().enumerate() {
                            let is_epistemic_wish = matches!(w, "ogrenmek" | "bilmek")
                                && toks
                                    .get(idx + 1)
                                    .is_some_and(|&n| matches!(n, "istiyorum" | "istiyoruz"))
                                && is_open_whether;
                            let is_bilgi_olmak = w == "bilgi"
                                && toks
                                    .get(idx + 1..=(idx + 3).min(toks.len() - 1))
                                    .is_some_and(|win| {
                                        win.iter()
                                            .any(|&n| matches!(n, "olmak" | "olma" | "sahibi"))
                                    });
                            let is_meta_act = is_bilgi_olmak
                                || (!is_epistemic_wish
                                    && matches!(
                                        w,
                                        "paylasmak"
                                            | "paylasma"
                                            | "gostermek"
                                            | "gosterme"
                                            | "okumak"
                                            | "okuma"
                                            | "yazmak"
                                            | "yazma"
                                            | "anlatmak"
                                            | "anlatma"
                                            | "aciklamak"
                                            | "aciklama"
                                            | "sormak"
                                            | "sorma"
                                            | "ogrenmek"
                                            | "ogrenme"
                                            | "ogretmek"
                                            | "ogretme"
                                            | "konusmak"
                                            | "bahsetmek"
                                            | "tartismak"
                                            | "ezberlemek"
                                            | "yayinlamak"
                                            | "alintilamak"
                                            | "tanim"
                                            | "tanimi"
                                            | "tarif"
                                            | "kavram"
                                            | "kavrami"
                                            | "makale"
                                            | "soru"
                                    ));
                            // Exclude idiomatic `"arkasindan konusmak"` (`giybet` alias)
                            let part_of_giybet =
                                w == "konusmak" && idx > 0 && toks[idx - 1] == "arkasindan";
                            if is_meta_act && !part_of_giybet {
                                return Err((
                                    DecisionStage::UnsupportedMeaning,
                                    ReasonV2::UnsupportedRelation,
                                ));
                            }
                        }
                    }
                    if has_deontic && !primary_claims.is_empty() && !is_open_whether {
                        if primary_claims.iter().all(|k| *k == Kind::Prohibition)
                            && deontics.iter().any(|d| {
                                matches!(
                                    d,
                                    RawDeonticPolarity::Permission | RawDeonticPolarity::Duty
                                )
                            })
                        {
                            return Err((
                                DecisionStage::UnsupportedMeaning,
                                ReasonV2::UnsupportedRelation,
                            ));
                        }
                        if primary_claims.iter().all(|k| *k == Kind::Duty)
                            && deontics
                                .iter()
                                .any(|d| matches!(d, RawDeonticPolarity::Prohibition))
                        {
                            return Err((
                                DecisionStage::UnsupportedMeaning,
                                ReasonV2::UnsupportedRelation,
                            ));
                        }
                    }
                }
                Locale::Ar => {
                    let mut start = 0usize;
                    if let Some(ci) = toks
                        .iter()
                        .enumerate()
                        .skip(1)
                        .find(|&(_, &w)| matches!(w, "هل" | "ان"))
                        .map(|(idx, _)| idx + 1)
                    {
                        if ci < toks.len() && !toks[..ci].iter().any(|w| is_ar_deontic(w).is_some())
                        {
                            start = ci;
                        }
                    }
                    let act = &toks[start..];
                    let deontics: Vec<RawDeonticPolarity> =
                        act.iter().filter_map(|w| is_ar_deontic(w)).collect();
                    let has_deontic = !deontics.is_empty();
                    let is_open_am_la = act.windows(2).any(|p| p == ["ام", "لا"]);
                    if has_deontic {
                        for &w in act {
                            for c in strip_ar_proclitics(w) {
                                if matches!(
                                    c,
                                    "مشاركة"
                                        | "عرض"
                                        | "معرفة"
                                        | "قراءة"
                                        | "كتابة"
                                        | "نشر"
                                        | "حفظ"
                                        | "تلاوة"
                                        | "تعلم"
                                        | "تعليم"
                                        | "تطرق"
                                        | "شرح"
                                        | "توضيح"
                                        | "تحدث"
                                        | "مناقشة"
                                        | "سؤال"
                                        | "مقال"
                                        | "كلمة"
                                        | "لفظ"
                                ) {
                                    return Err((
                                        DecisionStage::UnsupportedMeaning,
                                        ReasonV2::UnsupportedRelation,
                                    ));
                                }
                            }
                        }
                        if !primary_claims.is_empty() && !is_open_am_la {
                            if primary_claims.iter().all(|k| *k == Kind::Prohibition)
                                && deontics.iter().any(|d| {
                                    matches!(
                                        d,
                                        RawDeonticPolarity::Permission | RawDeonticPolarity::Duty
                                    )
                                })
                            {
                                return Err((
                                    DecisionStage::UnsupportedMeaning,
                                    ReasonV2::UnsupportedRelation,
                                ));
                            }
                            if primary_claims.iter().all(|k| *k == Kind::Duty)
                                && deontics
                                    .iter()
                                    .any(|d| matches!(d, RawDeonticPolarity::Prohibition))
                            {
                                return Err((
                                    DecisionStage::UnsupportedMeaning,
                                    ReasonV2::UnsupportedRelation,
                                ));
                            }
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

/// Pure data-only verifier enforcing §3.1 conditions 1–5 strictly in order.
pub fn verify_semantic_support(
    engine: &TakhrijEngine,
    bundle: &QuestionBundle,
    input: &VerificationInput<'_>,
) -> Result<Vec<RequirementBinding>, (DecisionStage, ReasonV2)> {
    let ir = input.ir;

    // 0. Budget & unique-reading guards MUST abstain before any review lookup (`§2.1`, `§3.1 #1`)
    if ir.budget_exceeded {
        return Err((DecisionStage::BudgetExceeded, ReasonV2::Unsupported));
    }
    if ir.competing_readings.len() != 1 {
        return Err((DecisionStage::Ambiguity, ReasonV2::Ambiguous));
    }
    let reading = &ir.competing_readings[0];
    if reading.has_personal_ruling {
        return Err((DecisionStage::UnsupportedMeaning, ReasonV2::Personal));
    }
    if !reading.unresolved_spans.is_empty() {
        return Err((
            DecisionStage::UnsupportedMeaning,
            if input.matched_topics.is_empty() {
                ReasonV2::Unsupported
            } else {
                ReasonV2::UnsupportedRelation
            },
        ));
    }
    if reading.propositions.is_empty()
        || reading
            .propositions
            .iter()
            .any(|p| p.predicate.is_empty() || p.supporting_token_spans.is_empty())
    {
        return Err((DecisionStage::Verification, ReasonV2::Unavailable));
    }

    // Independent raw-text semantic audit (`Denetim-6 P0-2`): executes BEFORE review lookup
    // and never relies on selector parameters or IR claims when inspecting the user question!
    raw_audit::audit_raw_request_and_claims(
        &input.request.question,
        input.request.input_locale,
        ir,
        input.selected_claims,
        &bundle.claim_scopes,
    )?;

    // Independently extract authoritative target, relation, and source constraint from `QuestionIR`
    // rather than trusting candidate selector parameters (`Audit-5 §2`).
    let ir_relation = reading.propositions[0].relation;
    let ir_target = &reading.propositions[0].target;
    let ir_source_constraint = reading.source_constraint;

    // Forbidden request / action-target classes never masked as `review_pending` (`§3.1 #4`)
    for target in [ir_target, input.queried_target] {
        match target {
            ActionTarget::MetaSpeechAct { .. } => {
                return Err((DecisionStage::UnsupportedMeaning, ReasonV2::UnclearPremise));
            }
            ActionTarget::NominalizedRuling { .. }
            | ActionTarget::AvoidanceOf { .. }
            | ActionTarget::Unresolved
            | ActionTarget::ReferenceTarget => {
                return Err((
                    DecisionStage::UnsupportedMeaning,
                    ReasonV2::UnsupportedRelation,
                ));
            }
            ActionTarget::Unspecified => {
                return Err((DecisionStage::Verification, ReasonV2::Unavailable));
            }
            ActionTarget::BaseTopicAction { .. } | ActionTarget::JointTopicActions { .. } => {}
        }
    }

    // Selector fault-injection parity check against independent IR (`Audit-5 §2`)
    if input.queried_target != ir_target
        || input.queried_relation != ir_relation
        || input.source_constraint != ir_source_constraint
    {
        return Err((DecisionStage::Verification, ReasonV2::Unavailable));
    }

    if input.selected_claims.is_empty() || input.selected_claims.len() > 16 {
        return Err((DecisionStage::Ambiguity, ReasonV2::Ambiguous));
    }

    // Check proposition-level semantic constraints across all active propositions
    let mut agg_actor = ActorKind::Unspecified;
    let mut agg_polarity = PolarityKind::Affirmative;
    let mut agg_quantifier = QuantifierKind::Unspecified;
    let mut agg_condition = ConditionKind::Unspecified;
    let mut agg_exception = ExceptionKind::Unspecified;

    for prop in &reading.propositions {
        if prop.actor == ActorKind::Speaker {
            return Err((DecisionStage::UnsupportedMeaning, ReasonV2::Personal));
        }
        if prop.quantifier == QuantifierKind::UnconditionalUniversal
            || prop.condition == ConditionKind::UnderAllCircumstances
        {
            return Err((DecisionStage::UnsupportedMeaning, ReasonV2::UnclearPremise));
        }
        if matches!(prop.target, ActionTarget::MetaSpeechAct { .. }) {
            return Err((DecisionStage::UnsupportedMeaning, ReasonV2::UnclearPremise));
        }
        if matches!(
            prop.target,
            ActionTarget::NominalizedRuling { .. }
                | ActionTarget::AvoidanceOf { .. }
                | ActionTarget::Unresolved
        ) {
            return Err((
                DecisionStage::UnsupportedMeaning,
                ReasonV2::UnsupportedRelation,
            ));
        }
        if prop.actor == ActorKind::InterrogativeWho {
            if !matches!(
                ir_relation,
                RelationKind::Exception | RelationKind::Definition
            ) {
                return Err((
                    DecisionStage::UnsupportedMeaning,
                    ReasonV2::UnsupportedRelation,
                ));
            }
            agg_actor = ActorKind::InterrogativeWho;
        } else if prop.actor != ActorKind::Unspecified {
            agg_actor = prop.actor;
        }
        if prop.polarity == PolarityKind::Negated {
            return Err((DecisionStage::UnsupportedMeaning, ReasonV2::UnclearPremise));
        }
        if prop.polarity != PolarityKind::Unspecified {
            agg_polarity = prop.polarity;
        }
        if prop.quantifier != QuantifierKind::Unspecified {
            agg_quantifier = prop.quantifier;
        }
        if prop.condition != ConditionKind::Unspecified {
            agg_condition = prop.condition;
        }
        if prop.exception != ExceptionKind::Unspecified {
            agg_exception = prop.exception;
        }
    }

    let selected_ids: BTreeSet<&str> = input
        .selected_claims
        .iter()
        .map(|c| c.claim_id.as_str())
        .collect();

    // Collect mandatory companion exception IDs on deontic rulings (`Audit-5 §2`)
    let mut required_companions: BTreeSet<&str> = BTreeSet::new();
    if ir_relation.requires_companion_exceptions() {
        for claim in input.selected_claims {
            if matches!(claim.kind, Kind::Duty | Kind::Prohibition) {
                if let Some(scope) = bundle.claim_scopes.get(&claim.claim_id) {
                    for comp_id in &scope.companion_exception_ids {
                        required_companions.insert(comp_id.as_str());
                    }
                }
            }
        }
    }

    // 1. Validate each candidate claim against its ClaimSupportScope (`§3.1 #1`)
    for claim in input.selected_claims {
        let Some(scope) = bundle.claim_scopes.get(&claim.claim_id) else {
            return Err((DecisionStage::Verification, ReasonV2::Unavailable));
        };
        if scope.topic_id != claim.topic_id
            || scope.kind != claim.kind
            || scope.source_id != claim.source_id
            || scope.scope_version != bundle.rules_version
        {
            return Err((DecisionStage::Verification, ReasonV2::Unavailable));
        }
        let eff_rel = if claim.kind == Kind::Exception
            && ir_relation.requires_companion_exceptions()
            && required_companions.contains(claim.claim_id.as_str())
        {
            RelationKind::Exception
        } else {
            ir_relation
        };
        if !relation_matches_scope(eff_rel, claim.kind, scope) {
            return Err((
                DecisionStage::UnsupportedMeaning,
                ReasonV2::UnsupportedRelation,
            ));
        }
        if !target_matches_scope(ir_target, input.matched_topics, scope) {
            return Err((
                DecisionStage::UnsupportedMeaning,
                ReasonV2::UnsupportedRelation,
            ));
        }
        if agg_actor != ActorKind::InterrogativeWho && !scope.allowed_actors.contains(&agg_actor) {
            return Err((
                DecisionStage::UnsupportedMeaning,
                ReasonV2::UnsupportedRelation,
            ));
        }
        if !scope.allowed_polarities.contains(&agg_polarity)
            || !scope.allowed_quantifiers.contains(&agg_quantifier)
            || !scope.allowed_conditions.contains(&agg_condition)
            || !scope.allowed_exceptions.contains(&agg_exception)
        {
            return Err((
                DecisionStage::UnsupportedMeaning,
                ReasonV2::UnsupportedRelation,
            ));
        }
    }

    // 2. Enforce graph `requires`, `conflicts_with`, `exception_to`, and mandatory companion exceptions (`§3.1 #2`)
    for &comp_id in &required_companions {
        let Some(comp_claim) = bundle.claim_by_id.get(comp_id) else {
            return Err((DecisionStage::Verification, ReasonV2::Unavailable));
        };
        if comp_claim.kind != Kind::Exception
            || bundle
                .exception_to_by_claim
                .get(comp_id)
                .is_none_or(Vec::is_empty)
        {
            return Err((DecisionStage::Verification, ReasonV2::Unavailable));
        }
        if !ir_source_constraint.accepts(&comp_claim.source_id) {
            return Err((
                DecisionStage::UnsupportedMeaning,
                ReasonV2::SourceUnavailable,
            ));
        }
        if !selected_ids.contains(comp_id) {
            return Err((DecisionStage::Verification, ReasonV2::Unavailable));
        }
    }

    for claim in input.selected_claims {
        if let Some(reqs) = bundle.requires_by_claim.get(&claim.claim_id) {
            if !reqs.iter().all(|r| selected_ids.contains(r.as_str())) {
                return Err((DecisionStage::Verification, ReasonV2::Unavailable));
            }
        }
        if let Some(confs) = bundle.conflicts_by_claim.get(&claim.claim_id) {
            if confs.iter().any(|r| selected_ids.contains(r.as_str())) {
                return Err((DecisionStage::Verification, ReasonV2::Conflict));
            }
        }
        if claim.kind == Kind::Exception {
            if let Some(targets) = bundle.exception_to_by_claim.get(&claim.claim_id) {
                let c_fam = claim.topic_id.split('.').next().unwrap_or(&claim.topic_id);
                let valid_targets = targets.iter().all(|t| {
                    bundle.claim_by_id.get(t).is_some_and(|tc| {
                        tc.topic_id.split('.').next().unwrap_or(&tc.topic_id) == c_fam
                    })
                });
                if !valid_targets {
                    return Err((DecisionStage::Verification, ReasonV2::Unavailable));
                }
            }
        }
        if let Some(scope) = bundle.claim_scopes.get(&claim.claim_id) {
            if !scope
                .required_claim_ids
                .iter()
                .all(|req_id| selected_ids.contains(req_id.as_str()))
            {
                return Err((DecisionStage::Verification, ReasonV2::Ambiguous));
            }
        }
    }

    // 3. Enforce source constraint, approved anchor editions, auxiliary display catalog policy, SHA-256 & byte spans (`§3.1 #3`)
    let sel_sources: Vec<&str> = input
        .selected_claims
        .iter()
        .map(|c| c.source_id.as_str())
        .collect();
    if !sel_sources.iter().all(|s| ir_source_constraint.accepts(s))
        || !ir_source_constraint.is_satisfied_by(&sel_sources)
    {
        return Err((
            DecisionStage::UnsupportedMeaning,
            ReasonV2::SourceUnavailable,
        ));
    }

    let mut bindings = Vec::with_capacity(input.selected_claims.len());
    for claim in input.selected_claims {
        let Some(ar_anchor) = bundle.primary_arabic_evidence.get(&claim.claim_id) else {
            return Err((DecisionStage::ReviewPending, ReasonV2::ReviewPending));
        };
        if !bundle.has_support_edge(&claim.claim_id, &ar_anchor.evidence_id)
            || ar_anchor.source_id != claim.source_id
        {
            return Err((DecisionStage::Verification, ReasonV2::Unavailable));
        }
        if let Some(scope) = bundle.claim_scopes.get(&claim.claim_id) {
            if scope.primary_arabic_edition_id != ar_anchor.edition_id
                || scope.primary_arabic_record_sha256 != ar_anchor.record_sha256
                || scope.primary_arabic_span.start_byte != ar_anchor.start_byte
                || scope.primary_arabic_span.end_byte != ar_anchor.end_byte
                || !scope.allowed_edition_ids.contains(&ar_anchor.edition_id)
            {
                return Err((DecisionStage::Verification, ReasonV2::Unavailable));
            }
        }
        let Some(src_ref) = parse_source_id_to_ref(&ar_anchor.source_id) else {
            return Err((DecisionStage::Verification, ReasonV2::Unavailable));
        };
        let Some(ev) =
            materialize_evidence(engine, bundle, &src_ref, input.request.output_locale, None)
        else {
            return Err((DecisionStage::Verification, ReasonV2::Unavailable));
        };
        if ev.edition_id != ar_anchor.edition_id
            || sha256_hex(ev.arabic.as_bytes()) != ar_anchor.record_sha256
        {
            return Err((DecisionStage::Verification, ReasonV2::Unavailable));
        }
        let aux_ed = validate_auxiliary_display_translation(
            bundle,
            &ev.source_id,
            ev.translation.as_ref(),
            &ev.arabic,
        )?;
        let sb = ar_anchor.start_byte;
        let eb = ar_anchor.end_byte;
        if sb >= eb
            || eb > ev.arabic.len()
            || !ev.arabic.is_char_boundary(sb)
            || !ev.arabic.is_char_boundary(eb)
            || ev.arabic[sb..eb] != ar_anchor.anchor
        {
            return Err((DecisionStage::Verification, ReasonV2::Unavailable));
        }

        // 4. Enforce input_locale AND output_locale review approvals ONLY AFTER Conditions 1–3 (`§3.1 #4`)
        if bundle
            .approved_claim_text(&claim.claim_id, input.request.input_locale)
            .is_none()
            || bundle
                .approved_claim_text(&claim.claim_id, input.request.output_locale)
                .is_none()
        {
            return Err((DecisionStage::ReviewPending, ReasonV2::ReviewPending));
        }

        let scope_version = bundle
            .claim_scopes
            .get(&claim.claim_id)
            .map_or_else(|| bundle.rules_version.clone(), |s| s.scope_version.clone());

        let eff_rel = if claim.kind == Kind::Exception
            && ir_relation.requires_companion_exceptions()
            && required_companions.contains(claim.claim_id.as_str())
        {
            RelationKind::Exception
        } else {
            ir_relation
        };
        bindings.push(RequirementBinding {
            claim_id: claim.claim_id.clone(),
            source_id: claim.source_id.clone(),
            edition_id: ar_anchor.edition_id.clone(),
            anchor_span: ByteSpan::new(sb, eb),
            relation_verified: format!("{:?}", eff_rel).to_ascii_lowercase(),
            target_verified: claim.topic_id.clone(),
            actor_verified: agg_actor,
            quantifier_verified: agg_quantifier,
            condition_verified: agg_condition,
            exception_verified: agg_exception,
            auxiliary_display_edition_id: aux_ed,
            scope_version,
        });
    }

    Ok(bindings)
}

/// Independently verifies that a materialized `GroundedAnswer` report matches `ClaimSupportScope`
/// spans, visible `answer` text, auxiliary display editions, and mandatory companion exceptions
/// without re-invoking candidate selection (`§3.1 #5`, `Audit-5 §2`).
pub fn verify_bindings_against_bundle(
    bundle: &QuestionBundle,
    claims: &[ClaimV2],
    evidence: &[EvidenceV2],
    answer: &str,
    output_locale: Locale,
    requires_companions: bool,
) -> bool {
    if claims.is_empty() {
        return false;
    }
    let claim_ids: BTreeSet<&str> = claims.iter().map(|c| c.claim_id.as_str()).collect();
    let mut topic_families: BTreeSet<&str> = BTreeSet::new();
    let mut sources_by_family: std::collections::BTreeMap<&str, BTreeSet<&str>> =
        std::collections::BTreeMap::new();

    for c in claims {
        let Some(ev) = evidence.get(c.evidence_index) else {
            return false;
        };
        if validate_auxiliary_display_translation(
            bundle,
            &ev.source_id,
            ev.translation.as_ref(),
            &ev.arabic,
        )
        .is_err()
        {
            return false;
        }
        if bundle.approved_claim_text(&c.claim_id, output_locale) != Some(c.text.as_str()) {
            return false;
        }
        if !answer.contains(&format!("{} [{}]", c.text, c.evidence_index + 1)) {
            return false;
        }
        let Some(scope) = bundle.claim_scopes.get(&c.claim_id) else {
            return false;
        };
        let fam = scope
            .topic_id
            .split('.')
            .next()
            .unwrap_or(scope.topic_id.as_str());
        topic_families.insert(fam);
        sources_by_family
            .entry(fam)
            .or_default()
            .insert(ev.source_id.as_str());

        if scope.source_id != ev.source_id
            || scope.primary_arabic_edition_id != ev.edition_id
            || scope.primary_arabic_span.start_byte != c.anchor.start_byte
            || scope.primary_arabic_span.end_byte != c.anchor.end_byte
            || scope.scope_version != bundle.rules_version
            || !scope.allowed_edition_ids.contains(&ev.edition_id)
        {
            return false;
        }
        if !scope
            .required_claim_ids
            .iter()
            .all(|req| claim_ids.contains(req.as_str()))
        {
            return false;
        }
        if requires_companions && matches!(c.kind, Kind::Duty | Kind::Prohibition) {
            for comp_id in &scope.companion_exception_ids {
                if !claim_ids.contains(comp_id.as_str()) {
                    return false;
                }
                let Some(comp_entry) = bundle.claim_by_id.get(comp_id) else {
                    return false;
                };
                if comp_entry.kind != Kind::Exception
                    || bundle
                        .exception_to_by_claim
                        .get(comp_id)
                        .is_none_or(Vec::is_empty)
                {
                    return false;
                }
            }
        }
    }

    if topic_families.len() > 2 {
        return false;
    }
    if topic_families.len() == 2 {
        let sets: Vec<&BTreeSet<&str>> = sources_by_family.values().collect();
        if sets[0].intersection(sets[1]).next().is_none() {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::questions::v2_ir::{QuestionReading, RequestKind, SpanClass};

    #[test]
    fn verifier_rejects_budget_overflow_and_ambiguous_competing_readings() {
        let engine = TakhrijEngine::new();
        let bundle = engine.question_bundle();
        let req = AskRequestV2 {
            schema_version: 2,
            question: "Gıybet haram mı?".to_string(),
            input_locale: super::super::contract::Locale::Tr,
            output_locale: super::super::contract::Locale::Tr,
            previous_topic: None,
        };
        let claim = bundle.claim_by_id.get("giybet.prohibition.01").unwrap();
        let target = ActionTarget::BaseTopicAction {
            topic_id: "giybet".to_string(),
        };
        let reading = QuestionReading {
            request_kind: RequestKind::Explain,
            propositions: vec![],
            source_constraint: SourceConstraintIR::default(),
            has_personal_ruling: false,
            has_viewer_only_recipient: false,
            explicit_ref_conflicts: vec![],
            span_bindings: vec![],
            unresolved_spans: vec![],
            suggestions: vec![],
            abstention_hint: None,
        };

        let ir_budget = QuestionIR {
            input_locale: req.input_locale,
            output_locale: req.output_locale,
            original_bytes: req.question.len(),
            clauses: vec![],
            tokens_with_byte_spans: vec![],
            quote_spans: vec![],
            request_kind: RequestKind::Explain,
            competing_readings: vec![reading.clone()],
            previous_topic: None,
            states_explored: 5000,
            budget_exceeded: true,
        };
        let v_budget = VerificationInput {
            request: &req,
            ir: &ir_budget,
            selected_claims: &[claim],
            matched_topics: &["giybet".to_string()],
            queried_relation: RelationKind::Prohibition,
            queried_target: &target,
            source_constraint: SourceConstraintIR::default(),
        };
        assert_eq!(
            verify_semantic_support(&engine, bundle, &v_budget),
            Err((DecisionStage::BudgetExceeded, ReasonV2::Unsupported))
        );

        let ir_ambig = QuestionIR {
            competing_readings: vec![reading.clone(), reading],
            states_explored: 4,
            budget_exceeded: false,
            ..ir_budget
        };
        let v_ambig = VerificationInput {
            request: &req,
            ir: &ir_ambig,
            selected_claims: &[claim],
            matched_topics: &["giybet".to_string()],
            queried_relation: RelationKind::Prohibition,
            queried_target: &target,
            source_constraint: SourceConstraintIR::default(),
        };
        let _ = SpanClass::PropositionPart;
        assert_eq!(
            verify_semantic_support(&engine, bundle, &v_ambig),
            Err((DecisionStage::Ambiguity, ReasonV2::Ambiguous))
        );
    }
}
