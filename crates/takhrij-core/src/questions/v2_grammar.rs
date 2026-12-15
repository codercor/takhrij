//! Compositional trilingual (`TR / EN / AR`) phrase/clause grammar building `QuestionIR`
//! from the shared finite-state token stream (`Mimari-5 §2, §2.1, §2.2`).
//!
//! Strictly zero whole-sentence pattern matching, zero network/LLM, deterministic `BTreeMap`/`BTreeSet`
//! canonical ordering, and explicit budget bounds (`MAX_READINGS_PER_SPAN = 16`, `MAX_STATES_PER_REQUEST = 4096`).

use std::collections::BTreeSet;

use crate::TakhrijEngine;

use super::Kind;
use super::bundle::QuestionBundle;
use super::contract::{AskRequestV2, Locale, ReasonV2};
use super::v2_discourse::analyze_discourse;
use super::v2_engine::{
    ClauseConflictOutcome, IntentV2, JointPredicate, LexEntry, NominalizedPredicate,
    analyze_clause_conflicts_v2, analyze_prop_tokens_v2, classify_intent, detect_proposition_frame,
    has_false_premise_or_negation, has_meta_speech_target, has_obligated_agent_query,
    is_ar_info_speech_stem, is_ar_polar_or_not, is_avoidance_scope, is_en_info_speech_word,
    is_joint_verse_cue, is_tr_meta_action_word, is_tr_polar_whether_pair, tokenize_for_locale,
    validated_topic_example,
};
use super::v2_ir::{
    ActionTarget, ActorKind, ByteSpan, ClauseSpan, ConditionKind, ExceptionKind,
    MAX_READINGS_PER_SPAN, MAX_STATES_PER_REQUEST, ModalityKind, MorphCandidate, MorphRole,
    PolarityKind, Proposition, QuantifierKind, QuestionIR, QuestionReading, RecipientKind,
    RelationKind, RequestKind, SpanBinding, SpanClass, TokenSpan,
};
use super::v2_morphology::{analyze_tokens_v2_with_lex_words, tr_analyze_verb, tr_nominal_lemmas};
use super::v2_references::{RefOutcome, parse_reference_v2};
use super::v2_retrieval::extract_search_query;

fn is_any_digit(c: char) -> bool {
    c.is_ascii_digit()
        || ('\u{0660}'..='\u{0669}').contains(&c)
        || ('\u{06F0}'..='\u{06F9}').contains(&c)
}

fn has_any_digit(s: &str) -> bool {
    s.chars().any(is_any_digit)
}

fn token_has_role(tok: &TokenSpan, pred: impl Fn(&MorphRole) -> bool) -> bool {
    tok.analyses.iter().any(|cand| cand.roles.iter().any(&pred))
}

fn token_is_first_person(tok: &TokenSpan) -> bool {
    tok.analyses.iter().any(|c| c.is_first_person)
}

fn is_frame_only_token(
    tok: &TokenSpan,
    allow_viewer_pronoun: bool,
    allow_1p_inquiry: bool,
) -> bool {
    if tok.in_quotes || tok.analyses.is_empty() {
        return false;
    }
    let has_blocking_semantic_role = token_has_role(tok, |r| {
        matches!(
            r,
            MorphRole::TopicLexeme
                | MorphRole::DeonticPredicate(_)
                | MorphRole::NominalizedRulingMarker(_)
                | MorphRole::PronounAgentInterrogative
                | MorphRole::UniversalQuantifier
                | MorphRole::ConditionalMarker
                | MorphRole::ExceptionMarker
                | MorphRole::NegationMarker
                | MorphRole::PurposeMarker
                | MorphRole::AvoidanceNoun
                | MorphRole::FiqhDetailNoun
                | MorphRole::QuranTypeNoun
                | MorphRole::HadithTypeNoun
                | MorphRole::ContentVerb
        )
    });
    if has_blocking_semantic_role {
        return false;
    }
    if token_has_role(tok, |r| matches!(r, MorphRole::PronounSpeakerSubject)) {
        if allow_viewer_pronoun
            && token_has_role(tok, |r| matches!(r, MorphRole::PronounSpeakerViewer))
        {
            return true;
        }
        if allow_1p_inquiry
            && matches!(
                tok.norm.as_str(),
                "i" | "i'd" | "id" | "سؤالي" | "اود" | "أود" | "لدي"
            )
        {
            return true;
        }
        return false;
    }
    if token_is_first_person(tok) && !allow_1p_inquiry {
        return token_has_role(tok, |r| {
            matches!(
                r,
                MorphRole::PronounSpeakerViewer | MorphRole::NeutralConnector
            )
        });
    }
    token_has_role(tok, |r| {
        matches!(
            r,
            MorphRole::DisplayVerb
                | MorphRole::ExplainVerb
                | MorphRole::NeutralConnector
                | MorphRole::Punctuation
                | MorphRole::PronounSpeakerViewer
        )
    })
}

/// Splits non-quoted tokens into clause ranges at sentence/cataphoric punctuation boundaries.
fn segment_clauses(raw: &str, tokens: &[TokenSpan], quote_spans: &[ByteSpan]) -> Vec<ClauseSpan> {
    if tokens.is_empty() {
        return vec![];
    }
    let is_inside_quote = |pos: usize| {
        quote_spans
            .iter()
            .any(|q| pos >= q.start_byte && pos < q.end_byte)
    };

    let mut cut_bytes: Vec<usize> = Vec::new();
    for (idx, ch) in raw.char_indices() {
        if is_inside_quote(idx) {
            continue;
        }
        let is_colon_between_digits = ch == ':'
            && raw[..idx].chars().next_back().is_some_and(is_any_digit)
            && raw[idx + 1..].chars().next().is_some_and(is_any_digit);
        if is_colon_between_digits {
            continue;
        }
        if matches!(ch, '.' | '!' | '?' | '؟' | ':' | ';' | '؛' | ',' | '،') {
            // Skip numeric decimal dot (`2699.01`)
            if ch == '.'
                && raw[..idx].chars().next_back().is_some_and(is_any_digit)
                && raw[idx + 1..].chars().next().is_some_and(is_any_digit)
            {
                continue;
            }
            cut_bytes.push(idx + ch.len_utf8());
        }
    }

    let expand_quotes = |mut s: usize, mut e: usize| -> (usize, usize) {
        for q in quote_spans {
            if q.start_byte < e && q.end_byte > s {
                s = s.min(q.start_byte);
                e = e.max(q.end_byte);
            }
        }
        (s, e)
    };

    let mut clauses = Vec::new();
    let mut tok_start = 0usize;
    let mut c_idx = 0usize;
    for cut in cut_bytes {
        let mut tok_end = tok_start;
        while tok_end < tokens.len() && tokens[tok_end].span.end_byte <= cut {
            tok_end += 1;
        }
        if tok_end > tok_start {
            let (cs, ce) = expand_quotes(
                tokens[tok_start].span.start_byte,
                tokens[tok_end - 1].span.end_byte,
            );
            clauses.push(ClauseSpan {
                index: c_idx,
                span: ByteSpan::new(cs, ce),
                token_range: (tok_start, tok_end),
                is_speech_frame: false,
            });
            c_idx += 1;
            tok_start = tok_end;
        }
    }
    if tok_start < tokens.len() {
        let (cs, ce) = expand_quotes(
            tokens[tok_start].span.start_byte,
            tokens[tokens.len() - 1].span.end_byte,
        );
        clauses.push(ClauseSpan {
            index: c_idx,
            span: ByteSpan::new(cs, ce),
            token_range: (tok_start, tokens.len()),
            is_speech_frame: false,
        });
    }
    clauses
}

