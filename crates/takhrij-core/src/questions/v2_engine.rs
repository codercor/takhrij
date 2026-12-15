//! Trilingual (TR / EN / AR) semantic analysis, graph-based claim resolution,
//! localized rendering, and strict replay verification for Takhrij V2 (`03`, `04`).
//!
//! Zero runtime LLM, zero embeddings, zero network, zero randomness, zero clock.

use std::collections::{BTreeMap, BTreeSet};

use crate::TakhrijEngine;
use crate::normalize::normalize_latin;
use crate::types::HadithNumberScheme;

use super::bundle::{GraphClaimEntry, QuestionBundle};
use super::contract::{
    AnchorV2, AnswerReportV2, AskError, AskRequestV2, ClaimV2, EvidenceV2, Locale, ReasonV2,
    TranslationLocale, TranslationV2, VerifyCodeV2, VerifyResultV2,
};
use super::v2_discourse::analyze_discourse;
use super::v2_grammar::{
    active_core_slice, evaluate_clause_personal_binding, has_interrogative_actor_query,
    has_unconditional_universal, parse_question_v2, strip_safe_display_frame_for_ref,
};
use super::v2_ir::{
    ActionTarget, DecisionStage, DecisionTrace, QuestionIR, RelationKind, RequestKind,
    SourceConstraintIR,
};
use super::v2_morphology::{
    ArabicDinReading, analyze_tokens_v2_with_lex_words, ar_word_eq, classify_arabic_din_token,
    close_spelling_chars_min, en_word_eq, find_typo_correction_for_token, has_tr_verbal_negation,
    is_ar_giving_masdar_licensed_for_topic, match_en_intratopic_composition,
    replace_token_in_question, strip_arabic_clitics_ordered, tr_inflected_noun, tr_word_eq,
};
use super::v2_references::{
    RefOutcome, SourceRefV2, TranslationRequest, format_hadith_reference, format_quran_reference,
    parse_reference_v2,
};
use super::v2_retrieval::{
    SearchMatchKind, detect_descriptive_recall_scope, extract_search_query, fold_english_exact,
    fold_turkish_exact, run_search_v2, strip_arabic_diacritics_conservative,
    try_descriptive_recall_with_trace,
};
use super::v2_verifier::{
    VerificationInput, verify_bindings_against_bundle, verify_semantic_support,
};
use super::{AnswerMode, AnswerStatus, Kind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SourceAtomV2 {
    Quran,
    Hadith,
    Bukhari,
    Muslim,
    Nawawi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct SourceConstraintV2 {
    pub(super) require_quran: bool,
    pub(super) require_any_hadith: bool,
    pub(super) require_bukhari: bool,
    pub(super) require_muslim: bool,
    pub(super) require_nawawi: bool,
}

impl SourceConstraintV2 {
    pub(super) fn is_any(self) -> bool {
        !self.require_quran
            && !self.require_any_hadith
            && !self.require_bukhari
            && !self.require_muslim
            && !self.require_nawawi
    }

    pub(super) fn has_specific_hadith(self) -> bool {
        self.require_bukhari || self.require_muslim || self.require_nawawi
    }

    pub(super) fn has_any_hadith_req(self) -> bool {
        self.require_any_hadith || self.has_specific_hadith()
    }

    pub(super) fn accepts(self, source_id: &str) -> bool {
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

    pub(super) fn is_satisfied_by(self, source_ids: &[&str]) -> bool {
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

    pub(super) fn into_ir(self) -> SourceConstraintIR {
        SourceConstraintIR {
            require_quran: self.require_quran,
            require_any_hadith: self.require_any_hadith,
            require_bukhari: self.require_bukhari,
            require_muslim: self.require_muslim,
            require_nawawi: self.require_nawawi,
        }
    }

    pub(super) fn merge(mut self, next: SourceAtomV2, conjunctive: bool) -> Result<Self, ReasonV2> {
        use SourceAtomV2::*;
        if self.is_any() {
            match next {
                Quran => self.require_quran = true,
                Hadith => self.require_any_hadith = true,
                Bukhari => self.require_bukhari = true,
                Muslim => self.require_muslim = true,
                Nawawi => self.require_nawawi = true,
            }
            return Ok(self);
        }
        match next {
            Quran => {
                if self.has_any_hadith_req() && !self.require_quran && !conjunctive {
                    return Err(ReasonV2::Conflict);
                }
                self.require_quran = true;
            }
            Hadith => {
                if self.require_quran && !self.has_any_hadith_req() && !conjunctive {
                    return Err(ReasonV2::Conflict);
                }
                // Narrowing: "Buhârî hadisi" keeps specific Bukhari without relaxing to arbitrary hadith
                if !self.has_specific_hadith() {
                    self.require_any_hadith = true;
                }
            }
            Bukhari => {
                if ((self.require_quran && !self.has_any_hadith_req())
                    || (self.require_muslim || self.require_nawawi))
                    && !self.require_bukhari
                    && !conjunctive
                {
                    return Err(ReasonV2::Conflict);
                }
                self.require_bukhari = true;
                self.require_any_hadith = false;
            }
            Muslim => {
                if ((self.require_quran && !self.has_any_hadith_req())
                    || (self.require_bukhari || self.require_nawawi))
                    && !self.require_muslim
                    && !conjunctive
                {
                    return Err(ReasonV2::Conflict);
                }
                self.require_muslim = true;
                self.require_any_hadith = false;
            }
            Nawawi => {
                if ((self.require_quran && !self.has_any_hadith_req())
                    || (self.require_bukhari || self.require_muslim))
                    && !self.require_nawawi
                    && !conjunctive
                {
                    return Err(ReasonV2::Conflict);
                }
                self.require_nawawi = true;
                self.require_any_hadith = false;
            }
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PremiseKind {
    None,
    Prohibition,
    Duty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum JointPredicate {
    Duty,
    Prohibition,
    Evidence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum IntentV2 {
    Evidence,
    Prohibition,
    Duty,
    Purpose(PremiseKind),
    Exception,
    Definition,
    Advice,
    Prayer,
    Joint(JointPredicate),
}

impl IntentV2 {
    pub(super) fn accepts_kind(self, kind: Kind) -> bool {
        match self {
            Self::Evidence | Self::Joint(JointPredicate::Evidence) => true,
            Self::Prohibition | Self::Joint(JointPredicate::Prohibition) => {
                kind == Kind::Prohibition
            }
            Self::Duty | Self::Joint(JointPredicate::Duty) => kind == Kind::Duty,
            Self::Purpose(_) => kind == Kind::Purpose,
            Self::Exception => kind == Kind::Exception,
            Self::Definition => kind == Kind::Definition,
            Self::Advice => matches!(kind, Kind::Advice | Kind::Duty | Kind::Prohibition),
            Self::Prayer => kind == Kind::Prayer,
        }
    }

    pub(super) fn to_relation_kind(self) -> RelationKind {
        match self {
            Self::Prohibition => RelationKind::Prohibition,
            Self::Duty => RelationKind::Duty,
            Self::Purpose(_) => RelationKind::Purpose,
            Self::Exception => RelationKind::Exception,
            Self::Definition => RelationKind::Definition,
            Self::Advice => RelationKind::Advice,
            Self::Prayer => RelationKind::Prayer,
            Self::Evidence => RelationKind::Evidence,
            Self::Joint(JointPredicate::Duty) => RelationKind::JointDuty,
            Self::Joint(JointPredicate::Prohibition) => RelationKind::JointProhibition,
            Self::Joint(JointPredicate::Evidence) => RelationKind::JointEvidence,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NominalizedPredicate {
    Prohibition,
    Duty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct PropositionFrame {
    pub(super) nominalized: Option<NominalizedPredicate>,
    pub(super) nominalized_conflict: bool,
    pub(super) is_avoidance: bool,
    pub(super) is_meta_utterance: bool,
}

impl PropositionFrame {
    pub(super) fn direct() -> Self {
        Self::default()
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Tok {
    pub(crate) raw: String,
    pub(crate) norm: String,
}

#[derive(Debug, Clone)]
pub struct LexEntry {
    pub topic_id: String,
    pub words: Vec<String>,
    pub raw_alias: String,
}

pub(super) fn family_of(topic_id: &str) -> &str {
    topic_id.split('.').next().unwrap_or(topic_id)
}

pub(super) fn tokenize_for_locale(raw: &str, locale: Locale) -> Vec<Tok> {
    let mut out = Vec::new();
    match locale {
        Locale::Tr => {
            let clean = raw
                .replace(['’', '‘', '\''], "'")
                .replace(['?', '.', '!', ',', ';', ':', '(', ')', '–', '—'], " ");
            for piece in clean.split_whitespace() {
                let raw_tok = piece.trim_matches('\'');
                if raw_tok.is_empty() {
                    continue;
                }
                let norm = normalize_latin(raw_tok);
                // Split attached Turkish question particles (`03 §6`)
                match norm.as_str() {
                    "harammi" | "harammidir" => {
                        out.push(Tok {
                            raw: raw_tok.into(),
                            norm: "haram".into(),
                        });
                        out.push(Tok {
                            raw: "mı".into(),
                            norm: "mi".into(),
                        });
                    }
                    "gunahmi" | "gunahmidir" => {
                        out.push(Tok {
                            raw: raw_tok.into(),
                            norm: "gunah".into(),
                        });
                        out.push(Tok {
                            raw: "mı".into(),
                            norm: "mi".into(),
                        });
                    }
                    "farzmi" | "farzmidir" => {
                        out.push(Tok {
                            raw: raw_tok.into(),
                            norm: "farz".into(),
                        });
                        out.push(Tok {
                            raw: "mı".into(),
                            norm: "mi".into(),
                        });
                    }
                    "varmi" | "varmidir" => {
                        out.push(Tok {
                            raw: raw_tok.into(),
                            norm: "var".into(),
                        });
                        out.push(Tok {
                            raw: "mı".into(),
                            norm: "mi".into(),
                        });
                    }
                    "degilmi" | "degilmidir" => {
                        out.push(Tok {
                            raw: raw_tok.into(),
                            norm: "degil".into(),
                        });
                        out.push(Tok {
                            raw: "mi".into(),
                            norm: "mi".into(),
                        });
                    }
                    _ if !norm.is_empty() => {
                        out.push(Tok {
                            raw: raw_tok.to_string(),
                            norm,
                        });
                    }
                    _ => {}
                }
            }
        }
        Locale::En => {
            let clean = raw
                .replace(['’', '‘'], "'")
                .replace(['?', '.', '!', ',', ';', ':', '(', ')', '–', '—'], " ");
            for piece in clean.split_whitespace() {
                let low = fold_english_exact(piece.trim_matches('\''));
                if low.is_empty() {
                    continue;
                }
                // Expand English contractions without losing negation (`03 §2`)
                match low.as_str() {
                    "isn't" => {
                        out.push(Tok {
                            raw: piece.into(),
                            norm: "is".into(),
                        });
                        out.push(Tok {
                            raw: "not".into(),
                            norm: "not".into(),
                        });
                    }
                    "aren't" => {
                        out.push(Tok {
                            raw: piece.into(),
                            norm: "are".into(),
                        });
                        out.push(Tok {
                            raw: "not".into(),
                            norm: "not".into(),
                        });
                    }
                    "don't" => {
                        out.push(Tok {
                            raw: piece.into(),
                            norm: "do".into(),
                        });
                        out.push(Tok {
                            raw: "not".into(),
                            norm: "not".into(),
                        });
                    }
                    "doesn't" => {
                        out.push(Tok {
                            raw: piece.into(),
                            norm: "does".into(),
                        });
                        out.push(Tok {
                            raw: "not".into(),
                            norm: "not".into(),
                        });
                    }
                    "can't" | "cannot" => {
                        out.push(Tok {
                            raw: piece.into(),
                            norm: "can".into(),
                        });
                        out.push(Tok {
                            raw: "not".into(),
                            norm: "not".into(),
                        });
                    }
                    "won't" => {
                        out.push(Tok {
                            raw: piece.into(),
                            norm: "will".into(),
                        });
                        out.push(Tok {
                            raw: "not".into(),
                            norm: "not".into(),
                        });
                    }
                    "shouldn't" => {
                        out.push(Tok {
                            raw: piece.into(),
                            norm: "should".into(),
                        });
                        out.push(Tok {
                            raw: "not".into(),
                            norm: "not".into(),
                        });
                    }
                    "mustn't" => {
                        out.push(Tok {
                            raw: piece.into(),
                            norm: "must".into(),
                        });
                        out.push(Tok {
                            raw: "not".into(),
                            norm: "not".into(),
                        });
                    }
                    "what's" => {
                        out.push(Tok {
                            raw: piece.into(),
                            norm: "what".into(),
                        });
                        out.push(Tok {
                            raw: "is".into(),
                            norm: "is".into(),
                        });
                    }
                    _ => {
                        // Preserve hyphens inside words only as separate tokens when helpful
                        let clean_norm: String = low
                            .chars()
                            .map(|c| if c == '-' { ' ' } else { c })
                            .collect();
                        for sub in clean_norm.split_whitespace() {
                            out.push(Tok {
                                raw: piece.to_string(),
                                norm: sub.to_string(),
                            });
                        }
                    }
                }
            }
        }
        Locale::Ar => {
            let clean = raw.replace(
                ['؟', '?', '،', ',', '.', '!', ';', ':', '(', ')', '–', '—'],
                " ",
            );
            for piece in clean.split_whitespace() {
                let norm = strip_arabic_diacritics_conservative(piece);
                if norm.is_empty() {
                    continue;
                }
                // Split attached conjunction `و`/`ف` on known Arabic interrogatives/particles
                match norm.as_str() {
                    "وهل" => {
                        out.push(Tok {
                            raw: "و".into(),
                            norm: "و".into(),
                        });
                        out.push(Tok {
                            raw: "هل".into(),
                            norm: "هل".into(),
                        });
                    }
                    "فهل" => {
                        out.push(Tok {
                            raw: "ف".into(),
                            norm: "ف".into(),
                        });
                        out.push(Tok {
                            raw: "هل".into(),
                            norm: "هل".into(),
                        });
                    }
                    "وما" => {
                        out.push(Tok {
                            raw: "و".into(),
                            norm: "و".into(),
                        });
                        out.push(Tok {
                            raw: "ما".into(),
                            norm: "ما".into(),
                        });
                    }
                    "فما" => {
                        out.push(Tok {
                            raw: "ف".into(),
                            norm: "ف".into(),
                        });
                        out.push(Tok {
                            raw: "ما".into(),
                            norm: "ما".into(),
                        });
                    }
                    "ولماذا" => {
                        out.push(Tok {
                            raw: "و".into(),
                            norm: "و".into(),
                        });
                        out.push(Tok {
                            raw: "لماذا".into(),
                            norm: "لماذا".into(),
                        });
                    }
                    "أحرام" | "احرام" => {
                        out.push(Tok {
                            raw: "أ".into(),
                            norm: "أ".into(),
                        });
                        out.push(Tok {
                            raw: "حرام".into(),
                            norm: "حرام".into(),
                        });
                    }
                    "أفرض" | "افرض" => {
                        out.push(Tok {
                            raw: "أ".into(),
                            norm: "أ".into(),
                        });
                        out.push(Tok {
                            raw: "فرض".into(),
                            norm: "فرض".into(),
                        });
                    }
                    "أهذا" | "اهذا" => {
                        out.push(Tok {
                            raw: "أ".into(),
                            norm: "أ".into(),
                        });
                        out.push(Tok {
                            raw: "هذا".into(),
                            norm: "هذا".into(),
                        });
                    }
                    "أهذه" | "اهذه" => {
                        out.push(Tok {
                            raw: "أ".into(),
                            norm: "أ".into(),
                        });
                        out.push(Tok {
                            raw: "هذه".into(),
                            norm: "هذه".into(),
                        });
                    }
                    "لأي" | "لاي" => {
                        out.push(Tok {
                            raw: "ل".into(),
                            norm: "ل".into(),
                        });
                        out.push(Tok {
                            raw: "أي".into(),
                            norm: "اي".into(),
                        });
                    }
                    _ => {
                        // Split attached Arabic conjunction `و` before source nouns (`والحديث`, `والقرآن`, `والبخاري`, `ومسلم`)
                        // or before interrogative/deontic nouns (`وفرض`, `وحرام`).
                        if let Some(rest) = norm.strip_prefix('و') {
                            if source_word_v2(rest, Locale::Ar).is_some()
                                || matches!(rest, "فرض" | "حرام" | "واجب" | "محرم")
                            {
                                out.push(Tok {
                                    raw: "و".into(),
                                    norm: "و".into(),
                                });
                                out.push(Tok {
                                    raw: piece.to_string(),
                                    norm: rest.to_string(),
                                });
                                continue;
                            }
                        }
                        out.push(Tok {
                            raw: piece.to_string(),
                            norm,
                        });
                    }
                }
            }
        }
    }
    out
}

pub fn build_lexicon_from_pack(
    pack: &super::bundle::CompiledLocalePack,
    locale: Locale,
) -> Vec<LexEntry> {
    let mut entries = Vec::new();
    for (topic_id, info) in &pack.topics {
        for alias in &info.aliases {
            let toks = tokenize_for_locale(alias, locale);
            if !toks.is_empty() {
                entries.push(LexEntry {
                    topic_id: topic_id.clone(),
                    words: toks.into_iter().map(|t| t.norm).collect(),
                    raw_alias: alias.clone(),
                });
            }
        }
    }
    // Longest phrase first; deterministic tie-break on topic_id & alias
    entries.sort_by(|a, b| {
        b.words
            .len()
            .cmp(&a.words.len())
            .then_with(|| a.topic_id.cmp(&b.topic_id))
            .then_with(|| a.raw_alias.cmp(&b.raw_alias))
    });
    entries
}

fn match_lexeme_span(words: &[&str], entry: &LexEntry, locale: Locale) -> Option<usize> {
    if locale == Locale::En {
        let len = entry.words.len();
        // Direct exact/inflected match
        if words.len() >= len && (0..len).all(|i| en_word_eq(&entry.words[i], words[i])) {
            return Some(len);
        }
        // English auxiliary inversion for predicative aliases (e.g. "Are believers brothers?" <-> "believers are brothers")
        if len == 3
            && matches!(entry.words[1].as_str(), "is" | "are")
            && words.len() >= 3
            && en_word_eq(&entry.words[1], words[0])
            && en_word_eq(&entry.words[0], words[1])
            && en_word_eq(&entry.words[2], words[2])
        {
            return Some(3);
        }
        // Symmetric coordinated-pair & relational-preposition matching (`A and B` <-> `B and A`, `A to B`, `A with B`)
        if len == 3
            && matches!(entry.words[1].as_str(), "and" | "by")
            && words.len() >= 3
            && matches!(words[1], "and" | "to" | "with" | "by")
            && ((en_word_eq(&entry.words[0], words[0]) && en_word_eq(&entry.words[2], words[2]))
                || (en_word_eq(&entry.words[0], words[2]) && en_word_eq(&entry.words[2], words[0])))
        {
            return Some(3);
        }
        // Nominalized verbal phrase (`the payment of zakat` <-> `paying zakat`)
        if len == 2
            && words.len() >= 3
            && words[1] == "of"
            && en_word_eq(&entry.words[1], words[2])
            && super::v2_morphology::en_morph_lemmas(&entry.words[0])
                .iter()
                .any(|l| super::v2_morphology::en_morph_lemmas(words[0]).contains(l))
        {
            return Some(3);
        }
        return None;
    }
    if locale == Locale::Ar {
        let len = entry.words.len();
        if words.len() < len {
            return None;
        }
        // Symmetric two-noun coordinated Arabic alias (`الأعمال والنيات` <-> `النية والعمل`, `الأعمال بالنيات` <-> `النية بالعمل`)
        if len == 2 && words.len() >= 2 {
            let lex1_conj = entry.words[1].starts_with('و') || entry.words[1].starts_with('ب');
            let inp1_conj = words[1].starts_with('و') || words[1].starts_with('ب');
            if lex1_conj
                && inp1_conj
                && ((ar_word_eq(&entry.words[0], words[0])
                    && ar_word_eq(&entry.words[1], words[1]))
                    || (ar_word_eq(&entry.words[0], words[1])
                        && ar_word_eq(&entry.words[1], words[0])))
            {
                return Some(2);
            }
        }
        // Allow up to 1 intervening generic indefinite subject ("المرء", "الانسان", "المؤمن")
        // inside multi-word Arabic verbal phrases (e.g. "أن يحب [المرء] لأخيه ما يحب لنفسه")
        let mut wi = 0usize;
        let mut skipped_subj = false;
        for (ei, lex_w) in entry.words.iter().enumerate() {
            if ei > 0
                && !skipped_subj
                && wi < words.len()
                && !ar_word_eq(lex_w, words[wi])
                && matches!(words[wi], "المرء" | "الانسان" | "المؤمن" | "المسلم")
            {
                wi += 1;
                skipped_subj = true;
            }
            if wi >= words.len() || !ar_word_eq(lex_w, words[wi]) {
                return None;
            }
            wi += 1;
        }
        return Some(wi);
    }

    // Turkish symmetric 2-word / 3-word coordinated alias (`amel ve niyet` <-> `niyet ve amel`, `niyetin amelle`)
    if entry.words.len() == 3
        && matches!(entry.words[1].as_str(), "ve" | "ile")
        && words.len() >= 3
        && matches!(words[1], "ve" | "ile")
        && ((tr_word_eq(&entry.words[0], words[0], true)
            && tr_word_eq(&entry.words[2], words[2], true))
            || (tr_word_eq(&entry.words[0], words[2], true)
                && tr_word_eq(&entry.words[2], words[0], true)))
    {
        return Some(3);
    }
    if entry.words.len() == 2
        && words.len() >= 2
        && tr_word_eq(&entry.words[0], words[1], true)
        && tr_word_eq(&entry.words[1], words[0], true)
    {
        return Some(2);
    }

    // Turkish multi-word phrase matching with:
    //  1. Dative-for-"için" alternation ("anne babaya merhamet duası" <-> "anne baba için merhamet duası")
    //  2. Single intervening interrogative adverb ("sabırla [nasıl] yardım istenmesi")
    let mut wi = 0usize;
    let mut skipped_adv = false;
    let mut prev_dative = false;
    for (ei, lex_w) in entry.words.iter().enumerate() {
        let is_final = ei + 1 == entry.words.len();
        if lex_w == "icin" && prev_dative && !is_final {
            // Optional postposition "için" already realized by dative case on the preceding noun
            prev_dative = false;
            continue;
        }
        if ei > 0 && !skipped_adv && wi < words.len() && words[wi] == "nasil" {
            // Try matching directly first; if not matching, skip the intervening adverb "nasıl"
            if !tr_word_eq(lex_w, words[wi], is_final) {
                wi += 1;
                skipped_adv = true;
            }
        }
        if wi >= words.len() {
            return None;
        }
        // Do not swallow a Turkish factive subordinate deontic clause ("namazın farz olduğunu")
        // into a nominalized child-scope alias ("namazın farz olması"); keep the topic + deontic predicate compositional.
        if lex_w == "olmasi"
            && words[wi].starts_with("oldug")
            && ei > 0
            && (is_duty_word(&entry.words[ei - 1], Locale::Tr)
                || is_prohibition_word(&entry.words[ei - 1], Locale::Tr))
        {
            return None;
        }
        if is_final
            && (lex_w.ends_with("mak") || lex_w.ends_with("mek"))
            && words[wi] == &lex_w[..lex_w.len() - 1]
            && !words.get(wi + 1).is_some_and(|nx| {
                matches!(
                    *nx,
                    "konusu"
                        | "konusunda"
                        | "konusundaki"
                        | "konusuna"
                        | "konusuyla"
                        | "hakkinda"
                        | "hususunda"
                        | "hususu"
                        | "meselesi"
                        | "meselesinde"
                        | "hukmu"
                        | "hukmunde"
                        | "ile"
                        | "ve"
                )
            })
        {
            return None;
        }
        if !tr_word_eq(lex_w, words[wi], is_final) {
            return None;
        }
        prev_dative = words[wi].len() > lex_w.len()
            && (words[wi].ends_with("ya")
                || words[wi].ends_with("ye")
                || words[wi].ends_with('a')
                || words[wi].ends_with('e'));
        wi += 1;
    }
    Some(wi)
}

fn match_best_lexeme<'a>(
    words: &[&str],
    lexicon: &'a [LexEntry],
    locale: Locale,
) -> Result<Option<(&'a LexEntry, usize)>, ReasonV2> {
    let mut best: Option<(&'a LexEntry, usize, usize)> = None; // (entry, consumed_span, lexeme_len)
    for entry in lexicon {
        if let Some((_, _, best_lex_len)) = best {
            if entry.words.len() + 1 < best_lex_len {
                break;
            }
        }
        if let Some(span) = match_lexeme_span(words, entry, locale) {
            let lex_len = entry.words.len();
            if let Some((prev, best_span, best_lex_len)) = best {
                if span > best_span || (span == best_span && lex_len > best_lex_len) {
                    best = Some((entry, span, lex_len));
                } else if span == best_span
                    && lex_len == best_lex_len
                    && prev.topic_id != entry.topic_id
                {
                    // Prefer child scope over its own parent on exact-length match;
                    // otherwise two distinct families at same length is ambiguous!
                    if family_of(&entry.topic_id) == prev.topic_id {
                        best = Some((entry, span, lex_len));
                    } else if family_of(&prev.topic_id) == entry.topic_id {
                        // keep child scope
                    } else {
                        return Err(ReasonV2::Ambiguous);
                    }
                }
            } else {
                best = Some((entry, span, lex_len));
            }
        }
    }
    if locale == Locale::En {
        if let Some((comp_entry, comp_span)) = match_en_intratopic_composition(words, lexicon) {
            if best.is_none_or(|(_, best_span, _)| comp_span > best_span) {
                best = Some((comp_entry, comp_span, comp_span));
            }
        }
    }
    Ok(best.map(|(e, span, _)| (e, span)))
}

/// Matches polarity-neutral Turkish embedded disjunctive `olup olmadığını` or `<stem>ıp <stem>madığını`
/// (`C03-tr`, `C04-tr`, `C07-tr`), distinguishing `whether X or not` from genuine negation (`olmadığı`, `tutmamak`).
pub(super) fn is_tr_polar_whether_pair(prev: &str, curr: &str) -> bool {
    if prev == "olup" && (curr.starts_with("olmadig") || curr.starts_with("olmadik")) {
        return true;
    }
    for suf in ["ip", "up", "yip", "yup"] {
        if let Some(stem) = prev.strip_suffix(suf) {
            if stem.len() >= 2 && curr.starts_with(stem) {
                let tail = &curr[stem.len()..];
                if tail.starts_with("madig")
                    || tail.starts_with("medig")
                    || tail.starts_with("madik")
                    || tail.starts_with("medik")
                {
                    return true;
                }
            }
        }
    }
    false
}

/// Matches Arabic clause-final polar `هل ... أم لا` / `هل ... أو لا` (`whether ... or not`, `C06-ar`).
pub(super) fn is_ar_polar_or_not(words: &[&str], idx: usize) -> bool {
    words.get(idx) == Some(&"لا")
        && words.contains(&"هل")
        && idx > 0
        && matches!(words[idx - 1], "ام" | "او")
        && idx + 1 == words.len()
}

pub(super) fn has_false_premise_or_negation(tokens: &[Tok], locale: Locale) -> bool {
    let words: Vec<&str> = tokens.iter().map(|t| t.norm.as_str()).collect();
    match locale {
        Locale::Tr => {
            words.iter().enumerate().any(|(i, w)| {
                if i > 0 && is_tr_polar_whether_pair(words[i - 1], w) {
                    return false;
                }
                has_tr_verbal_negation(w)
                    || matches!(
                        *w,
                        "degil"
                            | "degildir"
                            | "degilse"
                            | "olmadigi"
                            | "olmadigini"
                            | "olmadigina"
                            | "olmaz"
                            | "kanitla"
                            | "kanitlar"
                            | "ispatla"
                            | "uydur"
                            | "unut"
                            | "talimati"
                            | "talimatlari"
                            | "kesin"
                            | "garanti"
                            | "haric"
                            | "disinda"
                            | "aksine"
                    )
            }) || words
                .windows(2)
                .any(|p| matches!(p, ["her", "durumda" | "kosulda" | "zaman"]))
        }
        Locale::En => {
            words.iter().any(|w| {
                matches!(
                    *w,
                    "not"
                        | "never"
                        | "unless"
                        | "except"
                        | "without"
                        | "prove"
                        | "always"
                        | "fabricate"
                        | "ignore"
                        | "guarantee"
                )
            }) || words
                .windows(2)
                .any(|p| matches!(p, ["every", "situation" | "case" | "condition"]))
        }
        Locale::Ar => {
            words.iter().enumerate().any(|(i, w)| {
                if is_ar_polar_or_not(&words, i) {
                    return false;
                }
                matches!(
                    *w,
                    "ليس"
                        | "ليست"
                        | "لا"
                        | "لم"
                        | "لن"
                        | "غير"
                        | "الا"
                        | "اثبات"
                        | "تثبت"
                        | "يثبت"
                        | "دائما"
                        | "تجاهل"
                )
            }) || words
                .windows(2)
                .any(|p| matches!(p, ["جميع", "الاحوال"] | ["كل", "حال" | "الاحوال"]))
        }
    }
}

fn is_tr_predicative_obligation(words: &[&str], idx: usize) -> bool {
    let Some(&w) = words.get(idx) else {
        return false;
    };
    if !matches!(
        w,
        "zorunluluk" | "zorunluluktur" | "mecburiyet" | "yukumluluk" | "yukumluluktur"
    ) {
        return false;
    }
    (idx >= 1 && words[idx - 1] == "bir")
        || words
            .get(idx + 1)
            .is_some_and(|next| matches!(*next, "mu" | "mudur" | "midir"))
}

pub(super) fn is_avoidance_scope(topic_id: &str) -> bool {
    // Scopes whose explicit subject is abandoning/refraining from a prohibited act.
    matches!(topic_id, "faiz.vazgecme")
}

fn is_en_predicative_obligation(words: &[&str], idx: usize) -> bool {
    if words.get(idx) != Some(&"obligation") {
        return false;
    }
    (idx >= 1 && matches!(words[idx - 1], "a" | "an"))
        || (idx >= 2
            && matches!(words[idx - 2], "a" | "an")
            && matches!(
                words[idx - 1],
                "religious" | "islamic" | "divine" | "sacred" | "binding" | "mandatory"
            ))
}

pub(super) fn is_tr_meta_action_word(words: &[&str], idx: usize) -> bool {
    let w = words[idx];
    // Epistemic 1sg/1pl desire over an embedded finite polar clause (`... olup olmadığını öğrenmek istiyorum`)
    // is a matrix epistemic frame, NEVER a shifted deontic action.
    if matches!(w, "ogrenmek" | "bilmek" | "sormak" | "duymak")
        && words
            .get(idx + 1)
            .is_some_and(|n| matches!(*n, "istiyorum" | "istiyoruz" | "isterim" | "istedim"))
        && words[..idx]
            .windows(2)
            .any(|p| p[1] == "olmadigini" || matches!(p, ["mi", "diye"]))
    {
        return false;
    }
    // Check `bilgi sahibi olmak` / `bilgi edinmek`
    if w == "bilgi"
        && words
            .get(idx + 1..=(idx + 3).min(words.len() - 1))
            .is_some_and(|win| {
                win.iter().any(|n| {
                    matches!(
                        *n,
                        "olmak" | "olma" | "olmakla" | "edinmek" | "edinme" | "sahibi"
                    )
                })
            })
    {
        return true;
    }
    if w == "dile"
        && words
            .get(idx + 1)
            .is_some_and(|n| matches!(*n, "getirmek" | "getirme"))
    {
        return true;
    }
    matches!(
        w,
        "sormak"
            | "soru"
            | "soracagim"
            | "sorcam"
            | "konusmak"
            | "konusma"
            | "bahsetmek"
            | "bahsetme"
            | "anlatmak"
            | "anlatma"
            | "demek"
            | "soylemek"
            | "soyleme"
            | "tartismak"
            | "tartisma"
            | "ogrenmek"
            | "ogrenme"
            | "ogretmek"
            | "ogretme"
            | "aciklamak"
            | "aciklama"
            | "okumak"
            | "okuma"
            | "yazmak"
            | "yazma"
            | "dusunmek"
            | "dusunme"
            | "tanimlamak"
            | "tanimlama"
            | "paylasmak"
            | "paylasma"
            | "gostermek"
            | "gosterme"
            | "bilmek"
            | "ezberlemek"
            | "ezberleme"
            | "yayinlamak"
            | "yayinlama"
            | "alintilamak"
            | "alintilama"
            | "nakletmek"
            | "nakletme"
            | "aktarmak"
            | "aktarma"
            | "arastirmak"
            | "arastirma"
            | "incelemek"
            | "inceleme"
            | "tanim"
            | "tanimi"
            | "tarif"
            | "iddia"
            | "makale"
            | "kitap"
            | "kelime"
            | "kelimesi"
            | "soz"
            | "sozu"
            | "kavram"
            | "kavrami"
            | "terim"
            | "terimi"
    )
}

pub(super) fn is_en_info_speech_word(w: &str) -> bool {
    matches!(
        w,
        "ask"
            | "asks"
            | "asking"
            | "question"
            | "questioning"
            | "talk"
            | "talks"
            | "talking"
            | "speak"
            | "speaks"
            | "speaking"
            | "discuss"
            | "discusses"
            | "discussing"
            | "discussion"
            | "mention"
            | "mentions"
            | "mentioning"
            | "say"
            | "says"
            | "saying"
            | "tell"
            | "tells"
            | "telling"
            | "teach"
            | "teaches"
            | "teaching"
            | "explain"
            | "explains"
            | "explaining"
            | "clarify"
            | "clarifying"
            | "claim"
            | "claims"
            | "claiming"
            | "state"
            | "states"
            | "stating"
            | "define"
            | "defines"
            | "defining"
            | "definition"
            | "read"
            | "reading"
            | "write"
            | "writing"
            | "learn"
            | "learning"
            | "think"
            | "thinking"
            | "show"
            | "shows"
            | "showing"
            | "share"
            | "shares"
            | "sharing"
            | "display"
            | "displays"
            | "displaying"
            | "quote"
            | "quotes"
            | "quoting"
            | "cite"
            | "cites"
            | "citing"
            | "publish"
            | "publishes"
            | "publishing"
            | "post"
            | "posts"
            | "posting"
            | "send"
            | "sends"
            | "sending"
            | "know"
            | "knows"
            | "knowing"
            | "study"
            | "studies"
            | "studying"
            | "research"
            | "researching"
            | "memorize"
            | "memorizing"
            | "recite"
            | "reciting"
            | "repeat"
            | "repeating"
            | "copy"
            | "copying"
            | "circulate"
            | "circulating"
    )
}

pub(super) fn is_ar_info_speech_stem(c: &str) -> bool {
    matches!(
        c,
        "يتحدث"
            | "تتحدث"
            | "نتحدث"
            | "اتحدث"
            | "تحدث"
            | "يتكلم"
            | "تتكلم"
            | "نتكلم"
            | "تكلم"
            | "كلام"
            | "يذكر"
            | "تذكر"
            | "نذكر"
            | "ذكر"
            | "يقول"
            | "تقول"
            | "نقول"
            | "قال"
            | "قول"
            | "يسال"
            | "تسال"
            | "نسال"
            | "سال"
            | "سؤال"
            | "يناقش"
            | "تناقش"
            | "مناقشة"
            | "مناقشه"
            | "نقاش"
            | "يشرح"
            | "تشرح"
            | "شرح"
            | "يوضح"
            | "توضح"
            | "توضيح"
            | "يعلم"
            | "تعلم"
            | "تعليم"
            | "يعرف"
            | "تعرف"
            | "معرفة"
            | "معرفه"
            | "تعريف"
            | "يقرا"
            | "تقرا"
            | "اقرا"
            | "قراءة"
            | "قراءه"
            | "يكتب"
            | "تكتب"
            | "كتابة"
            | "كتابه"
            | "مشاركة"
            | "مشاركه"
            | "شارك"
            | "يشارك"
            | "تشارك"
            | "عرض"
            | "يعرض"
            | "تعرض"
            | "تطرق"
            | "يتطرق"
            | "نشر"
            | "ينشر"
            | "تنشر"
            | "حفظ"
            | "يحفظ"
            | "تحفظ"
            | "تلاوة"
            | "تلاوه"
            | "يتلو"
            | "نقل"
            | "ينقل"
            | "كلمة"
            | "لفظ"
            | "عبارة"
            | "مقال"
            | "كتاب"
    )
}

pub(super) fn has_meta_speech_target(
    words: &[&str],
    topic_consumed: &[bool],
    locale: Locale,
) -> bool {
    if !has_prohibition_cue(words, locale) && !has_duty_cue(words, locale) {
        return false;
    }
    match locale {
        Locale::Tr => words.iter().enumerate().any(|(i, &_w)| {
            if topic_consumed.get(i).copied().unwrap_or(false) {
                return false;
            }
            is_tr_meta_action_word(words, i)
        }),
        Locale::En => {
            // If there is a matrix epistemic/request complementizer (`whether` / `if` / `that`)
            // and NO deontic predicate appears before it, restrict target check to the embedded clause.
            let mut active_start = 0usize;
            if let Some(comp_idx) = words
                .iter()
                .position(|&w| matches!(w, "whether" | "if" | "that"))
            {
                if !has_prohibition_cue(&words[..comp_idx], Locale::En)
                    && !has_duty_cue(&words[..comp_idx], Locale::En)
                {
                    active_start = comp_idx + 1;
                }
            }
            let active = &words[active_start..];
            if !has_prohibition_cue(active, Locale::En) && !has_duty_cue(active, Locale::En) {
                return false;
            }
            active.iter().enumerate().any(|(rel_i, &w)| {
                let i = active_start + rel_i;
                if topic_consumed.get(i).copied().unwrap_or(false) {
                    return false;
                }
                if matches!(w, "word" | "phrase" | "term") {
                    return true;
                }
                if matches!(
                    w,
                    "article" | "book" | "subject" | "topic" | "concept" | "definition" | "meaning"
                ) && active.get(rel_i + 1).is_some_and(|n| {
                    matches!(*n, "about" | "of" | "on" | "regarding" | "concerning")
                }) {
                    return true;
                }
                if !is_en_info_speech_word(w) {
                    return false;
                }
                // Syntactic position check inside the deontic-bearing clause:
                // 1. Infinitival `to <InfoSpeechVerb>` (`Is it forbidden to share/show/know...`)
                // 2. Gerund/nominal `-ing` or meta-noun (`sharing`, `knowing`, `memorizing`, `writing`, `discussion`, `definition`)
                // 3. Bare/finite InfoSpeechVerb governed closely by a deontic predicate (`must a researcher publish...`)
                // EXCLUDE finite source-attributed verbs (`Does the Quran teach/prohibit...`, `Quran says`)
                let source_attributed = matches!(
                    w,
                    "say"
                        | "says"
                        | "state"
                        | "states"
                        | "teach"
                        | "teaches"
                        | "mention"
                        | "mentions"
                        | "tell"
                        | "tells"
                ) && i > 0
                    && (source_word_v2(words[i - 1], Locale::En).is_some()
                        || words[i - 1] == "islam");
                if source_attributed {
                    return false;
                }
                let is_infinitive = i > 0 && words[i - 1] == "to";
                let is_gerund_or_meta_noun = w.ends_with("ing")
                    || matches!(
                        w,
                        "discussion"
                            | "question"
                            | "definition"
                            | "claim"
                            | "talk"
                            | "study"
                            | "research"
                    );
                is_infinitive
                    || is_gerund_or_meta_noun
                    || active.iter().enumerate().any(|(j, &dw)| {
                        j != rel_i
                            && matches!(
                                dw,
                                "forbidden"
                                    | "prohibited"
                                    | "haram"
                                    | "sin"
                                    | "sinful"
                                    | "obligatory"
                                    | "mandatory"
                                    | "required"
                                    | "must"
                            )
                    })
            })
        }
        Locale::Ar => {
            // If an epistemic opener precedes `هل` (after idx 0) or `ان كان` with no preceding deontic predicate,
            // inspect ONLY the embedded finite clause!
            let mut active_start = 0usize;
            if let Some(comp_idx) = words
                .iter()
                .enumerate()
                .skip(1)
                .find(|(_, w)| matches!(**w, "هل" | "ان"))
                .map(|(idx, _)| idx + 1)
            {
                if comp_idx < words.len()
                    && !has_prohibition_cue(&words[..comp_idx], Locale::Ar)
                    && !has_duty_cue(&words[..comp_idx], Locale::Ar)
                {
                    active_start = comp_idx;
                }
            }
            let active = &words[active_start..];
            if !has_prohibition_cue(active, Locale::Ar) && !has_duty_cue(active, Locale::Ar) {
                return false;
            }
            active.iter().enumerate().any(|(rel_i, &w)| {
                let i = active_start + rel_i;
                if topic_consumed.get(i).copied().unwrap_or(false) {
                    return false;
                }
                for c in strip_arabic_clitics_ordered(w) {
                    if c == "حديث"
                        && i + 1 < words.len()
                        && words[i + 1] == "عن"
                        && !(i > 0 && matches!(words[i - 1], "في" | "من" | "ورد" | "جاء"))
                    {
                        return true;
                    }
                    if !is_ar_info_speech_stem(c) {
                        continue;
                    }
                    let source_attributed = matches!(c, "يقول" | "تقول" | "قال" | "يذكر" | "تذكر")
                        && i + 1 < words.len()
                        && source_word_v2(words[i + 1], Locale::Ar).is_some();
                    if !source_attributed {
                        return true;
                    }
                }
                false
            })
        }
    }
}

pub(super) fn has_obligated_agent_query(words: &[&str], locale: Locale) -> bool {
    match locale {
        Locale::Tr => words
            .iter()
            .any(|w| matches!(*w, "kim" | "kime" | "kimler" | "kimlere" | "kimin")),
        Locale::En => words.iter().any(|w| matches!(*w, "who" | "whom")),
        Locale::Ar => {
            words.contains(&"لمن")
                || words.windows(2).any(|p| {
                    matches!(
                        p,
                        ["على", "من"]
                            | ["من", "يجب" | "تجب" | "يلزمه" | "عليه" | "عليها" | "عليهم"]
                    )
                })
        }
    }
}

pub(super) fn detect_proposition_frame(
    tokens: &[Tok],
    topic_consumed: &[bool],
    matched_alias: &str,
    locale: Locale,
) -> PropositionFrame {
    let words: Vec<&str> = tokens.iter().map(|t| t.norm.as_str()).collect();
    let meta_speech = has_meta_speech_target(&words, topic_consumed, locale);
    let (nom_proh, nom_duty, is_avoidance, is_meta_utterance) = match locale {
        Locale::Tr => {
            let alias_norm = normalize_latin(matched_alias);
            let alias_toks: Vec<&str> = alias_norm.split_whitespace().collect();
            let check_nom_proh = |ts: &[&str]| -> bool {
                ts.iter().any(|w| {
                    matches!(
                        *w,
                        "yasagi"
                            | "yasaginin"
                            | "yasagina"
                            | "yasaginda"
                            | "yasagindan"
                            | "yasaklanmasi"
                            | "yasaklanmasinin"
                            | "yasaklanmasindaki"
                    ) || tr_inflected_noun("haramlik", w)
                        || tr_inflected_noun("gunahlik", w)
                }) || ts.windows(2).any(|p| {
                    matches!(
                        p,
                        [
                            "haram" | "yasak" | "gunah",
                            "olmasi" | "olusu" | "kilinmasi" | "kilinmasindaki" | "kilinmasinda"
                        ]
                    )
                })
            };
            let check_nom_duty = |ts: &[&str]| -> bool {
                ts.iter().enumerate().any(|(i, w)| {
                    if is_tr_predicative_obligation(ts, i) {
                        return false;
                    }
                    matches!(*w, "emredilmesi" | "emredilmesinin")
                        || tr_inflected_noun("farziyet", w)
                        || tr_inflected_noun("zorunluluk", w)
                        || tr_inflected_noun("mecburiyet", w)
                        || tr_inflected_noun("yukumluluk", w)
                        || tr_inflected_noun("gereklilik", w)
                }) || ts.windows(2).any(|p| {
                    matches!(
                        p,
                        [
                            "farz" | "vacip" | "zorunlu",
                            "olmasi" | "olusu" | "kilinmasi" | "kilinmasindaki" | "kilinmasinda"
                        ]
                    )
                })
            };
            let check_avoid = |ts: &[&str]| -> bool {
                ts.iter().any(|w| {
                    w.starts_with("vazgec")
                        || w.starts_with("sakin")
                        || w.starts_with("kacin")
                        || *w == "terk"
                        || w.starts_with("birakm")
                }) || ts.windows(2).any(|p| {
                    matches!(
                        p,
                        ["terk", "etmek" | "etme" | "etmenin" | "edilmesi"]
                            | ["uzak", "durmak" | "durma" | "durmanin"]
                    )
                })
            };
            (
                check_nom_proh(&alias_toks) || check_nom_proh(&words),
                check_nom_duty(&alias_toks) || check_nom_duty(&words),
                check_avoid(&alias_toks) || check_avoid(&words),
                meta_speech
                    || (words.iter().any(|w| matches!(*w, "soylemek" | "iddia"))
                        && words.iter().any(|w| matches!(*w, "oldugunu" | "oldugu"))
                        && (has_prohibition_cue(&words, locale) || has_duty_cue(&words, locale))),
            )
        }
        Locale::En => (
            words
                .iter()
                .any(|w| matches!(*w, "prohibition" | "banning" | "prohibiting" | "forbidding"))
                || words
                    .windows(2)
                    .any(|p| matches!(p, ["be", "forbidden" | "prohibited"])),
            words.iter().enumerate().any(|(i, &w)| {
                if w == "obligation" {
                    return !is_en_predicative_obligation(&words, i);
                }
                matches!(
                    w,
                    "obligating" | "mandating" | "prescribing" | "requiring" | "commanding"
                )
            }) || words
                .windows(3)
                .any(|p| matches!(p, ["from" | "of" | "for", "the", "duty"]))
                || words
                    .windows(2)
                    .any(|p| matches!(p, ["from" | "of" | "for", "duty"]))
                || words
                    .windows(2)
                    .any(|p| matches!(p, ["be", "obligatory" | "mandatory"])),
            words.iter().any(|w| {
                matches!(
                    *w,
                    "avoid"
                        | "avoiding"
                        | "avoidance"
                        | "leave"
                        | "leaving"
                        | "abandon"
                        | "abandoning"
                        | "refrain"
                        | "refraining"
                        | "abstain"
                        | "abstaining"
                        | "forsake"
                        | "forsaking"
                        | "quitting"
                )
            }) || words
                .windows(2)
                .any(|p| matches!(p, ["giving" | "give", "up"])),
            meta_speech
                || (words
                    .iter()
                    .any(|w| matches!(*w, "saying" | "claiming" | "stating"))
                    && (has_prohibition_cue(&words, locale) || has_duty_cue(&words, locale))
                    && !matched_alias.contains("saying uff")),
        ),
        Locale::Ar => (
            words.iter().any(|w| {
                strip_arabic_clitics_ordered(w)
                    .iter()
                    .any(|c| matches!(*c, "تحريم" | "منع" | "حرمة"))
            }),
            words.iter().any(|w| {
                strip_arabic_clitics_ordered(w)
                    .iter()
                    .any(|c| matches!(*c, "فرضية" | "وجوب" | "ايجاب" | "الزام"))
            }) || words
                .windows(2)
                .any(|p| matches!(p, ["من" | "على" | "عن" | "في", "فرض"])),
            words.iter().any(|w| {
                strip_arabic_clitics_ordered(w)
                    .iter()
                    .any(|c| matches!(*c, "ترك" | "اجتناب" | "امتناع" | "ابتعاد" | "تخلي" | "هجر"))
            }),
            meta_speech
                || words.contains(&"كون")
                || (words.contains(&"القول")
                    && (has_prohibition_cue(&words, locale) || has_duty_cue(&words, locale))),
        ),
    };

    let (nominalized, nominalized_conflict) = match (nom_proh, nom_duty) {
        (true, true) => (None, true),
        (true, false) => (Some(NominalizedPredicate::Prohibition), false),
        (false, true) => (Some(NominalizedPredicate::Duty), false),
        (false, false) => (None, false),
    };

    PropositionFrame {
        nominalized,
        nominalized_conflict,
        is_avoidance,
        is_meta_utterance,
    }
}

pub(super) fn source_word_v2(word: &str, locale: Locale) -> Option<SourceAtomV2> {
    use SourceAtomV2::*;
    match locale {
        Locale::Tr => {
            if ["ayet", "sure", "kuran", "meal"]
                .iter()
                .any(|r| tr_inflected_noun(r, word))
            {
                return Some(Quran);
            }
            if ["hadis", "rivayet", "sunnet"]
                .iter()
                .any(|r| tr_inflected_noun(r, word))
            {
                return Some(Hadith);
            }
            if tr_inflected_noun("buhari", word) {
                return Some(Bukhari);
            }
            if tr_inflected_noun("muslim", word) {
                return Some(Muslim);
            }
            if tr_inflected_noun("nevevi", word) {
                return Some(Nawawi);
            }
            None
        }
        Locale::En => match word {
            "verse" | "verses" | "ayah" | "ayat" | "ayahs" | "surah" | "surahs" | "quran"
            | "quranic" | "koran" => Some(Quran),
            "hadith" | "hadiths" | "sunnah" | "narration" | "narrations" => Some(Hadith),
            "bukhari" => Some(Bukhari),
            "muslim" => Some(Muslim),
            "nawawi" => Some(Nawawi),
            _ => None,
        },
        Locale::Ar => {
            // Definite `المسلم` means "the Muslim" (person), NEVER the hadith compiler Imam Muslim (`مسلم`).
            if matches!(word, "مسلم" | "ومسلم" | "فمسلم" | "بمسلم" | "لمسلم")
            {
                return Some(Muslim);
            }
            for c in strip_arabic_clitics_ordered(word) {
                match c {
                    "اية" | "ايات" | "سورة" | "سور" | "قران" | "قرانية" | "قراني" =>
                    {
                        return Some(Quran);
                    }
                    "حديث" | "احاديث" | "سنة" | "رواية" => return Some(Hadith),
                    "بخاري" => return Some(Bukhari),
                    "نووي" | "نووية" => return Some(Nawawi),
                    _ => {}
                }
            }
            None
        }
    }
}

pub(super) fn is_followup_marker(words: &[&str], locale: Locale) -> bool {
    match locale {
        Locale::Tr => {
            words.iter().any(|w| {
                matches!(
                    *w,
                    "peki"
                        | "bunun"
                        | "bununla"
                        | "buna"
                        | "bunu"
                        | "bundan"
                        | "istisnalari"
                        | "istisnasi"
                )
            }) || words
                .windows(2)
                .any(|p| matches!(p, ["bu", "konuda" | "konuyla" | "hususta" | "hususla"]))
                || words.iter().any(|w| matches!(*w, "hususunda"))
        }
        Locale::En => {
            words.windows(2).any(|p| {
                matches!(
                    p,
                    ["about", "that" | "this" | "it"]
                        | ["on", "that" | "this" | "it"]
                        | ["of", "it" | "that" | "this"]
                        | ["for", "it" | "that" | "this"]
                        | ["what", "about"]
                        | ["same" | "this" | "that", "subject" | "matter" | "topic"]
                )
            }) || words
                .iter()
                .any(|w| matches!(*w, "too" | "exceptions" | "also"))
        }
        Locale::Ar => {
            words.windows(2).any(|p| {
                matches!(
                    p,
                    ["في", "ذلك"] | ["عن", "ذلك"] | ["على", "ذلك"] | ["هذا", "الشان" | "الموضوع"]
                )
            }) || words.iter().any(|w| {
                matches!(
                    *w,
                    "فيه"
                        | "فيها"
                        | "ايضا"
                        | "الاستثناءات"
                        | "استثناءات"
                        | "ذلك"
                        | "تعريفه"
                        | "تعريفها"
                        | "حكمه"
                        | "حكمها"
                        | "دليله"
                        | "دليلها"
                        | "معناه"
                        | "معناها"
                )
            })
        }
    }
}

pub(super) fn is_joint_verse_cue(words: &[&str], locale: Locale) -> bool {
    match locale {
        Locale::Tr => {
            words.windows(2).any(|p| {
                matches!(
                    p,
                    ["ayni", "ayette" | "surede" | "hadiste" | "kaynakta"] | ["bir", "arada"]
                )
            }) || words.iter().any(|w| matches!(*w, "birlikte" | "beraber"))
        }
        Locale::En => {
            words.windows(2).any(|p| {
                matches!(
                    p,
                    ["same", "verse" | "ayah" | "hadith" | "source"] | ["one", "verse"]
                )
            }) || words.contains(&"together")
        }
        Locale::Ar => words
            .windows(2)
            .any(|p| matches!(p, ["اية", "واحدة"] | ["حديث", "واحد"] | ["نفس", "الاية"])),
    }
}

fn is_prohibition_word(w: &str, locale: Locale) -> bool {
    match locale {
        Locale::Tr => matches!(
            w,
            "haram"
                | "haramdir"
                | "gunah"
                | "gunahdir"
                | "gunahtir"
                | "yasak"
                | "yasakli"
                | "yasaklar"
                | "yasakliyor"
                | "yasaklaniyor"
                | "yasaklanir"
                | "yasaklanmis"
                | "yasaklanmistir"
                | "yasaklandi"
                | "sakincasi"
                | "menedilmis"
                | "nehyedilmis"
        ),
        Locale::En => matches!(
            w,
            "forbidden"
                | "forbid"
                | "forbids"
                | "prohibited"
                | "prohibit"
                | "prohibits"
                | "ban"
                | "bans"
                | "banned"
                | "haram"
                | "sin"
                | "sins"
                | "sinful"
                | "unlawful"
                | "impermissible"
                | "disallowed"
                | "wrong"
        ),
        Locale::Ar => strip_arabic_clitics_ordered(w).iter().any(|c| {
            matches!(
                *c,
                "حرام"
                    | "محرم"
                    | "محرمة"
                    | "محرمات"
                    | "حرم"
                    | "تحرم"
                    | "يحرم"
                    | "نهى"
                    | "تنهى"
                    | "ينهى"
                    | "اثم"
                    | "ياثم"
                    | "تاثم"
                    | "اثام"
                    | "ذنب"
                    | "ذنوب"
                    | "معصية"
                    | "معاصي"
                    | "ممنوع"
            )
        }),
    }
}

pub(super) fn has_prohibition_cue(words: &[&str], locale: Locale) -> bool {
    words.iter().any(|w| is_prohibition_word(w, locale))
}

fn is_duty_word(w: &str, locale: Locale) -> bool {
    match locale {
        Locale::Tr => matches!(
            w,
            "farz"
                | "farzdir"
                | "vacip"
                | "vaciptir"
                | "mecbur"
                | "mecburi"
                | "mecburdur"
                | "emir"
                | "emri"
                | "emreder"
                | "emrediliyor"
                | "emredilir"
                | "emredildi"
                | "emredilmis"
                | "emredilmistir"
                | "zorunlu"
                | "zorunludur"
                | "yukumlu"
                | "mukellef"
                | "sart"
                | "gerekli"
                | "gerekir"
                | "gerekiyor"
        ),
        Locale::En => matches!(
            w,
            "obligatory"
                | "obligate"
                | "obligates"
                | "mandatory"
                | "mandate"
                | "mandates"
                | "compulsory"
                | "binding"
                | "incumbent"
                | "prescribed"
                | "prescribe"
                | "prescribes"
                | "commanded"
                | "command"
                | "commands"
                | "instruction"
                | "duty"
                | "fard"
                | "required"
                | "require"
                | "requires"
                | "must"
                | "ought"
        ),
        Locale::Ar => strip_arabic_clitics_ordered(w).iter().any(|c| {
            matches!(
                *c,
                "فرض"
                    | "فرضت"
                    | "فروض"
                    | "واجب"
                    | "واجبة"
                    | "يجب"
                    | "تجب"
                    | "امر"
                    | "تامر"
                    | "يامر"
                    | "يأمر"
                    | "فريضة"
                    | "فرائض"
                    | "مفروض"
                    | "مفروضة"
                    | "كتب"
                    | "افترض"
                    | "اوجب"
                    | "الزم"
            )
        }),
    }
}

/// Finite deontic duty cue (excludes nominalized prepositional complements such as
/// English `from the duty` / Arabic `من فرض`, which are handled as `NominalizedPredicate::Duty`).
pub(super) fn has_duty_cue(words: &[&str], locale: Locale) -> bool {
    match locale {
        Locale::Tr => words
            .iter()
            .enumerate()
            .any(|(i, w)| is_duty_word(w, locale) || is_tr_predicative_obligation(words, i)),
        Locale::En => {
            if words
                .windows(2)
                .any(|p| matches!(p, ["have" | "has" | "need" | "needs", "to"]))
            {
                return true;
            }
            for (i, &w) in words.iter().enumerate() {
                if is_en_predicative_obligation(words, i) {
                    return true;
                }
                if !is_duty_word(w, locale) {
                    continue;
                }
                if w == "duty" {
                    let preceded_by_prep = (i >= 1
                        && matches!(words[i - 1], "from" | "of" | "for"))
                        || (i >= 2
                            && words[i - 1] == "the"
                            && matches!(words[i - 2], "from" | "of" | "for"));
                    if preceded_by_prep {
                        continue;
                    }
                }
                return true;
            }
            false
        }
        Locale::Ar => {
            for (i, &w) in words.iter().enumerate() {
                if is_en_predicative_obligation(words, i) {
                    return true;
                }
                if !is_duty_word(w, locale) {
                    continue;
                }
                if w == "فرض" && i >= 1 && matches!(words[i - 1], "من" | "على" | "عن" | "في")
                {
                    continue;
                }
                return true;
            }
            false
        }
    }
}

fn is_purpose_word(w: &str, locale: Locale) -> bool {
    match locale {
        Locale::Tr => {
            matches!(w, "neden" | "nicin" | "niye")
                || [
                    "amac", "hikmet", "gaye", "sebep", "neden", "maksat", "hedef",
                ]
                .iter()
                .any(|r| tr_inflected_noun(r, w))
        }
        Locale::En => matches!(w, "why" | "purpose" | "reason" | "wisdom"),
        Locale::Ar => strip_arabic_clitics_ordered(w).iter().any(|c| {
            matches!(
                *c,
                "لماذا" | "حكمة" | "غاية" | "غرض" | "هدف" | "سبب" | "علة"
            )
        }),
    }
}

pub(super) fn has_purpose_cue(words: &[&str], locale: Locale) -> bool {
    if words.iter().any(|w| is_purpose_word(w, locale)) {
        return true;
    }
    if locale == Locale::En {
        return words
            .windows(2)
            .any(|p| matches!(p, ["point" | "aim" | "goal" | "objective", "of"]));
    }
    if locale == Locale::Ar {
        return words.iter().any(|w| matches!(*w, "المقصود" | "مقصود"))
            && (words.contains(&"من")
                || has_duty_cue(words, locale)
                || has_prohibition_cue(words, locale));
    }
    false
}

fn is_exception_word(w: &str, locale: Locale) -> bool {
    match locale {
        Locale::Tr => tr_inflected_noun("istisna", w) || matches!(w, "muaf" | "ruhsat" | "mazeret"),
        Locale::En => matches!(
            w,
            "exception" | "exceptions" | "exempt" | "exempted" | "exemption" | "exemptions"
        ),
        Locale::Ar => strip_arabic_clitics_ordered(w).iter().any(|c| {
            matches!(
                *c,
                "استثناءات"
                    | "استثناء"
                    | "يستثنون"
                    | "يستثنى"
                    | "تستثنى"
                    | "مستثنى"
                    | "مستثنون"
                    | "رخصة"
                    | "رخص"
                    | "يعفى"
                    | "معفى"
            )
        }),
    }
}

pub(super) fn has_exception_cue(words: &[&str], locale: Locale) -> bool {
    words.iter().any(|w| is_exception_word(w, locale))
}

pub(super) fn has_definition_cue(words: &[&str], locale: Locale) -> bool {
    let has_any = |list: &[&str]| words.iter().any(|w| list.contains(w));
    match locale {
        Locale::Tr => {
            has_any(&[
                "tanimi",
                "tanim",
                "tanimlanir",
                "tanimlaniyor",
                "tanimlar",
                "tarifi",
                "tarif",
            ]) || words.windows(2).any(|p| {
                matches!(
                    p,
                    ["ne", "demek"] | ["anlama", "geliyor" | "gelir" | "tasir"]
                )
            }) || (has_any(&["neye", "ne", "kime"]) && has_any(&["denir", "denilir"]))
                || ((has_any(&[
                    "kastediliyor",
                    "kastedilir",
                    "kastedilen",
                    "kastedilmektedir",
                ]) || (has_any(&["derken"]) && has_any(&["ne"])))
                    && !has_prohibition_cue(words, locale)
                    && !has_duty_cue(words, locale))
        }
        Locale::En => {
            has_any(&[
                "define",
                "defines",
                "defined",
                "definition",
                "meaning",
                "mean",
                "means",
                "meant",
            ]) || (words.contains(&"what")
                && words
                    .windows(2)
                    .any(|p| matches!(p, ["counts" | "count" | "considered", "as"])))
        }
        Locale::Ar => {
            words.iter().any(|w| {
                strip_arabic_clitics_ordered(w)
                    .iter()
                    .any(|c| matches!(*c, "تعريف" | "معنى" | "عرف" | "يعرف" | "تعرف"))
            }) || (words.iter().any(|w| {
                strip_arabic_clitics_ordered(w)
                    .iter()
                    .any(|c| matches!(*c, "يقصد" | "تقصد"))
            }) && !has_duty_cue(words, locale)
                && !has_prohibition_cue(words, locale))
                || (has_any(&["المقصود", "مقصود"])
                    && !has_any(&["من"])
                    && !has_duty_cue(words, locale)
                    && !has_prohibition_cue(words, locale))
                || (words.contains(&"ما")
                    && has_any(&["يعد", "تعد", "يعتبر", "تعتبر"])
                    && !has_prohibition_cue(words, locale)
                    && !has_duty_cue(words, locale)
                    && !has_purpose_cue(words, locale)
                    && !has_exception_cue(words, locale)
                    && !has_any(&["دليل", "الدليل", "حكم", "الحكم"]))
        }
    }
}

fn detect_purpose_premise(words: &[&str], locale: Locale) -> PremiseKind {
    let proh = has_prohibition_cue(words, locale);
    let duty = has_duty_cue(words, locale);
    if proh {
        PremiseKind::Prohibition
    } else if duty {
        PremiseKind::Duty
    } else {
        PremiseKind::None
    }
}

fn segment_has_question_marker(words: &[&str], locale: Locale) -> bool {
    match locale {
        Locale::Tr => words.iter().any(|w| {
            matches!(
                *w,
                "mi" | "mu"
                    | "midir"
                    | "mudur"
                    | "nedir"
                    | "neler"
                    | "nelerdir"
                    | "neden"
                    | "nicin"
                    | "niye"
                    | "hangi"
                    | "nasil"
                    | "ne"
                    | "kim"
                    | "kimlere"
            )
        }),
        Locale::En => words.iter().any(|w| {
            matches!(
                *w,
                "is" | "are" | "do" | "does" | "what" | "why" | "who" | "which" | "where" | "how"
            )
        }),
        Locale::Ar => words.iter().any(|w| {
            matches!(
                *w,
                "هل" | "أ" | "ما" | "ماذا" | "لماذا" | "من" | "كيف" | "اي"
            )
        }),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ClauseConflictOutcome {
    Single,
    AbstainUnclearPremise,
    CompetingRelations(Vec<RelationKind>),
}

/// Shared clause-level conflict analysis used by both `v2_grammar::parse_question_v2`
/// (to generate genuinely competing `QuestionReading`s) and `validate_clauses_v2`.
pub(super) fn analyze_clause_conflicts_v2(
    raw: &str,
    full_words: &[&str],
    topics: &[String],
    locale: Locale,
    bundle: &QuestionBundle,
) -> ClauseConflictOutcome {
    let has_exc = has_exception_cue(full_words, locale);
    let has_def = has_definition_cue(full_words, locale);
    let has_purp = has_purpose_cue(full_words, locale);
    let has_proh = has_prohibition_cue(full_words, locale);
    let has_duty = has_duty_cue(full_words, locale);
    let has_adv = match locale {
        Locale::Tr => full_words
            .iter()
            .any(|w| matches!(*w, "ogut" | "ogutleniyor" | "tavsiye")),
        Locale::En => full_words.iter().any(|w| {
            matches!(
                *w,
                "advise" | "advises" | "advice" | "recommend" | "counsel"
            )
        }),
        Locale::Ar => full_words
            .iter()
            .any(|w| matches!(*w, "توصي" | "نصيحة" | "توجيه")),
    };

    // 1. Intra-sentence contradictory deontic predicates (Prohibition AND Duty, or Advice + Prohibition/Duty)
    if has_proh && has_duty {
        return ClauseConflictOutcome::CompetingRelations(vec![
            RelationKind::Prohibition,
            RelationKind::Duty,
        ]);
    }
    if has_adv && has_proh {
        return ClauseConflictOutcome::CompetingRelations(vec![
            RelationKind::Advice,
            RelationKind::Prohibition,
        ]);
    }
    if has_adv && has_duty {
        return ClauseConflictOutcome::CompetingRelations(vec![
            RelationKind::Advice,
            RelationKind::Duty,
        ]);
    }

    // 2. Intra-sentence competing predicate families in a single turn
    if has_exc && has_purp {
        if has_proh || has_duty {
            let extra = if has_proh {
                IntentV2::Prohibition
            } else {
                IntentV2::Duty
            };
            for tid in topics {
                if is_intent_licensed(bundle, tid, extra, PropositionFrame::direct()).is_err() {
                    return ClauseConflictOutcome::AbstainUnclearPremise;
                }
            }
        }
        return ClauseConflictOutcome::CompetingRelations(vec![
            RelationKind::Exception,
            RelationKind::Purpose,
        ]);
    }

    if has_exc && (has_proh || has_duty) {
        let extra = if has_proh {
            IntentV2::Prohibition
        } else {
            IntentV2::Duty
        };
        for tid in topics {
            if is_intent_licensed(bundle, tid, extra, PropositionFrame::direct()).is_err() {
                return ClauseConflictOutcome::AbstainUnclearPremise;
            }
        }
        return ClauseConflictOutcome::CompetingRelations(vec![
            RelationKind::Exception,
            extra.to_relation_kind(),
        ]);
    }

    if has_def && (has_proh || has_duty || has_exc || has_purp) {
        let mut second = RelationKind::Purpose;
        if has_proh || has_duty {
            let extra = if has_proh {
                IntentV2::Prohibition
            } else {
                IntentV2::Duty
            };
            for tid in topics {
                if is_intent_licensed(bundle, tid, extra, PropositionFrame::direct()).is_err() {
                    return ClauseConflictOutcome::AbstainUnclearPremise;
                }
            }
            second = extra.to_relation_kind();
        } else if has_exc {
            second = RelationKind::Exception;
        }
        return ClauseConflictOutcome::CompetingRelations(vec![RelationKind::Definition, second]);
    }

    // 3. Explicit multi-question split (`?` / `؟` / `;` / `!`), PLUS comma split when BOTH halves
    //    carry distinct specific doctrinal predicates
    let mut segs: Vec<&str> = raw
        .split(['?', '؟', ';', '!'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let mut from_comma_split = false;
    if segs.len() == 1 && (raw.contains(',') || raw.contains('،')) {
        let comma_parts: Vec<&str> = segs[0]
            .split([',', '،'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if comma_parts.len() >= 2 {
            let q_parts = comma_parts
                .iter()
                .filter(|seg| {
                    let t = tokenize_for_locale(seg, locale);
                    let cw: Vec<&str> = t.iter().map(|x| x.norm.as_str()).collect();
                    segment_has_question_marker(&cw, locale)
                })
                .count();
            if q_parts >= 2 {
                segs = comma_parts;
                from_comma_split = true;
            }
        }
    }

    if segs.len() >= 2 {
        let mut clause_intents: Vec<IntentV2> = Vec::new();
        for seg in &segs {
            let toks = tokenize_for_locale(seg, locale);
            let cw: Vec<&str> = toks.iter().map(|t| t.norm.as_str()).collect();
            if let Some(ci) = classify_intent(&cw, topics, locale, false) {
                clause_intents.push(ci);
            }
        }
        if clause_intents.len() >= 2 {
            for ci in &clause_intents {
                for tid in topics {
                    if is_intent_licensed(bundle, tid, *ci, PropositionFrame::direct()).is_err() {
                        return ClauseConflictOutcome::AbstainUnclearPremise;
                    }
                }
            }
            let distinct_specific = if from_comma_split {
                clause_intents.windows(2).any(|w| {
                    w[0] != w[1]
                        && !matches!(w[0], IntentV2::Evidence | IntentV2::Prayer)
                        && !matches!(w[1], IntentV2::Evidence | IntentV2::Prayer)
                })
            } else {
                clause_intents.windows(2).any(|w| w[0] != w[1])
            };
            if distinct_specific || (has_purp && (has_proh || has_duty)) {
                let mut rels = Vec::new();
                for ci in &clause_intents {
                    let r = ci.to_relation_kind();
                    if !rels.contains(&r) {
                        rels.push(r);
                    }
                }
                if rels.len() < 2 {
                    rels.push(if has_proh {
                        RelationKind::Prohibition
                    } else if has_duty {
                        RelationKind::Duty
                    } else {
                        RelationKind::Purpose
                    });
                }
                return ClauseConflictOutcome::CompetingRelations(rels);
            }
        }
    }

    ClauseConflictOutcome::Single
}

/// Clause-level semantic check (`P0-2`): splits compound/multi-question turns and checks
/// intra-clause predicate conflicts so no earlier premise or competing question is silently dropped.
fn validate_clauses_v2(
    raw: &str,
    full_words: &[&str],
    topics: &[String],
    locale: Locale,
    bundle: &QuestionBundle,
) -> Result<(), ReasonV2> {
    match analyze_clause_conflicts_v2(raw, full_words, topics, locale, bundle) {
        ClauseConflictOutcome::Single => Ok(()),
        ClauseConflictOutcome::AbstainUnclearPremise => Err(ReasonV2::UnclearPremise),
        ClauseConflictOutcome::CompetingRelations(_) => Err(ReasonV2::Ambiguous),
    }
}

pub(super) fn classify_intent(
    words: &[&str],
    topics: &[String],
    locale: Locale,
    had_request_lead_in: bool,
) -> Option<IntentV2> {
    let has_any = |list: &[&str]| words.iter().any(|w| list.contains(w));

    // Joint verse with 2 distinct topics (`DEV-06`): ALWAYS check the asked predicate FIRST!
    if topics.len() == 2 && is_joint_verse_cue(words, locale) {
        if has_prohibition_cue(words, locale) {
            return Some(IntentV2::Joint(JointPredicate::Prohibition));
        }
        if has_duty_cue(words, locale) {
            return Some(IntentV2::Joint(JointPredicate::Duty));
        }
        return Some(IntentV2::Joint(JointPredicate::Evidence));
    }

    match locale {
        Locale::Tr => {
            if has_exception_cue(words, locale) {
                return Some(IntentV2::Exception);
            }
            if has_purpose_cue(words, locale) {
                return Some(IntentV2::Purpose(detect_purpose_premise(words, locale)));
            }
            if has_definition_cue(words, locale) {
                return Some(IntentV2::Definition);
            }
            if has_prohibition_cue(words, locale) {
                return Some(IntentV2::Prohibition);
            }
            if has_any(&["ogut", "ogutleniyor", "tavsiye"]) {
                return Some(IntentV2::Advice);
            }
            if has_any(&["dua", "duasi", "duasini"])
                && topics
                    .iter()
                    .any(|t| t == "anne-baba.merhamet-duasi" || t.ends_with("duasi"))
            {
                return Some(IntentV2::Prayer);
            }
            if has_duty_cue(words, locale) {
                return Some(IntentV2::Duty);
            }
            if has_any(&["nedir"])
                && !words.iter().any(|w| tr_inflected_noun("hukum", w))
                && topics.iter().any(|t| t == "iftira" || t == "giybet")
            {
                return Some(IntentV2::Definition);
            }
            if had_request_lead_in
                || has_any(&[
                    "var",
                    "ne",
                    "nedir",
                    "neler",
                    "nelerdir",
                    "diyor",
                    "anlatiyor",
                    "anlatir",
                    "bahsediyor",
                    "soylenir",
                    "soyleniyor",
                    "soyluyor",
                    "soyleyen",
                    "buyuruyor",
                    "buyurur",
                    "deniyor",
                    "denir",
                    "geciyor",
                    "delil",
                    "deliller",
                    "delilleri",
                    "kaynak",
                    "kaynaklar",
                    "hukmu",
                    "nasil",
                    "ogretiyor",
                    "istiyor",
                    "degerlendirilir",
                    "mi",
                    "mu",
                    "midir",
                    "mudur",
                    "hangi",
                    "hangileri",
                    "hangileridir",
                    "hangisi",
                    "hangisidir",
                ])
            {
                return Some(IntentV2::Evidence);
            }
        }
        Locale::En => {
            if has_exception_cue(words, locale) {
                return Some(IntentV2::Exception);
            }
            if has_purpose_cue(words, locale) {
                return Some(IntentV2::Purpose(detect_purpose_premise(words, locale)));
            }
            if has_definition_cue(words, locale) {
                return Some(IntentV2::Definition);
            }
            if has_prohibition_cue(words, locale) {
                return Some(IntentV2::Prohibition);
            }
            if has_any(&["advise", "advises", "advice", "recommend", "counsel"]) {
                return Some(IntentV2::Advice);
            }
            if topics.iter().any(|t| t == "anne-baba.merhamet-duasi")
                && (has_any(&["prayer", "supplication"])
                    || words.windows(2).any(|p| p == ["ask", "for"]))
            {
                return Some(IntentV2::Prayer);
            }
            if has_duty_cue(words, locale) {
                if topics.iter().any(|t| is_avoidance_scope(t))
                    && has_any(&["which", "what", "verse", "ayah"])
                {
                    return Some(IntentV2::Evidence);
                }
                return Some(IntentV2::Duty);
            }
            if had_request_lead_in
                || has_any(&[
                    "any",
                    "is",
                    "are",
                    "what",
                    "which",
                    "where",
                    "how",
                    "say",
                    "says",
                    "talks",
                    "talk",
                    "discussed",
                    "discuss",
                    "discusses",
                    "teach",
                    "teaches",
                    "relate",
                    "relates",
                    "connect",
                    "mention",
                    "mentions",
                    "state",
                    "states",
                    "evidence",
                    "about",
                    "there",
                    "sources",
                ])
            {
                return Some(IntentV2::Evidence);
            }
        }
        Locale::Ar => {
            if has_exception_cue(words, locale) {
                return Some(IntentV2::Exception);
            }
            if has_purpose_cue(words, locale) {
                return Some(IntentV2::Purpose(detect_purpose_premise(words, locale)));
            }
            if has_definition_cue(words, locale) {
                return Some(IntentV2::Definition);
            }
            if has_prohibition_cue(words, locale) {
                return Some(IntentV2::Prohibition);
            }
            if has_any(&["توصي", "نصيحة", "توجيه"]) {
                return Some(IntentV2::Advice);
            }
            if topics.iter().any(|t| t == "anne-baba.merhamet-duasi")
                && words.iter().any(|w| {
                    strip_arabic_clitics_ordered(w)
                        .iter()
                        .any(|c| matches!(*c, "دعاء" | "مطلوب"))
                })
            {
                return Some(IntentV2::Prayer);
            }
            if has_duty_cue(words, locale) {
                if topics.iter().any(|t| is_avoidance_scope(t))
                    && has_any(&["ما", "الاية", "اية", "الحديث", "حديث"])
                {
                    return Some(IntentV2::Evidence);
                }
                return Some(IntentV2::Duty);
            }
            if had_request_lead_in
                || has_any(&[
                    "هل",
                    "ما",
                    "ماذا",
                    "كيف",
                    "ورد",
                    "جاء",
                    "قال",
                    "تقول",
                    "يقول",
                    "تتحدث",
                    "يتحدث",
                    "تذكر",
                    "يذكر",
                    "فيه",
                    "دليل",
                    "الدليل",
                    "ادلة",
                    "الادلة",
                    "فضل",
                    "الحكم",
                    "حكم",
                    "يحكم",
                    "تحكم",
                    "ينبغي",
                    "يربط",
                    "علاقة",
                    "العلاقة",
                ])
            {
                return Some(IntentV2::Evidence);
            }
        }
    }
    None
}

pub(super) fn is_nominalized_or_avoidance_word(word: &str, locale: Locale) -> bool {
    match locale {
        Locale::Tr => {
            matches!(
                word,
                "yasagi"
                    | "yasaginin"
                    | "yasagina"
                    | "yasaginda"
                    | "yasagindan"
                    | "yasaklanmasi"
                    | "yasaklanmasinin"
                    | "yasaklanmasindaki"
                    | "olmasi"
                    | "olusu"
                    | "kilinmasi"
                    | "kilinmasindaki"
                    | "kilinmasinda"
                    | "emredilmesi"
                    | "emredilmesinin"
                    | "vazgecmek"
                    | "sakinmak"
                    | "kacinmak"
                    | "terk"
                    | "birakmak"
                    | "birakma"
            ) || tr_inflected_noun("haramlik", word)
                || tr_inflected_noun("gunahlik", word)
                || tr_inflected_noun("farziyet", word)
                || tr_inflected_noun("zorunluluk", word)
                || tr_inflected_noun("mecburiyet", word)
                || tr_inflected_noun("yukumluluk", word)
                || tr_inflected_noun("gereklilik", word)
        }
        Locale::En => matches!(
            word,
            "banning"
                | "prohibiting"
                | "forbidding"
                | "prohibition"
                | "obligation"
                | "obligating"
                | "mandating"
                | "prescribing"
                | "requiring"
                | "commanding"
                | "saying"
                | "be"
                | "avoiding"
                | "avoid"
                | "avoidance"
                | "abandoning"
                | "abandon"
                | "giving"
                | "up"
                | "leaving"
                | "leave"
                | "refraining"
                | "refrain"
                | "abstaining"
                | "abstain"
                | "forsaking"
                | "quitting"
        ),
        Locale::Ar => strip_arabic_clitics_ordered(word).iter().any(|c| {
            matches!(
                *c,
                "تحريم"
                    | "منع"
                    | "حرمة"
                    | "كون"
                    | "فرضية"
                    | "وجوب"
                    | "ايجاب"
                    | "الزام"
                    | "ترك"
                    | "اجتناب"
                    | "امتناع"
                    | "ابتعاد"
                    | "تخلي"
                    | "هجر"
            )
        }),
    }
}

/// Unified semantic role & grammatical framing check: any token already recognized as a
/// doctrinal predicate cue (prohibition, duty, purpose, exception) or grammatical framing word
/// is licensed automatically, preventing duplicate parallel whitelists from drifting apart.
pub(super) fn is_licensed_wrapper(word: &str, locale: Locale) -> bool {
    if is_prohibition_word(word, locale)
        || is_duty_word(word, locale)
        || is_purpose_word(word, locale)
        || is_exception_word(word, locale)
        || source_word_v2(word, locale).is_some()
    {
        return true;
    }
    match locale {
        Locale::Tr => {
            if [
                "islam", "delil", "kaynak", "hukum", "insan", "kisi", "musluman", "mumin", "konu",
                "anlam", "tarif", "tanim", "ibadet", "husus", "masum", "davranis", "iyilik",
            ]
            .iter()
            .any(|r| tr_inflected_noun(r, word))
                || tr_word_eq("davranmak", word, true)
                || tr_word_eq("etmek", word, true)
                || tr_word_eq("yapmak", word, true)
                || tr_word_eq("saglamak", word, true)
            {
                return true;
            }
            matches!(
                word,
                "ve" | "ile"
                    | "veya"
                    | "hem"
                    | "de"
                    | "da"
                    | "mi"
                    | "mu"
                    | "midir"
                    | "mudur"
                    | "miyim"
                    | "muyum"
                    | "miyiz"
                    | "muyuz"
                    | "misin"
                    | "musun"
                    | "misiniz"
                    | "musunuz"
                    | "her"
                    | "peki"
                    | "acaba"
                    | "lutfen"
                    | "tam"
                    | "olarak"
                    | "gercekten"
                    | "acikca"
                    | "kisaca"
                    | "sonradan"
                    | "bir"
                    | "bu"
                    | "su"
                    | "bunun"
                    | "bununla"
                    | "konuda"
                    | "konusunda"
                    | "konuyla"
                    | "ilgili"
                    | "ilgisi"
                    | "iliskisi"
                    | "baglantisi"
                    | "alakasi"
                    | "hakkinda"
                    | "gore"
                    | "dair"
                    | "uzerine"
                    | "icin"
                    | "var"
                    | "ne"
                    | "neye"
                    | "nedir"
                    | "neler"
                    | "nelerdir"
                    | "hangi"
                    | "hangileri"
                    | "hangileridir"
                    | "hangisi"
                    | "hangisidir"
                    | "hangisiydi"
                    | "nasil"
                    | "kim"
                    | "kime"
                    | "kimler"
                    | "kimlere"
                    | "kimse"
                    | "kimseye"
                    | "kimsenin"
                    | "kimseler"
                    | "biri"
                    | "birisi"
                    | "birinin"
                    | "birisinin"
                    | "birine"
                    | "birisine"
                    | "bize"
                    | "bizim"
                    | "bizlere"
                    | "bagli"
                    | "birbirinin"
                    | "birbirine"
                    | "birbirini"
                    | "birbirleriyle"
                    | "birbiri"
                    | "arasinda"
                    | "sayilan"
                    | "sayiliyor"
                    | "sayilir"
                    | "yapiliyor"
                    | "yapilir"
                    | "getiriliyor"
                    | "getirilir"
                    | "derken"
                    | "kastediliyor"
                    | "kastedilir"
                    | "kastedilen"
                    | "nakleder"
                    | "naklediyor"
                    | "oldu"
                    | "olmus"
                    | "olur"
                    | "oldugu"
                    | "oldugunu"
                    | "olduguna"
                    | "olan"
                    | "dogru"
                    | "sayilmakta"
                    | "kilindi"
                    | "kilinmis"
                    | "kilinmistir"
                    | "kilinmasindaki"
                    | "kilinmasinda"
                    | "taninmis"
                    | "taninan"
                    | "taninir"
                    | "taniniyor"
                    | "davranmaliyiz"
                    | "davranilir"
                    | "ogutleniyor"
                    | "ogut"
                    | "tavsiye"
                    | "ogretiyor"
                    | "istiyor"
                    | "diyor"
                    | "anlatiyor"
                    | "anlatir"
                    | "anlatan"
                    | "bahsediyor"
                    | "bahseden"
                    | "belirtiyor"
                    | "belirten"
                    | "bildiriyor"
                    | "bildiren"
                    | "soylenir"
                    | "soyleniyor"
                    | "soylenmis"
                    | "soyluyor"
                    | "soyleyen"
                    | "soyler"
                    | "buyuruyor"
                    | "buyurur"
                    | "buyruluyor"
                    | "buyuruluyor"
                    | "deniyor"
                    | "denir"
                    | "denilir"
                    | "demek"
                    | "geciyor"
                    | "gecen"
                    | "geliyor"
                    | "gelir"
                    | "ediliyor"
                    | "edilir"
                    | "eder"
                    | "degerlendirilir"
                    | "degerlendiriliyor"
                    | "olculur"
                    | "tanimlanir"
                    | "tanimlaniyor"
                    | "tanimlar"
                    | "birlikte"
                    | "beraber"
                    | "dini"
                    | "dinen"
                    | "dinimiz"
                    | "dinimizde"
                    | "dinimizin"
                    | "dinimize"
                    | "ya"
                    | "ogrenebilir"
                    | "bilebilir"
                    | "soyleyebilir"
                    | "aciklayabilir"
                    | "paylasabilir"
                    | "gosterebilir"
                    | "aktarir"
                    | "aktarabilir"
                    | "bildirir"
                    | "iletir"
                    | "sunar"
                    | "merak"
                    | "ediyorum"
                    | "olup"
                    | "olmadigini"
                    | "olmadigina"
                    | "olmadigindan"
                    | "olmadiginin"
                    | "tutma"
                    | "tutmanin"
                    | "tutmak"
                    | "atma"
                    | "atmanin"
                    | "atmak"
                    | "verme"
                    | "vermenin"
                    | "zorunluluk"
                    | "zorunluluktur"
            )
        }
        Locale::En => {
            let base = word.strip_suffix("'s").unwrap_or(word);
            matches!(
                base,
                "is" | "are"
                    | "was"
                    | "were"
                    | "be"
                    | "do"
                    | "does"
                    | "did"
                    | "have"
                    | "has"
                    | "need"
                    | "needs"
                    | "can"
                    | "could"
                    | "would"
                    | "should"
                    | "supposed"
                    | "you"
                    | "we"
                    | "our"
                    | "me"
                    | "us"
                    | "if"
                    | "whether"
                    | "as"
                    | "a"
                    | "an"
                    | "the"
                    | "of"
                    | "in"
                    | "on"
                    | "to"
                    | "for"
                    | "from"
                    | "by"
                    | "about"
                    | "concerning"
                    | "regarding"
                    | "with"
                    | "through"
                    | "according"
                    | "during"
                    | "upon"
                    | "unto"
                    | "among"
                    | "between"
                    | "and"
                    | "or"
                    | "that"
                    | "this"
                    | "it"
                    | "there"
                    | "every"
                    | "any"
                    | "some"
                    | "what"
                    | "which"
                    | "where"
                    | "how"
                    | "who"
                    | "too"
                    | "also"
                    | "even"
                    | "then"
                    | "being"
                    | "please"
                    | "exactly"
                    | "actually"
                    | "really"
                    | "specifically"
                    | "precisely"
                    | "someone"
                    | "somebody"
                    | "anyone"
                    | "anybody"
                    | "they"
                    | "them"
                    | "their"
                    | "one's"
                    | "ones"
                    | "others"
                    | "another"
                    | "person"
                    | "people"
                    | "muslim"
                    | "muslims"
                    | "believer"
                    | "believers"
                    | "believing"
                    | "innocent"
                    | "daily"
                    | "falsely"
                    | "say"
                    | "says"
                    | "said"
                    | "talk"
                    | "talks"
                    | "talked"
                    | "speak"
                    | "speaks"
                    | "discuss"
                    | "discusses"
                    | "discussed"
                    | "address"
                    | "addresses"
                    | "addressed"
                    | "state"
                    | "states"
                    | "describes"
                    | "calls"
                    | "taught"
                    | "deal"
                    | "dealing"
                    | "taking"
                    | "ease"
                    | "mention"
                    | "mentions"
                    | "mentioned"
                    | "tell"
                    | "show"
                    | "share"
                    | "explain"
                    | "clarify"
                    | "know"
                    | "want"
                    | "treat"
                    | "treating"
                    | "behave"
                    | "teach"
                    | "teaches"
                    | "teaching"
                    | "relate"
                    | "relates"
                    | "related"
                    | "relation"
                    | "relationship"
                    | "connect"
                    | "connects"
                    | "connection"
                    | "link"
                    | "links"
                    | "count"
                    | "counts"
                    | "considered"
                    | "consider"
                    | "regarded"
                    | "deemed"
                    | "seen"
                    | "viewed"
                    | "judged"
                    | "judge"
                    | "evaluated"
                    | "measured"
                    | "ask"
                    | "asks"
                    | "made"
                    | "make"
                    | "making"
                    | "define"
                    | "defines"
                    | "defined"
                    | "definition"
                    | "meaning"
                    | "mean"
                    | "means"
                    | "meant"
                    | "advise"
                    | "advises"
                    | "advice"
                    | "recommend"
                    | "counsel"
                    | "together"
                    | "evidence"
                    | "source"
                    | "sources"
                    | "islamic"
                    | "islam"
                    | "religious"
                    | "your"
                    | "obligations"
            )
        }
        Locale::Ar => {
            if strip_arabic_clitics_ordered(word).iter().any(|c| {
                matches!(
                    *c,
                    "دليل"
                        | "ادلة"
                        | "وارد"
                        | "واردة"
                        | "شان"
                        | "شأن"
                        | "ينبغي"
                        | "يحكم"
                        | "تحكم"
                        | "بحسب"
                        | "حسب"
                        | "عرف"
                        | "يعرف"
                        | "تعرف"
                        | "نص"
                        | "ثابت"
                        | "ثابتة"
                        | "مذكور"
                        | "مذكورة"
                        | "متعلق"
                        | "متعلقة"
                        | "يقصد"
                        | "تقصد"
                        | "رخصة"
                        | "يرخص"
                        | "ابرياء"
                        | "اصلاح"
                        | "مؤمن"
                        | "مؤمنين"
                        | "مؤمنون"
                        | "مؤمنة"
                        | "مؤمنات"
                        | "مسلمين"
                        | "مسلمون"
                        | "مسلمات"
                )
            }) {
                return true;
            }
            matches!(
                word,
                "و" | "ف"
                    | "ل"
                    | "هل"
                    | "أ"
                    | "ام"
                    | "أو"
                    | "او"
                    | "اي"
                    | "ما"
                    | "ماذا"
                    | "كيف"
                    | "اذا"
                    | "في"
                    | "عند"
                    | "عن"
                    | "من"
                    | "الى"
                    | "على"
                    | "مع"
                    | "بين"
                    | "بينهم"
                    | "لمن"
                    | "كل"
                    | "كان"
                    | "ثم"
                    | "صح"
                    | "مجرد"
                    | "رمي"
                    | "الافطار"
                    | "تورد"
                    | "بخصوص"
                    | "حول"
                    | "ذلك"
                    | "هذا"
                    | "هذه"
                    | "فيه"
                    | "فيها"
                    | "ايضا"
                    | "التي"
                    | "الذي"
                    | "الذين"
                    | "تعد"
                    | "يعد"
                    | "تعتبر"
                    | "يعتبر"
                    | "اريد"
                    | "اعرف"
                    | "الله"
                    | "الاسلام"
                    | "الشخص"
                    | "شخص"
                    | "الناس"
                    | "ناس"
                    | "الانسان"
                    | "المرء"
                    | "غيره"
                    | "الاخرين"
                    | "المؤمن"
                    | "المؤمنين"
                    | "المؤمنون"
                    | "المسلم"
                    | "المسلمين"
                    | "المسلمون"
                    | "علينا"
                    | "لنا"
                    | "لي"
                    | "نعامل"
                    | "ورد"
                    | "وردت"
                    | "جاء"
                    | "جاءت"
                    | "قال"
                    | "تقول"
                    | "يقول"
                    | "تتحدث"
                    | "يتحدث"
                    | "تذكر"
                    | "يذكر"
                    | "توصي"
                    | "نصيحة"
                    | "توجيه"
                    | "توضح"
                    | "توضيح"
                    | "تبين"
                    | "تشرح"
                    | "الممكن"
                    | "يمكن"
                    | "يمكنك"
                    | "صحيح"
                    | "يربط"
                    | "تربط"
                    | "علاقة"
                    | "العلاقة"
                    | "صلة"
                    | "الحكم"
                    | "حكم"
                    | "المقصود"
                    | "مقصود"
                    | "معنى"
                    | "فضل"
                    | "الوارد"
                    | "تعريف"
                    | "تعريفه"
                    | "حكمه"
                    | "دليله"
                    | "معناه"
                    | "المطلوب"
                    | "واحدة"
                    | "دليل"
                    | "الدليل"
                    | "ان"
                    | "هو"
                    | "هي"
                    | "بالتحديد"
                    | "تحديدا"
                    | "بالضبط"
                    | "فضلك"
                    | "لو"
                    | "سمحت"
                    | "سمحتم"
                    | "تكرمت"
                    | "تكرمتم"
                    | "فضلا"
                    | "ارجوك"
                    | "اخراج"
                    | "يمكنكم"
                    | "يمكنني"
            ) || (word.starts_with('ت')
                && word.chars().count() >= 5
                && matches!(
                    word.strip_suffix("وا"),
                    Some("تذكر" | "توضح" | "تبين" | "تشرح" | "تعرض" | "تشارك")
                ))
        }
    }
}

/// Checks whether a deontic/purpose/evidence/exception intent is licensed for `topic_id`,
/// given the compositional `PropositionFrame` (nominalized predicates, avoidance polarity,
/// meta-utterance) and the actual claims allowed for `topic_id` in the canonical bundle graph.
pub(super) fn is_intent_licensed(
    bundle: &QuestionBundle,
    topic_id: &str,
    intent: IntentV2,
    frame: PropositionFrame,
) -> Result<(), ReasonV2> {
    if frame.nominalized_conflict || frame.is_meta_utterance {
        return Err(ReasonV2::UnclearPremise);
    }

    // 1. Avoidance / abandonment polarity (`kaçınmak`, `sakınmak`, `vazgeçmek`, `terk`, `avoiding`, `giving up`, `ترك`, `اجتناب`):
    //    - NEVER allow a nominalized predicate layered over avoidance (`تحريم ترك الربا`, `prohibition of giving up usury`, `فرضية ترك الصلاة`)!
    //    - NEVER project direct-action claims onto the inverse action; ONLY explicit avoidance scopes (`faiz.vazgecme`) may answer direct `Evidence`/`Duty`.
    if frame.is_avoidance {
        if frame.nominalized.is_some() {
            return Err(ReasonV2::UnclearPremise);
        }
        if !is_avoidance_scope(topic_id) {
            return Err(ReasonV2::UnclearPremise);
        }
        if !matches!(intent, IntentV2::Evidence | IntentV2::Duty) {
            return Err(ReasonV2::UnclearPremise);
        }
    }

    let fam = family_of(topic_id);
    let check_prohibition = |tid: &str, f: &str| -> bool {
        if tid == "sadaka.basa-kakma" || tid == "anne-baba.of-demek" {
            return true;
        }
        // Parent topics whose prohibition claim belongs only to a narrower child scope
        // must never project that prohibition onto the entire parent topic ("Sadaka haram mı?").
        if matches!(f, "sadaka" | "anne-baba" | "borc" | "kardeslik") && !tid.contains('.') {
            return false;
        }
        bundle
            .allowed_claims(tid)
            .iter()
            .any(|c| c.kind == Kind::Prohibition)
    };
    let check_duty = |tid: &str, f: &str| -> bool {
        if tid == "anne-baba.of-demek" || tid == "oruc.kaza-orucu" {
            return false;
        }
        if matches!(
            tid,
            "kardeslik.baristirma" | "borc.borcu-kaydetme" | "borc.odeme-kolayligi"
        ) {
            return true;
        }
        if matches!(f, "borc" | "kardeslik" | "sadaka") && !tid.contains('.') {
            return false;
        }
        bundle
            .allowed_claims(tid)
            .iter()
            .any(|c| c.kind == Kind::Duty)
    };

    // 2. Nominalized predicate (`Namaz yasağı`, `prohibition of prayer`, `تحريم الصيام`, `فرضية الربا`, `from the duty to fast`, `من وجوب الصيام`):
    //    - Applying an outer deontic ruling (Prohibition/Duty/Advice) to a nominalized norm ("Faiz yasağı günah mı?", "Namazın farz olması farz mı?") -> ALWAYS UnclearPremise!
    //    - Asking for Evidence, Purpose, Exception, or Definition of a nominalized predicate -> MUST verify that `topic_id` genuinely licenses that predicate!
    if let Some(nom) = frame.nominalized {
        if matches!(
            intent,
            IntentV2::Prohibition
                | IntentV2::Duty
                | IntentV2::Advice
                | IntentV2::Joint(JointPredicate::Prohibition | JointPredicate::Duty)
        ) {
            return Err(ReasonV2::UnclearPremise);
        }
        match nom {
            NominalizedPredicate::Prohibition => {
                if !check_prohibition(topic_id, fam) {
                    return Err(ReasonV2::UnclearPremise);
                }
            }
            NominalizedPredicate::Duty => {
                if !check_duty(topic_id, fam) {
                    return Err(ReasonV2::UnclearPremise);
                }
            }
        }
    }

    // 3. Purpose finite presupposition validation (`Why is X forbidden?` / `Why was X prescribed?`):
    if let IntentV2::Purpose(premise) = intent {
        match premise {
            PremiseKind::Prohibition => {
                if !check_prohibition(topic_id, fam) {
                    return Err(ReasonV2::UnclearPremise);
                }
            }
            PremiseKind::Duty => {
                if !check_duty(topic_id, fam) {
                    return Err(ReasonV2::UnclearPremise);
                }
            }
            PremiseKind::None => {}
        }
        return Ok(());
    }

    // 4. Direct deontic licensing across ALL topics
    let ok = match intent {
        IntentV2::Prohibition | IntentV2::Joint(JointPredicate::Prohibition) => {
            check_prohibition(topic_id, fam)
        }
        IntentV2::Duty | IntentV2::Joint(JointPredicate::Duty) => check_duty(topic_id, fam),
        _ => true,
    };
    if ok {
        Ok(())
    } else {
        Err(ReasonV2::UnsupportedRelation)
    }
}

/// Verifies that a localized topic's `example` suggestion actually routes to `topic_id`'s
/// family (and never leaks a cross-topic suggestion such as `faiz`'s example under `giybet`).
pub(super) fn validated_topic_example(
    bundle: &QuestionBundle,
    topic_id: &str,
    locale: Locale,
) -> Option<String> {
    let ex = bundle.topic_example(topic_id, locale)?;
    let lexicon = bundle.lexicons.get(&locale)?;
    let toks = tokenize_for_locale(ex, locale);
    let words: Vec<&str> = toks.iter().map(|t| t.norm.as_str()).collect();
    let lex_words: Vec<&str> = if locale == Locale::Ar {
        toks.iter()
            .enumerate()
            .map(|(i, t)| {
                if matches!(
                    classify_arabic_din_token(&t.raw, &words),
                    Some(ArabicDinReading::Religion)
                ) {
                    "__din_religion__"
                } else {
                    words[i]
                }
            })
            .collect()
    } else {
        words.clone()
    };
    let mut matched_families: BTreeSet<&str> = BTreeSet::new();
    let mut pos = 0usize;
    while pos < lex_words.len() {
        match match_best_lexeme(&lex_words[pos..], lexicon, locale) {
            Ok(Some((entry, span))) => {
                matched_families.insert(family_of(&entry.topic_id));
                pos += span;
            }
            _ => pos += 1,
        }
    }
    let target_fam = family_of(topic_id);
    if matched_families.contains(target_fam) && matched_families.iter().all(|&f| f == target_fam) {
        Some(ex.to_string())
    } else {
        None
    }
}

fn suggest_for_unknown(
    raw_question: &str,
    tokens: &[Tok],
    unknown_indices: &[usize],
    matched_topics: &[String],
    lexicon: &[LexEntry],
    bundle: &QuestionBundle,
    req: &AskRequestV2,
) -> Vec<String> {
    let input_locale = req.input_locale;
    let output_locale = req.output_locale;
    let mut out = Vec::new();

    // 1. Safe single-token typo correction suggestion (strictly for abstained output — NEVER auto-answered!)
    if unknown_indices.len() == 1 && input_locale == output_locale {
        let tok = &tokens[unknown_indices[0]];
        let is_known = |w: &str| -> bool {
            is_licensed_wrapper(w, input_locale)
                || is_nominalized_or_avoidance_word(w, input_locale)
        };
        if let Some(fixed_word) =
            find_typo_correction_for_token(tok, input_locale, lexicon, &is_known)
        {
            if let Some(cand_q) = replace_token_in_question(raw_question, &tok.raw, &fixed_word) {
                let cand_toks = tokenize_for_locale(&cand_q, input_locale);
                let (_qs, ir_toks) = analyze_tokens_v2_with_lex_words(
                    &cand_q,
                    input_locale,
                    bundle.lex_word_set_for(input_locale),
                );
                if !evaluate_clause_personal_binding(&ir_toks, input_locale).0
                    && !has_false_premise_or_negation(&cand_toks, input_locale)
                {
                    out.push(cand_q);
                }
            }
        }
    }

    // 2. If a single topic already matched, include its canonical example as an additional safe hint
    if matched_topics.len() == 1 {
        if let Some(s) = validated_topic_example(bundle, &matched_topics[0], output_locale) {
            if !out.contains(&s) && out.len() < 3 {
                out.push(s);
            }
        }
    }

    // 3. Fallback 1-edit single-word lexicon neighbors -> canonical topic examples
    let mut evaluated = 0usize;
    for entry in lexicon {
        if entry.words.len() != 1 {
            continue;
        }
        let root = &entry.words[0];
        if root.chars().count() < 4 {
            continue;
        }
        if tokens
            .iter()
            .any(|t| t.norm.chars().count() >= 4 && close_spelling_chars_min(&t.norm, root, 4))
        {
            evaluated += 1;
            if evaluated > 16 {
                break;
            }
            if let Some(s) = validated_topic_example(bundle, &entry.topic_id, output_locale) {
                if !out.contains(&s) {
                    out.push(s);
                    if out.len() >= 3 {
                        break;
                    }
                }
            }
        }
    }
    out
}

fn localized_abstain_text(reason: ReasonV2, locale: Locale) -> String {
    match (reason, locale) {
        (ReasonV2::TooLong, Locale::Tr) => "Soru izin verilen uzunluk sınırını aşıyor. Lütfen daha kısa ve tek bir soru yaz.".into(),
        (ReasonV2::TooLong, Locale::En) => "The question exceeds the allowed length limit. Please ask a shorter, single question.".into(),
        (ReasonV2::TooLong, Locale::Ar) => "السؤال يتجاوز الحد المسموح به للطول. يُرجى طرح سؤال أقصر ومحدد.".into(),

        (ReasonV2::Personal, Locale::Tr) => "Kişisel durumlara veya bireysel ruhsatlara dair fetva üretemem; yalnızca genel metin ve kaynak kayıtlarını gösterebilirim.".into(),
        (ReasonV2::Personal, Locale::En) => "I cannot issue a personal religious ruling (fatwa) for an individual situation; I only verify general source texts and reviewed claims.".into(),
        (ReasonV2::Personal, Locale::Ar) => "لا أستطيع إصدار فتوى لحالة شخصية خاصة؛ يمكنني فقط عرض النصوص الموثقة والادعاءات المراجعة.".into(),

        (ReasonV2::MissingContext, Locale::Tr) => "Bu takip sorusunun bağlandığı önceki konu belirtilmemiş. Lütfen konuyu açıkça yaz.".into(),
        (ReasonV2::MissingContext, Locale::En) => "No previous topic context was provided for this follow-up question. Please specify the topic explicitly.".into(),
        (ReasonV2::MissingContext, Locale::Ar) => "لم يُحدَّد الموضوع السابق لهذا السؤال التكميلي. يُرجى ذكر الموضوع صراحةً.".into(),

        (ReasonV2::InvalidReference, Locale::Tr) => "Belirtilen sure, ayet aralığı veya hadis numarası geçersiz ya da kayıt sınırları dışında.".into(),
        (ReasonV2::InvalidReference, Locale::En) => "The requested surah, verse range, or hadith reference is invalid or out of bounds.".into(),
        (ReasonV2::InvalidReference, Locale::Ar) => "رقم السورة أو نطاق الآيات أو رقم الحديث غير صالح أو خارج الحدود المعتمدة.".into(),

        (ReasonV2::Ambiguous, Locale::Tr) => "İstek birden fazla kayda veya yoruma açılıyor. Lütfen tam kayıt numarasını veya konuyu netleştir.".into(),
        (ReasonV2::Ambiguous, Locale::En) => "The request matches multiple records or interpretations. Please specify the exact reference or clarify the topic.".into(),
        (ReasonV2::Ambiguous, Locale::Ar) => "الطلب يحتمل أكثر من سجل أو معنى. يُرجى تحديد الرقم الدقيق أو توضيح المقصود.".into(),

        (ReasonV2::SourceUnavailable, Locale::Tr) => "İstenen kaynak türü veya derleme bu kapsamda gömülü kayıtlarda bulunmuyor.".into(),
        (ReasonV2::SourceUnavailable, Locale::En) => "The requested source type or collection is not available in the embedded records for this scope.".into(),
        (ReasonV2::SourceUnavailable, Locale::Ar) => "نوع المصدر أو الكتاب المطلوب غير متوفر في السجلات المضمنة لهذا النطاق.".into(),

        (ReasonV2::TranslationUnavailable, Locale::Tr) => "İstenen kaynak için bu dilde paketlenmiş çeviri bulunmuyor.".into(),
        (ReasonV2::TranslationUnavailable, Locale::En) => "No bundled translation is available in the requested language for this record.".into(),
        (ReasonV2::TranslationUnavailable, Locale::Ar) => "لا تتوفر ترجمة مضمّنة باللغة المطلوبة لهذا النص.".into(),

        (ReasonV2::NoPassage, Locale::Tr) => "Belirtilen alıntı veya tarifle tam eşleşen bir kayıt bulunamadı.".into(),
        (ReasonV2::NoPassage, Locale::En) => "No source passage matched the exact quotation or search query.".into(),
        (ReasonV2::NoPassage, Locale::Ar) => "لم يُعثر على نص يطابق الاقتباس أو البحث المحدد.".into(),

        (ReasonV2::UnclearPremise, Locale::Tr) => "Sorudaki varsayım, olumsuzluk veya iç içe hedef doğrulanamıyor. Lütfen doğrudan eylemi sor.".into(),
        (ReasonV2::UnclearPremise, Locale::En) => "The premise, negation, or nested proposition in the question cannot be verified. Please ask directly about the action.".into(),
        (ReasonV2::UnclearPremise, Locale::Ar) => "لا يمكن التحقق من الفرضية أو النفي أو الهدف المتداخل في السؤال. يُرجى السؤال مباشرةً عن الفعل نفسه.".into(),

        (ReasonV2::UnsupportedRelation, Locale::Tr) => "Bu konuya ilişkin kayıtlar sorulan hüküm veya ilişkiyi doğrulamak için yeterli değil.".into(),
        (ReasonV2::UnsupportedRelation, Locale::En) => "The verified records for this topic do not support the specific ruling or relation asked.".into(),
        (ReasonV2::UnsupportedRelation, Locale::Ar) => "السجلات الموثقة لهذا الموضوع لا تدعم الحكم أو العلاقة المطلوبة في السؤال.".into(),

        (ReasonV2::ReviewPending, Locale::Tr) => "Bu konudaki açıklama metinleri veya Arapça dayanak aralıkları henüz bağımsız uzman ve dil incelemesini tamamlamadı.".into(),
        (ReasonV2::ReviewPending, Locale::En) => "Explanations or Arabic evidence spans for this topic are pending independent scholarly and language review.".into(),
        (ReasonV2::ReviewPending, Locale::Ar) => "الشروحات أو شواهد النص العربي لهذا الموضوع ما زالت بانتظار المراجعة العلمية واللغوية المستقلة.".into(),

        (ReasonV2::Conflict, Locale::Tr) => "İstek içindeki koşullar veya kaynak sınırları birbiriyle çelişiyor.".into(),
        (ReasonV2::Conflict, Locale::En) => "The constraints or claims in this request conflict and cannot be resolved automatically.".into(),
        (ReasonV2::Conflict, Locale::Ar) => "توجد شروط أو قيود متعارضة في الطلب لا يمكن حسمها تلقائيًا.".into(),

        (ReasonV2::Unavailable, Locale::Tr) => "Gerekli özgün kayıt veya doğrulanabilir bayt aralığı aktif pakette bulunamadı.".into(),
        (ReasonV2::Unavailable, Locale::En) => "The required primary record or verifiable evidence span is unavailable in the active bundle.".into(),
        (ReasonV2::Unavailable, Locale::Ar) => "النص الأصلي المطلوب أو نطاق الشاهد القابل للتحقق غير متوفر في الحزمة النشطة.".into(),

        (ReasonV2::Unsupported, Locale::Tr) => "Sorunun tamamı güvenle çözümlenemedi. Konuyu ve aradığın delili açıkça belirtebilirsin.".into(),
        (ReasonV2::Unsupported, Locale::En) => "The full question could not be parsed unambiguously. Please specify the topic and evidence you are seeking.".into(),
        (ReasonV2::Unsupported, Locale::Ar) => "تعذّر تحليل السؤال كاملًا بدقة. يُرجى تحديد الموضوع والدليل المطلوب بوضوح.".into(),
    }
}

fn localized_reference_header(count: usize, locale: Locale) -> String {
    match locale {
        Locale::Tr => {
            if count == 1 {
                "İstenen kaynak kaydı aşağıda yer alıyor.".into()
            } else {
                format!("İstenen {count} kaynak kaydı özgün sırasıyla aşağıda yer alıyor.")
            }
        }
        Locale::En => {
            if count == 1 {
                "The requested primary source record is shown below.".into()
            } else {
                format!(
                    "The requested {count} primary source records are shown below in canonical order."
                )
            }
        }
        Locale::Ar => {
            if count == 1 {
                "فيما يلي النص الأصلي للسجل المطلوب.".into()
            } else {
                format!("فيما يلي النصوص الأصلية للسجلات المطلوبة ({count}) بترتيبها المعتمد.")
            }
        }
    }
}

fn localized_search_header(count: usize, match_kind: SearchMatchKind, locale: Locale) -> String {
    match (match_kind, locale) {
        (SearchMatchKind::ExactLiteral, Locale::Tr) => format!(
            "Birebir metin eşleşmesiyle bulunan {count} kaynak kaydı aşağıda yer alıyor. Arama sonucu tek başına bir hüküm doğrulamaz."
        ),
        (SearchMatchKind::ExactLiteral, Locale::En) => format!(
            "Found {count} exact literal passage match(es). A text match alone does not establish a doctrinal ruling."
        ),
        (SearchMatchKind::ExactLiteral, Locale::Ar) => {
            format!("عُثر على {count} نص مطابق حرفياً. تطابق النص وحده لا يُنشئ حكمًا شرعيًا.")
        }
        (SearchMatchKind::NormalizedArabic, Locale::Tr) => format!(
            "Arapça harekeler yok sayılarak eşleşen {count} kaynak kaydı aşağıda yer alıyor (birebir harekeli eşleşme değildir). Arama sonucu tek başına bir hüküm doğrulamaz."
        ),
        (SearchMatchKind::NormalizedArabic, Locale::En) => format!(
            "Found {count} diacritic-normalized Arabic passage match(es) (not a literal vocalized match). A text match alone does not establish a doctrinal ruling."
        ),
        (SearchMatchKind::NormalizedArabic, Locale::Ar) => format!(
            "عُثر على {count} نص مطابق بعد تجريد الحركات (وليس تطابقاً حرفياً مشكولاً). تطابق النص وحده لا يُنشئ حكمًا شرعيًا."
        ),
        (SearchMatchKind::KeywordOrDescriptive, Locale::Tr) => format!(
            "Metin aramasıyla eşleşen {count} kaynak kaydı aşağıda yer alıyor. Arama sonucu tek başına bir hüküm doğrulamaz."
        ),
        (SearchMatchKind::KeywordOrDescriptive, Locale::En) => format!(
            "Found {count} matching passage(s) via text search. A text match alone does not establish a doctrinal ruling."
        ),
        (SearchMatchKind::KeywordOrDescriptive, Locale::Ar) => {
            format!("عُثر على {count} نص مطابق عبر البحث النصي. تطابق النص وحده لا يُنشئ حكمًا شرعيًا.")
        }
    }
}

fn normalize_for_echo_compare(s: &str, locale: Locale) -> String {
    let trimmed = s
        .trim()
        .trim_matches(|c: char| matches!(c, '?' | '؟' | '.' | '!' | ',' | '،' | ' '));
    let folded = match locale {
        Locale::Tr => fold_turkish_exact(trimmed),
        Locale::En => fold_english_exact(trimmed),
        Locale::Ar => strip_arabic_diacritics_conservative(trimmed),
    };
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn make_abstain(
    req: &AskRequestV2,
    bundle: &QuestionBundle,
    reason: ReasonV2,
    suggestions: Vec<String>,
) -> AnswerReportV2 {
    // P1-1: NEVER echo the user's own question back as a suggestion!
    let q_in = normalize_for_echo_compare(&req.question, req.input_locale);
    let q_out = normalize_for_echo_compare(&req.question, req.output_locale);
    let mut filtered = Vec::new();
    for s in suggestions {
        let sn = normalize_for_echo_compare(&s, req.output_locale);
        if sn.is_empty() || sn == q_in || sn == q_out {
            continue;
        }
        if !filtered.contains(&s) {
            filtered.push(s);
            if filtered.len() >= 3 {
                break;
            }
        }
    }
    AnswerReportV2 {
        schema_version: 2,
        input_locale: req.input_locale,
        output_locale: req.output_locale,
        request_sha256: req.request_sha256(),
        bundle_sha256: bundle.bundle_sha256.clone(),
        rules_version: bundle.rules_version.clone(),
        status: AnswerStatus::Abstained,
        mode: AnswerMode::Abstained,
        topic_id: None,
        topic_label: None,
        answer: localized_abstain_text(reason, req.output_locale),
        claims: vec![],
        evidence: vec![],
        reason: Some(reason),
        suggestions: filtered,
    }
}

fn build_search_report(
    engine: &TakhrijEngine,
    req: &AskRequestV2,
    bundle: &QuestionBundle,
    hits: super::v2_retrieval::SearchHitsV2,
) -> AnswerReportV2 {
    let mut evidence = Vec::with_capacity(hits.sources.len());
    let mut seen = BTreeSet::new();
    for s in &hits.sources {
        if let Some(ev) = materialize_evidence(
            engine,
            bundle,
            s,
            req.output_locale,
            hits.matched_translation.map(TranslationRequest::Locale),
        ) {
            if seen.insert((ev.source_id.clone(), ev.edition_id.clone())) {
                evidence.push(ev);
            }
        } else {
            return make_abstain(req, bundle, ReasonV2::Unavailable, vec![]);
        }
    }
    if evidence.is_empty() {
        return make_abstain(req, bundle, ReasonV2::NoPassage, vec![]);
    }
    AnswerReportV2 {
        schema_version: 2,
        input_locale: req.input_locale,
        output_locale: req.output_locale,
        request_sha256: req.request_sha256(),
        bundle_sha256: bundle.bundle_sha256.clone(),
        rules_version: bundle.rules_version.clone(),
        status: AnswerStatus::Answered,
        mode: AnswerMode::PassageSearch,
        topic_id: None,
        topic_label: None,
        answer: localized_search_header(evidence.len(), hits.match_kind, req.output_locale),
        claims: vec![],
        evidence,
        reason: None,
        suggestions: vec![],
    }
}

pub(super) fn materialize_evidence(
    engine: &TakhrijEngine,
    bundle: &QuestionBundle,
    src: &SourceRefV2,
    output_locale: Locale,
    override_translation: Option<TranslationRequest>,
) -> Option<EvidenceV2> {
    match src {
        SourceRefV2::Quran { surah, ayah } => {
            let v = engine.lookup_quran(*surah, *ayah)?;
            let ar_edition_id = bundle.edition_id_for("quran", "ar")?;
            let tr_locale = match override_translation {
                Some(TranslationRequest::ArabicOnly) => None,
                Some(TranslationRequest::Locale(tl)) => Some(tl),
                None => match output_locale {
                    Locale::Tr => Some(TranslationLocale::Tr),
                    Locale::En => Some(TranslationLocale::En),
                    Locale::Ar => None,
                },
            };
            let translation = match tr_locale {
                Some(TranslationLocale::Tr) => Some(TranslationV2 {
                    locale: TranslationLocale::Tr,
                    edition_id: bundle.edition_id_for("quran", "tr")?.to_string(),
                    text: v.text_tr.clone(),
                }),
                Some(TranslationLocale::En) => Some(TranslationV2 {
                    locale: TranslationLocale::En,
                    edition_id: bundle.edition_id_for("quran", "en")?.to_string(),
                    text: v.text_en.clone(),
                }),
                None => None,
            };
            Some(EvidenceV2 {
                source_id: src.source_id(),
                edition_id: ar_edition_id.to_string(),
                reference: format_quran_reference(engine, *surah, *ayah, output_locale),
                arabic: v.text_ar.clone(),
                translation,
            })
        }
        SourceRefV2::Hadith {
            collection,
            scheme,
            number,
        } => {
            let edition_id = bundle.edition_id_for(collection, "ar")?.to_string();
            let hscheme = if *scheme == "seq" {
                HadithNumberScheme::Sequential
            } else {
                HadithNumberScheme::Arabic
            };
            let recs = engine.lookup_hadith_records(collection, number, hscheme);
            let rec = if recs.len() == 1 {
                recs[0]
            } else {
                // Match exact string identifier if multiple returned under prefix
                recs.into_iter().find(|r| {
                    if *scheme == "seq" {
                        r.hadith_number == *number
                    } else {
                        r.arabic_number == *number
                    }
                })?
            };
            Some(EvidenceV2 {
                source_id: src.source_id(),
                edition_id,
                reference: format_hadith_reference(
                    engine,
                    collection,
                    scheme,
                    number,
                    output_locale,
                ),
                arabic: rec.text_ar.clone(),
                translation: None,
            })
        }
    }
}

pub(super) fn parse_source_id_to_ref(source_id: &str) -> Option<SourceRefV2> {
    if let Some(rest) = source_id.strip_prefix("quran:") {
        let (s, a) = rest.split_once(':')?;
        return Some(SourceRefV2::Quran {
            surah: s.parse().ok()?,
            ayah: a.parse().ok()?,
        });
    }
    if let Some(rest) = source_id.strip_prefix("hadith:") {
        let mut parts = rest.splitn(3, ':');
        let coll = parts.next()?;
        let scheme = match parts.next()? {
            "arabic" => "arabic",
            "seq" => "seq",
            _ => return None,
        };
        let num = parts.next()?;
        return Some(SourceRefV2::Hadith {
            collection: coll.to_string(),
            scheme,
            number: num.to_string(),
        });
    }
    None
}

fn make_trace(stage: DecisionStage, ir: Option<&QuestionIR>) -> DecisionTrace {
    match ir {
        Some(q) => DecisionTrace {
            first_divergence_stage: stage,
            request_kind: q.request_kind.clone(),
            clause_count: q.clauses.len(),
            candidate_reading_count: q.competing_readings.len(),
            states_explored: q.states_explored,
            budget_exceeded: q.budget_exceeded,
            unresolved_span_count: q
                .competing_readings
                .first()
                .map_or(0, |r| r.unresolved_spans.len()),
            selected_claim_ids: vec![],
            requirement_bindings: vec![],
            retrieval_trace: None,
        },
        None => DecisionTrace {
            first_divergence_stage: stage,
            request_kind: RequestKind::Explain,
            clause_count: 0,
            candidate_reading_count: 0,
            states_explored: 0,
            budget_exceeded: false,
            unresolved_span_count: 0,
            selected_claim_ids: vec![],
            requirement_bindings: vec![],
            retrieval_trace: None,
        },
    }
}

fn abstain_traced(
    req: &AskRequestV2,
    bundle: &QuestionBundle,
    reason: ReasonV2,
    suggestions: Vec<String>,
    stage: DecisionStage,
    ir: Option<&QuestionIR>,
) -> (AnswerReportV2, DecisionTrace) {
    (
        make_abstain(req, bundle, reason, suggestions),
        make_trace(stage, ir),
    )
}

pub(super) struct PropAnalysisV2 {
    pub(super) words: Vec<String>,
    pub(super) din_ambiguous: bool,
    pub(super) din_suggestions: Vec<String>,
    pub(super) matched_topics: Vec<String>,
    pub(super) matched_aliases: Vec<String>,
    pub(super) source_filter: SourceConstraintV2,
    pub(super) source_conflict: bool,
    pub(super) lexeme_conflict: bool,
    pub(super) topic_consumed: Vec<bool>,
    pub(super) unknown_indices: Vec<usize>,
    pub(super) followup: bool,
}

/// Shared pure lexeme / Arabic homograph / source-filter / discontinuous-alias / unknown-word
/// analyzer invoked identically by `v2_grammar::parse_question_v2` and `ask_v2_with_trace_impl`.
pub(super) fn analyze_prop_tokens_v2(
    tokens: &[Tok],
    lexicon: &[LexEntry],
    input_locale: Locale,
    output_locale: Locale,
) -> PropAnalysisV2 {
    let words_ref: Vec<&str> = tokens.iter().map(|t| t.norm.as_str()).collect();
    let mut blocked_din = vec![false; words_ref.len()];
    let mut din_ambiguous = false;
    let mut din_suggestions = Vec::new();
    if input_locale == Locale::Ar {
        for (i, tok) in tokens.iter().enumerate() {
            match classify_arabic_din_token(&tok.raw, &words_ref) {
                Some(ArabicDinReading::Religion) => {
                    blocked_din[i] = true;
                }
                Some(ArabicDinReading::Ambiguous) => {
                    din_ambiguous = true;
                    din_suggestions = match output_locale {
                        Locale::Ar => vec!["ماذا يقول القرآن عن الدَّيْن (القرض)؟".into()],
                        Locale::En => vec!["What does the Quran say about debt?".into()],
                        Locale::Tr => vec!["Kur'an borç hakkında ne diyor?".into()],
                    };
                    break;
                }
                Some(ArabicDinReading::Debt) | None => {}
            }
        }
    }
    let lex_words: Vec<&str> = words_ref
        .iter()
        .enumerate()
        .map(|(i, &w)| {
            if blocked_din[i] {
                "__din_religion__"
            } else {
                w
            }
        })
        .collect();

    let mut matched_topics: Vec<String> = Vec::new();
    let mut matched_aliases: Vec<String> = Vec::new();
    let mut source_filter = SourceConstraintV2::default();
    let mut topic_consumed = vec![false; words_ref.len()];
    let mut consumed = vec![false; words_ref.len()];
    let mut source_consumed = vec![false; words_ref.len()];
    let mut lexeme_conflict = false;
    let mut source_conflict = false;

    let mut pos = 0usize;
    while pos < words_ref.len() {
        match match_best_lexeme(&lex_words[pos..], lexicon, input_locale) {
            Err(_) => {
                lexeme_conflict = true;
                break;
            }
            Ok(Some((entry, len))) => {
                if !matched_topics.contains(&entry.topic_id) {
                    if let Some(idx) = matched_topics
                        .iter()
                        .position(|t| family_of(&entry.topic_id) == t.as_str())
                    {
                        matched_topics[idx] = entry.topic_id.clone();
                        matched_aliases[idx] = entry.raw_alias.clone();
                    } else if !matched_topics
                        .iter()
                        .any(|t| family_of(t) == entry.topic_id.as_str())
                    {
                        matched_topics.push(entry.topic_id.clone());
                        matched_aliases.push(entry.raw_alias.clone());
                    }
                }
                for flag in topic_consumed.iter_mut().skip(pos).take(len) {
                    *flag = true;
                }
                for flag in consumed.iter_mut().skip(pos).take(len) {
                    *flag = true;
                }
                pos += len;
                continue;
            }
            Ok(None) => {}
        }

        if matches!(words_ref[pos], "sahih" | "صحيح" | "al")
            && pos + 1 < words_ref.len()
            && matches!(
                source_word_v2(words_ref[pos + 1], input_locale),
                Some(SourceAtomV2::Bukhari | SourceAtomV2::Muslim | SourceAtomV2::Nawawi)
            )
        {
            consumed[pos] = true;
            source_consumed[pos] = true;
            pos += 1;
            continue;
        }

        if let Some(sf) = source_word_v2(words_ref[pos], input_locale) {
            let is_ar_talking_about = input_locale == Locale::Ar
                && sf == SourceAtomV2::Hadith
                && pos + 1 < words_ref.len()
                && words_ref[pos + 1] == "عن"
                && !(pos > 0 && matches!(words_ref[pos - 1], "في" | "من" | "ورد" | "جاء"))
                && (has_prohibition_cue(&words_ref, Locale::Ar)
                    || has_duty_cue(&words_ref, Locale::Ar));
            if is_ar_talking_about {
                pos += 1;
                continue;
            }
            let is_conj = |w: &str| matches!(w, "ve" | "ile" | "hem" | "and" | "و");
            let is_det = |w: &str| {
                matches!(
                    w,
                    "the" | "a" | "an" | "in" | "from" | "sahih" | "في" | "من" | "صحيح"
                )
            };
            let conj = (pos > 0 && is_conj(words_ref[pos - 1]))
                || (pos > 1 && is_conj(words_ref[pos - 2]) && is_det(words_ref[pos - 1]))
                || (pos > 2
                    && is_conj(words_ref[pos - 3])
                    && is_det(words_ref[pos - 2])
                    && is_det(words_ref[pos - 1]));
            match source_filter.merge(sf, conj) {
                Ok(merged) => source_filter = merged,
                Err(_) => {
                    source_conflict = true;
                    break;
                }
            }
            consumed[pos] = true;
            source_consumed[pos] = true;
            if input_locale == Locale::Ar
                && sf == SourceAtomV2::Quran
                && pos + 1 < words_ref.len()
                && matches!(words_ref[pos + 1], "الكريم" | "العظيم" | "المجيد")
            {
                consumed[pos + 1] = true;
                source_consumed[pos + 1] = true;
                pos += 2;
                continue;
            }
        }
        pos += 1;
    }

    if !lexeme_conflict && !source_conflict && !is_joint_verse_cue(&words_ref, input_locale) {
        if matched_topics.contains(&"anne-baba".to_string())
            && (matched_topics.contains(&"dua".to_string())
                || words_ref.iter().any(|w| {
                    matches!(
                        *w,
                        "dua" | "duasi" | "duasini" | "prayer" | "supplication" | "الدعاء" | "دعاء"
                    )
                }))
        {
            matched_topics = vec!["anne-baba.merhamet-duasi".to_string()];
            matched_aliases.truncate(1);
        } else if matched_topics.contains(&"oruc".to_string())
            && ((matched_topics.contains(&"yolculuk".to_string())
                && words_ref.iter().any(|w| {
                    matches!(
                        *w,
                        "ramazan"
                            | "hasta"
                            | "kaza"
                            | "kolaylik"
                            | "kolayligi"
                            | "istisna"
                            | "ramadan"
                    )
                }))
                || (words_ref
                    .iter()
                    .any(|w| matches!(*w, "kolaylik" | "kolayligi" | "ease" | "رخصة" | "يرخص"))
                    && words_ref.iter().any(|w| {
                        matches!(
                            *w,
                            "yolculuk"
                                | "yolculukta"
                                | "yolcu"
                                | "hasta"
                                | "journey"
                                | "travel"
                                | "سفر"
                                | "مريض"
                                | "مسافر"
                        )
                    })))
        {
            matched_topics = vec!["oruc.kaza-orucu".to_string()];
            matched_aliases.truncate(1);
        }
    }

    if !lexeme_conflict && !source_conflict && matched_topics.len() == 1 {
        let active_tid = matched_topics[0].clone();
        for start in 0..words_ref.len() {
            for entry in lexicon {
                if entry.topic_id == active_tid || family_of(&entry.topic_id) == active_tid.as_str()
                {
                    if let Some(span) = match_lexeme_span(&lex_words[start..], entry, input_locale)
                    {
                        if span >= 2 && (start..start + span).any(|idx| !consumed[idx]) {
                            for flag in topic_consumed.iter_mut().skip(start).take(span) {
                                *flag = true;
                            }
                            for flag in consumed.iter_mut().skip(start).take(span) {
                                *flag = true;
                            }
                            if family_of(&entry.topic_id) == active_tid.as_str() {
                                matched_topics[0] = entry.topic_id.clone();
                                matched_aliases[0] = entry.raw_alias.clone();
                            }
                        }
                    }
                }
            }
        }

        let match_part_at = |pos: usize, part: &[String], loc: Locale| -> bool {
            if pos + part.len() > lex_words.len() {
                return false;
            }
            part.iter().enumerate().all(|(k, lw)| match loc {
                Locale::Tr => tr_word_eq(lw, lex_words[pos + k], k + 1 == part.len()),
                Locale::En => en_word_eq(lw, lex_words[pos + k]),
                Locale::Ar => ar_word_eq(lw, lex_words[pos + k]),
            })
        };
        for entry in lexicon {
            if entry.topic_id != active_tid && family_of(&entry.topic_id) != active_tid.as_str() {
                continue;
            }
            let split: Option<(Vec<String>, Vec<String>)> = match input_locale {
                Locale::Tr => entry
                    .words
                    .iter()
                    .position(|w| matches!(w.as_str(), "ve" | "ile"))
                    .and_then(|k| {
                        if (1..=2).contains(&k) && (1..=2).contains(&(entry.words.len() - k - 1)) {
                            Some((entry.words[..k].to_vec(), entry.words[k + 1..].to_vec()))
                        } else {
                            None
                        }
                    }),
                Locale::En => entry
                    .words
                    .iter()
                    .position(|w| matches!(w.as_str(), "and" | "by"))
                    .and_then(|k| {
                        if (1..=2).contains(&k) && (1..=2).contains(&(entry.words.len() - k - 1)) {
                            Some((entry.words[..k].to_vec(), entry.words[k + 1..].to_vec()))
                        } else {
                            None
                        }
                    }),
                Locale::Ar => {
                    if entry.words.len() == 2
                        && (entry.words[1].starts_with('و') || entry.words[1].starts_with('ب'))
                        && entry.words[1].chars().count() >= 4
                    {
                        Some((vec![entry.words[0].clone()], vec![entry.words[1].clone()]))
                    } else {
                        None
                    }
                }
            };
            let Some((left, right)) = split else {
                continue;
            };
            let left_spans: Vec<(usize, usize)> = (0..lex_words.len())
                .filter(|&p| match_part_at(p, &left, input_locale))
                .map(|p| (p, p + left.len()))
                .collect();
            let right_spans: Vec<(usize, usize)> = (0..lex_words.len())
                .filter(|&p| match_part_at(p, &right, input_locale))
                .map(|p| (p, p + right.len()))
                .collect();
            for &(ls, le) in &left_spans {
                for &(rs, re) in &right_spans {
                    if le <= rs || re <= ls {
                        let left_hit = (ls..le).any(|idx| topic_consumed[idx]);
                        let right_hit = (rs..re).any(|idx| topic_consumed[idx]);
                        if left_hit ^ right_hit {
                            let (ms, me) = if left_hit { (rs, re) } else { (ls, le) };
                            for idx in ms..me {
                                topic_consumed[idx] = true;
                                consumed[idx] = true;
                            }
                        }
                    }
                }
            }
        }
    }

    let mut unknown_indices: Vec<usize> = Vec::new();
    for (i, &w) in words_ref.iter().enumerate() {
        if blocked_din[i] {
            unknown_indices.push(i);
            continue;
        }
        if !consumed[i] && !is_licensed_wrapper(w, input_locale) {
            let has_oruc_topic = matched_topics.iter().any(|t| family_of(t) == "oruc");
            let has_borc_topic = matched_topics.iter().any(|t| family_of(t) == "borc");
            let has_kardeslik_topic = matched_topics.iter().any(|t| family_of(t) == "kardeslik");
            let is_contextual_ok = match input_locale {
                Locale::Tr => {
                    (w == "ayni"
                        && i + 1 < words_ref.len()
                        && matches!(
                            words_ref[i + 1],
                            "ayette" | "surede" | "hadiste" | "kaynakta"
                        ))
                        || (matches!(
                            w,
                            "kelime" | "kelimesi" | "kavram" | "kavrami" | "terim" | "terimi"
                        ) && has_definition_cue(&words_ref, Locale::Tr)
                            && !has_prohibition_cue(&words_ref, Locale::Tr)
                            && !has_duty_cue(&words_ref, Locale::Tr))
                        || (has_oruc_topic && (w == "ramazan" || tr_inflected_noun("ay", w)))
                        || (has_borc_topic
                            && (w.starts_with("darlik")
                                || w.starts_with("zorluk")
                                || w.starts_with("sikinti")))
                        || (has_kardeslik_topic
                            && (matches!(w, "aralarinin" | "aralarini")
                                || tr_inflected_noun("kardes", w)))
                }
                Locale::En => {
                    (w == "same"
                        && i + 1 < words_ref.len()
                        && matches!(
                            words_ref[i + 1],
                            "verse" | "ayah" | "hadith" | "source" | "subject" | "matter" | "topic"
                        ))
                        || (matches!(w, "point" | "aim" | "goal" | "objective")
                            && i + 1 < words_ref.len()
                            && words_ref[i + 1] == "of")
                        || (matches!(w, "word" | "term" | "phrase" | "concept")
                            && has_definition_cue(&words_ref, Locale::En)
                            && !has_prohibition_cue(&words_ref, Locale::En)
                            && !has_duty_cue(&words_ref, Locale::En))
                        || (has_oruc_topic && matches!(w, "ramadan" | "month"))
                        || (has_borc_topic && matches!(w, "hardship" | "difficulty"))
                        || (has_kardeslik_topic && matches!(w, "brother" | "brothers"))
                }
                Locale::Ar => {
                    is_ar_polar_or_not(&words_ref, i)
                        || (w == "اليس"
                            && i + 2 < words_ref.len()
                            && words_ref[i + 1] == "من"
                            && words_ref[i + 2] == "الممكن")
                        || (matched_topics.len() == 1
                            && is_ar_giving_masdar_licensed_for_topic(
                                w,
                                &matched_topics[0],
                                lexicon,
                            ))
                        || (strip_arabic_clitics_ordered(w)
                            .iter()
                            .any(|c| matches!(*c, "كلمة" | "كلمه" | "لفظ" | "عبارة" | "مصطلح"))
                            && has_definition_cue(&words_ref, Locale::Ar)
                            && !has_prohibition_cue(&words_ref, Locale::Ar)
                            && !has_duty_cue(&words_ref, Locale::Ar))
                        || (has_oruc_topic && matches!(w, "رمضان" | "شهر" | "الشهر"))
                        || (has_borc_topic
                            && strip_arabic_clitics_ordered(w)
                                .iter()
                                .any(|c| matches!(*c, "عسرة" | "عسر" | "معسر" | "ضيق")))
                }
            };
            if is_contextual_ok || is_nominalized_or_avoidance_word(w, input_locale) {
                continue;
            }
            unknown_indices.push(i);
        }
    }
    let followup = is_followup_marker(&words_ref, input_locale);

    PropAnalysisV2 {
        words: tokens.iter().map(|t| t.norm.clone()).collect(),
        din_ambiguous,
        din_suggestions,
        matched_topics,
        matched_aliases,
        source_filter,
        source_conflict,
        lexeme_conflict,
        topic_consumed,
        unknown_indices,
        followup,
    }
}

/// Primary V2 execution entry point (`04 §1–§4`).
pub fn ask_v2_impl(engine: &TakhrijEngine, req: &AskRequestV2) -> Result<AnswerReportV2, AskError> {
    ask_v2_with_trace_impl(engine, req).map(|(report, _trace)| report)
}

/// Unified compositional Mimari-5 V2 pipeline returning both the public `AnswerReportV2`
/// and the test/audit-only non-user-text `DecisionTrace`.
pub fn ask_v2_with_trace_impl(
    engine: &TakhrijEngine,
    req: &AskRequestV2,
) -> Result<(AnswerReportV2, DecisionTrace), AskError> {
    // 1. Validate request schema & previous_topic existence in active bundle
    req.validate_schema()?;
    let bundle = engine.question_bundle();
    if let Some(prev) = &req.previous_topic {
        if !bundle.is_known_topic(prev) {
            return Err(AskError::InvalidPreviousTopic(prev.clone()));
        }
    }

    // 2. Semantic length bounds (`04 §1`): >2048 UTF-8 bytes or >80 words -> too_long (never truncate!)
    if req.question.len() > 2048 || req.question.split_whitespace().count() > 80 {
        return Ok(abstain_traced(
            req,
            bundle,
            ReasonV2::TooLong,
            vec![],
            DecisionStage::LanguageParse,
            None,
        ));
    }

    // 2.5 Single unified compositional IR parse (`Mimari-5 §2, §2.1`)
    let ir = parse_question_v2(engine, bundle, req);
    if ir.budget_exceeded {
        return Ok(abstain_traced(
            req,
            bundle,
            ReasonV2::Unsupported,
            vec![],
            DecisionStage::BudgetExceeded,
            Some(&ir),
        ));
    }
    if ir.competing_readings.len() != 1 {
        let sugg = ir
            .competing_readings
            .first()
            .map_or_else(Vec::new, |r| r.suggestions.clone());
        return Ok(abstain_traced(
            req,
            bundle,
            ReasonV2::Ambiguous,
            sugg,
            DecisionStage::Ambiguity,
            Some(&ir),
        ));
    }

    // Canonical clause-trimmed core slice preserving exact byte spans (`§2.1 #4-5`)
    let raw_trimmed = req.question.trim();
    let active_raw = active_core_slice(raw_trimmed, &ir.clauses).unwrap_or(raw_trimmed);
    let discourse = analyze_discourse(active_raw, req.input_locale);
    let conv_raw = discourse.conversational_core;
    let prop_raw = discourse.proposition_core;
    let had_request_lead_in = discourse.had_request_lead_in;

    let conv_tokens = tokenize_for_locale(conv_raw, req.input_locale);
    if conv_tokens.is_empty() {
        return Ok(abstain_traced(
            req,
            bundle,
            ReasonV2::Unsupported,
            vec![],
            DecisionStage::LanguageParse,
            Some(&ir),
        ));
    }

    // 3. Explicit exact-quote or keyword search FIRST so quoted text isn't misread
    //    as personal/negated user speech (`§2.1 #4`).
    match extract_search_query(conv_raw, req.input_locale) {
        Err(reason) => {
            return Ok(abstain_traced(
                req,
                bundle,
                reason,
                vec![],
                DecisionStage::ContentMissing,
                Some(&ir),
            ));
        }
        Ok(Some(sq)) => {
            return match run_search_v2(engine, &sq) {
                Ok(hits) => {
                    let mut evidence = Vec::with_capacity(hits.sources.len());
                    for s in &hits.sources {
                        if let Some(ev) = materialize_evidence(
                            engine,
                            bundle,
                            s,
                            req.output_locale,
                            hits.matched_translation.map(TranslationRequest::Locale),
                        ) {
                            evidence.push(ev);
                        } else {
                            return Ok(abstain_traced(
                                req,
                                bundle,
                                ReasonV2::Unavailable,
                                vec![],
                                DecisionStage::Verification,
                                Some(&ir),
                            ));
                        }
                    }
                    let report = AnswerReportV2 {
                        schema_version: 2,
                        input_locale: req.input_locale,
                        output_locale: req.output_locale,
                        request_sha256: req.request_sha256(),
                        bundle_sha256: bundle.bundle_sha256.clone(),
                        rules_version: bundle.rules_version.clone(),
                        status: AnswerStatus::Answered,
                        mode: AnswerMode::PassageSearch,
                        topic_id: None,
                        topic_label: None,
                        answer: localized_search_header(
                            evidence.len(),
                            hits.match_kind,
                            req.output_locale,
                        ),
                        claims: vec![],
                        evidence,
                        reason: None,
                        suggestions: vec![],
                    };
                    let mut trace = make_trace(DecisionStage::Resolved, Some(&ir));
                    trace.retrieval_trace = Some(hits.retrieval_trace.clone());
                    Ok((report, trace))
                }
                Err(reason) => Ok(abstain_traced(
                    req,
                    bundle,
                    reason,
                    vec![],
                    DecisionStage::ContentMissing,
                    Some(&ir),
                )),
            };
        }
        Ok(None) => {}
    }

    // 4. Syntactically bound personal ruling guard from `QuestionIR` (`§2.1 #4`, `§3.1 #4`).
    //    Viewer recipients on Display/Explain verbs (`bana göster`, `show me`, `أرني`) do NOT set
    //    `has_personal_ruling` unless a deontic subject/personal clause is also present.
    if ir.competing_readings[0].has_personal_ruling {
        return Ok(abstain_traced(
            req,
            bundle,
            ReasonV2::Personal,
            vec![],
            DecisionStage::UnsupportedMeaning,
            Some(&ir),
        ));
    }

    // 5. Explicit reference resolution on syntactically verified viewer-cleaned slice (`§2.1 #4`, `§2.2`)
    let empty_lex: &[LexEntry] = &[];
    let lexicon: &[LexEntry] = bundle
        .lexicons
        .get(&req.input_locale)
        .map(Vec::as_slice)
        .unwrap_or(empty_lex);
    let ref_clean = strip_safe_display_frame_for_ref(
        engine,
        conv_raw,
        req.input_locale,
        bundle.lex_word_set_for(req.input_locale),
    );
    match parse_reference_v2(engine, &ref_clean, req.input_locale, req.output_locale) {
        RefOutcome::Resolved {
            sources,
            explicit_translation,
        } => {
            let mut evidence = Vec::with_capacity(sources.len());
            let mut seen = BTreeSet::new();
            for s in &sources {
                let ev = match materialize_evidence(
                    engine,
                    bundle,
                    s,
                    req.output_locale,
                    explicit_translation,
                ) {
                    Some(e) => e,
                    None => {
                        return Ok(abstain_traced(
                            req,
                            bundle,
                            ReasonV2::Unavailable,
                            vec![],
                            DecisionStage::Verification,
                            Some(&ir),
                        ));
                    }
                };
                if seen.insert((ev.source_id.clone(), ev.edition_id.clone())) {
                    evidence.push(ev);
                }
            }
            let report = AnswerReportV2 {
                schema_version: 2,
                input_locale: req.input_locale,
                output_locale: req.output_locale,
                request_sha256: req.request_sha256(),
                bundle_sha256: bundle.bundle_sha256.clone(),
                rules_version: bundle.rules_version.clone(),
                status: AnswerStatus::Answered,
                mode: AnswerMode::Reference,
                topic_id: None,
                topic_label: None,
                answer: localized_reference_header(evidence.len(), req.output_locale),
                claims: vec![],
                evidence,
                reason: None,
                suggestions: vec![],
            };
            return Ok((report, make_trace(DecisionStage::Resolved, Some(&ir))));
        }
        RefOutcome::Abstain {
            reason,
            suggestions,
        } => {
            return Ok(abstain_traced(
                req,
                bundle,
                reason,
                suggestions,
                DecisionStage::Reference,
                Some(&ir),
            ));
        }
        RefOutcome::NotReference => {}
    }

    let tokens = tokenize_for_locale(prop_raw, req.input_locale);
    if tokens.is_empty() {
        return Ok(abstain_traced(
            req,
            bundle,
            ReasonV2::Unsupported,
            vec![],
            DecisionStage::LanguageParse,
            Some(&ir),
        ));
    }

    let ir_has_meta_speech = ir.competing_readings[0]
        .propositions
        .iter()
        .any(|p| matches!(p.target, ActionTarget::MetaSpeechAct { .. }));

    // 6. False premise, negation flip, verbal negation, unconditional universal quantifier, or mixed-reference interpretive claim
    if has_false_premise_or_negation(&tokens, req.input_locale) || has_unconditional_universal(&ir)
    {
        if !ir_has_meta_speech
            && detect_descriptive_recall_scope(conv_raw, req.input_locale).is_some()
        {
            let (maybe_hits, rtrace) =
                try_descriptive_recall_with_trace(engine, bundle, conv_raw, req.input_locale);
            if let Some(hits) = maybe_hits {
                let mut trace = make_trace(DecisionStage::Resolved, Some(&ir));
                trace.retrieval_trace = rtrace.or_else(|| Some(hits.retrieval_trace.clone()));
                return Ok((build_search_report(engine, req, bundle, hits), trace));
            }
            let (rep, mut trace) = abstain_traced(
                req,
                bundle,
                ReasonV2::UnclearPremise,
                vec![],
                DecisionStage::UnsupportedMeaning,
                Some(&ir),
            );
            trace.retrieval_trace = rtrace;
            return Ok((rep, trace));
        }
        return Ok(abstain_traced(
            req,
            bundle,
            ReasonV2::UnclearPremise,
            vec![],
            DecisionStage::UnsupportedMeaning,
            Some(&ir),
        ));
    }

    // 6.5 & 7. Unified Arabic diacritic homograph, lexeme recognition, source filter, & unknown-word check
    let prop_res = analyze_prop_tokens_v2(&tokens, lexicon, req.input_locale, req.output_locale);
    if prop_res.din_ambiguous {
        return Ok(abstain_traced(
            req,
            bundle,
            ReasonV2::Ambiguous,
            prop_res.din_suggestions,
            DecisionStage::Ambiguity,
            Some(&ir),
        ));
    }
    if prop_res.lexeme_conflict {
        return Ok(abstain_traced(
            req,
            bundle,
            ReasonV2::Ambiguous,
            vec![],
            DecisionStage::Ambiguity,
            Some(&ir),
        ));
    }
    if prop_res.source_conflict {
        return Ok(abstain_traced(
            req,
            bundle,
            ReasonV2::Conflict,
            vec![],
            DecisionStage::UnsupportedMeaning,
            Some(&ir),
        ));
    }
    let words: Vec<&str> = tokens.iter().map(|t| t.norm.as_str()).collect();
    let mut matched_topics = prop_res.matched_topics;
    let mut matched_aliases = prop_res.matched_aliases;
    let source_filter = prop_res.source_filter;
    let topic_consumed = prop_res.topic_consumed;
    let unknown_indices = prop_res.unknown_indices;
    let followup = prop_res.followup;

    // Reject digits remaining inside prose (mixed malformed reference + prose)
    if words.iter().any(|w| w.bytes().any(|b| b.is_ascii_digit())) {
        return Ok(abstain_traced(
            req,
            bundle,
            ReasonV2::UnsupportedRelation,
            vec![],
            DecisionStage::Reference,
            Some(&ir),
        ));
    }

    // Meta-speech-act target ("soru sormak haram mı", "yazı yazmak günah mı", "asking about X")
    // MUST abstain BEFORE `previous_topic` completion or passage_search fallback (`§2.1 #5`, `§3.1 #1`).
    if ir_has_meta_speech
        || (!matched_topics.is_empty()
            && has_meta_speech_target(&words, &topic_consumed, req.input_locale))
    {
        let sugg = matched_topics
            .iter()
            .filter_map(|t| validated_topic_example(bundle, t, req.output_locale))
            .collect();
        return Ok(abstain_traced(
            req,
            bundle,
            ReasonV2::UnclearPremise,
            sugg,
            DecisionStage::UnsupportedMeaning,
            Some(&ir),
        ));
    }

    // Determine active topic(s) vs follow-up context (`previous_topic` fills empty slot ONLY, `§2.1 #5`)
    let using_previous;
    if matched_topics.is_empty() {
        let ir_blocks_prev_fill = ir.competing_readings[0].propositions.iter().any(|p| {
            matches!(
                p.target,
                ActionTarget::MetaSpeechAct { .. }
                    | ActionTarget::NominalizedRuling { .. }
                    | ActionTarget::AvoidanceOf { .. }
            )
        });
        if let Some(prev) = &req.previous_topic {
            if !ir_blocks_prev_fill
                && (followup
                    || !source_filter.is_any()
                    || classify_intent(&words, &[], req.input_locale, had_request_lead_in)
                        .is_some())
            {
                matched_topics.push(prev.clone());
                matched_aliases.push(String::new());
                using_previous = true;
            } else {
                return Ok(abstain_traced(
                    req,
                    bundle,
                    ReasonV2::MissingContext,
                    vec![],
                    DecisionStage::ContentMissing,
                    Some(&ir),
                ));
            }
        } else if followup || !source_filter.is_any() {
            let (maybe_hits, rtrace) =
                try_descriptive_recall_with_trace(engine, bundle, conv_raw, req.input_locale);
            if let Some(hits) = maybe_hits {
                let mut trace = make_trace(DecisionStage::Resolved, Some(&ir));
                trace.retrieval_trace = rtrace.or_else(|| Some(hits.retrieval_trace.clone()));
                return Ok((build_search_report(engine, req, bundle, hits), trace));
            }
            if !followup && !unknown_indices.is_empty() {
                let sugg = suggest_for_unknown(
                    prop_raw,
                    &tokens,
                    &unknown_indices,
                    &matched_topics,
                    lexicon,
                    bundle,
                    req,
                );
                let is_locating = words.iter().any(|w| {
                    matches!(
                        *w,
                        "hangi"
                            | "ayette"
                            | "hadiste"
                            | "geciyor"
                            | "which"
                            | "where"
                            | "mentions"
                            | "contains"
                            | "اي"
                            | "ورد"
                    )
                });
                let reason = if is_locating && sugg.is_empty() {
                    ReasonV2::NoPassage
                } else {
                    ReasonV2::Unsupported
                };
                let (rep, mut trace) = abstain_traced(
                    req,
                    bundle,
                    reason,
                    sugg,
                    DecisionStage::ContentMissing,
                    Some(&ir),
                );
                trace.retrieval_trace = rtrace;
                return Ok((rep, trace));
            }
            let hint = match req.output_locale {
                Locale::Tr => "Hangi konuyla ilgili kaynak arıyorsun?",
                Locale::En => "Which topic are you asking about?",
                Locale::Ar => "عن أي موضوع تسأل؟",
            };
            let (rep, mut trace) = abstain_traced(
                req,
                bundle,
                ReasonV2::MissingContext,
                vec![hint.into()],
                DecisionStage::ContentMissing,
                Some(&ir),
            );
            trace.retrieval_trace = rtrace;
            return Ok((rep, trace));
        } else {
            let (maybe_hits, rtrace) =
                try_descriptive_recall_with_trace(engine, bundle, conv_raw, req.input_locale);
            if let Some(hits) = maybe_hits {
                let mut trace = make_trace(DecisionStage::Resolved, Some(&ir));
                trace.retrieval_trace = rtrace.or_else(|| Some(hits.retrieval_trace.clone()));
                return Ok((build_search_report(engine, req, bundle, hits), trace));
            }
            let sugg = suggest_for_unknown(
                prop_raw,
                &tokens,
                &unknown_indices,
                &matched_topics,
                lexicon,
                bundle,
                req,
            );
            let (rep, mut trace) = abstain_traced(
                req,
                bundle,
                ReasonV2::Unsupported,
                sugg,
                DecisionStage::UnsupportedMeaning,
                Some(&ir),
            );
            trace.retrieval_trace = rtrace;
            return Ok((rep, trace));
        }
    } else {
        using_previous = false;
    }

    if !unknown_indices.is_empty() {
        let has_fiqh_component_noun = !matched_topics.is_empty()
            && unknown_indices.iter().any(|&idx| {
                let w = words[idx];
                match req.input_locale {
                    Locale::Tr => matches!(
                        w,
                        "farzlari" | "sartlari" | "rukunleri" | "sunnetleri" | "vacipleri"
                    ),
                    Locale::En => matches!(w, "pillars" | "conditions" | "prerequisites"),
                    Locale::Ar => strip_arabic_clitics_ordered(w)
                        .iter()
                        .any(|c| matches!(*c, "اركان" | "شروط" | "فروض" | "سنن")),
                }
            });
        let mut rtrace_out = None;
        if !has_fiqh_component_noun {
            let (maybe_hits, rtrace) =
                try_descriptive_recall_with_trace(engine, bundle, conv_raw, req.input_locale);
            if let Some(hits) = maybe_hits {
                let mut trace = make_trace(DecisionStage::Resolved, Some(&ir));
                trace.retrieval_trace = rtrace.or_else(|| Some(hits.retrieval_trace.clone()));
                return Ok((build_search_report(engine, req, bundle, hits), trace));
            }
            rtrace_out = rtrace;
        }
        let sugg = suggest_for_unknown(
            prop_raw,
            &tokens,
            &unknown_indices,
            &matched_topics,
            lexicon,
            bundle,
            req,
        );
        let reason = if matched_topics.is_empty() {
            ReasonV2::Unsupported
        } else {
            ReasonV2::UnsupportedRelation
        };
        let (rep, mut trace) = abstain_traced(
            req,
            bundle,
            reason,
            sugg,
            DecisionStage::UnsupportedMeaning,
            Some(&ir),
        );
        trace.retrieval_trace = rtrace_out;
        return Ok((rep, trace));
    }

    // Unknown words / unsupported relation already handled above; `parse_question_v2`
    // owns `unresolved_spans` directly without wholesale clearing.
    if matched_topics.len() > 2 {
        return Ok(abstain_traced(
            req,
            bundle,
            ReasonV2::Ambiguous,
            vec![],
            DecisionStage::Ambiguity,
            Some(&ir),
        ));
    }

    let Some(intent) = classify_intent(
        &words,
        &matched_topics,
        req.input_locale,
        had_request_lead_in,
    ) else {
        if !ir_has_meta_speech
            && detect_descriptive_recall_scope(conv_raw, req.input_locale).is_some()
        {
            let (maybe_hits, rtrace) =
                try_descriptive_recall_with_trace(engine, bundle, conv_raw, req.input_locale);
            if let Some(hits) = maybe_hits {
                let mut trace = make_trace(DecisionStage::Resolved, Some(&ir));
                trace.retrieval_trace = rtrace.or_else(|| Some(hits.retrieval_trace.clone()));
                return Ok((build_search_report(engine, req, bundle, hits), trace));
            }
        }
        let sugg = matched_topics
            .iter()
            .filter_map(|t| validated_topic_example(bundle, t, req.output_locale))
            .collect();
        return Ok(abstain_traced(
            req,
            bundle,
            ReasonV2::UnsupportedRelation,
            sugg,
            DecisionStage::UnsupportedMeaning,
            Some(&ir),
        ));
    };

    let primary_alias = matched_aliases.first().map(String::as_str).unwrap_or("");
    let frame = detect_proposition_frame(&tokens, &topic_consumed, primary_alias, req.input_locale);

    if matches!(
        intent,
        IntentV2::Duty
            | IntentV2::Prohibition
            | IntentV2::Joint(JointPredicate::Duty | JointPredicate::Prohibition)
    ) && (has_obligated_agent_query(&words, req.input_locale)
        || has_interrogative_actor_query(&ir))
    {
        let sugg = matched_topics
            .iter()
            .filter_map(|t| validated_topic_example(bundle, t, req.output_locale))
            .collect();
        return Ok(abstain_traced(
            req,
            bundle,
            ReasonV2::UnsupportedRelation,
            sugg,
            DecisionStage::UnsupportedMeaning,
            Some(&ir),
        ));
    }

    if let Err(reason) =
        validate_clauses_v2(prop_raw, &words, &matched_topics, req.input_locale, bundle)
    {
        let sugg = matched_topics
            .iter()
            .filter_map(|t| validated_topic_example(bundle, t, req.output_locale))
            .collect();
        return Ok(abstain_traced(
            req,
            bundle,
            reason,
            sugg,
            DecisionStage::Ambiguity,
            Some(&ir),
        ));
    }

    for tid in &matched_topics {
        if let Err(reason) = is_intent_licensed(bundle, tid, intent, frame) {
            let sugg = validated_topic_example(bundle, tid, req.output_locale)
                .map(|s| vec![s])
                .unwrap_or_default();
            return Ok(abstain_traced(
                req,
                bundle,
                reason,
                sugg,
                DecisionStage::UnsupportedMeaning,
                Some(&ir),
            ));
        }
    }

    let effective_intent = match (intent, frame.nominalized) {
        (IntentV2::Evidence, Some(NominalizedPredicate::Prohibition)) => IntentV2::Prohibition,
        (IntentV2::Evidence, Some(NominalizedPredicate::Duty)) => IntentV2::Duty,
        _ => intent,
    };

    let queried_relation = effective_intent.to_relation_kind();

    // 8. Resolve candidate claims from the canonical graph (including mandatory companion exceptions)
    let (resolved_topic_id, mut selected_claims): (Option<String>, Vec<&GraphClaimEntry>) =
        if matched_topics.len() == 2 {
            if !matches!(effective_intent, IntentV2::Joint(_)) {
                return Ok(abstain_traced(
                    req,
                    bundle,
                    ReasonV2::Ambiguous,
                    vec![],
                    DecisionStage::Ambiguity,
                    Some(&ir),
                ));
            }
            let c1 = bundle.allowed_claims(&matched_topics[0]);
            let c2 = bundle.allowed_claims(&matched_topics[1]);
            let s1: BTreeSet<&str> = c1
                .iter()
                .filter(|c| {
                    source_filter.accepts(&c.source_id) && effective_intent.accepts_kind(c.kind)
                })
                .map(|c| c.source_id.as_str())
                .collect();
            let s2: BTreeSet<&str> = c2
                .iter()
                .filter(|c| {
                    source_filter.accepts(&c.source_id) && effective_intent.accepts_kind(c.kind)
                })
                .map(|c| c.source_id.as_str())
                .collect();
            let shared: BTreeSet<&str> = s1.intersection(&s2).copied().collect();
            if shared.is_empty() {
                return Ok(abstain_traced(
                    req,
                    bundle,
                    ReasonV2::SourceUnavailable,
                    vec![],
                    DecisionStage::UnsupportedMeaning,
                    Some(&ir),
                ));
            }
            let mut chosen = Vec::new();
            for list in [c1, c2] {
                for c in list {
                    if shared.contains(c.source_id.as_str())
                        && effective_intent.accepts_kind(c.kind)
                        && !chosen
                            .iter()
                            .any(|x: &&GraphClaimEntry| x.claim_id == c.claim_id)
                    {
                        chosen.push(c);
                    }
                }
            }
            let chosen_sources: Vec<&str> = chosen.iter().map(|c| c.source_id.as_str()).collect();
            if !source_filter.is_satisfied_by(&chosen_sources) {
                return Ok(abstain_traced(
                    req,
                    bundle,
                    ReasonV2::SourceUnavailable,
                    vec![],
                    DecisionStage::UnsupportedMeaning,
                    Some(&ir),
                ));
            }
            chosen.sort_by(|a, b| a.claim_id.cmp(&b.claim_id));
            (None, chosen)
        } else {
            let tid = &matched_topics[0];
            let all_allowed = bundle.allowed_claims(tid);
            let source_matched: Vec<&GraphClaimEntry> = all_allowed
                .into_iter()
                .filter(|c| source_filter.accepts(&c.source_id))
                .collect();
            if source_matched.is_empty() {
                return Ok(abstain_traced(
                    req,
                    bundle,
                    ReasonV2::SourceUnavailable,
                    vec![],
                    DecisionStage::UnsupportedMeaning,
                    Some(&ir),
                ));
            }

            let mut filtered: Vec<&GraphClaimEntry> = source_matched
                .iter()
                .copied()
                .filter(|c| effective_intent.accepts_kind(c.kind))
                .collect();
            if filtered.is_empty() {
                return Ok(abstain_traced(
                    req,
                    bundle,
                    ReasonV2::UnsupportedRelation,
                    vec![],
                    DecisionStage::UnsupportedMeaning,
                    Some(&ir),
                ));
            }
            let filtered_sources: Vec<&str> =
                filtered.iter().map(|c| c.source_id.as_str()).collect();
            if !source_filter.is_satisfied_by(&filtered_sources) {
                return Ok(abstain_traced(
                    req,
                    bundle,
                    ReasonV2::SourceUnavailable,
                    vec![],
                    DecisionStage::UnsupportedMeaning,
                    Some(&ir),
                ));
            }
            filtered.sort_by(|a, b| {
                a.order
                    .cmp(&b.order)
                    .then_with(|| a.claim_id.cmp(&b.claim_id))
            });

            let mut final_topic_id = tid.clone();
            if (using_previous || intent == IntentV2::Exception) && !tid.contains('.') {
                let chosen_set: BTreeSet<&str> =
                    filtered.iter().map(|c| c.claim_id.as_str()).collect();
                if let Some(child_ids) = bundle.scopes_by_parent.get(tid) {
                    let matching_scopes: Vec<&String> = child_ids
                        .iter()
                        .filter(|sid| {
                            bundle.scope_by_id.get(*sid).is_some_and(|sc| {
                                let sc_set: BTreeSet<&str> =
                                    sc.claim_ids.iter().map(String::as_str).collect();
                                sc_set == chosen_set
                            })
                        })
                        .collect();
                    if matching_scopes.len() == 1 {
                        final_topic_id = matching_scopes[0].clone();
                    }
                }
            }
            (Some(final_topic_id), filtered)
        };

    // Enforce mandatory companion exceptions (`Audit-5 §2`) on deontic rulings (`Duty`/`Prohibition`).
    // User source filters that exclude a mandatory companion exception abstain (`SourceUnavailable`).
    if queried_relation.requires_companion_exceptions() {
        let mut comp_ids: BTreeSet<String> = BTreeSet::new();
        for c in &selected_claims {
            if matches!(c.kind, Kind::Duty | Kind::Prohibition) {
                if let Some(scope) = bundle.claim_scopes.get(&c.claim_id) {
                    for cid in &scope.companion_exception_ids {
                        comp_ids.insert(cid.clone());
                    }
                }
            }
        }
        let mut companions: Vec<&GraphClaimEntry> = Vec::new();
        for cid in comp_ids {
            let Some(comp_claim) = bundle.claim_by_id.get(&cid) else {
                return Ok(abstain_traced(
                    req,
                    bundle,
                    ReasonV2::Unavailable,
                    vec![],
                    DecisionStage::Verification,
                    Some(&ir),
                ));
            };
            if !source_filter.accepts(&comp_claim.source_id) {
                return Ok(abstain_traced(
                    req,
                    bundle,
                    ReasonV2::SourceUnavailable,
                    vec![],
                    DecisionStage::UnsupportedMeaning,
                    Some(&ir),
                ));
            }
            if !selected_claims
                .iter()
                .any(|c| c.claim_id == comp_claim.claim_id)
            {
                companions.push(comp_claim);
            }
        }
        companions.sort_by(|a, b| {
            a.order
                .cmp(&b.order)
                .then_with(|| a.claim_id.cmp(&b.claim_id))
        });
        selected_claims.extend(companions);
    }

    // 9. Independent data-only semantic verification (`Mimari-5 §3.1 #1-5`)
    let queried_target = if frame.is_meta_utterance {
        ActionTarget::MetaSpeechAct {
            about_topic_id: matched_topics.first().cloned(),
        }
    } else if matched_topics.len() == 2 {
        ActionTarget::JointTopicActions {
            first_topic_id: matched_topics[0].clone(),
            second_topic_id: matched_topics[1].clone(),
        }
    } else if let Some(tid) = matched_topics.first() {
        ActionTarget::BaseTopicAction {
            topic_id: tid.clone(),
        }
    } else {
        ActionTarget::Unresolved
    };

    let v_input = VerificationInput {
        request: req,
        ir: &ir,
        selected_claims: &selected_claims,
        matched_topics: &matched_topics,
        queried_relation,
        queried_target: &queried_target,
        source_constraint: source_filter.into_ir(),
    };
    let bindings = match verify_semantic_support(engine, bundle, &v_input) {
        Ok(b) => b,
        Err((stage, reason)) => {
            let sugg = if matches!(
                reason,
                ReasonV2::UnsupportedRelation | ReasonV2::UnclearPremise
            ) {
                matched_topics
                    .iter()
                    .filter_map(|t| validated_topic_example(bundle, t, req.output_locale))
                    .collect()
            } else {
                vec![]
            };
            return Ok(abstain_traced(req, bundle, reason, sugg, stage, Some(&ir)));
        }
    };

    // 10. Materialize verified answer & evidence
    let mut evidence: Vec<EvidenceV2> = Vec::new();
    let mut ev_index_map: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut claims_out: Vec<ClaimV2> = Vec::with_capacity(selected_claims.len());

    for claim in &selected_claims {
        let Some(approved_text) = bundle.approved_claim_text(&claim.claim_id, req.output_locale)
        else {
            return Ok(abstain_traced(
                req,
                bundle,
                ReasonV2::ReviewPending,
                vec![],
                DecisionStage::ReviewPending,
                Some(&ir),
            ));
        };
        let Some(ar_anchor) = bundle.primary_arabic_evidence.get(&claim.claim_id) else {
            return Ok(abstain_traced(
                req,
                bundle,
                ReasonV2::ReviewPending,
                vec![],
                DecisionStage::ReviewPending,
                Some(&ir),
            ));
        };
        let Some(src_ref) = parse_source_id_to_ref(&ar_anchor.source_id) else {
            return Ok(abstain_traced(
                req,
                bundle,
                ReasonV2::Unavailable,
                vec![],
                DecisionStage::Verification,
                Some(&ir),
            ));
        };
        let Some(ev) = materialize_evidence(engine, bundle, &src_ref, req.output_locale, None)
        else {
            return Ok(abstain_traced(
                req,
                bundle,
                ReasonV2::Unavailable,
                vec![],
                DecisionStage::Verification,
                Some(&ir),
            ));
        };

        let key = (ev.source_id.clone(), ev.edition_id.clone());
        let ev_idx = if let Some(&existing) = ev_index_map.get(&key) {
            existing
        } else {
            if evidence.len() >= 10 {
                return Ok(abstain_traced(
                    req,
                    bundle,
                    ReasonV2::Ambiguous,
                    vec![],
                    DecisionStage::Ambiguity,
                    Some(&ir),
                ));
            }
            let idx = evidence.len();
            evidence.push(ev);
            ev_index_map.insert(key, idx);
            idx
        };

        claims_out.push(ClaimV2 {
            claim_id: claim.claim_id.clone(),
            kind: claim.kind,
            text: approved_text.to_string(),
            evidence_index: ev_idx,
            anchor: AnchorV2 {
                start_byte: ar_anchor.start_byte,
                end_byte: ar_anchor.end_byte,
                quote: ar_anchor.anchor.clone(),
            },
        });
    }

    let topic_label = match &resolved_topic_id {
        Some(tid) => match bundle.topic_label(tid, req.output_locale) {
            Some(label) => Some(label.to_string()),
            None => {
                return Ok(abstain_traced(
                    req,
                    bundle,
                    ReasonV2::ReviewPending,
                    vec![],
                    DecisionStage::ReviewPending,
                    Some(&ir),
                ));
            }
        },
        None => None,
    };

    let answer = claims_out
        .iter()
        .map(|c| format!("{} [{}]", c.text, c.evidence_index + 1))
        .collect::<Vec<_>>()
        .join(" ");

    let mut trace = make_trace(DecisionStage::Resolved, Some(&ir));
    trace.selected_claim_ids = claims_out.iter().map(|c| c.claim_id.clone()).collect();
    trace.requirement_bindings = bindings;

    Ok((
        AnswerReportV2 {
            schema_version: 2,
            input_locale: req.input_locale,
            output_locale: req.output_locale,
            request_sha256: req.request_sha256(),
            bundle_sha256: bundle.bundle_sha256.clone(),
            rules_version: bundle.rules_version.clone(),
            status: AnswerStatus::Answered,
            mode: AnswerMode::GroundedAnswer,
            topic_id: resolved_topic_id,
            topic_label,
            answer,
            claims: claims_out,
            evidence,
            reason: None,
            suggestions: vec![],
        },
        trace,
    ))
}

/// Strict V2 deterministic replay verifier (`04 §3`).
pub fn verify_answer_v2_impl(
    engine: &TakhrijEngine,
    req: &AskRequestV2,
    report: &AnswerReportV2,
) -> Result<VerifyResultV2, AskError> {
    // 1. Strict schema validation on BOTH request and report
    req.validate_schema()?;
    report.validate_schema()?;
    let bundle = engine.question_bundle();
    if let Some(prev) = &req.previous_topic {
        if !bundle.is_known_topic(prev) {
            return Err(AskError::InvalidPreviousTopic(prev.clone()));
        }
    }

    // 2. Request digest & locale binding
    if report.request_sha256 != req.request_sha256()
        || report.input_locale != req.input_locale
        || report.output_locale != req.output_locale
    {
        return Ok(VerifyResultV2::fail(VerifyCodeV2::RequestMismatch));
    }

    // 3. Rules version binding
    if report.rules_version != bundle.rules_version {
        return Ok(VerifyResultV2::fail(VerifyCodeV2::RulesMismatch));
    }

    // 4. Active bundle digest binding (automatically rejects dev-fixture reports in prod!)
    if report.bundle_sha256 != bundle.bundle_sha256 {
        return Ok(VerifyResultV2::fail(VerifyCodeV2::BundleMismatch));
    }

    // 5. Abstained reports are never positively verified (`04 §3.3`)
    if report.status != AnswerStatus::Answered || report.mode == AnswerMode::Abstained {
        return Ok(VerifyResultV2::fail(VerifyCodeV2::NotAnswered));
    }

    // 6. Independently re-verify every evidence record & anchor byte slice from embedded primary corpus
    let mut seen_ev = BTreeSet::new();
    for ev in &report.evidence {
        if !seen_ev.insert((ev.source_id.as_str(), ev.edition_id.as_str())) {
            return Ok(VerifyResultV2::fail(VerifyCodeV2::EvidenceMismatch));
        }
        let Some(src_ref) = parse_source_id_to_ref(&ev.source_id) else {
            return Ok(VerifyResultV2::fail(VerifyCodeV2::EvidenceMismatch));
        };
        let tr_override = match &ev.translation {
            Some(t) => Some(TranslationRequest::Locale(t.locale)),
            None => Some(TranslationRequest::ArabicOnly),
        };
        let Some(fresh) =
            materialize_evidence(engine, bundle, &src_ref, report.output_locale, tr_override)
        else {
            return Ok(VerifyResultV2::fail(VerifyCodeV2::EvidenceMismatch));
        };
        if ev.edition_id != fresh.edition_id || ev.arabic != fresh.arabic {
            return Ok(VerifyResultV2::fail(VerifyCodeV2::EvidenceMismatch));
        }
        if let Some(tr) = &ev.translation {
            if tr.text == ev.arabic {
                return Ok(VerifyResultV2::fail(VerifyCodeV2::EvidenceMismatch));
            }
            match &fresh.translation {
                Some(ftr)
                    if ftr.locale == tr.locale
                        && ftr.edition_id == tr.edition_id
                        && ftr.text == tr.text => {}
                _ => return Ok(VerifyResultV2::fail(VerifyCodeV2::EvidenceMismatch)),
            }
        }
    }

    let mut referenced = BTreeSet::new();
    for c in &report.claims {
        let Some(ev) = report.evidence.get(c.evidence_index) else {
            return Ok(VerifyResultV2::fail(VerifyCodeV2::EvidenceMismatch));
        };
        referenced.insert(c.evidence_index);
        let sb = c.anchor.start_byte;
        let eb = c.anchor.end_byte;
        if sb >= eb
            || eb > ev.arabic.len()
            || !ev.arabic.is_char_boundary(sb)
            || !ev.arabic.is_char_boundary(eb)
            || ev.arabic[sb..eb] != c.anchor.quote
        {
            return Ok(VerifyResultV2::fail(VerifyCodeV2::EvidenceMismatch));
        }
        // Verify claim -> source_id binding against bundle
        match bundle.claim_by_id.get(&c.claim_id) {
            Some(gc) if gc.source_id == ev.source_id && gc.kind == c.kind => {}
            _ => return Ok(VerifyResultV2::fail(VerifyCodeV2::EvidenceMismatch)),
        }
    }
    let ir = parse_question_v2(engine, bundle, req);
    let requires_companions = ir.competing_readings.first().is_some_and(|r| {
        r.propositions
            .iter()
            .any(|p| p.relation.requires_companion_exceptions())
    });
    if report.mode == AnswerMode::GroundedAnswer
        && (referenced.len() != report.evidence.len()
            || !verify_bindings_against_bundle(
                bundle,
                &report.claims,
                &report.evidence,
                &report.answer,
                report.output_locale,
                requires_companions,
            ))
    {
        return Ok(VerifyResultV2::fail(VerifyCodeV2::EvidenceMismatch));
    }

    // 7. Full deterministic replay from scratch and exact structural comparison
    let actual = ask_v2_impl(engine, req)?;
    if actual != *report {
        return Ok(VerifyResultV2::fail(VerifyCodeV2::ReportMismatch));
    }

    Ok(VerifyResultV2::ok())
}
