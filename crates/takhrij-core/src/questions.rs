//! Offline Turkish evidence engine. A topic is a set of typed, independently
//! sourced facts. Examples are for discovery only and never drive dispatch.
pub mod bundle;
pub mod contract;
mod language;
mod recall;
mod references;
mod retrieval;
pub mod strict_json;
pub mod v2_discourse;
pub mod v2_engine;
pub mod v2_grammar;
pub mod v2_ir;
pub mod v2_morphology;
pub mod v2_references;
pub mod v2_retrieval;
pub mod v2_verifier;

pub use bundle::QuestionBundle;
pub use contract::{
    AnchorV2, AnswerReportV2, AskError, AskRequestV2, ClaimV2, EvidenceV2, Locale, ReasonV2,
    TranslationLocale, TranslationV2, VerifyCodeV2, VerifyResultV2,
};
pub use strict_json::{
    parse_report_v2_json, parse_report_value, parse_request_v2_json, parse_request_value,
    validate_no_duplicate_keys,
};
pub use v2_ir::{DecisionStage, DecisionTrace, RequirementBinding, RetrievalStage, RetrievalTrace};

use crate::TakhrijEngine;
use crate::corpus::collection_label_tr;
use crate::normalize::normalize_latin;
use crate::types::HadithNumberScheme;
use language::{Intent, Request, Source};
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerStatus {
    Answered,
    Abstained,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnswerMode {
    GroundedAnswer,
    Reference,
    /// Lexical matches in the Turkish translation or anchored summaries.
    /// No conclusion is asserted.
    PassageSearch,
    Abstained,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnswerReport {
    pub status: AnswerStatus,
    pub mode: AnswerMode,
    pub topic_id: Option<String>,
    pub topic_tr: Option<String>,
    pub answer_tr: String,
    pub claims: Vec<Claim>,
    pub evidence: Vec<Evidence>,
    pub reason: Option<String>,
    pub suggestions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    pub text_tr: String,
    /// Zero-based index into this report's evidence; rendered as [index + 1].
    pub evidence_index: usize,
    /// Exact source excerpt, never a generated translation.
    pub anchor: String,
    pub kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Prohibition,
    Duty,
    Advice,
    Description,
    Purpose,
    Definition,
    Exception,
    Prayer,
    Location,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub reference: String,
    pub arabic: String,
    pub translation_tr: Option<String>,
    pub source: String,
    pub locator: Locator,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Locator {
    Quran(u16, u16),
    Hadith(String, String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Topic {
    id: String,
    label: String,
    aliases: Vec<String>,
    example: String,
    facts: Vec<Fact>,
    #[serde(default)]
    scopes: Vec<Scope>,
}

/// A narrower action inherits only the allowed records from its parent.
/// The qualified ID keeps this restriction when the next question omits it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Scope {
    id: String,
    label: String,
    aliases: Vec<String>,
    sources: Vec<Locator>,
    #[serde(default)]
    kinds: Vec<Kind>,
}

impl Topic {
    fn family(&self) -> &str {
        self.id
            .split_once('.')
            .map_or(&self.id, |(family, _)| family)
    }
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fact {
    text: String,
    kind: Kind,
    source: Locator,
    anchor: String,
}

fn topics() -> &'static [Topic] {
    static DATA: OnceLock<Vec<Topic>> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut data: Vec<Topic> = serde_json::from_str(include_str!("../assets/facts.tr.json"))
            .expect("valid embedded facts");
        let mut scoped = vec![];
        for parent in &mut data {
            for scope in std::mem::take(&mut parent.scopes) {
                assert!(
                    scope
                        .sources
                        .iter()
                        .all(|loc| parent.facts.iter().any(|f| &f.source == loc))
                );
                scoped.push(Topic {
                    id: format!("{}.{}", parent.id, scope.id),
                    label: scope.label,
                    example: format!("{} hakkında delil var mı?", scope.aliases[0]),
                    aliases: scope.aliases,
                    facts: parent
                        .facts
                        .iter()
                        .filter(|f| {
                            scope.sources.contains(&f.source)
                                && (scope.kinds.is_empty() || scope.kinds.contains(&f.kind))
                        })
                        .cloned()
                        .collect(),
                    scopes: vec![],
                });
            }
        }
        data.extend(scoped);
        data
    })
}

fn topic(id: &str) -> Option<&'static Topic> {
    topics().iter().find(|t| t.id == id)
}

#[derive(Debug, Clone, Copy)]
enum Refusal {
    Unsupported,
    Ambiguous,
    Personal,
    Conflict,
    InvalidReference,
    MissingEvidence,
    NoTranslation,
    SourceMismatch,
    Uncertain,
    NoContext,
    NoResult,
    TooLong,
}

impl Refusal {
    fn report(self, suggestions: Vec<String>) -> AnswerReport {
        let (reason, text) = match self {
            Self::Unsupported => (
                "unsupported",
                "Sorunun tamamını güvenle yorumlayamadım. Konuyu ve aradığın delili birlikte sorabilirsin.",
            ),
            Self::Ambiguous => (
                "ambiguous",
                "Soruda birden fazla olası anlam var. Hangi konuyu inceleyelim?",
            ),
            Self::Personal => (
                "personal",
                "Kişisel durumun için hüküm veremem. İstersen konuyla ilgili genel kaynakları ayrı bir soruda inceleyebiliriz.",
            ),
            Self::Conflict => (
                "unclear_premise",
                "Sorudaki varsayımı doğrulayamadım. Konuyu tarafsız bir ifadeyle sorabilir veya açık kaynak numarası verebilirsin.",
            ),
            Self::InvalidReference => (
                "invalid_reference",
                "Kaynak numarasını ve sorunun tamamını birlikte doğrulayamadım. Tek bir kaynağı, örneğin Bakara 2:255 şeklinde yazabilirsin.",
            ),
            Self::MissingEvidence => (
                "unavailable",
                "Gerekli kaynak metnini ve alıntıyı eksiksiz doğrulayamadığım için yanıt veremiyorum.",
            ),
            Self::NoTranslation => (
                "translation_unavailable",
                "Bu hadis için Türkçe çeviri bulunmuyor. Kaynak numarasıyla Arapça metni isteyebilirsin.",
            ),
            Self::SourceMismatch => (
                "source_unavailable",
                "İstediğin kaynak türünde bu soruyu destekleyen bir delil eşleştiremedim. Başka bir kaynak türünü ayrıca sorabilirsin.",
            ),
            Self::Uncertain => (
                "unsupported_relation",
                "Bu konuya ilişkin kayıtlar, sorduğun ayrıntıyı açıklamak için yeterli değil.",
            ),
            Self::NoContext => (
                "missing_context",
                "Hangi konuyu kastediyorsun? Konuyu da yazarak sorabilirsin.",
            ),
            Self::NoResult => (
                "no_passage",
                "Bu ifadeyle güvenilir bir meal eşleşmesi bulamadım. Aradığın sözcükleri veya ayet numarasını yazabilirsin.",
            ),
            Self::TooLong => (
                "too_long",
                "Soruyu kısaltarak tek bir konu veya kaynak sorabilirsin.",
            ),
        };
        AnswerReport {
            status: AnswerStatus::Abstained,
            mode: AnswerMode::Abstained,
            topic_id: None,
            topic_tr: None,
            answer_tr: text.to_owned(),
            claims: vec![],
            evidence: vec![],
            reason: Some(reason.into()),
            suggestions,
        }
    }
}

impl TakhrijEngine {
    /// Examples are hints, not a list of accepted prompts.
    pub fn list_questions(&self) -> Vec<&'static str> {
        topics()
            .iter()
            .filter(|t| t.id == t.family())
            .map(|t| t.example.as_str())
            .collect()
    }

    pub fn ask(&self, question: &str) -> AnswerReport {
        self.respond(question, None)
    }

    /// Stateless continuation. Only a known topic ID is accepted as context.
    pub fn ask_followup(&self, question: &str, previous_topic: &str) -> AnswerReport {
        let Some(previous) = topic(previous_topic) else {
            return Refusal::NoContext.report(vec![]);
        };
        self.respond(question, Some(previous))
    }

    /// Re-execute the request and compare the complete, ordered evidence and
    /// claims. This verifies provenance and integrity, not scholarly meaning.
    pub fn verify_answer(
        &self,
        question: &str,
        previous_topic: Option<&str>,
        report: &AnswerReport,
    ) -> bool {
        if report.status != AnswerStatus::Answered {
            return false;
        }
        let actual = match previous_topic {
            Some(id) => self.ask_followup(question, id),
            None => self.ask(question),
        };
        actual == *report
    }

    /// V2 deterministic multilingual (TR/EN/AR) question-answering entry point.
    pub fn ask_v2(&self, request: &AskRequestV2) -> Result<AnswerReportV2, AskError> {
        v2_engine::ask_v2_impl(self, request)
    }

    /// V2 entry point returning both the user-facing report and the test/audit-only
    /// `DecisionTrace` (zero raw user text).
    pub fn ask_v2_with_trace(
        &self,
        request: &AskRequestV2,
    ) -> Result<(AnswerReportV2, DecisionTrace), AskError> {
        v2_engine::ask_v2_with_trace_impl(self, request)
    }

    /// V2 strict raw-JSON request entry point (rejects duplicate keys at every nesting depth).
    pub fn ask_v2_json(&self, request_json: &str) -> Result<AnswerReportV2, AskError> {
        let req = strict_json::parse_request_v2_json(request_json)?;
        self.ask_v2(&req)
    }

    /// V2 deterministic replay verifier checking request digest, rules version,
    /// bundle digest, primary corpus slices, and complete structural equality.
    pub fn verify_answer_v2(
        &self,
        request: &AskRequestV2,
        report: &AnswerReportV2,
    ) -> Result<VerifyResultV2, AskError> {
        v2_engine::verify_answer_v2_impl(self, request, report)
    }

    /// V2 strict raw-JSON replay verifier (rejects duplicate keys in either payload before parsing).
    pub fn verify_answer_v2_json(
        &self,
        request_json: &str,
        report_json: &str,
    ) -> Result<VerifyResultV2, AskError> {
        let req = strict_json::parse_request_v2_json(request_json)?;
        let rep = strict_json::parse_report_v2_json(report_json)?;
        self.verify_answer_v2(&req, &rep)
    }

    fn respond(&self, question: &str, previous: Option<&'static Topic>) -> AnswerReport {
        if question.len() > 2048 {
            return Refusal::TooLong.report(vec![]);
        }
        let raw = question.trim().trim_end_matches(['?', '.', '!']).trim();
        if raw.is_empty()
            || !raw.chars().all(|c| {
                c.is_ascii_alphanumeric()
                    || c.is_whitespace()
                    || "çÇğĞıİöÖşŞüÜâÂîÎûÛ’‘'.,:-–/()#“”«»\"".contains(c)
                    || matches!(c, '٠'..='٩' | '۰'..='۹')
            })
        {
            return Refusal::Unsupported.report(vec![]);
        }
        let key = normalize_latin(raw);
        if key.split_whitespace().count() > 80 {
            return Refusal::TooLong.report(vec![]);
        }
        let result = if let Some(locators) = references::parse(self, raw) {
            self.present(
                locators,
                AnswerMode::Reference,
                references::wants_translation(raw),
            )
        } else if key.bytes().any(|c| c.is_ascii_digit()) {
            Err(Refusal::InvalidReference)
        } else {
            match language::parse(raw, &key, previous) {
                Ok(Request::Facts {
                    subjects,
                    intent,
                    source,
                }) => {
                    let result = self.ground(&subjects, intent, source);
                    if let Err(reason) = result {
                        return reason.report(subjects.iter().map(|t| t.example.clone()).collect());
                    }
                    result
                }
                Ok(Request::Search(query)) => {
                    let hits = retrieval::search(self, &query);
                    if hits.is_empty() {
                        return Refusal::NoResult
                            .report(language::suggestions(&key, Refusal::NoResult));
                    } else {
                        self.present(
                            hits.into_iter()
                                .map(|(s, a)| Locator::Quran(s, a))
                                .collect(),
                            AnswerMode::PassageSearch,
                            false,
                        )
                    }
                }
                Ok(Request::Recall {
                    source,
                    features,
                    fallback_reason,
                }) => {
                    if let Some(locator) = recall::search_features(self, source, &features) {
                        self.present(vec![locator], AnswerMode::PassageSearch, false)
                    } else {
                        return fallback_reason
                            .report(language::suggestions(&key, fallback_reason));
                    }
                }
                Err(reason) => {
                    return reason.report(language::suggestions(&key, reason));
                }
            }
        };
        result.unwrap_or_else(|reason| reason.report(vec![]))
    }

    fn present(
        &self,
        sources: Vec<Locator>,
        mode: AnswerMode,
        translation: bool,
    ) -> Result<AnswerReport, Refusal> {
        let mut evidence = vec![];
        for source in sources {
            self.append_evidence(source, &mut evidence)
                .ok_or(Refusal::MissingEvidence)?;
        }
        if evidence.is_empty() {
            return Err(Refusal::MissingEvidence);
        }
        if translation && evidence.iter().any(|e| e.translation_tr.is_none()) {
            return Err(Refusal::NoTranslation);
        }
        let answer_tr = if mode == AnswerMode::PassageSearch {
            "Tarifinle eşleşen kaynak metnini inceleyebilirsin. Arama sonucu tek başına bir hüküm veya yorum doğrulamaz."
        } else {
            "İstenen kaynak metni aşağıda yer alıyor."
        };
        Ok(AnswerReport {
            status: AnswerStatus::Answered,
            mode,
            topic_id: None,
            topic_tr: None,
            answer_tr: answer_tr.into(),
            evidence,
            claims: vec![],
            reason: None,
            suggestions: vec![],
        })
    }

    fn ground(
        &self,
        subjects: &[&Topic],
        intent: Intent,
        source: Source,
    ) -> Result<AnswerReport, Refusal> {
        let mut evidence = Vec::new();
        let mut claims = Vec::new();
        for subject in subjects {
            let facts: Vec<_> = subject
                .facts
                .iter()
                .filter(|f| source.accepts(&f.source))
                .collect();
            if facts.is_empty() {
                return Err(Refusal::SourceMismatch);
            }
            // When multiple subjects request evidence together, require a shared
            // record. Independent sources cannot substantiate a joint assertion.
            let chosen: Vec<_> = facts
                .iter()
                .copied()
                .filter(|f| {
                    intent.accepts(f.kind)
                        && subjects.iter().all(|other| {
                            other
                                .facts
                                .iter()
                                .any(|peer| peer.source == f.source && intent.accepts(peer.kind))
                        })
                })
                .collect();
            if chosen.is_empty() {
                return Err(Refusal::Uncertain);
            }
            if source == Source::Both
                && !(chosen
                    .iter()
                    .any(|f| matches!(f.source, Locator::Quran(..)))
                    && chosen
                        .iter()
                        .any(|f| matches!(f.source, Locator::Hadith(..))))
            {
                return Err(Refusal::SourceMismatch);
            }
            // If any required record or exact supporting excerpt is missing,
            // discard the whole result rather than returning a partial answer.
            for fact in chosen {
                let idx = if let Some(i) = evidence
                    .iter()
                    .position(|e: &Evidence| e.locator == fact.source)
                {
                    i
                } else {
                    let i = evidence.len();
                    self.append_evidence(fact.source.clone(), &mut evidence)
                        .ok_or(Refusal::MissingEvidence)?;
                    if evidence.len() != i + 1 || evidence[i].locator != fact.source {
                        return Err(Refusal::MissingEvidence);
                    }
                    i
                };
                let item = &evidence[idx];
                let text = item.translation_tr.as_deref().unwrap_or(&item.arabic);
                if !intact(&fact.anchor) || !intact(&fact.text) || !text.contains(&fact.anchor) {
                    return Err(Refusal::MissingEvidence);
                }
                let claim = Claim {
                    text_tr: fact.text.clone(),
                    evidence_index: idx,
                    anchor: fact.anchor.clone(),
                    kind: fact.kind,
                };
                if !claims.contains(&claim) {
                    claims.push(claim);
                }
            }
        }
        if claims.is_empty() {
            return Err(Refusal::MissingEvidence);
        }
        let answer_tr = claims
            .iter()
            .map(|c| format!("{} [{}]", c.text_tr, c.evidence_index + 1))
            .collect::<Vec<_>>()
            .join(" ");
        let single = match subjects {
            [only] => Some(*only),
            _ => None,
        };
        let suggestions = single
            .map(|t| language::next_questions(t, intent, source))
            .unwrap_or_default();
        Ok(AnswerReport {
            status: AnswerStatus::Answered,
            mode: AnswerMode::GroundedAnswer,
            topic_id: single.map(|t| t.id.clone()),
            topic_tr: single.map(|t| t.label.clone()),
            answer_tr,
            claims,
            evidence,
            reason: None,
            suggestions,
        })
    }
    fn append_evidence(&self, locator: Locator, out: &mut Vec<Evidence>) -> Option<()> {
        match locator {
            Locator::Quran(s, a) => {
                let verse = self.lookup_quran(s, a)?;
                let surah = self.corpus.get_surah(s)?;
                if !intact(&verse.text_ar) || !intact(&verse.text_tr) {
                    return None;
                }
                out.push(Evidence {
                    reference: format!("{} {s}:{a}", surah.name_tr),
                    arabic: verse.text_ar.clone(),
                    translation_tr: Some(verse.text_tr.clone()),
                    source: "Tanzil Uthmani 1.1 · Elmalılı Hamdi Yazır".into(),
                    locator,
                });
            }
            Locator::Hadith(collection, number) => {
                let records =
                    self.lookup_hadith_records(&collection, &number, HadithNumberScheme::Default);
                if records.is_empty() {
                    return None;
                }
                for record in records {
                    if !intact(&record.text_ar) {
                        return None;
                    }
                    let n = if record.collection == "muslim" {
                        &record.arabic_number
                    } else {
                        &record.hadith_number
                    };
                    out.push(Evidence {
                        reference: format!("{} #{n}", collection_label_tr(&record.collection)),
                        arabic: record.text_ar.clone(),
                        translation_tr: None,
                        source: format!(
                            "fawazahmed0/hadith-api@1 · {} · sıra {}",
                            record.collection, record.hadith_number
                        ),
                        locator: Locator::Hadith(record.collection.clone(), n.clone()),
                    });
                }
            }
        }
        Some(())
    }
}

