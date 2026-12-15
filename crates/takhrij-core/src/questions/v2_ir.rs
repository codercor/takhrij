//! Typed language-independent intermediate representation (IR), deterministic search
//! budgets, and non-user-text-storing decision trace for Takhrij V2 (`Mimari-5 §2, §3.1, §5`).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::Kind;
use super::contract::{Locale, ReasonV2, TranslationLocale};
use crate::types::HadithNumberScheme;

/// Maximum distinct candidate interpretations allowed per token/phrase span (`§2.1`).
pub const MAX_READINGS_PER_SPAN: usize = 16;

/// Maximum total intermediate composition states allowed per request (`§2.1`).
/// Exceeding this budget MUST abstain safely and MUST NOT select the first candidate.
pub const MAX_STATES_PER_REQUEST: usize = 4096;

/// Byte range in `original` (`[start_byte, end_byte)`), always at UTF-8 char boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ByteSpan {
    pub start_byte: usize,
    pub end_byte: usize,
}

impl ByteSpan {
    pub const fn new(start_byte: usize, end_byte: usize) -> Self {
        Self {
            start_byte,
            end_byte,
        }
    }
}

/// First pipeline stage where a decision diverged or abstained (`§5.1`, test trace only).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionStage {
    LanguageParse,
    Ambiguity,
    UnsupportedMeaning,
    Reference,
    ContentMissing,
    ReviewPending,
    Verification,
    BudgetExceeded,
    Resolved,
}

/// Explicit functional classification assigned to every token span outside quotes (`§2.1 #6`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpanClass {
    GrammaticalFunction,
    ProvenDiscourseFrame,
    ReferenceComponent,
    QuoteContent,
    PropositionPart,
    UnresolvedConstraint,
}

/// Grammatical part-of-speech & semantic role candidates emitted by finite-state morphology.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MorphRole {
    DisplayVerb,
    ExplainVerb,
    MetaSpeechVerb,
    ContentVerb,
    DeonticPredicate(Kind),
    PronounSpeakerViewer,
    PronounSpeakerSubject,
    PronounAgentInterrogative,
    UniversalQuantifier,
    ConditionalMarker,
    ExceptionMarker,
    NegationMarker,
    PurposeMarker,
    DefinitionMarker,
    EvidenceMarker,
    QuranTypeNoun,
    HadithTypeNoun,
    TextUnitNoun,
    SchemeMarker(HadithNumberScheme),
    TranslationMarker(Option<TranslationLocale>),
    TranslationGenericMarker,
    ArabicOnlyMarker,
    AvoidanceNoun,
    FiqhDetailNoun,
    NominalizedRulingMarker(Kind),
    TopicLexeme,
    NeutralConnector,
    Punctuation,
}

/// One candidate finite-state morphological analysis for a surface token (`§2.1 #2-3`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MorphCandidate {
    pub lemma: String,
    pub roles: BTreeSet<MorphRole>,
    pub is_first_person: bool,
    pub is_passive: bool,
    pub is_negated: bool,
    pub is_question_inflected: bool,
    pub rule_tag: &'static str,
}

/// Original token with exact UTF-8 byte offsets and all finite-state analyses (`§2 #1`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenSpan {
    pub raw: String,
    pub norm: String,
    pub span: ByteSpan,
    pub in_quotes: bool,
    pub analyses: Vec<MorphCandidate>,
    pub assigned_class: SpanClass,
}

/// Clause segmentation outside quotes (`§2.1 #5`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClauseSpan {
    pub index: usize,
    pub span: ByteSpan,
    pub token_range: (usize, usize),
    pub is_speech_frame: bool,
}

/// High-level request intent determined jointly across syntax, references, and quotes.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RequestKind {
    Lookup,
    Search,
    Explain,
    FollowUp,
    MultiClauseConflict,
}

/// Subject/actor scope of a proposition (`§2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorKind {
    Unspecified,
    GeneralPerson,
    UniversalAll,
    Anyone,
    Speaker,
    TravelerOrIll,
    InterrogativeWho,
    Unresolved,
}

/// Syntactically bound recipient of the governing verb (`§2.1 #4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecipientKind {
    Unspecified,
    SpeakerAsViewer,
    SpeakerAsSubject,
    GeneralRecipient,
    Unresolved,
}