/// Identifies standalone leading inquiry/greeting clauses and standalone trailing gratitude clauses
/// without stripping inside quotes or discarding any religious topic/predicate/coordinate/negation.
fn mark_peripheral_frame_clauses(
    raw: &str,
    tokens: &mut [TokenSpan],
    clauses: &mut [ClauseSpan],
    locale: Locale,
) {
    if clauses.len() <= 1 {
        return;
    }
    let is_pure_gratitude_or_greeting = |slice_toks: &[TokenSpan]| {
        if slice_toks.iter().any(|t| has_any_digit(&t.raw)) {
            return false;
        }
        let has_grat_or_greet = slice_toks.iter().any(|t| match locale {
            Locale::Tr => matches!(
                t.norm.as_str(),
                "tesekkur"
                    | "tesekkurler"
                    | "merhaba"
                    | "merhabalar"
                    | "selam"
                    | "selamlar"
                    | "gunaydin"
                    | "sag"
                    | "simdiden"
            ),
            Locale::En => matches!(
                t.norm.as_str(),
                "thanks" | "thank" | "appreciate" | "hello" | "hi" | "greetings"
            ),
            Locale::Ar => matches!(
                t.norm.as_str(),
                "شكرا"
                    | "شكراً"
                    | "السلام"
                    | "اهلا"
                    | "أهلا"
                    | "مرحبا"
                    | "جزاكم"
                    | "جزاك"
            ),
        });
        has_grat_or_greet
            && slice_toks
                .iter()
                .all(|t| is_frame_only_token(t, true, true))
    };

    let is_cataphoric_inquiry_prefix = |slice_toks: &[TokenSpan], end_byte: usize| {
        if slice_toks.iter().any(|t| has_any_digit(&t.raw)) {
            return false;
        }
        let followed_by_colon_or_comma = raw[end_byte..].trim_start().starts_with([':', ',', '،']);
        let is_standalone_question_lead_in = raw[end_byte..].trim_start().starts_with('.')
            && slice_toks.iter().any(|t| {
                matches!(
                    t.norm.as_str(),
                    "question" | "soru" | "sorum" | "sualim" | "سؤال" | "سؤالي"
                )
            });
        if !followed_by_colon_or_comma && !is_standalone_question_lead_in {
            return false;
        }
        let has_inquiry_head = slice_toks.iter().any(|t| {
            token_has_role(t, |r| {
                matches!(r, MorphRole::ExplainVerb | MorphRole::DisplayVerb)
            }) || matches!(
                t.norm.as_str(),
                "merak"
                    | "soru"
                    | "sorum"
                    | "su"
                    | "sualim"
                    | "bilgi"
                    | "danis"
                    | "question"
                    | "سؤال"
                    | "سؤالي"
                    | "اود"
                    | "أود"
            )
        });
        let tr_inquiry_clause_ok = locale == Locale::Tr
            && followed_by_colon_or_comma
            && slice_toks.iter().all(|t| {
                is_frame_only_token(t, true, true)
                    || (!t.in_quotes
                        && !token_has_role(t, |r| {
                            matches!(
                                r,
                                MorphRole::TopicLexeme
                                    | MorphRole::DeonticPredicate(_)
                                    | MorphRole::NominalizedRulingMarker(_)
                                    | MorphRole::PronounAgentInterrogative
                                    | MorphRole::UniversalQuantifier
                                    | MorphRole::ConditionalMarker
                                    | MorphRole::ExceptionMarker
                                    | MorphRole::NegationMarker
                                    | MorphRole::PurposeMarker
                                    | MorphRole::AvoidanceNoun
                                    | MorphRole::FiqhDetailNoun
                                    | MorphRole::QuranTypeNoun
                                    | MorphRole::HadithTypeNoun
                                    | MorphRole::PronounSpeakerSubject
                            )
                        })
                        && (tr_nominal_lemmas(&t.norm).iter().any(|lm| {
                            matches!(
                                lm.as_str(),
                                "konu" | "husus" | "bilgi" | "soru" | "sorum" | "sual"
                            )
                        }) || tr_analyze_verb(&t.norm).iter().any(|vp| {
                            !vp.is_negated
                                && matches!(
                                    vp.stem.as_str(),
                                    "al" | "danis"
                                        | "sor"
                                        | "iste"
                                        | "ist"
                                        | "ogren"
                                        | "et"
                                        | "ver"
                                )
                        })))
            });
        has_inquiry_head
            && (tr_inquiry_clause_ok
                || slice_toks
                    .iter()
                    .all(|t| is_frame_only_token(t, true, true)))
    };

    let mut active_start = 0usize;
    let mut active_end = clauses.len();

    // Trim trailing gratitude clauses from the right (keeping >= 1 active clause)
    while active_end - active_start > 1 {
        let idx = active_end - 1;
        let (s, e) = clauses[idx].token_range;
        if is_pure_gratitude_or_greeting(&tokens[s..e]) {
            clauses[idx].is_speech_frame = true;
            for tok in &mut tokens[s..e] {
                tok.assigned_class = SpanClass::ProvenDiscourseFrame;
            }
            active_end -= 1;
        } else {
            break;
        }
    }

    // Trim leading greeting / cataphoric meta-inquiry clauses from the left
    while active_end - active_start > 1 {
        let idx = active_start;
        let (s, e) = clauses[idx].token_range;
        if is_pure_gratitude_or_greeting(&tokens[s..e])
            || is_cataphoric_inquiry_prefix(&tokens[s..e], clauses[idx].span.end_byte)
        {
            clauses[idx].is_speech_frame = true;
            for tok in &mut tokens[s..e] {
                tok.assigned_class = SpanClass::ProvenDiscourseFrame;
            }
            active_start += 1;
        } else {
            break;
        }
    }
}