fn intact(text: &str) -> bool {
    !text.trim().is_empty() && !text.contains(char::REPLACEMENT_CHARACTER)
}

impl AnswerReport {
    /// Validate the complete shape before replay. Serde normally accepts missing
    /// optional fields and positional arrays for structs.
    pub fn from_wire(value: &serde_json::Value) -> Option<Self> {
        let report = Self::deserialize(value).ok()?;
        (serde_json::to_value(&report).ok()? == *value).then_some(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn all_facts_are_grounded_in_the_named_record() {
        let engine = TakhrijEngine::global();
        let mut ids = BTreeSet::new();
        let mut issues = vec![];
        assert!(!topics().is_empty());
        for t in topics() {
            assert!(ids.insert(&t.id) && !t.id.is_empty() && !t.facts.is_empty());
            let r = engine
                .ground(&[t], Intent::Evidence, Source::Any)
                .expect(&t.id);
            assert_eq!(t.facts.len(), r.claims.len(), "{}", t.id);
            for (fact, claim) in t.facts.iter().zip(&r.claims) {
                let item = &r.evidence[claim.evidence_index];
                assert_eq!(item.locator, fact.source);
                assert_eq!(claim.text_tr, fact.text);
                assert!(claim.anchor.chars().count() >= 5);
                assert!(
                    item.translation_tr
                        .as_ref()
                        .unwrap_or(&item.arabic)
                        .contains(&fact.anchor)
                );
                assert!(r.answer_tr.contains(&format!(
                    "{} [{}]",
                    fact.text,
                    claim.evidence_index + 1
                )));
            }
            for a in &t.aliases {
                let q = format!("{a} hakkında delil var mı?");
                let got = engine.ask(&q);
                if got.topic_id.as_ref() != Some(&t.id) {
                    issues.push((q, got.reason, got.topic_id));
                }
            }
        }
        assert!(issues.is_empty(), "{issues:?}");
    }

    #[test]
    fn incomplete_or_unrelated_sources_block_the_whole_answer() {
        let engine = TakhrijEngine::global();
        assert!(!intact(" "));
        assert!(!intact("ع��د"));
        let mut data: Vec<Topic> =
            serde_json::from_str(include_str!("../assets/facts.tr.json")).unwrap();
        for bad in ["", "İlgisiz ek cümle", "a�"] {
            data[0].facts.last_mut().unwrap().anchor = bad.to_owned();
            assert!(matches!(
                engine.ground(&[&data[0]], Intent::Evidence, Source::Any),
                Err(Refusal::MissingEvidence)
            ));
        }
    }
}