/// Quantifier semantics attached to an act or condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuantifierKind {
    Unspecified,
    Universal,
    UnconditionalUniversal,
    Existential,
    Interrogative,
    Unresolved,
}

/// Deontic / epistemic polarity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolarityKind {
    Unspecified,
    Affirmative,
    Negated,
    Interrogative,
}

/// Modality expressed on the clause verb/predicate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModalityKind {
    Unspecified,
    Indicative,
    ImperativeRequest,
    DeonticObligation,
    DeonticProhibition,
    DeonticPermissionOrExemption,
    ReasonOrPurposeQuery,
    DefinitionQuery,
}

/// Condition or circumstance constraining a proposition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConditionKind {
    Unspecified,
    None,
    IllnessOrTravel,
    HardshipOrNecessity,
    UnderAllCircumstances,
    Unresolved,
}

/// Exception class explicitly queried or required.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExceptionKind {
    Unspecified,
    SickOrTravelerFasting,
    NecessityHarmAvoidance,
    Unresolved,
}

/// Semantic relation queried between a topic/action and religious evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationKind {
    Unspecified,
    Evidence,
    Prohibition,
    Duty,
    Purpose,
    Exception,
    Definition,
    Advice,
    Prayer,
    Description,
    JointDuty,
    JointProhibition,
    JointEvidence,
}

impl RelationKind {
    pub fn requires_companion_exceptions(self) -> bool {
        matches!(
            self,
            Self::Duty | Self::Prohibition | Self::JointDuty | Self::JointProhibition
        )
    }

    pub fn accepts_kind(self, kind: Kind) -> bool {
        match self {
            Self::Unspecified | Self::Evidence | Self::JointEvidence => true,
            Self::Prohibition | Self::JointProhibition => kind == Kind::Prohibition,
            Self::Duty | Self::JointDuty => kind == Kind::Duty,
            Self::Purpose => kind == Kind::Purpose,
            Self::Exception => kind == Kind::Exception,
            Self::Definition => kind == Kind::Definition,
            Self::Advice => matches!(kind, Kind::Advice | Kind::Duty | Kind::Prohibition),
            Self::Prayer => kind == Kind::Prayer,
            Self::Description => kind == Kind::Description,
        }
    }
}

/// Exact action-target distinction (`§2`, `§3`, `anlam4-12`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionTarget {
    Unspecified,
    BaseTopicAction {
        topic_id: String,
    },
    JointTopicActions {
        first_topic_id: String,
        second_topic_id: String,
    },
    MetaSpeechAct {
        about_topic_id: Option<String>,
    },
    NominalizedRuling {
        nominalized_kind: Kind,
        base_topic_id: Option<String>,
    },
    AvoidanceOf {
        base_topic_id: Option<String>,
    },
    ReferenceTarget,
    Unresolved,
}

/// Composed semantic proposition for a clause (`§2`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposition {
    pub relation: RelationKind,
    pub predicate: String,
    pub target: ActionTarget,
    pub actor: ActorKind,
    pub recipient: RecipientKind,
    pub object: Option<String>,
    pub polarity: PolarityKind,
    pub quantifier: QuantifierKind,
    pub modality: ModalityKind,
    pub condition: ConditionKind,
    pub exception: ExceptionKind,
    pub scope: Option<String>,
    pub evidence_requested: bool,
    pub supporting_token_spans: Vec<ByteSpan>,
    pub predicate_span: Option<ByteSpan>,
    pub action_span: Option<ByteSpan>,
}

/// Source collection constraint attached to a reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SourceConstraintIR {
    pub require_quran: bool,
    pub require_any_hadith: bool,
    pub require_bukhari: bool,
    pub require_muslim: bool,
    pub require_nawawi: bool,
}

impl SourceConstraintIR {
    pub fn is_any(self) -> bool {
        !self.require_quran
            && !self.require_any_hadith
            && !self.require_bukhari
            && !self.require_muslim
            && !self.require_nawawi
    }

    pub fn accepts(self, source_id: &str) -> bool {
        if self.is_any() {
            return true;
        }
        if source_id.starts_with("quran:") {
            return self.require_quran;
        }
        if source_id.starts_with("hadith:bukhari:") {
            return self.require_bukhari || self.require_any_hadith;
        }
        if source_id.starts_with("hadith:muslim:") {
            return self.require_muslim || self.require_any_hadith;
        }
        if source_id.starts_with("hadith:nawawi40:") {
            return self.require_nawawi || self.require_any_hadith;
        }
        if source_id.starts_with("hadith:") {
            return self.require_any_hadith;
        }
        false
    }