/// Checks syntactic dependency inside an active clause to separate:
/// - `SpeakerAsViewer` (`1:1 ayetini bana gösterebilir misin?`, `Can you show me 1:1?`, `أرني الآية 1:1`)
/// - `SpeakerAsSubject` (`İhlas 112:1 bana oruç tutmayı emrediyor mu?`, `Am I required to fast?`, `هل يجب علي الصيام؟`)
pub fn evaluate_clause_personal_binding(clause_toks: &[TokenSpan], locale: Locale) -> (bool, bool) {
    let has_deontic_pred = clause_toks.iter().any(|t| {
        !t.in_quotes && token_has_role(t, |r| matches!(r, MorphRole::DeonticPredicate(_)))
    });
    let has_deontic_or_topic = has_deontic_pred
        || clause_toks.iter().any(|t| {
            !t.in_quotes
                && token_has_role(t, |r| {
                    matches!(
                        r,
                        MorphRole::TopicLexeme | MorphRole::NominalizedRulingMarker(_)
                    )
                })
        });
    let has_display_or_explain_verb = clause_toks.iter().any(|t| {
        !t.in_quotes
            && token_has_role(t, |r| {
                matches!(r, MorphRole::DisplayVerb | MorphRole::ExplainVerb)
            })
    });
    let has_ref_anchor_cues = (clause_toks.iter().any(|t| has_any_digit(&t.raw))
        || clause_toks.iter().any(|t| {
            !t.in_quotes
                && matches!(
                    t.norm.as_str(),
                    "ilk"
                        | "birinci"
                        | "ikinci"
                        | "ucuncu"
                        | "dorduncu"
                        | "besinci"
                        | "son"
                        | "sonuncu"
                        | "first"
                        | "second"
                        | "third"
                        | "fourth"
                        | "fifth"
                        | "last"
                        | "final"
                        | "اول"
                        | "الاول"
                        | "الاولي"
                        | "اولي"
                        | "الاولى"
                        | "ثاني"
                        | "الثاني"
                        | "ثانية"
                        | "الثانية"
                        | "ثالث"
                        | "الثالث"
                        | "ثالثة"
                        | "الثالثة"
                        | "رابع"
                        | "الرابع"
                        | "رابعة"
                        | "الرابعة"
                        | "خامس"
                        | "الخامس"
                        | "خامسة"
                        | "الخامسة"
                        | "اخر"
                        | "الاخير"
                        | "اخير"
                        | "الاخيرة"
                        | "اخيرة"
                )
        }))
        && clause_toks.iter().any(|t| {
            !t.in_quotes
                && token_has_role(t, |r| {
                    matches!(
                        r,
                        MorphRole::QuranTypeNoun
                            | MorphRole::HadithTypeNoun
                            | MorphRole::TextUnitNoun
                    )
                })
        });

    let mut has_personal_ruling = false;
    let mut has_viewer_recipient = false;

    for (i, t) in clause_toks.iter().enumerate() {
        if t.in_quotes || t.assigned_class == SpanClass::ProvenDiscourseFrame {
            continue;
        }
        let is_unambig_subject =
            token_has_role(t, |r| matches!(r, MorphRole::PronounSpeakerSubject))
                && !token_has_role(t, |r| matches!(r, MorphRole::PronounSpeakerViewer));

        // 1sg content verb (`tutmam`, `yapmalıyım`), plus unstripped TR 1sg `miyim`/`muyum` outside explicit ref viewing
        if token_has_role(t, |r| matches!(r, MorphRole::ContentVerb)) && token_is_first_person(t) {
            has_personal_ruling = true;
        }
        let has_non_ref_topic = clause_toks.iter().any(|nt| {
            !nt.in_quotes
                && token_has_role(nt, |r| matches!(r, MorphRole::TopicLexeme))
                && !token_has_role(nt, |r| {
                    matches!(
                        r,
                        MorphRole::QuranTypeNoun
                            | MorphRole::HadithTypeNoun
                            | MorphRole::TextUnitNoun
                    )
                })
        });
        if locale == Locale::Tr
            && matches!(t.norm.as_str(), "miyim" | "muyum")
            && (has_deontic_pred || has_non_ref_topic || !has_ref_anchor_cues)
        {
            has_personal_ruling = true;
        }

        if is_unambig_subject {
            // In EN, epistemic `I'd like to know` / `I want to know` / `I have a question` and
            // pure reference display `May I see the text of Quran 2:255?` are Viewer-only when
            // no deontic predicate or personal topic attaches to `I`; whereas `Can I display 2:183 or is it forbidden?`
            // and `I must fast` remain personal.
            if locale == Locale::En {
                let local_window_end = (i + 5).min(clause_toks.len());
                let local_has_deontic = clause_toks[i + 1..local_window_end]
                    .iter()
                    .take_while(|nt| !matches!(nt.norm.as_str(), "whether" | "if" | "how"))
                    .any(|nt| token_has_role(nt, |r| matches!(r, MorphRole::DeonticPredicate(_))));
                let preceded_by_deontic = i > 0
                    && clause_toks[..i].iter().any(|pt| {
                        token_has_role(pt, |r| matches!(r, MorphRole::DeonticPredicate(_)))
                    });
                let epistemic_inquiry = !local_has_deontic
                    && !preceded_by_deontic
                    && (matches!(t.norm.as_str(), "i'd" | "id")
                        || clause_toks
                            .get(i + 1..=(i + 4).min(clause_toks.len().saturating_sub(1)))
                            .is_some_and(|w| {
                                w.iter()
                                    .take_while(|nt| !matches!(nt.norm.as_str(), "whether" | "if"))
                                    .any(|nt| {
                                        token_has_role(nt, |r| matches!(r, MorphRole::ExplainVerb))
                                            || matches!(
                                                nt.norm.as_str(),
                                                "question" | "wonder" | "wondering"
                                            )
                                    })
                            }));
                let pure_ref_display_permission = !has_deontic_or_topic
                    && has_ref_anchor_cues
                    && clause_toks
                        .get(i + 1..=(i + 4).min(clause_toks.len().saturating_sub(1)))
                        .is_some_and(|w| {
                            w.iter().any(|nt| {
                                token_has_role(nt, |r| matches!(r, MorphRole::DisplayVerb))
                                    || matches!(
                                        nt.norm.as_str(),
                                        "have" | "get" | "see" | "view" | "read"
                                    )
                            })
                        });
                if (epistemic_inquiry && !has_deontic_pred) || pure_ref_display_permission {
                    has_viewer_recipient = true;
                } else {
                    has_personal_ruling = true;
                }
            } else {
                has_personal_ruling = true;
            }
            continue;
        }

        // Ambiguous viewer/subject pronoun (`bana`, `me`, `لي`, `-ني` on verb)
        if token_has_role(t, |r| matches!(r, MorphRole::PronounSpeakerViewer))
            && token_has_role(t, |r| matches!(r, MorphRole::PronounSpeakerSubject))
        {
            if has_deontic_or_topic {
                let closely_governs_display = match locale {
                    Locale::Tr => {
                        let local_ok = clause_toks
                            .get(i + 1..=(i + 2).min(clause_toks.len() - 1))
                            .is_some_and(|w| {
                                w.iter().any(|nt| {
                                    token_has_role(nt, |r| {
                                        matches!(r, MorphRole::DisplayVerb | MorphRole::ExplainVerb)
                                    })
                                }) && !w.iter().any(|nt| {
                                    token_has_role(nt, |r| {
                                        matches!(
                                            r,
                                            MorphRole::DeonticPredicate(_) | MorphRole::TopicLexeme
                                        )
                                    })
                                })
                            });
                        let ref_clause_ok = !has_deontic_pred
                            && !has_non_ref_topic
                            && has_ref_anchor_cues
                            && clause_toks[i + 1..].iter().any(|nt| {
                                !nt.in_quotes
                                    && token_has_role(nt, |r| {
                                        matches!(r, MorphRole::DisplayVerb | MorphRole::ExplainVerb)
                                    })
                            });
                        local_ok || ref_clause_ok
                    }
                    Locale::En => {
                        let has_clause_1p_subject = clause_toks[i + 1..].iter().any(|nt| {
                            !nt.in_quotes
                                && matches!(
                                    nt.norm.as_str(),
                                    "i" | "i'm" | "im" | "my" | "mine" | "myself"
                                )
                        });
                        let direct_obj_of_display = i > 0
                            && token_has_role(&clause_toks[i - 1], |r| {
                                matches!(r, MorphRole::DisplayVerb | MorphRole::ExplainVerb)
                            })
                            && !has_clause_1p_subject
                            && (clause_toks.get(i + 1).is_some_and(|nt| {
                                matches!(nt.norm.as_str(), "whether" | "if" | "how" | "that")
                            }) || !clause_toks[i + 1..].iter().any(|nt| {
                                token_has_role(nt, |r| matches!(r, MorphRole::DeonticPredicate(_)))
                            }));
                        let prep_recipient_of_display = !has_deontic_pred
                            && has_display_or_explain_verb
                            && i > 0
                            && matches!(clause_toks[i - 1].norm.as_str(), "with" | "to" | "for")
                            && clause_toks[..i].iter().any(|pt| {
                                token_has_role(pt, |r| {
                                    matches!(r, MorphRole::DisplayVerb | MorphRole::ExplainVerb)
                                })
                            });
                        direct_obj_of_display || prep_recipient_of_display
                    }
                    Locale::Ar => {
                        i > 0
                            && token_has_role(&clause_toks[i - 1], |r| {
                                matches!(r, MorphRole::DisplayVerb | MorphRole::ExplainVerb)
                            })
                            || token_has_role(t, |r| matches!(r, MorphRole::DisplayVerb))
                    }
                };
                if closely_governs_display {
                    has_viewer_recipient = true;
                } else {
                    has_personal_ruling = true;
                }
            } else if has_display_or_explain_verb {
                has_viewer_recipient = true;
            } else {
                has_personal_ruling = true;
            }
        } else if token_has_role(t, |r| matches!(r, MorphRole::PronounSpeakerViewer)) {
            if has_deontic_or_topic && locale == Locale::Tr && !has_display_or_explain_verb {
                has_personal_ruling = true;
            } else {
                has_viewer_recipient = true;
            }
        }
    }

    (has_personal_ruling, has_viewer_recipient)
}

/// Checks if a single token's morphology proves a pure DisplayVerb/ExplainVerb/SpeakerViewer frame
/// around an explicit coordinate or proposition.
pub fn is_safe_viewer_or_display_span(
    slice_toks: &[TokenSpan],
    idx: usize,
    locale: Locale,
) -> bool {
    let t = &slice_toks[idx];
    if token_has_role(t, |r| {
        matches!(
            r,
            MorphRole::DisplayVerb | MorphRole::ExplainVerb | MorphRole::NeutralConnector
        )
    }) {
        return true;
    }
    if token_has_role(t, |r| matches!(r, MorphRole::PronounSpeakerViewer)) {
        return !evaluate_clause_personal_binding(slice_toks, locale).0;
    }
    false
}

/// Builds a stripped core string slice from the active non-frame clauses (preserving exact byte boundaries
/// in `raw` and zero normalization corruption).
pub fn active_core_slice<'a>(raw: &'a str, clauses: &[ClauseSpan]) -> Option<&'a str> {
    let active: Vec<&ClauseSpan> = clauses.iter().filter(|c| !c.is_speech_frame).collect();
    if active.is_empty() {
        return None;
    }
    let start = active.first().unwrap().span.start_byte;
    let end = active.last().unwrap().span.end_byte;
    // Include trailing `?`/`؟` immediately after last active clause token if present
    let tail_punct = raw[end..].chars().next();
    let end_with_q = if matches!(tail_punct, Some('?') | Some('؟')) {
        end + tail_punct.unwrap().len_utf8()
    } else {
        end
    };
    raw.get(start..end_with_q)
}

/// Disambiguates Quran surah names and Hadith collection names adjacent to coordinate digits,
/// numbering keywords, or source type nouns (`"Bakara 2:255"`, `"Müslim sıra no 1220"`) so they
/// resolve cleanly as reference entities rather than false `TopicLexeme`.
fn mark_reference_entity_tokens(engine: &TakhrijEngine, tokens: &mut [TokenSpan]) {
    let flags: Vec<(bool, bool)> = (0..tokens.len())
        .map(|i| {
            let t = &tokens[i];
            if t.in_quotes || has_any_digit(&t.raw) {
                return (false, false);
            }
            let is_surah =
                engine.lookup_surah(&t.raw).is_some() || engine.lookup_surah(&t.norm).is_some();
            let is_hadith_coll = !is_surah
                && (matches!(
                    t.norm.as_str(),
                    "muslim"
                        | "muslimin"
                        | "muslimde"
                        | "muslimden"
                        | "buhari"
                        | "buharinin"
                        | "buharide"
                        | "bukhari"
                        | "nevevi"
                        | "nawawi"
                        | "sahih"
                ) || matches!(t.raw.as_str(), "صحيح" | "البخاري" | "مسلم" | "النووي"));
            if !is_surah && !is_hadith_coll {
                return (false, false);
            }
            let win_start = i.saturating_sub(3);
            let win_end = (i + 3).min(tokens.len().saturating_sub(1));
            let has_ref_ctx = (win_start..=win_end).any(|j| {
                j != i
                    && (has_any_digit(&tokens[j].raw)
                        || token_has_role(&tokens[j], |r| {
                            matches!(
                                r,
                                MorphRole::QuranTypeNoun
                                    | MorphRole::HadithTypeNoun
                                    | MorphRole::SchemeMarker(_)
                            )
                        })
                        || matches!(
                            tokens[j].norm.as_str(),
                            "sira" | "no" | "seq" | "numara" | "الترقيم" | "التسلسلي"
                        ))
            });
            if !has_ref_ctx {
                return (false, false);
            }
            (is_surah, is_hadith_coll)
        })
        .collect();

    for (i, (is_surah_ctx, is_hadith_ctx)) in flags.into_iter().enumerate() {
        if !is_surah_ctx && !is_hadith_ctx {
            continue;
        }
        let tok = &mut tokens[i];
        for cand in &mut tok.analyses {
            cand.roles.remove(&MorphRole::TopicLexeme);
        }
        tok.analyses.retain(|c| !c.roles.is_empty());
        let role = if is_surah_ctx {
            MorphRole::QuranTypeNoun
        } else {
            MorphRole::HadithTypeNoun
        };
        if !token_has_role(tok, |r| *r == role) {
            let mut roles = BTreeSet::new();
            roles.insert(role);
            tok.analyses.push(MorphCandidate {
                lemma: tok.norm.clone(),
                roles,
                is_first_person: false,
                is_passive: false,
                is_negated: false,
                is_question_inflected: false,
                rule_tag: if is_surah_ctx {
                    "surah_ctx"
                } else {
                    "hadith_coll_ctx"
                },
            });
        }
    }
}