    pub fn is_satisfied_by(self, source_ids: &[&str]) -> bool {
        if self.require_quran && !source_ids.iter().any(|s| s.starts_with("quran:")) {
            return false;
        }
        if self.require_any_hadith && !source_ids.iter().any(|s| s.starts_with("hadith:")) {
            return false;
        }
        if self.require_bukhari && !source_ids.iter().any(|s| s.starts_with("hadith:bukhari:")) {
            return false;
        }
        if self.require_muslim && !source_ids.iter().any(|s| s.starts_with("hadith:muslim:")) {
            return false;
        }
        if self.require_nawawi && !source_ids.iter().any(|s| s.starts_with("hadith:nawawi40:")) {
            return false;
        }
        true
    }
}

/// Explicit structural binding for an individual question byte span (`Audit-5 §2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpanBinding {
    pub span: ByteSpan,
    pub class: SpanClass,
    pub role_tag: String,
}

/// One candidate reading assembled from spans under deterministic budgets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionReading {
    pub request_kind: RequestKind,
    pub propositions: Vec<Proposition>,
    pub source_constraint: SourceConstraintIR,
    pub has_personal_ruling: bool,
    pub has_viewer_only_recipient: bool,
    pub explicit_ref_conflicts: Vec<ReasonV2>,
    pub span_bindings: Vec<SpanBinding>,
    pub unresolved_spans: Vec<ByteSpan>,
    pub suggestions: Vec<String>,
    pub abstention_hint: Option<ReasonV2>,
}

/// Complete typed intermediate representation of an `AskRequestV2` (`§2`).
#[derive(Debug, Clone)]
pub struct QuestionIR {
    pub input_locale: Locale,
    pub output_locale: Locale,
    pub original_bytes: usize,
    pub clauses: Vec<ClauseSpan>,
    pub tokens_with_byte_spans: Vec<TokenSpan>,
    pub quote_spans: Vec<ByteSpan>,
    pub request_kind: RequestKind,
    pub competing_readings: Vec<QuestionReading>,
    pub previous_topic: Option<String>,
    pub states_explored: usize,
    pub budget_exceeded: bool,
}

/// Machine-readable trace linking each queried requirement to verified claim/source/span (`§3.1 #5`, `§5.1`).
/// Stores ONLY structural IDs and counts — NEVER stores raw user question strings (`§5.1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequirementBinding {
    pub claim_id: String,
    pub source_id: String,
    pub edition_id: String,
    pub anchor_span: ByteSpan,
    pub relation_verified: String,
    pub target_verified: String,
    pub actor_verified: ActorKind,
    pub quantifier_verified: QuantifierKind,
    pub condition_verified: ConditionKind,
    pub exception_verified: ExceptionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auxiliary_display_edition_id: Option<String>,
    pub scope_version: String,
}

/// Descriptive/passage retrieval stage reached during query execution (`Audit-5 §1`, test trace only).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum RetrievalStage {
    #[default]
    None,
    ExactQuote,
    ConceptAllFeatures,
    StrictDescriptive,
}

/// Canonical feature-matching trace for descriptive/quote passage retrieval (`Audit-5 §1`).
/// Stores ONLY canonical role tags and counts — NEVER stores raw user question strings.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RetrievalTrace {
    pub stage: RetrievalStage,
    pub matched_action_features: Vec<String>,
    pub matched_object_features: Vec<String>,
    pub matched_condition_features: Vec<String>,
    pub unmatched_distinguishing_count: usize,
    pub candidate_count: usize,
}

/// Test-only non-user-text decision trace (`§5.1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionTrace {
    pub first_divergence_stage: DecisionStage,
    pub request_kind: RequestKind,
    pub clause_count: usize,
    pub candidate_reading_count: usize,
    pub states_explored: usize,
    pub budget_exceeded: bool,
    pub unresolved_span_count: usize,
    pub selected_claim_ids: Vec<String>,
    pub requirement_bindings: Vec<RequirementBinding>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retrieval_trace: Option<RetrievalTrace>,
}