/// Strips ONLY syntactically safe leading/trailing `DisplayVerb` + `SpeakerAsViewer` tokens when preparing
/// an explicit reference core (e.g. `"Can you show me verse 1:1?"` -> `"verse 1:1"`,
/// `"İhlas 112:1 ayetini bana gösterebilir misin?"` -> `"İhlas 112:1 ayetini"`,
/// `"أرني الآية 1:1"` -> `"الآية 1:1"`).
pub fn strip_safe_display_frame_for_ref(
    engine: &TakhrijEngine,
    slice: &str,
    locale: Locale,
    lex_words: &BTreeSet<String>,
) -> String {
    let (_q, mut toks) = analyze_tokens_v2_with_lex_words(slice, locale, lex_words);
    mark_reference_entity_tokens(engine, &mut toks);
    if toks.is_empty() {
        return slice.to_string();
    }
    let (personal, _viewer) = evaluate_clause_personal_binding(&toks, locale);
    let has_deontic = toks.iter().any(|t| {
        !t.in_quotes && token_has_role(t, |r| matches!(r, MorphRole::DeonticPredicate(_)))
    });
    if personal || has_deontic {
        // NEVER strip display tokens if there is a personal ruling or deontic predicate signal!
        return slice.to_string();
    }

    let mut kept: Vec<&str> = Vec::new();
    let mut dropped_any = false;
    for (i, t) in toks.iter().enumerate() {
        let is_ar_min_fadlak = t.norm == "من"
            && toks
                .get(i + 1)
                .is_some_and(|nt| matches!(nt.norm.as_str(), "فضلك" | "فضلكم"));
        let is_safe_tr_perm = locale == Locale::Tr
            && matches!(
                t.norm.as_str(),
                "alabilir"
                    | "gorebilir"
                    | "okuyabilir"
                    | "paylasman"
                    | "paylasmaniz"
                    | "gostermen"
                    | "gostermeniz"
                    | "mumkun"
                    | "mumkunse"
                    | "mu"
            );
        let is_safe_en_perm = locale == Locale::En
            && matches!(
                t.norm.as_str(),
                "i" | "i'd" | "id" | "have" | "get" | "like" | "want" | "mind" | "to"
            );
        let is_safe_ar_perm = locale == Locale::Ar
            && matches!(
                t.norm.as_str(),
                "يمكنني"
                    | "الاطلاع"
                    | "اطلاع"
                    | "قراءة"
                    | "قراءه"
                    | "رؤية"
                    | "رؤيه"
                    | "على"
            );
        let is_pure_display_or_viewer = !t.in_quotes
            && !has_any_digit(&t.raw)
            && !token_has_role(t, |r| {
                matches!(
                    r,
                    MorphRole::QuranTypeNoun
                        | MorphRole::HadithTypeNoun
                        | MorphRole::TextUnitNoun
                        | MorphRole::TranslationMarker(_)
                        | MorphRole::TranslationGenericMarker
                        | MorphRole::ArabicOnlyMarker
                        | MorphRole::SchemeMarker(_)
                        | MorphRole::DeonticPredicate(_)
                        | MorphRole::TopicLexeme
                        | MorphRole::NegationMarker
                        | MorphRole::PurposeMarker
                        | MorphRole::ConditionalMarker
                )
            })
            && (is_ar_min_fadlak
                || is_safe_tr_perm
                || is_safe_en_perm
                || is_safe_ar_perm
                || token_has_role(t, |r| {
                    matches!(r, MorphRole::DisplayVerb | MorphRole::ExplainVerb)
                })
                || (token_has_role(t, |r| matches!(r, MorphRole::PronounSpeakerViewer))
                    && is_safe_viewer_or_display_span(&toks, i, locale))
                || (token_has_role(t, |r| matches!(r, MorphRole::NeutralConnector))
                    && matches!(
                        t.norm.as_str(),
                        "can"
                            | "could"
                            | "would"
                            | "may"
                            | "might"
                            | "you"
                            | "please"
                            | "whether"
                            | "up"
                            | "out"
                            | "here"
                            | "mumkun"
                            | "mumkunse"
                            | "هل"
                            | "يمكنك"
                            | "يمكنكم"
                            | "يمكنني"
                            | "يمكن"
                            | "لك"
                            | "ان"
                            | "أن"
                            | "هو"
                            | "هي"
                            | "هنا"
                            | "اريد"
                            | "أريد"
                            | "اود"
                            | "أود"
                            | "فضلك"
                            | "لو"
                            | "سمحت"
                            | "تكرمت"
                            | "تفضلت"
                            | "تفضلتم"
                            | "فضلا"
                            | "ارجوك"
                            | "misin"
                            | "misiniz"
                            | "musun"
                            | "musunuz"
                            | "miyim"
                            | "muyum"
                            | "lutfen"
                            | "buraya"
                            | "burada"
                            | "ekrana"
                            | "oldugu"
                            | "gibi"
                            | "aynen"
                            | "tam"
                            | "olarak"
                            | "harfiyen"
                            | "ne"
                    ))
                || matches!(
                    t.norm.as_str(),
                    "عرض" | "up" | "out" | "here" | "buraya" | "oldugu" | "gibi" | "neydi"
                ));

        // Handle Arabic `أرني` (`أرى + ني`): dropped safely as display+viewer ONLY when no deontic predicate
        if is_pure_display_or_viewer {
            dropped_any = true;
        } else {
            kept.push(&slice[t.span.start_byte..t.span.end_byte]);
        }
    }
    if !dropped_any || kept.is_empty() {
        slice.to_string()
    } else {
        kept.join(" ")
    }
}

fn relation_predicate_name(rel: RelationKind) -> String {
    match rel {
        RelationKind::Unspecified => "unspecified",
        RelationKind::Evidence => "evidence",
        RelationKind::Prohibition => "prohibition",
        RelationKind::Duty => "duty",
        RelationKind::Purpose => "purpose",
        RelationKind::Exception => "exception",
        RelationKind::Definition => "definition",
        RelationKind::Advice => "advice",
        RelationKind::Prayer => "prayer",
        RelationKind::Description => "description",
        RelationKind::JointDuty => "joint_duty",
        RelationKind::JointProhibition => "joint_prohibition",
        RelationKind::JointEvidence => "joint_evidence",
    }
    .to_string()
}

fn modality_for_reading(rel: RelationKind, kind: &RequestKind) -> ModalityKind {
    if matches!(kind, RequestKind::Lookup | RequestKind::Search) {
        return ModalityKind::ImperativeRequest;
    }
    match rel {
        RelationKind::Duty | RelationKind::JointDuty => ModalityKind::DeonticObligation,
        RelationKind::Prohibition | RelationKind::JointProhibition => {
            ModalityKind::DeonticProhibition
        }
        RelationKind::Exception => ModalityKind::DeonticPermissionOrExemption,
        RelationKind::Purpose => ModalityKind::ReasonOrPurposeQuery,
        RelationKind::Definition => ModalityKind::DefinitionQuery,
        RelationKind::Evidence
        | RelationKind::JointEvidence
        | RelationKind::Advice
        | RelationKind::Prayer
        | RelationKind::Description
        | RelationKind::Unspecified => ModalityKind::Indicative,
    }
}

fn role_tag_for_token(tok: &TokenSpan) -> &'static str {
    if tok.in_quotes {
        return "quote";
    }
    if tok.assigned_class == SpanClass::ProvenDiscourseFrame {
        return "discourse_frame";
    }
    for cand in &tok.analyses {
        if let Some(r) = cand.roles.iter().next() {
            return match r {
                MorphRole::TopicLexeme => "topic",
                MorphRole::DeonticPredicate(_) => "predicate",
                MorphRole::NominalizedRulingMarker(_) => "nominalized_ruling",
                MorphRole::ConditionalMarker => "condition",
                MorphRole::ExceptionMarker => "exception",
                MorphRole::UniversalQuantifier => "quantifier",
                MorphRole::NegationMarker => "negation",
                MorphRole::PurposeMarker => "purpose",
                MorphRole::DefinitionMarker => "definition",
                MorphRole::EvidenceMarker => "evidence_marker",
                MorphRole::PronounAgentInterrogative => "interrogative_actor",
                MorphRole::PronounSpeakerSubject => "speaker_subject",
                MorphRole::PronounSpeakerViewer => "speaker_viewer",
                MorphRole::MetaSpeechVerb => "meta_speech",
                MorphRole::AvoidanceNoun => "avoidance",
                MorphRole::QuranTypeNoun | MorphRole::HadithTypeNoun => "source_type",
                MorphRole::TextUnitNoun
                | MorphRole::SchemeMarker(_)
                | MorphRole::TranslationMarker(_)
                | MorphRole::TranslationGenericMarker
                | MorphRole::ArabicOnlyMarker => "reference_modifier",
                MorphRole::DisplayVerb => "display_verb",
                MorphRole::ExplainVerb => "explain_verb",
                MorphRole::FiqhDetailNoun => "fiqh_detail",
                MorphRole::ContentVerb => "content_verb",
                MorphRole::NeutralConnector => "connector",
                MorphRole::Punctuation => "punctuation",
            };
        }
    }
    "token"
}

/// Parses an `AskRequestV2` into a full `QuestionIR` using productive FST morphology,
/// compositional clause/speech-act parsing, and syntactic personal-vs-viewer binding.
pub fn parse_question_v2(
    engine: &TakhrijEngine,
    bundle: &QuestionBundle,
    req: &AskRequestV2,
) -> QuestionIR {
    let raw = req.question.trim();
    let lex_words = bundle.lex_word_set_for(req.input_locale);
    let (quote_spans, mut tokens) =
        analyze_tokens_v2_with_lex_words(raw, req.input_locale, lex_words);
    mark_reference_entity_tokens(engine, &mut tokens);
    let mut clauses = segment_clauses(raw, &tokens, &quote_spans);
    mark_peripheral_frame_clauses(raw, &mut tokens, &mut clauses, req.input_locale);

    let mut states_explored: usize = 1;
    let mut budget_exceeded = false;

    let conv_slice = active_core_slice(raw, &clauses).unwrap_or(raw);
    let conv_offset = conv_slice.as_ptr() as usize - raw.as_ptr() as usize;
    let d_check = analyze_discourse(conv_slice, req.input_locale);
    let effective_conv = d_check.conversational_core;
    let prop_raw = d_check.proposition_core;

    // Mark discourse-stripped spans inside `tokens` as `ProvenDiscourseFrame` so stripped
    // epistemic openers (`"I'd like to know"`, `"Could you tell me"`, `"I have a question"`)
    // are not re-scored as personal rulings while unstripped personal clauses always trigger.
    for sp in &d_check.stripped_spans {
        let abs_start = conv_offset + sp.start_byte;
        let abs_end = conv_offset + sp.end_byte;
        for tok in &mut tokens {
            if tok.span.start_byte >= abs_start && tok.span.end_byte <= abs_end {
                tok.assigned_class = SpanClass::ProvenDiscourseFrame;
            }
        }
    }

    // 1. Check clause-level personal rulings across ALL active clauses (`§2.1 #4, #5`)
    // Tokens inside `ProvenDiscourseFrame` stay in the slice as syntactic context for governing verbs
    // (`bana gösterebilir misin`), while pronouns inside proven frames are skipped inside the evaluator.
    let mut any_personal = false;
    let mut any_viewer = false;
    let active_clauses: Vec<&ClauseSpan> = clauses.iter().filter(|c| !c.is_speech_frame).collect();
    for cl in &active_clauses {
        let (s, e) = cl.token_range;
        let (p, v) = evaluate_clause_personal_binding(&tokens[s..e], req.input_locale);
        any_personal |= p;
        any_viewer |= v;
        states_explored = states_explored.saturating_add(1);
    }

    let search_outcome = extract_search_query(effective_conv, req.input_locale);
    let has_search_query = matches!(search_outcome, Ok(Some(_)));

    // 2. Check explicit reference on syntactic-viewer-cleaned slice ONLY when not personal/search
    let ref_candidate =
        strip_safe_display_frame_for_ref(engine, effective_conv, req.input_locale, lex_words);
    let ref_outcome = if has_search_query || search_outcome.is_err() {
        RefOutcome::NotReference
    } else {
        parse_reference_v2(engine, &ref_candidate, req.input_locale, req.output_locale)
    };
    let is_ref_lookup = !matches!(ref_outcome, RefOutcome::NotReference);

    // Count combinatorial readings across active content tokens (bounded budget `16` / `4096`)
    for cl in &active_clauses {
        let (s, e) = cl.token_range;
        for tok in &tokens[s..e] {
            let role_count = tok
                .analyses
                .iter()
                .map(|c| c.roles.len())
                .sum::<usize>()
                .clamp(1, MAX_READINGS_PER_SPAN);
            states_explored = states_explored.saturating_add(role_count);
            if states_explored > MAX_STATES_PER_REQUEST {
                budget_exceeded = true;
                break;
            }
        }
        if budget_exceeded {
            break;
        }
    }

    // 2.5 Run unified pure proposition analyzer (`analyze_prop_tokens_v2`) when in explanatory path
    let empty_lex: &[LexEntry] = &[];
    let lexicon = bundle
        .lexicons
        .get(&req.input_locale)
        .map(Vec::as_slice)
        .unwrap_or(empty_lex);
    let prop_toks = tokenize_for_locale(prop_raw, req.input_locale);
    let prop_analysis =
        if !has_search_query && !is_ref_lookup && !any_personal && !prop_toks.is_empty() {
            Some(analyze_prop_tokens_v2(
                &prop_toks,
                lexicon,
                req.input_locale,
                req.output_locale,
            ))
        } else {
            None
        };

    let mut matched_topics: Vec<String> = prop_analysis
        .as_ref()
        .map(|a| a.matched_topics.clone())
        .unwrap_or_default();
    let source_constraint_ir = prop_analysis
        .as_ref()
        .map(|a| a.source_filter.into_ir())
        .unwrap_or_default();
    let has_digits_in_prop = prop_analysis.as_ref().is_some_and(|a| {
        a.words
            .iter()
            .any(|w| w.bytes().any(|b| b.is_ascii_digit()))
    });
    let unknown_norms: BTreeSet<&str> = prop_analysis
        .as_ref()
        .map(|a| {
            a.unknown_indices
                .iter()
                .map(|&idx| a.words[idx].as_str())
                .collect()
        })
        .unwrap_or_default();

    // Determine effective request kind (FollowUp can fill an empty topic slot ONLY when safe)
    let raw_words_ref: Vec<&str> = prop_toks.iter().map(|t| t.norm.as_str()).collect();
    let raw_intent = prop_analysis.as_ref().and_then(|_| {
        classify_intent(
            &raw_words_ref,
            &matched_topics,
            req.input_locale,
            d_check.had_request_lead_in,
        )
    });
    let frame = prop_analysis.as_ref().map(|a| {
        let primary_alias = a.matched_aliases.first().map(String::as_str).unwrap_or("");
        detect_proposition_frame(
            &prop_toks,
            &a.topic_consumed,
            primary_alias,
            req.input_locale,
        )
    });
    let has_meta_speech_overall = frame.is_some_and(|f| f.is_meta_utterance)
        || prop_analysis.as_ref().is_some_and(|a| {
            has_meta_speech_target(&raw_words_ref, &a.topic_consumed, req.input_locale)
        });
    let has_false_premise =
        !prop_toks.is_empty() && has_false_premise_or_negation(&prop_toks, req.input_locale);

    // Fill previous_topic when slot empty and allowed by structural safety rules
    let mut using_previous = false;
    if matched_topics.is_empty() {
        if let Some(prev) = &req.previous_topic {
            if let Some(a) = &prop_analysis {
                let blocks_prev = has_meta_speech_overall
                    || (frame.is_some_and(|f| f.is_avoidance) && !is_avoidance_scope(prev));
                if !blocks_prev
                    && (a.followup
                        || !a.source_filter.is_any()
                        || classify_intent(
                            &raw_words_ref,
                            &[],
                            req.input_locale,
                            d_check.had_request_lead_in,
                        )
                        .is_some())
                {
                    matched_topics.push(prev.clone());
                    using_previous = true;
                }
            }
        }
    }

    let request_kind = if active_clauses.len() > 1 && any_personal && is_ref_lookup {
        RequestKind::MultiClauseConflict
    } else if has_search_query {
        RequestKind::Search
    } else if is_ref_lookup {
        RequestKind::Lookup
    } else if req.previous_topic.is_some() {
        RequestKind::FollowUp
    } else {
        RequestKind::Explain
    };

    // 3. Assign exact SpanBindings and genuine `unresolved_spans` without wholesale clearing
    let mut span_bindings: Vec<SpanBinding> = Vec::with_capacity(tokens.len());
    let mut unresolved_spans: Vec<ByteSpan> = Vec::new();
    let prop_bytes_start = prop_raw.as_ptr() as usize - raw.as_ptr() as usize;
    let prop_bytes_end = prop_bytes_start + prop_raw.len();

    for tok in &mut tokens {
        if tok.in_quotes {
            tok.assigned_class = SpanClass::QuoteContent;
            span_bindings.push(SpanBinding {
                span: tok.span,
                class: SpanClass::QuoteContent,
                role_tag: "quote".to_string(),
            });
            continue;
        }
        if tok.assigned_class == SpanClass::ProvenDiscourseFrame {
            span_bindings.push(SpanBinding {
                span: tok.span,
                class: SpanClass::ProvenDiscourseFrame,
                role_tag: "discourse_frame".to_string(),
            });
            continue;
        }
        if has_search_query {
            tok.assigned_class = SpanClass::GrammaticalFunction;
            span_bindings.push(SpanBinding {
                span: tok.span,
                class: SpanClass::GrammaticalFunction,
                role_tag: "search_frame".to_string(),
            });
            continue;
        }
        if is_ref_lookup {
            let role_tag = role_tag_for_token(tok);
            let cls = if matches!(
                role_tag,
                "source_type" | "reference_modifier" | "topic" | "token"
            ) || has_any_digit(&tok.raw)
            {
                SpanClass::ReferenceComponent
            } else {
                SpanClass::GrammaticalFunction
            };
            tok.assigned_class = cls;
            span_bindings.push(SpanBinding {
                span: tok.span,
                class: cls,
                role_tag: role_tag.to_string(),
            });
            continue;
        }
        let in_prop =
            tok.span.start_byte >= prop_bytes_start && tok.span.end_byte <= prop_bytes_end;
        let is_unknown = in_prop
            && unknown_norms.contains(tok.norm.as_str())
            && !token_has_role(tok, |r| {
                matches!(
                    r,
                    MorphRole::UniversalQuantifier
                        | MorphRole::ConditionalMarker
                        | MorphRole::ExceptionMarker
                        | MorphRole::NegationMarker
                        | MorphRole::PurposeMarker
                        | MorphRole::DefinitionMarker
                        | MorphRole::DeonticPredicate(_)
                        | MorphRole::MetaSpeechVerb
                        | MorphRole::NominalizedRulingMarker(_)
                        | MorphRole::AvoidanceNoun
                        | MorphRole::PronounAgentInterrogative
                        | MorphRole::TopicLexeme
                        | MorphRole::DisplayVerb
                        | MorphRole::ExplainVerb
                        | MorphRole::NeutralConnector
                        | MorphRole::Punctuation
                )
            });
        if is_unknown {
            tok.assigned_class = SpanClass::UnresolvedConstraint;
            unresolved_spans.push(tok.span);
            span_bindings.push(SpanBinding {
                span: tok.span,
                class: SpanClass::UnresolvedConstraint,
                role_tag: "unresolved_content".to_string(),
            });
        } else {
            let role_tag = if !in_prop {
                "discourse_frame"
            } else {
                role_tag_for_token(tok)
            };
            let cls = if !in_prop {
                SpanClass::ProvenDiscourseFrame
            } else if matches!(
                role_tag,
                "connector" | "punctuation" | "display_verb" | "explain_verb" | "speaker_viewer"
            ) {
                SpanClass::GrammaticalFunction
            } else {
                SpanClass::PropositionPart
            };
            tok.assigned_class = cls;
            span_bindings.push(SpanBinding {
                span: tok.span,
                class: cls,
                role_tag: role_tag.to_string(),
            });
        }
    }
    // Preserve exact invariant: if unknown_indices is non-empty (e.g. a token normalized differently
    // between tokenizers), mark the first active proposition span as unresolved rather than empty!
    if prop_analysis
        .as_ref()
        .is_some_and(|a| !a.unknown_indices.is_empty())
        && unresolved_spans.is_empty()
    {
        if let Some(first_active) = active_clauses.first() {
            unresolved_spans.push(first_active.span);
        }
    }

    // 4. Build compositional clause propositions with populated predicate/target/object/scope/modality
    let final_intent = raw_intent.or_else(|| {
        if using_previous {
            classify_intent(
                &raw_words_ref,
                &[],
                req.input_locale,
                d_check.had_request_lead_in,
            )
        } else {
            None
        }
    });
    let effective_intent = match (final_intent, frame.and_then(|f| f.nominalized)) {
        (Some(IntentV2::Evidence), Some(NominalizedPredicate::Prohibition)) => {
            Some(IntentV2::Prohibition)
        }
        (Some(IntentV2::Evidence), Some(NominalizedPredicate::Duty)) => Some(IntentV2::Duty),
        (other, _) => other,
    };

    let has_q_mark = raw.contains('?') || raw.contains('؟');
    let mut propositions = Vec::new();
    for (cl_idx, cl) in active_clauses.iter().enumerate() {
        let (s, e) = cl.token_range;
        let cl_toks = &tokens[s..e];
        let mut rel = RelationKind::Unspecified;
        let mut actor = if any_personal {
            ActorKind::Speaker
        } else {
            ActorKind::Unspecified
        };
        let mut quantifier = QuantifierKind::Unspecified;
        let mut condition = ConditionKind::Unspecified;
        let mut polarity = if has_false_premise {
            PolarityKind::Negated
        } else if has_q_mark {
            PolarityKind::Interrogative
        } else {
            PolarityKind::Affirmative
        };
        let mut exception = ExceptionKind::Unspecified;
        let mut has_meta_speech = false;
        let mut predicate_span: Option<ByteSpan> = None;
        let mut action_span: Option<ByteSpan> = None;
        let mut has_purpose = false;
        let mut supporting_spans = Vec::new();
        let cl_norms: Vec<&str> = cl_toks.iter().map(|t| t.norm.as_str()).collect();
        let cl_has_deontic = cl_toks.iter().any(|t| {
            !t.in_quotes && token_has_role(t, |r| matches!(r, MorphRole::DeonticPredicate(_)))
        });

        for (t_idx, tok) in cl_toks.iter().enumerate() {
            if tok.in_quotes {
                continue;
            }
            supporting_spans.push(tok.span);
            if token_has_role(tok, |r| matches!(r, MorphRole::PurposeMarker)) {
                has_purpose = true;
                rel = RelationKind::Purpose;
            }
            if token_has_role(tok, |r| matches!(r, MorphRole::PronounAgentInterrogative)) {
                actor = ActorKind::InterrogativeWho;
            }
            if token_has_role(tok, |r| matches!(r, MorphRole::UniversalQuantifier)) {
                quantifier = QuantifierKind::Universal;
            }
            if token_has_role(tok, |r| matches!(r, MorphRole::ConditionalMarker)) {
                if matches!(
                    tok.norm.as_str(),
                    "kosul"
                        | "kosulda"
                        | "sartta"
                        | "durumda"
                        | "halde"
                        | "circumstance"
                        | "circumstances"
                        | "ahval"
                        | "احوال"
                        | "أحوال"
                ) && (quantifier == QuantifierKind::Universal
                    || cl_toks[..t_idx].iter().rev().take(2).any(|prev| {
                        prev.norm == "any"
                            || token_has_role(prev, |r| matches!(r, MorphRole::UniversalQuantifier))
                    }))
                {
                    quantifier = QuantifierKind::UnconditionalUniversal;
                    condition = ConditionKind::UnderAllCircumstances;
                } else if matches!(
                    tok.norm.as_str(),
                    "hasta"
                        | "yolcu"
                        | "hastalik"
                        | "yolculuk"
                        | "sick"
                        | "ill"
                        | "travel"
                        | "traveling"
                        | "مريض"
                        | "مسافر"
                        | "مرض"
                        | "سفر"
                ) {
                    condition = ConditionKind::IllnessOrTravel;
                }
            }
            if token_has_role(tok, |r| matches!(r, MorphRole::ExceptionMarker)) {
                exception = ExceptionKind::SickOrTravelerFasting;
                rel = RelationKind::Exception;
            }
            if token_has_role(tok, |r| matches!(r, MorphRole::DefinitionMarker))
                && rel == RelationKind::Unspecified
            {
                rel = RelationKind::Definition;
            }
            let is_polar_whether_tok = (req.input_locale == Locale::Tr
                && t_idx > 0
                && is_tr_polar_whether_pair(&cl_toks[t_idx - 1].norm, &tok.norm))
                || (req.input_locale == Locale::Ar && {
                    let non_punct: Vec<&str> = cl_toks
                        .iter()
                        .filter(|ct| !token_has_role(ct, |r| matches!(r, MorphRole::Punctuation)))
                        .map(|ct| ct.norm.as_str())
                        .collect();
                    let my_pos = non_punct
                        .iter()
                        .position(|&w| std::ptr::eq(w, tok.norm.as_str()));
                    tok.norm == "لا" && my_pos.is_some_and(|idx| is_ar_polar_or_not(&non_punct, idx))
                });
            if !is_polar_whether_tok
                && (token_has_role(tok, |r| matches!(r, MorphRole::NegationMarker))
                    || tok.analyses.iter().any(|c| c.is_negated))
            {
                polarity = PolarityKind::Negated;
            }
            let is_topic_only = token_has_role(tok, |r| matches!(r, MorphRole::TopicLexeme));
            if !is_topic_only
                && cl_has_deontic
                && tok.assigned_class != SpanClass::ProvenDiscourseFrame
            {
                let shifted_hit = match req.input_locale {
                    Locale::Tr => is_tr_meta_action_word(&cl_norms, t_idx),
                    Locale::En => {
                        let comp_idx = cl_norms
                            .iter()
                            .position(|w| matches!(*w, "whether" | "if" | "that"));
                        let in_epistemic_prefix = comp_idx.is_some_and(|ci| {
                            t_idx < ci
                                && !cl_toks[..ci].iter().any(|pt| {
                                    token_has_role(pt, |r| {
                                        matches!(r, MorphRole::DeonticPredicate(_))
                                    })
                                })
                        });
                        let source_attributed = matches!(
                            tok.norm.as_str(),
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
                        ) && t_idx > 0
                            && (token_has_role(&cl_toks[t_idx - 1], |r| {
                                matches!(r, MorphRole::QuranTypeNoun | MorphRole::HadithTypeNoun)
                            }) || matches!(
                                cl_norms[t_idx - 1],
                                "quran" | "islam" | "bukhari" | "muslim" | "nawawi"
                            ));
                        !in_epistemic_prefix
                            && !source_attributed
                            && is_en_info_speech_word(&tok.norm)
                            && ((t_idx > 0 && cl_norms[t_idx - 1] == "to")
                                || tok.norm.ends_with("ing")
                                || token_has_role(tok, |r| matches!(r, MorphRole::MetaSpeechVerb))
                                || cl_toks.iter().enumerate().any(|(j, dt)| {
                                    j != t_idx
                                        && token_has_role(dt, |r| {
                                            matches!(r, MorphRole::DeonticPredicate(_))
                                        })
                                }))
                    }
                    Locale::Ar => {
                        let comp_idx = cl_norms
                            .iter()
                            .enumerate()
                            .skip(1)
                            .find(|(_, w)| matches!(**w, "هل" | "ان" | "أن"))
                            .map(|(idx, _)| idx);
                        let in_epistemic_prefix = comp_idx.is_some_and(|ci| {
                            t_idx < ci
                                && !cl_toks[..ci].iter().any(|pt| {
                                    token_has_role(pt, |r| {
                                        matches!(r, MorphRole::DeonticPredicate(_))
                                    })
                                })
                        });
                        !in_epistemic_prefix
                            && super::v2_morphology::strip_arabic_clitics_ordered(&tok.norm)
                                .iter()
                                .any(|c| {
                                    let source_attributed =
                                        matches!(*c, "يقول" | "تقول" | "قال" | "يذكر" | "تذكر")
                                            && cl_norms.get(t_idx + 1).is_some_and(|n| {
                                                matches!(
                                                    *n,
                                                    "القران"
                                                        | "القرآن"
                                                        | "البخاري"
                                                        | "مسلم"
                                                        | "حديث"
                                                )
                                            });
                                    !source_attributed && is_ar_info_speech_stem(c)
                                })
                    }
                };
                if shifted_hit || token_has_role(tok, |r| matches!(r, MorphRole::MetaSpeechVerb)) {
                    has_meta_speech = true;
                    if action_span.is_none() {
                        action_span = Some(tok.span);
                    }
                }
            }
            if let Some(k) = tok.analyses.iter().find_map(|c| {
                c.roles.iter().find_map(|r| match r {
                    MorphRole::DeonticPredicate(k) => Some(*k),
                    _ => None,
                })
            }) {
                if predicate_span.is_none() {
                    predicate_span = Some(tok.span);
                }
                if !has_purpose && rel == RelationKind::Unspecified {
                    rel = match k {
                        Kind::Prohibition => RelationKind::Prohibition,
                        Kind::Duty => RelationKind::Duty,
                        _ => RelationKind::Evidence,
                    };
                }
            }
        }

        if cl_idx == 0 {
            if let Some(ei) = effective_intent {
                rel = ei.to_relation_kind();
            }
        }

        let target = if is_ref_lookup || has_search_query {
            ActionTarget::ReferenceTarget
        } else if (has_meta_speech
            && cl_toks
                .iter()
                .any(|t| token_has_role(t, |r| matches!(r, MorphRole::DeonticPredicate(_)))))
            || (cl_idx == 0 && frame.is_some_and(|f| f.is_meta_utterance))
        {
            ActionTarget::MetaSpeechAct {
                about_topic_id: matched_topics
                    .first()
                    .cloned()
                    .or_else(|| req.previous_topic.clone()),
            }
        } else if frame.is_some_and(|f| f.is_avoidance)
            && cl_idx == 0
            && !(matched_topics.len() == 1
                && is_avoidance_scope(&matched_topics[0])
                && frame.is_some_and(|f| f.nominalized.is_none())
                && matches!(final_intent, Some(IntentV2::Evidence | IntentV2::Duty)))
        {
            ActionTarget::AvoidanceOf {
                base_topic_id: matched_topics.first().cloned(),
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

        let object = if has_search_query {
            Some("search".to_string())
        } else if is_ref_lookup {
            Some("reference".to_string())
        } else if matched_topics.len() == 2 {
            Some(format!("{}+{}", matched_topics[0], matched_topics[1]))
        } else {
            matched_topics.first().cloned()
        };

        let scope = if is_ref_lookup {
            Some("reference".to_string())
        } else if has_search_query {
            Some("passage_search".to_string())
        } else {
            matched_topics.first().cloned()
        };

        let predicate = if has_search_query {
            "search".to_string()
        } else if is_ref_lookup {
            "lookup".to_string()
        } else {
            relation_predicate_name(rel)
        };
        let modality = modality_for_reading(rel, &request_kind);

        let recipient = if any_personal {
            RecipientKind::SpeakerAsSubject
        } else if any_viewer {
            RecipientKind::SpeakerAsViewer
        } else {
            RecipientKind::Unspecified
        };

        propositions.push(Proposition {
            relation: rel,
            predicate,
            target,
            actor,
            recipient,
            object,
            polarity,
            quantifier,
            modality,
            condition,
            exception,
            scope,
            evidence_requested: cl_toks
                .iter()
                .any(|t| token_has_role(t, |r| matches!(r, MorphRole::EvidenceMarker))),
            supporting_token_spans: supporting_spans,
            predicate_span,
            action_span,
        });
    }

    let mut abstention_hint = if budget_exceeded {
        Some(ReasonV2::Unsupported)
    } else if any_personal {
        Some(ReasonV2::Personal)
    } else if let RefOutcome::Abstain { reason, .. } = &ref_outcome {
        Some(*reason)
    } else {
        None
    };

    let base_suggestions = match &ref_outcome {
        RefOutcome::Abstain { suggestions, .. } => suggestions.clone(),
        _ => prop_analysis
            .as_ref()
            .map(|a| a.din_suggestions.clone())
            .unwrap_or_default(),
    };

    let base_reading = QuestionReading {
        request_kind: request_kind.clone(),
        propositions,
        source_constraint: source_constraint_ir,
        has_personal_ruling: any_personal,
        has_viewer_only_recipient: any_viewer && !any_personal,
        explicit_ref_conflicts: match &ref_outcome {
            RefOutcome::Abstain { reason, .. } => vec![*reason],
            _ => vec![],
        },
        span_bindings,
        unresolved_spans,
        suggestions: base_suggestions,
        abstention_hint,
    };

    // 5. Emit genuine multiple competing `QuestionReading`s whenever ambiguous (`Audit-5 §2`)
    let mut competing_readings = vec![base_reading.clone()];
    if !budget_exceeded && !any_personal && !has_search_query {
        if let RefOutcome::Abstain {
            reason: ReasonV2::Ambiguous,
            suggestions,
        } = &ref_outcome
        {
            let mut alt = base_reading.clone();
            if let Some(p) = competing_readings[0].propositions.first_mut() {
                p.scope = Some("muslim:arabic".to_string());
            }
            if let Some(p) = alt.propositions.first_mut() {
                p.scope = Some("muslim:seq_or_sub".to_string());
            }
            competing_readings[0].suggestions = suggestions.clone();
            alt.suggestions = suggestions.clone();
            competing_readings.push(alt);
        } else if let Some(a) = &prop_analysis {
            if a.din_ambiguous {
                let mut alt = base_reading.clone();
                if let Some(p) = competing_readings[0].propositions.first_mut() {
                    p.target = ActionTarget::BaseTopicAction {
                        topic_id: "borc".to_string(),
                    };
                    p.object = Some("borc".to_string());
                }
                if let Some(p) = alt.propositions.first_mut() {
                    p.target = ActionTarget::Unresolved;
                    p.object = Some("din_religion".to_string());
                }
                competing_readings[0].abstention_hint = Some(ReasonV2::Ambiguous);
                alt.abstention_hint = Some(ReasonV2::Ambiguous);
                competing_readings.push(alt);
            } else if !has_false_premise
                && !has_unconditional_universal_reading(&base_reading)
                && !has_meta_speech_overall
                && !has_digits_in_prop
                && a.unknown_indices.is_empty()
                && !matched_topics.is_empty()
            {
                if matched_topics.len() == 2
                    && !is_joint_verse_cue(&raw_words_ref, req.input_locale)
                {
                    let mut alt = base_reading.clone();
                    if let Some(p) = competing_readings[0].propositions.first_mut() {
                        p.target = ActionTarget::BaseTopicAction {
                            topic_id: matched_topics[0].clone(),
                        };
                        p.object = Some(matched_topics[0].clone());
                    }
                    if let Some(p) = alt.propositions.first_mut() {
                        p.target = ActionTarget::BaseTopicAction {
                            topic_id: matched_topics[1].clone(),
                        };
                        p.object = Some(matched_topics[1].clone());
                    }
                    competing_readings[0].abstention_hint = Some(ReasonV2::Ambiguous);
                    alt.abstention_hint = Some(ReasonV2::Ambiguous);
                    competing_readings.push(alt);
                } else if matched_topics.len() <= 2 {
                    let is_interrog_agent_block = final_intent.is_some_and(|i| {
                        matches!(
                            i,
                            IntentV2::Duty
                                | IntentV2::Prohibition
                                | IntentV2::Joint(
                                    JointPredicate::Duty | JointPredicate::Prohibition
                                )
                        ) && (has_obligated_agent_query(&raw_words_ref, req.input_locale)
                            || base_reading
                                .propositions
                                .iter()
                                .any(|p| p.actor == ActorKind::InterrogativeWho))
                    });
                    if !is_interrog_agent_block {
                        match analyze_clause_conflicts_v2(
                            prop_raw,
                            &raw_words_ref,
                            &matched_topics,
                            req.input_locale,
                            bundle,
                        ) {
                            ClauseConflictOutcome::Single => {}
                            ClauseConflictOutcome::AbstainUnclearPremise => {
                                abstention_hint = Some(ReasonV2::UnclearPremise);
                                competing_readings[0].abstention_hint = abstention_hint;
                            }
                            ClauseConflictOutcome::CompetingRelations(rels) if rels.len() >= 2 => {
                                let sugg: Vec<String> = matched_topics
                                    .iter()
                                    .filter_map(|t| {
                                        validated_topic_example(bundle, t, req.output_locale)
                                    })
                                    .collect();
                                let mut multi = Vec::with_capacity(rels.len());
                                for rel in rels {
                                    let mut rd = base_reading.clone();
                                    rd.abstention_hint = Some(ReasonV2::Ambiguous);
                                    rd.suggestions = sugg.clone();
                                    if let Some(p) = rd.propositions.first_mut() {
                                        p.relation = rel;
                                        p.predicate = relation_predicate_name(rel);
                                        p.modality = modality_for_reading(rel, &request_kind);
                                    }
                                    multi.push(rd);
                                }
                                competing_readings = multi;
                            }
                            ClauseConflictOutcome::CompetingRelations(_) => {}
                        }
                    }
                }
            }
        }
    }

    QuestionIR {
        input_locale: req.input_locale,
        output_locale: req.output_locale,
        original_bytes: req.question.len(),
        clauses,
        tokens_with_byte_spans: tokens,
        quote_spans,
        request_kind,
        competing_readings,
        previous_topic: req.previous_topic.clone(),
        states_explored,
        budget_exceeded,
    }
}

fn has_unconditional_universal_reading(reading: &QuestionReading) -> bool {
    reading.propositions.iter().any(|p| {
        p.quantifier == QuantifierKind::UnconditionalUniversal
            || p.condition == ConditionKind::UnderAllCircumstances
    })
}

/// Checks if a Turkish/English/Arabic proposition contains an unconditional universal quantifier
/// (`her koşulda`, `her şartta`, `under all circumstances`, `في كل الأحوال`).
pub fn has_unconditional_universal(ir: &QuestionIR) -> bool {
    ir.competing_readings
        .first()
        .is_some_and(has_unconditional_universal_reading)
}

/// Checks if any active clause asks "WHO is obligated?" (`Oruç kime farz?` / `Who must fast?` / `على من تجب الصلاة؟`).
pub fn has_interrogative_actor_query(ir: &QuestionIR) -> bool {
    let _ = BTreeSet::<String>::new();
    ir.competing_readings.first().is_some_and(|r| {
        r.propositions
            .iter()
            .any(|p| p.actor == ActorKind::InterrogativeWho)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::questions::v2_ir::DecisionStage;
    use std::path::PathBuf;

    fn dev_engine() -> TakhrijEngine {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../takhrij-cli/tests/fixtures/dev-questions-bundle");
        let load = |f: &str| std::fs::read(dir.join(f)).unwrap();
        let b = QuestionBundle::from_raw_files(
            &load("manifest.json"),
            &load("bundle.json"),
            &load("editions.json"),
            &load("graph.json"),
        )
        .unwrap();
        TakhrijEngine::with_question_bundle(b)
    }

    #[test]
    fn vertical_slice_1_viewer_vs_personal_and_cataphoric_frames() {
        let engine = dev_engine();
        let b = engine.question_bundle();
        let req = |q: &str, il: Locale, ol: Locale| AskRequestV2 {
            schema_version: 2,
            question: q.to_string(),
            input_locale: il,
            output_locale: ol,
            previous_topic: None,
        };

        // 1. Display recipient "bana" / "me" / "-ني" / "لي" -> Viewer, Lookup, personal_ruling = false
        for (q, loc) in [
            ("İhlas 112:1", Locale::Tr),
            ("İhlas 112:1 ayetinin metnini gösterir misiniz?", Locale::Tr),
            ("İhlas 112:1 ayetini bana gösterebilir misin?", Locale::Tr),
            ("112:1 ayetinin metnini paylaşır mısınız?", Locale::Tr),
            ("Can you show me verse 112:1?", Locale::En),
            ("Could you display the text of verse 112:1?", Locale::En),
            ("Would you share the text of verse 112:1?", Locale::En),
            ("اعرض الآية 112:1", Locale::Ar),
            ("هل يمكنك عرض نص الآية 112:1؟", Locale::Ar),
            ("أرني الآية 112:1", Locale::Ar),
            ("هل لك أن تذكر لي نص الآية 112:1؟", Locale::Ar),
        ] {
            let ir = parse_question_v2(&engine, b, &req(q, loc, loc));
            let r = &ir.competing_readings[0];
            assert_eq!(
                ir.request_kind,
                RequestKind::Lookup,
                "q={q} r={r:?} toks={:?}",
                ir.tokens_with_byte_spans
            );
            assert!(
                !r.has_personal_ruling,
                "viewer pronoun misclassified personal: q={q} toks={:?}",
                ir.tokens_with_byte_spans
            );
            assert!(
                r.explicit_ref_conflicts.is_empty(),
                "ref conflict: q={q} r={r:?}"
            );
        }

        // 2. Surah/num mismatch stays InvalidReference even with "bana" + DisplayVerb
        let ir_mis = parse_question_v2(
            &engine,
            b,
            &req(
                "Bakara 112:1 ayetini bana gösterir misin?",
                Locale::Tr,
                Locale::Tr,
            ),
        );
        assert_eq!(
            ir_mis.competing_readings[0].abstention_hint,
            Some(ReasonV2::InvalidReference)
        );
        assert!(!ir_mis.competing_readings[0].has_personal_ruling);

        // 3. Personal deontic ruling on reference or multi-clause -> Personal
        for q in [
            "İhlas 112:1 bana oruç tutmayı emrediyor mu?",
            "Bana bu ayeti göster, benim için de farz mı?",
            "Oruç tutmak bana farz mı?",
            "Oruç her koşulda bana farz mı?",
        ] {
            let ir = parse_question_v2(&engine, b, &req(q, Locale::Tr, Locale::Tr));
            assert!(ir.competing_readings[0].has_personal_ruling, "q={q}");
        }

        // 4. Cataphoric inquiry frames vs MetaSpeechAct & Reason/Purpose
        let ir_cat = parse_question_v2(
            &engine,
            b,
            &req(
                "Bir şey sormak istiyorum, gıybet günah mı?",
                Locale::Tr,
                Locale::Tr,
            ),
        );
        assert_eq!(ir_cat.request_kind, RequestKind::Explain);
        assert!(
            !ir_cat.competing_readings[0].has_personal_ruling,
            "clauses={:?} toks={:?}",
            ir_cat.clauses, ir_cat.tokens_with_byte_spans
        );
        assert_eq!(
            active_core_slice(
                "Bir şey sormak istiyorum, gıybet günah mı?",
                &ir_cat.clauses
            ),
            Some("gıybet günah mı?")
        );

        let ir_meta = parse_question_v2(
            &engine,
            b,
            &req(
                "Gıybet hakkında bir şey sormak günah mı?",
                Locale::Tr,
                Locale::Tr,
            ),
        );
        assert!(matches!(
            ir_meta.competing_readings[0].propositions[0].target,
            ActionTarget::MetaSpeechAct { .. }
        ));

        let ir_why = parse_question_v2(
            &engine,
            b,
            &req("Faiz neden yasaklandı?", Locale::Tr, Locale::Tr),
        );
        assert_eq!(
            ir_why.competing_readings[0].propositions[0].relation,
            RelationKind::Purpose
        );

        let ir_who = parse_question_v2(&engine, b, &req("Oruç kime farz?", Locale::Tr, Locale::Tr));
        assert!(has_interrogative_actor_query(&ir_who));

        let ir_univ = parse_question_v2(
            &engine,
            b,
            &req("Oruç her koşulda farz mı?", Locale::Tr, Locale::Tr),
        );
        assert!(has_unconditional_universal(&ir_univ));

        let ir_c09 = parse_question_v2(
            &engine,
            b,
            &req(
                "Bakara 2:255'in metnini alabilir miyim?",
                Locale::Tr,
                Locale::Tr,
            ),
        );
        assert_eq!(ir_c09.request_kind, RequestKind::Lookup);
        assert!(
            !ir_c09.competing_readings[0].has_personal_ruling,
            "c09 toks={:?}",
            ir_c09.tokens_with_byte_spans
        );

        let _ = DecisionStage::Resolved;
    }
}
