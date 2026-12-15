use crate::advisory::match_advisories;
use crate::citation::inspect_citations;
use crate::corpus::{
    Corpus, IndexedDua, collection_label_en, collection_label_tr, hadith_matches_scheme_number,
};
use crate::normalize::{
    LineIndex, extract_arabic_spans, is_arabic_char, is_arabic_framing, normalize_arabic,
    normalize_latin,
};
use crate::types::{
    CoverageSummary, Diagnostic, DiagnosticCode, DiffOp, HadithNumberScheme, MatchKind,
    OverallVerdict, Severity, VerifyReport,
};

/// Runs the full multi-stage deterministic verification pipeline over any text
/// (single dua, Quran quote, Sahih hadith, transliteration, WhatsApp forward, or full LLM response).
pub fn lint_document(input: &str, corpus: &Corpus) -> VerifyReport {
    let line_index = LineIndex::new(input);
    let mut diagnostics: Vec<Diagnostic> = Vec::new();
    let mut covered_ranges: Vec<(usize, usize)> = Vec::new();

    // Stage 1: Open Mawdu'at (CVE-style) Advisory Database scan across all languages
    let advisory_diags = match_advisories(input, &corpus.advisories, &line_index);
    let actionable_advisory_spans: Vec<(usize, usize)> = advisory_diags
        .iter()
        .filter(|d| matches!(d.severity, Severity::Error | Severity::Warning))
        .map(|d| (d.span.start, d.span.end))
        .collect();
    diagnostics.extend(advisory_diags);

    // Stage 2: Extract & validate Quran and Hadith citations (bounds check + retention)
    let (citation_diags, valid_quran_refs, valid_hadith_refs) =
        inspect_citations(input, corpus, &line_index);
    for d in &citation_diags {
        covered_ranges.push((d.span.start, d.span.end));
    }
    diagnostics.extend(citation_diags);

    // Stage 3: Extract & verify every Arabic span (exact-first across Quran -> Dua -> Hadith,
    // then splice detection, then fuzzy corruption detection)
    // Carve out valid/invalid citation spans cleanly instead of only dropping fully-contained spans,
    // so trailing Arabic scheme labels like `صحيح مسلم (الترقيم العربي 1220)` never contaminate the matn.
    let mut exclusion_ranges: Vec<(usize, usize)> =
        Vec::with_capacity(valid_quran_refs.len() + valid_hadith_refs.len() + covered_ranges.len());
    for q in &valid_quran_refs {
        exclusion_ranges.push((q.start, q.end));
    }
    for h in &valid_hadith_refs {
        exclusion_ranges.push((h.start, h.end));
    }
    exclusion_ranges.extend(covered_ranges.iter().copied());
    let arabic_spans =
        subtract_citation_spans(input, extract_arabic_spans(input, 2), &exclusion_ranges);

    // Full-range matched Quran spans: (start, end, surah, ayah_start, ayah_end)
    let mut matched_quran_spans: Vec<(usize, usize, u16, u16, u16)> = Vec::new();
    // Matched exact Hadith spans: (start, end, all_matched_hadith_indices)
    let mut matched_hadith_spans: Vec<(usize, usize, Vec<usize>)> = Vec::new();

    let mut titled_quotes = Vec::new();
    let mut previous_end = 0;
    for &(start, end, span_text) in &arabic_spans {
        let prefix_start = previous_end.max(floor_utf8(input, start.saturating_sub(120)));
        previous_end = end;
        let already_flagged_advisory = actionable_advisory_spans
            .iter()
            .any(|&(as_, ae)| as_ <= end && ae >= start);
        if already_flagged_advisory {
            continue;
        }

        // Find nearest adjacent valid Quran/Hadith citation to respect bound-citation preference
        // Titles may disambiguate a recurring excerpt but never override a numeric citation.
        let title = find_title(input, prefix_start, start, corpus);
        let bound_quran: Option<(u16, u16)> =
            find_nearest_quran_ref(input, &line_index, start, end, &valid_quran_refs)
                .map(|q| (q.surah, q.ayah_start))
                .or_else(|| title.as_ref().map(|t| (t.expected.0, t.expected.1)));
        let bound_hadith: Option<(&str, &str, Option<HadithNumberScheme>)> =
            find_nearest_hadith_ref(input, &line_index, start, end, &valid_hadith_refs)
                .map(|h| (h.collection_id.as_str(), h.number_raw.as_str(), h.scheme));

        // === 3.1 EXACT-FIRST ACROSS ALL THREE CORPORA ===
        // 3.1a Exact Quran (single, up to 10 consecutive ayahs, or exact contiguous excerpt >= 3 words)
        if let Some(exact_res) = corpus.find_exact_quran_matches(span_text, bound_quran) {
            let qm = exact_res.best;
            let v = &corpus.verses[qm.verse_idx].verse;
            let v_end = &corpus.verses[qm.end_verse_idx].verse;
            let s = corpus.get_surah(v.surah).unwrap();
            let ref_num = if qm.end_verse_idx > qm.verse_idx {
                format!("{}:{}-{}", v.surah, v.ayah, v_end.ayah)
            } else {
                format!("{}:{}", v.surah, v.ayah)
            };
            let canon_ar = (qm.verse_idx..=qm.end_verse_idx)
                .map(|i| corpus.verses[i].verse.text_ar.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let canon_en = (qm.verse_idx..=qm.end_verse_idx)
                .map(|i| corpus.verses[i].verse.text_en.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let canon_tr = (qm.verse_idx..=qm.end_verse_idx)
                .map(|i| corpus.verses[i].verse.text_tr.as_str())
                .collect::<Vec<_>>()
                .join(" ");

            if let Some(t) = title {
                titled_quotes.push((t, v.surah, v.ayah, v_end.ayah));
            }
            matched_quran_spans.push((start, end, v.surah, v.ayah, v_end.ayah));
            covered_ranges.push((start, end));

            if exact_res.all_conflict_harakat {
                diagnostics.push(Diagnostic {
                    code: DiagnosticCode::QurHarakatDiff,
                    severity: Severity::Warning,
                    span: line_index.make_span(input, start, end),
                    matched_text: span_text.to_string(),
                    title: format!(
                        "Vocalization differs from bundled Tanzil text: {} ({ref_num})",
                        s.name_en
                    ),
                    title_tr: format!(
                        "Hareke Farklılığı Tespit Edildi (Tanzil Metni): {} ({ref_num})",
                        s.name_tr
                    ),
                    message_en: format!(
                        "Vocalization differs from the bundled Tanzil text for Quran {} {ref_num}. Consonantal spelling matches, but one or more explicit short vowels (fatha/damma/kasra) conflict with the bundled Uthmani reference.",
                        s.name_en
                    ),
                    message_tr: format!(
                        "Alıntılanan metnin harekesi (fetha/damme/kesra) {} {ref_num} için paketli Tanzil Osmanî metninden farklılık gösteriyor; hareke farkı anlamı değiştirebilir.",
                        s.name_tr
                    ),
                    reference: Some(format!("Quran {ref_num} ({})", s.name_en)),
                    advisory_id: None,
                    canonical_arabic: Some(canon_ar.clone()),
                    translation_en: Some(canon_en),
                    translation_tr: Some(canon_tr),
                    suggestion_en: Some(format!(
                        "Verify vocalization against verbatim Tanzil text: {canon_ar}"
                    )),
                    suggestion_tr: Some(format!(
                        "Harekeleri Tanzil Osmanî asıl metniyle kontrol edin: {canon_ar}"
                    )),
                    citations: vec!["Tanzil Project — Uthmani Quran Text (tanzil.net)".to_string()],
                    word_diffs: Vec::new(),
                    match_kind: Some(if qm.is_partial_window {
                        MatchKind::ExactExcerpt
                    } else {
                        MatchKind::NormalizedExact
                    }),
                    alternative_references: exact_res.alternative_references,
                    edition: Some("Tanzil Uthmani 1.1".to_string()),
                    confidence: 0.95,
                });
            } else if qm.context_omitted {
                diagnostics.push(Diagnostic {
                    code: DiagnosticCode::ContextOmitted,
                    severity: Severity::Warning,
                    span: line_index.make_span(input, start, end),
                    matched_text: span_text.to_string(),
                    title: format!(
                        "Excerpt omits surrounding negation/qualification: {} ({ref_num})",
                        s.name_en
                    ),
                    title_tr: format!(
                        "Eksik Bağlam / Olumsuzluk Eki Atlanmış Alıntı: {} ({ref_num})",
                        s.name_tr
                    ),
                    message_en: format!(
                        "Exact excerpt from Quran {} {ref_num}, but it omits an immediately preceding negation or qualifying condition in the source verse. Verification is withheld — inspect the full verse.",
                        s.name_en
                    ),
                    message_tr: format!(
                        "Alıntı {} {ref_num} ayetinin bir bölümüyle eşleşiyor ancak hemen öncesindeki olumsuzluk edatı veya devamındaki şart/bağlam eksiltilmiş. Tam ayeti inceleyin.",
                        s.name_tr
                    ),
                    reference: Some(format!("Quran {ref_num} ({})", s.name_en)),
                    advisory_id: None,
                    canonical_arabic: Some(canon_ar.clone()),
                    translation_en: Some(canon_en),
                    translation_tr: Some(canon_tr),
                    suggestion_en: Some(format!("Quote with full context: {canon_ar}")),
                    suggestion_tr: Some(format!("Tam bağlamıyla aktarın: {canon_ar}")),
                    citations: vec!["Tanzil Project — Uthmani Quran Text (tanzil.net)".to_string()],
                    word_diffs: Vec::new(),
                    match_kind: Some(MatchKind::ExactExcerpt),
                    alternative_references: exact_res.alternative_references,
                    edition: Some("Tanzil Uthmani 1.1".to_string()),
                    confidence: 0.95,
                });
            } else {
                let raw_exact = span_text.trim() == canon_ar.trim();
                let mk = if qm.is_partial_window {
                    MatchKind::ExactExcerpt
                } else if raw_exact {
                    MatchKind::RawExact
                } else {
                    MatchKind::NormalizedExact
                };
                diagnostics.push(Diagnostic {
                    code: DiagnosticCode::QurExact,
                    severity: Severity::Verified,
                    span: line_index.make_span(input, start, end),
                    matched_text: span_text.to_string(),
                    title: format!("Verified Quranic verse: {} ({ref_num})", s.name_en),
                    title_tr: format!("Doğrulanan Kur'an Ayeti: {} ({ref_num})", s.name_tr),
                    message_en: format!(
                        "Matches Quran {} {ref_num} ({}).",
                        s.name_en,
                        match mk {
                            MatchKind::RawExact => "verbatim raw match",
                            MatchKind::ExactExcerpt => "exact excerpt",
                            _ if qm.end_verse_idx > qm.verse_idx => "consecutive verses",
                            _ => "orthographically normalized exact match",
                        }
                    ),
                    message_tr: format!(
                        "Kur'an-ı Kerim {} suresi {ref_num} ile doğrulandı ({}).",
                        s.name_tr,
                        match mk {
                            MatchKind::RawExact => "birebir tam metin",
                            MatchKind::ExactExcerpt => "tam bölüm alıntısı",
                            _ if qm.end_verse_idx > qm.verse_idx => "ardışık ayetler",
                            _ => "imlâ normalize tam eşleşme",
                        }
                    ),
                    reference: Some(format!("Quran {ref_num} ({})", s.name_en)),
                    advisory_id: None,
                    canonical_arabic: Some(canon_ar),
                    translation_en: Some(canon_en),
                    translation_tr: Some(canon_tr),
                    suggestion_en: None,
                    suggestion_tr: None,
                    citations: vec!["Tanzil Project — Uthmani Quran Text (tanzil.net)".to_string()],
                    word_diffs: Vec::new(),
                    match_kind: Some(mk),
                    alternative_references: exact_res.alternative_references,
                    edition: Some("Tanzil Uthmani 1.1".to_string()),
                    confidence: 1.0,
                });
            }
            continue;
        }

        // 3.1b Exact Prophetic Ma'thur Dua (checked BEFORE fuzzy Quran so HAD-DUA-015 is never hijacked!)
        if let Some(dm) = corpus.find_exact_arabic_dua(span_text) {
            let d = &corpus.duas[dm.dua_idx].dua;
            covered_ranges.push((start, end));
            if dm.context_omitted {
                diagnostics.push(Diagnostic {
                    code: DiagnosticCode::ContextOmitted,
                    severity: Severity::Warning,
                    span: line_index.make_span(input, start, end),
                    matched_text: span_text.to_string(),
                    title: format!("Excerpt omits negation/context from Ma'thur Dua: {}", d.title_en),
                    title_tr: format!("Me'sûr Duadan Eksik Bağlamlı Alıntı: {}", d.title_tr),
                    message_en: format!(
                        "Excerpt matches {} ({}), but omits preceding negation or qualification. Inspect full wording.",
                        d.title_en, d.source
                    ),
                    message_tr: format!(
                        "Alıntı {} ({}) metninin bir kısmıyla eşleşiyor ancak önceki olumsuzluk veya bağlam eksiltilmiş.",
                        d.title_tr, d.source
                    ),
                    reference: Some(d.source.clone()),
                    advisory_id: None,
                    canonical_arabic: Some(d.arabic.clone()),
                    translation_en: Some(d.meaning_en.clone()),
                    translation_tr: Some(d.meaning_tr.clone()),
                    suggestion_en: Some(format!("Quote full supplication: {}", d.arabic)),
                    suggestion_tr: Some(format!("Duayı tam metniyle aktarın: {}", d.arabic)),
                    citations: vec![d.source.clone()],
                    word_diffs: Vec::new(),
                    match_kind: Some(MatchKind::ExactExcerpt),
                    alternative_references: Vec::new(),
                    edition: None,
                    confidence: 0.95,
                });
            } else {
                let raw_exact = span_text.trim() == d.arabic.trim();
                let mk = if dm.is_partial_window {
                    MatchKind::ExactExcerpt
                } else if raw_exact {
                    MatchKind::RawExact
                } else {
                    MatchKind::NormalizedExact
                };
                diagnostics.push(Diagnostic {
                    code: DiagnosticCode::DuaVerified,
                    severity: Severity::Verified,
                    span: line_index.make_span(input, start, end),
                    matched_text: span_text.to_string(),
                    title: format!("Verified Ma'thur Prophetic Dua: {}", d.title_en),
                    title_tr: format!("Doğrulanan Me'sûr Nebevî Dua: {}", d.title_tr),
                    message_en: format!(
                        "Exact textual match with prophetic supplication ({}) traced to {}.",
                        d.grade, d.source
                    ),
                    message_tr: format!(
                        "Me'sûr nebevî dua ({}) ile tam eşleşme — Kaynak: {}.",
                        d.grade, d.source
                    ),
                    reference: Some(d.source.clone()),
                    advisory_id: None,
                    canonical_arabic: Some(d.arabic.clone()),
                    translation_en: Some(d.meaning_en.clone()),
                    translation_tr: Some(d.meaning_tr.clone()),
                    suggestion_en: None,
                    suggestion_tr: None,
                    citations: vec![d.source.clone()],
                    word_diffs: Vec::new(),
                    match_kind: Some(mk),
                    alternative_references: Vec::new(),
                    edition: None,
                    confidence: 1.0,
                });
            }
            continue;
        }

        // 3.1c Exact Classical Arabic Hadith (all 14,982 lossless records, deterministic!)
        if let Some(hm) = corpus.find_exact_arabic_hadith_with_scheme(span_text, bound_hadith) {
            let h = &corpus.hadiths[hm.hadith_idx];
            let coll_en = collection_label_en(&h.collection);
            let coll_tr = collection_label_tr(&h.collection);
            let disp_num = h.display_number();
            let edition_info = if h.collection == "muslim" && !h.arabic_number.is_empty() {
                Some(format!(
                    "fawazahmed0/hadith-api@1 (arabic #{}, seq #{})",
                    h.arabic_number, h.hadith_number
                ))
            } else {
                Some(format!("fawazahmed0/hadith-api@1 (#{})", h.hadith_number))
            };

            matched_hadith_spans.push((start, end, hm.all_matched_indices));
            covered_ranges.push((start, end));

            if hm.context_omitted {
                diagnostics.push(Diagnostic {
                    code: DiagnosticCode::ContextOmitted,
                    severity: Severity::Warning,
                    span: line_index.make_span(input, start, end),
                    matched_text: span_text.to_string(),
                    title: format!(
                        "Hadith excerpt omits negation/context: {coll_en} #{disp_num}"
                    ),
                    title_tr: format!(
                        "Hadis Alıntısında Eksik Olumsuzluk / Bağlam: {coll_tr} #{disp_num}"
                    ),
                    message_en: format!(
                        "Matches an excerpt inside {coll_en} #{disp_num}, but omits an immediately preceding negation or qualifying phrase (reversing or altering the statement's meaning). Verification withheld.",
                    ),
                    message_tr: format!(
                        "{coll_tr} #{disp_num} metninin bir bölümüyle eşleşiyor ancak hemen öncesindeki olumsuzluk edatı veya şart eksiltilmiş (anlam tersine dönebilir). Tam metni kontrol edin.",
                    ),
                    reference: Some(format!("{coll_en} #{disp_num}")),
                    advisory_id: None,
                    canonical_arabic: Some(h.text_ar.clone()),
                    translation_en: None,
                    translation_tr: None,
                    suggestion_en: Some(format!("Inspect full source matn in {coll_en} #{disp_num}.")),
                    suggestion_tr: Some(format!("{coll_tr} #{disp_num} tam metnini kontrol edin.")),
                    citations: vec![format!("{coll_en} #{disp_num} (Classical Arabic Matn)")],
                    word_diffs: Vec::new(),
                    match_kind: Some(MatchKind::ExactExcerpt),
                    alternative_references: hm.alternative_references,
                    edition: edition_info,
                    confidence: 0.95,
                });
            } else {
                // Neutral label for Nawawi 40 (e.g. #32 is explicitly graded Hasan in text!)
                let (title_en, title_tr) = if h.collection == "nawawi40" {
                    (
                        format!("Matched in {coll_en} #{disp_num}"),
                        format!("{coll_tr} #{disp_num} ile Eşleşti"),
                    )
                } else {
                    (
                        format!("Verified Hadith Matn: {coll_en} #{disp_num}"),
                        format!("Doğrulanan Hadis Metni: {coll_tr} #{disp_num}"),
                    )
                };
                let mk = if hm.is_partial_window {
                    MatchKind::ExactExcerpt
                } else if span_text.trim() == h.text_ar.trim() {
                    MatchKind::RawExact
                } else {
                    MatchKind::NormalizedExact
                };
                diagnostics.push(Diagnostic {
                    code: DiagnosticCode::HadVerified,
                    severity: Severity::Verified,
                    span: line_index.make_span(input, start, end),
                    matched_text: span_text.to_string(),
                    title: title_en,
                    title_tr,
                    message_en: format!(
                        "Exact textual match in {coll_en} #{disp_num} ({}).",
                        if hm.is_partial_window {
                            "exact excerpt"
                        } else {
                            "full record"
                        }
                    ),
                    message_tr: format!(
                        "{coll_tr} #{disp_num} klasik Arapça metniyle tam eşleşme ({}).",
                        if hm.is_partial_window {
                            "tam bölüm alıntısı"
                        } else {
                            "tam kayıt"
                        }
                    ),
                    reference: Some(format!("{coll_en} #{disp_num}")),
                    advisory_id: None,
                    canonical_arabic: Some(h.text_ar.clone()),
                    translation_en: None,
                    translation_tr: None,
                    suggestion_en: None,
                    suggestion_tr: None,
                    citations: vec![format!("{coll_en} #{disp_num} (Classical Arabic Matn)")],
                    word_diffs: Vec::new(),
                    match_kind: Some(mk),
                    alternative_references: hm.alternative_references,
                    edition: edition_info,
                    confidence: 1.0,
                });
            }
            continue;
        }

        // === 3.2 SPLICE DETECTION (minimum 6 words / 3 words per side) ===
        if let Some((m1, m2)) = corpus.detect_spliced_verses(span_text) {
            let v1 = &corpus.verses[m1.verse_idx].verse;
            let v2 = &corpus.verses[m2.verse_idx].verse;
            let s1 = corpus.get_surah(v1.surah).unwrap();
            let s2 = corpus.get_surah(v2.surah).unwrap();
            covered_ranges.push((start, end));
            diagnostics.push(Diagnostic {
                code: DiagnosticCode::QurSpliced,
                severity: Severity::Error,
                span: line_index.make_span(input, start, end),
                matched_text: span_text.to_string(),
                title: format!(
                    "Spliced Quranic verses detected ({}:{} fused with {}:{})",
                    v1.surah, v1.ayah, v2.surah, v2.ayah
                ),
                title_tr: format!(
                    "Birleştirilmiş (Spliced) Ayetler Tespit Edildi ({}:{} + {}:{})",
                    v1.surah, v1.ayah, v2.surah, v2.ayah
                ),
                message_en: format!(
                    "This Arabic quotation fuses non-consecutive Quranic verses: {} {}:{} and {} {}:{}.",
                    s1.name_en, v1.surah, v1.ayah, s2.name_en, v2.surah, v2.ayah
                ),
                message_tr: format!(
                    "Bu Arapça alıntı ardışık olmayan iki farklı ayeti birbirine yapıştırmış: {} {}:{} ile {} {}:{}.",
                    s1.name_tr, v1.surah, v1.ayah, s2.name_tr, v2.surah, v2.ayah
                ),
                reference: Some(format!("{}:{} + {}:{}", v1.surah, v1.ayah, v2.surah, v2.ayah)),
                advisory_id: None,
                canonical_arabic: Some(format!("{}  |  {}", v1.text_ar, v2.text_ar)),
                translation_en: Some(format!("{} | {}", v1.text_en, v2.text_en)),
                translation_tr: Some(format!("{} | {}", v1.text_tr, v2.text_tr)),
                suggestion_en: Some("Separate and quote each verse verbatim from Tanzil.".to_string()),
                suggestion_tr: Some("İki ayeti birbirinden ayırıp her birini tam lafzıyla aktarın.".to_string()),
                citations: vec!["Tanzil Quran Uthmani Text (CC BY 3.0)".to_string()],
                word_diffs: Vec::new(),
                match_kind: Some(MatchKind::Approximate),
                alternative_references: Vec::new(),
                edition: Some("Tanzil Uthmani 1.1".to_string()),
                confidence: (m1.similarity + m2.similarity) / 2.0,
            });
            continue;
        }

        // === 3.3 FUZZY ALTERATION DETECTION (NEVER VERIFIED!) ===
        let fq = corpus.match_fuzzy_arabic_quran(span_text);
        let fd = corpus.match_fuzzy_arabic_dua(span_text);
        let fh = corpus.match_fuzzy_arabic_hadith(span_text);

        let q_sim = fq.as_ref().map_or(-1.0f32, |m| m.similarity);
        let d_sim = fd.as_ref().map_or(-1.0f32, |m| m.similarity);
        let h_sim = fh.as_ref().map_or(-1.0f32, |m| m.similarity);

        enum FuzzyWinner {
            Quran(crate::corpus::QuranMatch),
            Dua(crate::corpus::DuaMatch),
            Hadith(crate::corpus::HadithMatch),
            None,
        }
        let winner = match (fq, fd, fh) {
            (Some(qm), _, _) if q_sim >= d_sim && q_sim >= h_sim => FuzzyWinner::Quran(qm),
            (_, Some(dm), _) if d_sim >= h_sim => FuzzyWinner::Dua(dm),
            (_, _, Some(hm)) => FuzzyWinner::Hadith(hm),
            _ => FuzzyWinner::None,
        };

        if let FuzzyWinner::Quran(qm) = winner {
            let v = &corpus.verses[qm.verse_idx].verse;
            let v_end = &corpus.verses[qm.end_verse_idx].verse;
            let s = corpus.get_surah(v.surah).unwrap();
            let ref_num = if qm.end_verse_idx > qm.verse_idx {
                format!("{}:{}-{}", v.surah, v.ayah, v_end.ayah)
            } else {
                format!("{}:{}", v.surah, v.ayah)
            };
            let canon_ar = (qm.verse_idx..=qm.end_verse_idx)
                .map(|i| corpus.verses[i].verse.text_ar.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let canon_en = (qm.verse_idx..=qm.end_verse_idx)
                .map(|i| corpus.verses[i].verse.text_en.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let canon_tr = (qm.verse_idx..=qm.end_verse_idx)
                .map(|i| corpus.verses[i].verse.text_tr.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let mutated_count = qm
                .word_diffs
                .iter()
                .filter(|d| d.op != DiffOp::Equal)
                .count();
            if let Some(t) = title {
                titled_quotes.push((t, v.surah, v.ayah, v_end.ayah));
            }
            matched_quran_spans.push((start, end, v.surah, v.ayah, v_end.ayah));
            covered_ranges.push((start, end));

            diagnostics.push(Diagnostic {
                code: DiagnosticCode::QurCorrupt,
                severity: Severity::Error,
                span: line_index.make_span(input, start, end),
                matched_text: span_text.to_string(),
                title: format!(
                    "Corrupted Quranic text near {} ({ref_num}) — {mutated_count} word discrepancy(ies)",
                    s.name_en
                ),
                title_tr: format!(
                    "Bozuk Kur'an Metni: {} ({ref_num}) — {mutated_count} kelime farkı",
                    s.name_tr
                ),
                message_en: format!(
                    "Quoted Arabic resembles Quran {} {ref_num} ({:.0}% alignment) but contains {mutated_count} missing, extra, or altered word(s).",
                    s.name_en,
                    qm.similarity * 100.0
                ),
                message_tr: format!(
                    "Alıntılanan Arapça metin {} {ref_num} ayetine benziyor (%{:.0} hizalama) ancak {mutated_count} kelimede eksiklik, fazlalık veya bozulma var.",
                    s.name_tr,
                    qm.similarity * 100.0
                ),
                reference: Some(format!("Quran {ref_num} ({})", s.name_en)),
                advisory_id: None,
                canonical_arabic: Some(canon_ar.clone()),
                translation_en: Some(canon_en),
                translation_tr: Some(canon_tr),
                suggestion_en: Some(format!("Replace with verbatim Tanzil Uthmani text: {canon_ar}")),
                suggestion_tr: Some(format!("Tanzil Osmanî asıl metniyle düzeltin: {canon_ar}")),
                citations: vec!["Tanzil Project — Uthmani Quran Text (tanzil.net)".to_string()],
                word_diffs: qm.word_diffs,
                match_kind: Some(MatchKind::Approximate),
                alternative_references: Vec::new(),
                edition: Some("Tanzil Uthmani 1.1".to_string()),
                confidence: qm.similarity,
            });
        } else if let FuzzyWinner::Dua(dm) = winner {
            let d = &corpus.duas[dm.dua_idx].dua;
            let mutated_count = dm
                .word_diffs
                .iter()
                .filter(|x| x.op != DiffOp::Equal)
                .count();
            covered_ranges.push((start, end));

            diagnostics.push(Diagnostic {
                code: DiagnosticCode::DuaCorrupt,
                severity: Severity::Warning,
                span: line_index.make_span(input, start, end),
                matched_text: span_text.to_string(),
                title: format!(
                    "Altered Ma'thur Dua wording near {} — {mutated_count} discrepancy(ies)",
                    d.title_en
                ),
                title_tr: format!(
                    "Değiştirilmiş Me'sûr Dua Lafzı ({}) — {mutated_count} kelime farkı",
                    d.title_tr
                ),
                message_en: format!(
                    "Quoted Arabic resembles {} ({:.0}% alignment) but contains {mutated_count} textual discrepancy(ies). Verification withheld — compare against canonical wording.",
                    d.title_en,
                    dm.similarity * 100.0
                ),
                message_tr: format!(
                    "Alıntılanan dua {} metnine benziyor (%{:.0} hizalama) ancak {mutated_count} kelimede farklılık tespit edildi. Asıl lafızla karşılaştırın.",
                    d.title_tr,
                    dm.similarity * 100.0
                ),
                reference: Some(d.source.clone()),
                advisory_id: None,
                canonical_arabic: Some(d.arabic.clone()),
                translation_en: Some(d.meaning_en.clone()),
                translation_tr: Some(d.meaning_tr.clone()),
                suggestion_en: Some(format!("Canonical wording: {}", d.arabic)),
                suggestion_tr: Some(format!("Sahih asıl metin: {}", d.arabic)),
                citations: vec![d.source.clone()],
                word_diffs: dm.word_diffs,
                match_kind: Some(MatchKind::Approximate),
                alternative_references: Vec::new(),
                edition: None,
                confidence: dm.similarity,
            });
        } else if let FuzzyWinner::Hadith(hm) = winner {
            let h = &corpus.hadiths[hm.hadith_idx];
            let coll_en = collection_label_en(&h.collection);
            let coll_tr = collection_label_tr(&h.collection);
            let disp_num = h.display_number();
            let mutated_count = hm
                .word_diffs
                .iter()
                .filter(|x| x.op != DiffOp::Equal)
                .count();
            covered_ranges.push((start, end));

            diagnostics.push(Diagnostic {
                code: DiagnosticCode::HadCorrupt,
                severity: Severity::Warning,
                span: line_index.make_span(input, start, end),
                matched_text: span_text.to_string(),
                title: format!(
                    "Altered Hadith wording near {coll_en} #{disp_num} — {mutated_count} discrepancy(ies)"
                ),
                title_tr: format!(
                    "Değiştirilmiş Hadis Metni ({coll_tr} #{disp_num}) — {mutated_count} kelime farkı"
                ),
                message_en: format!(
                    "Quoted Arabic approximates {coll_en} #{disp_num} ({:.0}% alignment) but contains {mutated_count} missing, extra, or substituted word(s). Verification withheld.",
                    hm.similarity * 100.0
                ),
                message_tr: format!(
                    "Alıntılanan metin {coll_tr} #{disp_num} rivayetine yaklaşıyor (%{:.0} hizalama) ancak {mutated_count} kelimede eksiklik, fazlalık veya değişim var. Doğrulama verilmedi.",
                    hm.similarity * 100.0
                ),
                reference: Some(format!("{coll_en} #{disp_num}")),
                advisory_id: None,
                canonical_arabic: Some(h.text_ar.clone()),
                translation_en: None,
                translation_tr: None,
                suggestion_en: Some(format!(
                    "Compare carefully against the verbatim Arabic matn in {coll_en} #{disp_num}."
                )),
                suggestion_tr: Some(format!(
                    "{coll_tr} #{disp_num} asıl Arapça metniyle karşılaştırın."
                )),
                citations: vec![format!("{coll_en} #{disp_num} (Classical Arabic Matn)")],
                word_diffs: hm.word_diffs,
                match_kind: Some(MatchKind::Approximate),
                alternative_references: Vec::new(),
                edition: Some(format!("fawazahmed0/hadith-api@1 (#{})", h.hadith_number)),
                confidence: hm.similarity,
            });
        }
    }

    // === Stage 4a: Cross-check Quran citations vs matched Arabic verse (FULL RANGE + same-line pref!) ===
    let mut bound_quran_ref_indices = vec![false; valid_quran_refs.len()];
    for (qi, qref) in valid_quran_refs.iter().enumerate() {
        let qref_line = line_index.line_col(input, qref.start).0;
        let mut best_key: Option<(u8, usize)> = None;
        let mut best_matches: Vec<(u16, u16, u16)> = Vec::new();
        for &(s_start, s_end, ms, ma_start, ma_end) in &matched_quran_spans {
            let dist = if qref.end <= s_start {
                s_start - qref.end
            } else {
                qref.start.saturating_sub(s_end)
            };
            if dist > 160 {
                continue;
            }
            let span_line = line_index.line_col(input, s_start).0;
            // Tier 0: same line; Tier 1: forward on next line; Tier 2: backward on previous line
            let tier = if span_line == qref_line {
                0
            } else if s_start >= qref.end {
                1
            } else {
                2
            };
            let key = (tier, dist);
            match best_key {
                None => {
                    best_key = Some(key);
                    best_matches.push((ms, ma_start, ma_end));
                }
                Some(bk) if key < bk => {
                    best_key = Some(key);
                    best_matches.clear();
                    best_matches.push((ms, ma_start, ma_end));
                }
                Some(bk) if key == bk && !best_matches.contains(&(ms, ma_start, ma_end)) => {
                    best_matches.push((ms, ma_start, ma_end));
                }
                _ => {}
            }
        }
        if best_matches.len() > 1 {
            bound_quran_ref_indices[qi] = true;
            covered_ranges.push((qref.start, qref.end));
            diagnostics.push(Diagnostic {
                code: DiagnosticCode::HadEditionWarn,
                severity: Severity::Warning,
                span: line_index.make_span(input, qref.start, qref.end),
                matched_text: qref.raw.clone(),
                title: format!(
                    "Ambiguous Quran citation proximity for \"{}\"",
                    qref.raw
                ),
                title_tr: format!("Belirsiz Kur'an Atfı Bağı: \"{}\"", qref.raw),
                message_en: format!(
                    "The citation \"{}\" is equidistant to multiple distinct Quran quotations. Clarify which quotation it cites.",
                    qref.raw
                ),
                message_tr: format!(
                    "\"{}\" atfı birden fazla farklı Kur'an alıntısına eşit uzaklıkta; hangi alıntıya ait olduğu belirsiz.",
                    qref.raw
                ),
                reference: Some(qref.raw.clone()),
                advisory_id: None,
                canonical_arabic: None,
                translation_en: None,
                translation_tr: None,
                suggestion_en: Some("Place each citation immediately next to its corresponding quotation.".into()),
                suggestion_tr: Some("Her atfı yalnızca ait olduğu alıntının hemen yanına yerleştirin.".into()),
                citations: vec!["Tanzil Quran Cross-Reference Check".to_string()],
                word_diffs: Vec::new(),
                match_kind: None,
                alternative_references: Vec::new(),
                edition: None,
                confidence: 0.5,
            });
            continue;
        }
        if let Some(&(actual_s, actual_a_start, actual_a_end)) = best_matches.first() {
            bound_quran_ref_indices[qi] = true;
            covered_ranges.push((qref.start, qref.end));
            let cited_end = qref.ayah_end.unwrap_or(qref.ayah_start);
            let matches_cited = actual_s == qref.surah
                && actual_a_start >= qref.ayah_start
                && actual_a_end <= cited_end;
            if !matches_cited {
                let actual_meta = corpus.get_surah(actual_s).unwrap();
                let cited_label = if let Some(ce) = qref.ayah_end {
                    format!("{}:{}-{ce}", qref.surah, qref.ayah_start)
                } else {
                    format!("{}:{}", qref.surah, qref.ayah_start)
                };
                let actual_label = if actual_a_end > actual_a_start {
                    format!("{actual_s}:{actual_a_start}-{actual_a_end}")
                } else {
                    format!("{actual_s}:{actual_a_start}")
                };
                diagnostics.push(Diagnostic {
                    code: DiagnosticCode::QurRefMismatch,
                    severity: Severity::Error,
                    span: line_index.make_span(input, qref.start, qref.end),
                    matched_text: qref.raw.clone(),
                    title: format!(
                        "Citation mismatch: cited {cited_label} but quoted Arabic is {actual_label}"
                    ),
                    title_tr: format!(
                        "Atıf Uyuşmazlığı: {cited_label} yazılmış ancak ayet {actual_label}"
                    ),
                    message_en: format!(
                        "The citation \"{}\" points to {cited_label}, whereas the adjacent quoted Arabic verse is actually {} {actual_label}.",
                        qref.raw, actual_meta.name_en
                    ),
                    message_tr: format!(
                        "\"{}\" atfı {cited_label} aralığını gösteriyor; ancak hemen yanındaki Arapça ayet aslında {} {actual_label} ayetidir.",
                        qref.raw, actual_meta.name_tr
                    ),
                    reference: Some(format!("Actual verse: {actual_label}")),
                    advisory_id: None,
                    canonical_arabic: corpus
                        .get_verse(actual_s, actual_a_start)
                        .map(|v| v.verse.text_ar.clone()),
                    translation_en: None,
                    translation_tr: None,
                    suggestion_en: Some(format!("Update citation to Quran {actual_label}.")),
                    suggestion_tr: Some(format!(
                        "Atfı {} {actual_label} olarak düzeltin.",
                        actual_meta.name_tr
                    )),
                    citations: vec!["Tanzil Quran Cross-Reference Check".to_string()],
                    word_diffs: Vec::new(),
                    match_kind: None,
                    alternative_references: Vec::new(),
                    edition: None,
                    confidence: 0.98,
                });
            }
        }
    }

    // === Stage 4b: Cross-check known famous dua titles (e.g. "Ayetel Kürsi: قل هو الله أحد") ===
    check_known_title_cross_refs(
        input,
        corpus,
        &line_index,
        titled_quotes,
        &mut diagnostics,
        &mut covered_ranges,
    );

    // === Stage 4c: Cross-check valid Hadith citations against matched Arabic hadiths ===
    let mut bound_hadith_ref_indices = vec![false; valid_hadith_refs.len()];
    for (hi, href) in valid_hadith_refs.iter().enumerate() {
        // A valid number is not evidence of a quotation. Preserve an unresolved
        // citation even when the same text occurs in another collection.
        let key = (href.collection_id.clone(), href.number_raw.clone());
        let exists_under_scheme = match href.scheme {
            Some(HadithNumberScheme::Arabic) => corpus.hadith_arabic_lookup.contains_key(&key),
            Some(HadithNumberScheme::Sequential) => corpus.hadith_seq_lookup.contains_key(&key),
            None | Some(HadithNumberScheme::Default) => {
                corpus.hadith_arabic_lookup.contains_key(&key)
                    || corpus.hadith_seq_lookup.contains_key(&key)
            }
        };
        if !exists_under_scheme {
            diagnostics.push(Diagnostic {
                code: DiagnosticCode::HadRefUnverified,
                severity: Severity::Info,
                span: line_index.make_span(input, href.start, href.end),
                matched_text: href.raw.clone(),
                title: format!("Unverified citation: {}", href.raw),
                title_tr: format!("Doğrulanamayan atıf: {}", href.raw),
                message_en: "Only the number range was checked. This record is unavailable in the local corpus. A match elsewhere cannot confirm the cited source.".into(),
                message_tr: "Yalnızca numara aralığı kontrol edildi. Bu kaydın metni yerel derlemde yok. Başka bir eserdeki eşleşme bu atfı doğrulamaz.".into(),
                reference: None,
                advisory_id: None,
                canonical_arabic: None,
                translation_en: None,
                translation_tr: None,
                suggestion_en: None,
                suggestion_tr: None,
                citations: Vec::new(),
                word_diffs: Vec::new(),
                match_kind: None,
                alternative_references: Vec::new(),
                edition: None,
                confidence: 0.0,
            });
            continue;
        }
        let href_line = line_index.line_col(input, href.start).0;
        let mut best_key: Option<(u8, usize)> = None;
        let mut tied_spans: Vec<(usize, &Vec<usize>)> = Vec::new();
        for (si, (s_start, s_end, matched_indices)) in matched_hadith_spans.iter().enumerate() {
            let Some(dist) = effective_prox_dist(input, *s_start, *s_end, href.start, href.end)
            else {
                continue;
            };
            let span_line = line_index.line_col(input, *s_start).0;
            let tier = if span_line == href_line {
                0
            } else if *s_start >= href.end {
                1
            } else {
                2
            };
            let key = (tier, dist);
            match best_key {
                None => {
                    best_key = Some(key);
                    tied_spans.push((si, matched_indices));
                }
                Some(bk) if key < bk => {
                    best_key = Some(key);
                    tied_spans.clear();
                    tied_spans.push((si, matched_indices));
                }
                Some(bk) if key == bk => {
                    tied_spans.push((si, matched_indices));
                }
                _ => {}
            }
        }
        if let Some((tied_key, first_tied)) = best_key.zip(tied_spans.first().copied()) {
            let (bound_span_idx, matched_indices) = first_tied;
            let (b_start, b_end, _) = &matched_hadith_spans[bound_span_idx];
            let span_has_conflicting_ref_tie = {
                let mut ref_best: Option<(u8, usize)> = None;
                let mut tied_refs: Vec<usize> = Vec::new();
                for (ri, r) in valid_hadith_refs.iter().enumerate() {
                    let Some(dist) = effective_prox_dist(input, *b_start, *b_end, r.start, r.end)
                    else {
                        continue;
                    };
                    let rline = line_index.line_col(input, r.start).0;
                    let sline = line_index.line_col(input, *b_start).0;
                    let tier = if rline == sline {
                        0
                    } else if r.end <= *b_start {
                        1
                    } else {
                        2
                    };
                    let rk = (tier, dist);
                    match ref_best {
                        None => {
                            ref_best = Some(rk);
                            tied_refs.push(ri);
                        }
                        Some(rb) if rk < rb => {
                            ref_best = Some(rk);
                            tied_refs.clear();
                            tied_refs.push(ri);
                        }
                        Some(rb) if rk == rb => {
                            tied_refs.push(ri);
                        }
                        _ => {}
                    }
                }
                tied_refs.contains(&hi)
                    && tied_refs.iter().any(|&other| {
                        let o = &valid_hadith_refs[other];
                        (o.collection_id.as_str(), o.number_raw.as_str(), o.scheme)
                            != (
                                href.collection_id.as_str(),
                                href.number_raw.as_str(),
                                href.scheme,
                            )
                    })
            };
            let span_tie_ambiguous =
                tied_spans.len() > 1 && tied_spans.windows(2).any(|w| w[0].1 != w[1].1);
            if span_tie_ambiguous || span_has_conflicting_ref_tie {
                let _ = tied_key;
                bound_hadith_ref_indices[hi] = true;
                covered_ranges.push((href.start, href.end));
                diagnostics.push(Diagnostic {
                    code: DiagnosticCode::HadEditionWarn,
                    severity: Severity::Warning,
                    span: line_index.make_span(input, href.start, href.end),
                    matched_text: href.raw.clone(),
                    title: format!("Ambiguous hadith citation binding: \"{}\"", href.raw),
                    title_tr: format!("Belirsiz Hadis Atfı Bağı: \"{}\"", href.raw),
                    message_en: format!(
                        "The citation \"{}\" is equidistant to multiple distinct hadith quotations or competes equidistantly with another citation. Clarify the binding.",
                        href.raw
                    ),
                    message_tr: format!(
                        "\"{}\" atfı birden fazla hadis alıntısına ya da başka bir atfa eşit uzaklıkta; hangi metni gösterdiği belirsiz.",
                        href.raw
                    ),
                    reference: Some(href.raw.clone()),
                    advisory_id: None,
                    canonical_arabic: None,
                    translation_en: None,
                    translation_tr: None,
                    suggestion_en: Some("Place each hadith citation directly beside a single quotation.".into()),
                    suggestion_tr: Some("Her hadis atfını yalnızca ilgili alıntının hemen yanına yerleştirin.".into()),
                    citations: vec![href.collection_name.clone()],
                    word_diffs: Vec::new(),
                    match_kind: None,
                    alternative_references: Vec::new(),
                    edition: None,
                    confidence: 0.5,
                });
                continue;
            }
            let exact_ar_exists = corpus.hadith_arabic_lookup.get(&key).is_some_and(|ids| {
                ids.iter()
                    .any(|&i| corpus.hadiths[i].arabic_number == href.number_raw)
            });
            let any_matches_ref = matched_indices.iter().any(|&hidx| {
                let h = &corpus.hadiths[hidx];
                h.collection == href.collection_id
                    && hadith_matches_scheme_number(
                        h,
                        &href.number_raw,
                        href.scheme,
                        exact_ar_exists,
                    )
            });
            // Muslim's sequential index can point at a different narration than
            // the Arabic edition used for plain-number lookups and questions.
            // Only warn when NO explicit scheme was stated by the citation!
            if href.collection_id == "muslim"
                && href.scheme.is_none()
                && any_matches_ref
                && !corpus
                    .hadith_arabic_lookup
                    .get(&key)
                    .is_some_and(|ids| ids.iter().any(|idx| matched_indices.contains(idx)))
            {
                if !diagnostics
                    .iter()
                    .any(|d| d.code == DiagnosticCode::HadEditionWarn && d.span.start == href.start)
                {
                    diagnostics.push(Diagnostic {
                        code: DiagnosticCode::HadEditionWarn,
                        severity: Severity::Warning,
                        span: line_index.make_span(input, href.start, href.end),
                        matched_text: href.raw.clone(),
                        title: "Muslim citation matches sequential numbering only".into(),
                        title_tr: "Müslim atfı yalnızca sıralı kayıtta eşleşiyor".into(),
                        message_en: "The quotation matches the sequential record but cannot be confirmed under the default Arabic number. Specify the edition.".into(),
                        message_tr: "Alıntı sıralı kayıtta eşleşiyor. Varsayılan Arapça baskı numarasıyla doğrulanamadı. Lütfen baskıyı kontrol edin.".into(),
                        reference: Some(href.raw.clone()), advisory_id: None,
                        canonical_arabic: None, translation_en: None, translation_tr: None,
                        suggestion_en: None, suggestion_tr: None,
                        citations: vec![href.collection_name.clone()],
                        word_diffs: Vec::new(), match_kind: None, alternative_references: Vec::new(),
                        edition: Some("alternate_sequential".to_owned()), confidence: 1.0,
                    });
                }
                continue;
            }
            bound_hadith_ref_indices[hi] = true;
            covered_ranges.push((href.start, href.end));
            if !any_matches_ref {
                let primary = &corpus.hadiths[matched_indices[0]];
                let pcoll_en = collection_label_en(&primary.collection);
                let pcoll_tr = collection_label_tr(&primary.collection);
                let (actual_en, actual_tr) =
                    if primary.collection == "muslim" && primary.arabic_number.is_empty() {
                        (
                            format!("{pcoll_en} (seq #{})", primary.hadith_number),
                            format!("{pcoll_tr} (sıra no: {})", primary.hadith_number),
                        )
                    } else if primary.collection == "muslim"
                        && corpus
                            .hadith_seq_lookup
                            .get(&("muslim".to_string(), primary.arabic_number.clone()))
                            .is_some_and(|ids| {
                                ids.iter()
                                    .any(|&i| corpus.hadiths[i].arabic_number.is_empty())
                            })
                    {
                        (
                            format!("{pcoll_en} (Arabic #{})", primary.arabic_number),
                            format!("{pcoll_tr} (Arapça no: {})", primary.arabic_number),
                        )
                    } else {
                        let pnum = primary.display_number();
                        (format!("{pcoll_en} #{pnum}"), format!("{pcoll_tr} #{pnum}"))
                    };
                diagnostics.push(Diagnostic {
                        code: DiagnosticCode::HadRefMismatch,
                        severity: Severity::Error,
                        span: line_index.make_span(input, href.start, href.end),
                        matched_text: href.raw.clone(),
                        title: format!(
                            "Hadith citation mismatch: cited \"{}\" but matn matches {actual_en}",
                            href.raw
                        ),
                        title_tr: format!(
                            "Hadis Atfı Uyuşmazlığı: \"{}\" yazılmış ancak metin {actual_tr}",
                            href.raw
                        ),
                        message_en: format!(
                            "The citation \"{}\" does not match the adjacent quoted Arabic matn (matched in {actual_en}).",
                            href.raw
                        ),
                        message_tr: format!(
                            "\"{}\" atfı yanındaki Arapça hadis metniyle uyuşmuyor (metin {actual_tr} kaydında eşleşti).",
                            href.raw
                        ),
                        reference: Some(actual_en.clone()),
                        advisory_id: None,
                        canonical_arabic: Some(primary.text_ar.clone()),
                        translation_en: None,
                        translation_tr: None,
                        suggestion_en: Some(format!("Update citation to {actual_en}.")),
                        suggestion_tr: Some(format!("Atfı {actual_tr} olarak düzeltin.")),
                        citations: vec![format!("{actual_en} (Classical Arabic Matn)")],
                        word_diffs: Vec::new(),
                        match_kind: None,
                        alternative_references: Vec::new(),
                        edition: None,
                        confidence: 0.96,
                    });
            }
        }
    }

    // === Stage 5: Cross-Lingual Phonetic Latin -> Arabic Alignment (runs on non-Arabic lines too!) ===
    let mut phonetic_count = 0usize;
    let mut line_offset = 0usize;
    for raw_line in input.split('\n') {
        let line_len = raw_line.len();
        let line_start = line_offset;
        let line_end = line_offset + line_len;
        line_offset = line_end + 1;

        let trimmed = raw_line.trim();
        if trimmed.len() < 8 {
            continue;
        }
        // Skip lines that contain Arabic spans or actionable advisories
        let has_ar_on_line = arabic_spans
            .iter()
            .any(|&(s, e, _)| s < line_end && e > line_start);
        let has_adv_on_line = actionable_advisory_spans
            .iter()
            .any(|&(s, e)| s < line_end && e > line_start);
        if has_ar_on_line || has_adv_on_line {
            continue;
        }

        // Try whole line first; if no match, split into sentences (handles "Qul huwallahu ahad. Allahus samad.")
        let sub_segments: Vec<(usize, usize, &str)> = if try_emit_phonetic(
            input,
            corpus,
            &line_index,
            line_start,
            line_end,
            trimmed,
            &mut diagnostics,
        ) {
            phonetic_count += 1;
            Vec::new()
        } else {
            split_latin_sentences(raw_line, line_start)
        };

        for (seg_s, seg_e, seg_txt) in sub_segments {
            if seg_txt.len() >= 8
                && try_emit_phonetic(
                    input,
                    corpus,
                    &line_index,
                    seg_s,
                    seg_e,
                    seg_txt,
                    &mut diagnostics,
                )
            {
                phonetic_count += 1;
            }
        }
    }

    // === Stage 6: Classify benign unattributed personal prayers without false alarm ===
    if diagnostics.is_empty() && !input.trim().is_empty() {
        let norm = normalize_latin(input);
        let looks_like_prayer = [
            "allahim",
            "allah im",
            "ya rab",
            "yarabbi",
            "rabbim",
            "o allah",
            "ya allah",
            "my lord",
            "amin",
            "ameen",
            "nasip et",
            "bagisla",
            "forgive me",
            "grant me",
            "sifa ver",
            "hayirli",
            "koru",
            "dua",
        ]
        .iter()
        .any(|k| norm.contains(k));

        if looks_like_prayer {
            diagnostics.push(Diagnostic {
                code: DiagnosticCode::DuaPersonal,
                severity: Severity::Info,
                span: line_index.make_span(input, 0, input.len()),
                matched_text: input.trim().to_string(),
                title: "Personal / Unattributed Text (No Known Fabrication Detected)".to_string(),
                title_tr: "Şahsi / Nispetsiz Metin (Bilinen Uydurma Tespit Edilmedi)".to_string(),
                message_en: "This text does not match a verbatim Quranic verse, embedded hadith record, curated Ma'thur dua, or catalogued Mawdu'at advisory. This tool performs textual provenance checks only and does not issue religious rulings.".to_string(),
                message_tr: "Bu metin sabit bir Kur'an ayeti, gömülü hadis kaydı, me'sûr dua veya bilinen bir mevzûat kaydıyla eşleşmedi. Bu araç yalnızca metin ve kaynak doğrulaması yapar; dinî hüküm (fetva) vermez.".to_string(),
                reference: None,
                advisory_id: None,
                canonical_arabic: None,
                translation_en: None,
                translation_tr: None,
                suggestion_en: None,
                suggestion_tr: None,
                citations: Vec::new(),
                word_diffs: Vec::new(),
                match_kind: None,
                alternative_references: Vec::new(),
                edition: None,
                confidence: 1.0,
            });
        }
    }

    // === Stage 7: Anchored Coverage-Aware Verdict ===
    let error_count = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    let warning_count = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Warning)
        .count();
    let verified_count = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Verified)
        .count();

    let unresolved_quran = bound_quran_ref_indices.iter().filter(|&&b| !b).count();
    let unresolved_hadith = bound_hadith_ref_indices.iter().filter(|&&b| !b).count();
    let unresolved_citations = unresolved_quran + unresolved_hadith;

    let uncovered_non_trivial_text = if verified_count > 0 {
        has_substantive_uncovered_text(input, &covered_ranges, &diagnostics)
    } else {
        false
    };

    let verdict = if error_count > 0 {
        OverallVerdict::Flagged
    } else if warning_count > 0 {
        OverallVerdict::Caution
    } else if verified_count > 0 && (uncovered_non_trivial_text || unresolved_citations > 0) {
        OverallVerdict::PartiallyVerified
    } else if verified_count > 0 {
        OverallVerdict::Verified
    } else if phonetic_count > 0 {
        OverallVerdict::SuggestedMatch
    } else {
        OverallVerdict::PersonalOrUnattributed
    };

    VerifyReport {
        verdict,
        error_count,
        warning_count,
        verified_count,
        coverage: CoverageSummary {
            verified_spans: verified_count,
            uncovered_non_trivial_text,
            unresolved_citations,
        },
        diagnostics,
        elapsed_us: 0,
    }
}

// A phonetic suggestion never contributes to verified document coverage.
fn try_emit_phonetic(
    input: &str,
    corpus: &Corpus,
    line_index: &LineIndex,
    seg_start: usize,
    seg_end: usize,
    seg: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    if let Some(dm) = corpus.match_latin_phonetic_dua(seg) {
        let d = &corpus.duas[dm.dua_idx].dua;
        diagnostics.push(Diagnostic {
            code: DiagnosticCode::PhoneticMatch,
            severity: Severity::Info,
            span: line_index.make_span(input, seg_start, seg_end),
            matched_text: seg.to_string(),
            title: format!("Suggested phonetic match: {}", d.title_en),
            title_tr: format!("Önerilen Fonetik Eşleşme: {}", d.title_tr),
            message_en: format!(
                "Latin transliteration phonetically aligns ({:.0}%) with {} ({}). Phonetic matching is a suggestion, not verbatim Arabic verification — compare against the canonical Arabic text.",
                dm.similarity * 100.0,
                d.source,
                d.grade
            ),
            message_tr: format!(
                "Latin harfli okunuş fonetik olarak (%{:.0}) {} ({}) ile eşleşiyor. Fonetik eşleşme kesin metin doğrulaması değil öneridir — aşağıdaki Arapça aslıyla karşılaştırın.",
                dm.similarity * 100.0,
                d.source,
                d.grade
            ),
            reference: Some(d.source.clone()),
            advisory_id: None,
            canonical_arabic: Some(d.arabic.clone()),
            translation_en: Some(d.meaning_en.clone()),
            translation_tr: Some(d.meaning_tr.clone()),
            suggestion_en: Some("Compare against the canonical Arabic text for verbatim verification.".to_string()),
            suggestion_tr: Some("Kesin doğrulama için Arapça asıl metinle karşılaştırın.".to_string()),
            citations: vec![d.source.clone()],
            word_diffs: Vec::new(),
            match_kind: Some(MatchKind::PhoneticSuggested),
            alternative_references: Vec::new(),
            edition: None,
            confidence: dm.similarity,
        });
        return true;
    }

    if let Some(qm) = corpus.match_latin_phonetic_quran(seg) {
        let v = &corpus.verses[qm.verse_idx].verse;
        let s = corpus.get_surah(v.surah).unwrap();
        diagnostics.push(Diagnostic {
            code: DiagnosticCode::PhoneticMatch,
            severity: Severity::Info,
            span: line_index.make_span(input, seg_start, seg_end),
            matched_text: seg.to_string(),
            title: format!(
                "Suggested phonetic match: Quran {} ({}:{})",
                s.name_en, v.surah, v.ayah
            ),
            title_tr: format!(
                "Önerilen Fonetik Eşleşme: {} ({}:{})",
                s.name_tr, v.surah, v.ayah
            ),
            message_en: format!(
                "Transliteration phonetically aligns ({:.0}%) with Quran {} {}:{}. Phonetic matching is a suggestion, not verbatim verification — verify against the canonical Arabic verse.",
                qm.similarity * 100.0,
                s.name_en,
                v.surah,
                v.ayah
            ),
            message_tr: format!(
                "Latin harfli okunuş fonetik olarak (%{:.0}) {} {}:{} ayetiyle eşleşiyor. Kesin doğrulama için aşağıdaki Arapça ayetle karşılaştırın.",
                qm.similarity * 100.0,
                s.name_tr,
                v.surah,
                v.ayah
            ),
            reference: Some(format!("Quran {}:{} ({})", v.surah, v.ayah, s.name_en)),
            advisory_id: None,
            canonical_arabic: Some(v.text_ar.clone()),
            translation_en: Some(v.text_en.clone()),
            translation_tr: Some(v.text_tr.clone()),
            suggestion_en: Some("Compare against the verbatim Tanzil Arabic text.".to_string()),
            suggestion_tr: Some("Tanzil Arapça asıl metniyle karşılaştırın.".to_string()),
            citations: vec!["Tanzil Project — Uthmani Quran Text (tanzil.net)".to_string()],
            word_diffs: Vec::new(),
            match_kind: Some(MatchKind::PhoneticSuggested),
            alternative_references: Vec::new(),
            edition: Some("Tanzil Uthmani 1.1".to_string()),
            confidence: qm.similarity,
        });
        return true;
    }

    false
}

fn split_latin_sentences(raw_line: &str, line_start: usize) -> Vec<(usize, usize, &str)> {
    let mut out = Vec::new();
    let mut seg_start = 0usize;
    for (idx, c) in raw_line.char_indices() {
        if matches!(c, '.' | '!' | '?' | ';') {
            let slice = raw_line[seg_start..idx].trim();
            if !slice.is_empty() {
                out.push((line_start + seg_start, line_start + idx, slice));
            }
            seg_start = idx + c.len_utf8();
        }
    }
    if seg_start < raw_line.len() {
        let slice = raw_line[seg_start..].trim();
        if !slice.is_empty() && seg_start > 0 {
            out.push((line_start + seg_start, line_start + raw_line.len(), slice));
        }
    }
    out
}

struct Title<'a> {
    entry: &'a IndexedDua,
    reference: &'a str,
    expected: (u16, u16, u16),
    start: usize,
    end: usize,
}

fn find_title<'a>(input: &str, from: usize, to: usize, corpus: &'a Corpus) -> Option<Title<'a>> {
    let prefix = &input[from..to];
    if !prefix
        .chars()
        .any(|c| c.is_alphabetic() && !is_arabic_char(c))
    {
        return None;
    }
    corpus
        .duas
        .iter()
        .filter_map(|entry| {
            let reference = entry.dua.quran_ref.as_deref()?;
            let expected = parse_ref_range(reference)?;
            let (start, end) = entry
                .norm_titles
                .iter()
                .filter_map(|name| title_span(prefix, name))
                .max_by_key(|&(s, e)| (e, e - s))?;
            Some(Title {
                entry,
                reference,
                expected,
                start: from + start,
                end: from + end,
            })
        })
        .max_by_key(|t| (t.end, t.end - t.start))
}

/// A recognized title accounts for its own words, never the entire prefix.
fn check_known_title_cross_refs(
    input: &str,
    corpus: &Corpus,
    line_index: &LineIndex,
    titled_quotes: Vec<(Title<'_>, u16, u16, u16)>,
    diagnostics: &mut Vec<Diagnostic>,
    covered_ranges: &mut Vec<(usize, usize)>,
) {
    for (title, actual_s, actual_a_start, actual_a_end) in titled_quotes {
        let Title {
            entry: idua,
            reference: qref,
            expected: (exp_s, exp_a_start, exp_a_end),
            start: title_start,
            end: title_end,
        } = title;
        let matches_expected =
            actual_s == exp_s && actual_a_start >= exp_a_start && actual_a_end <= exp_a_end;
        if matches_expected {
            covered_ranges.push((title_start, title_end));
        } else {
            let actual_meta = corpus.get_surah(actual_s).unwrap();
            diagnostics.push(Diagnostic {
                code: DiagnosticCode::QurRefMismatch,
                severity: Severity::Error,
                span: line_index.make_span(input, title_start, title_end),
                matched_text: input[title_start..title_end].to_string(),
                title: format!(
                    "Title mismatch: labeled \"{}\" ({qref}) but quoted Arabic is {}:{actual_a_start}",
                    idua.dua.title_en, actual_s
                ),
                title_tr: format!(
                    "Başlık Uyuşmazlığı: \"{}\" ({qref}) denilmiş ancak ayet {}:{actual_a_start}",
                    idua.dua.title_tr, actual_s
                ),
                message_en: format!(
                    "The label refers to {} (Quran {qref}), whereas the adjacent quoted Arabic verse is {} {actual_s}:{actual_a_start}.",
                    idua.dua.title_en, actual_meta.name_en
                ),
                message_tr: format!(
                    "Metindeki başlık {} (Kur'an {qref}) ayetine işaret ediyor; ancak yanındaki Arapça ayet {} {actual_s}:{actual_a_start} ayetidir.",
                    idua.dua.title_tr, actual_meta.name_tr
                ),
                reference: Some(format!("Actual verse: {actual_s}:{actual_a_start}")),
                advisory_id: None,
                canonical_arabic: corpus
                    .get_verse(exp_s, exp_a_start)
                    .map(|v| v.verse.text_ar.clone()),
                translation_en: None,
                translation_tr: None,
                suggestion_en: Some(format!(
                    "Either replace the Arabic text with {} ({qref}) or update the label to {} {actual_s}:{actual_a_start}.",
                    idua.dua.title_en, actual_meta.name_en
                )),
                suggestion_tr: Some(format!(
                    "Arapça metni {} ({qref}) ile değiştirin veya başlığı {} {actual_s}:{actual_a_start} olarak düzeltin.",
                    idua.dua.title_tr, actual_meta.name_tr
                )),
                citations: vec!["Tanzil Quran Cross-Reference Check".to_string()],
                word_diffs: Vec::new(),
                match_kind: None,
                alternative_references: Vec::new(),
                edition: None,
                confidence: 0.98,
            });
        }
    }
}

/// Anchored residual coverage check (NO arbitrary N-word allowance!).
/// Strips covered spans and recognized benign lead-in/framing grammar; any remaining
/// substantive claim/prose causes `OverallVerdict::PartiallyVerified`.
fn has_substantive_uncovered_text(
    input: &str,
    covered_ranges: &[(usize, usize)],
    diagnostics: &[Diagnostic],
) -> bool {
    let mut ranges = covered_ranges.to_vec();
    ranges.sort_unstable();
    let mut quotes = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Verified)
        .peekable();
    let mut previous = None;
    let mut cursor = 0;
    for (start, end) in ranges.into_iter().chain([(input.len(), input.len())]) {
        if start > cursor {
            while quotes.peek().is_some_and(|d| d.span.end <= cursor) {
                previous = quotes.next();
            }
            // A label belongs to the following quotation, or to the final one
            // if the label is a suffix. Never pool labels across quotations.
            let code = quotes.peek().copied().or(previous).map(|d| d.code);
            if !is_framing(&input[cursor..start], code) {
                return true;
            }
        }
        cursor = cursor.max(end);
    }
    false
}

fn has_unrecognized_letters(text: &str) -> bool {
    text.chars().any(|c| {
        !c.is_ascii()
            && !is_arabic_char(c)
            && c.is_alphanumeric()
            && normalize_latin(c.encode_utf8(&mut [0; 4])).is_empty()
    })
}

fn is_neutral_source_label(uncovered: &str) -> bool {
    let ar = normalize_arabic(uncovered);
    let lat = normalize_latin(uncovered);
    (!ar.is_empty() && lat.is_empty() && crate::normalize::is_arabic_source_label(uncovered))
        || (ar.is_empty() && matches!(lat.as_str(), "source" | "reference" | "ref" | "kaynak"))
}

fn is_framing(uncovered: &str, code: Option<DiagnosticCode>) -> bool {
    if has_unrecognized_letters(uncovered)
        || !(normalize_arabic(uncovered).is_empty()
            || (code == Some(DiagnosticCode::QurExact) && is_arabic_framing(uncovered))
            || (matches!(
                code,
                Some(DiagnosticCode::QurExact | DiagnosticCode::HadVerified)
            ) && is_neutral_source_label(uncovered)))
    {
        return false;
    }
    let mut norm = normalize_latin(uncovered);
    if norm.is_empty() {
        return true;
    }
    for word in norm.split_whitespace() {
        let expected = match word {
            "quran" | "kuran" | "surah" | "sura" | "sure" | "suresi" | "ayah" | "ayet"
            | "ayeti" | "ayetinde" | "verse" | "quranic" => DiagnosticCode::QurExact,
            "hadith" | "hadis" | "hadisi" | "hadisinde" | "narrated" => DiagnosticCode::HadVerified,
            _ => continue,
        };
        if code != Some(expected) {
            return false;
        }
    }

    // Strip anchored recognized lead-in / framing clauses ONLY
    const FRAMING_PHRASES: &[&str] = &[
        "recite this before sleeping",
        "recite before sleeping",
        "read this before sleeping",
        "recite this after prayer",
        "recite this daily",
        "recite this",
        "read this",
        "as stated in",
        "according to",
        "as narrated in",
        "narrated in",
        "reported in",
        "from the quran",
        "in the quran",
        "quranic verse",
        "yatmadan once oku",
        "uyumadan once oku",
        "yatmadan once",
        "uyumadan once",
        "namazdan sonra oku",
        "sabah aksam oku",
        "bunu oku",
        "soyle buyrulur",
        "soyle gecmektedir",
        "ayetinde soyle buyrulur",
        "hadisinde soyle buyrulur",
    ];
    for phrase in FRAMING_PHRASES {
        norm = remove_phrase(&norm, phrase);
    }

    // Allowed standalone structural/framing tokens (punctuation already removed by normalize_latin)
    for tok in norm.split_whitespace() {
        let is_framing_tok = matches!(
            tok,
            "quran"
                | "kuran"
                | "surah"
                | "sura"
                | "sure"
                | "suresi"
                | "ayah"
                | "ayet"
                | "ayeti"
                | "ayetinde"
                | "verse"
                | "hadith"
                | "hadis"
                | "hadisi"
                | "dua"
                | "duasi"
                | "supplication"
                | "says"
                | "states"
                | "recite"
                | "read"
                | "oku"
                | "okunur"
                | "the"
                | "a"
                | "an"
                | "in"
                | "of"
                | "from"
                | "ve"
                | "ile"
        );
        if !is_framing_tok {
            return false;
        }
    }

    true
}

fn remove_phrase(haystack: &str, needle: &str) -> String {
    let mut cur = haystack.to_string();
    loop {
        let mut found = None;
        let mut start = 0;
        while let Some(pos) = cur[start..].find(needle) {
            let abs = start + pos;
            let left_ok = abs == 0 || cur.as_bytes()[abs - 1] == b' ';
            let end = abs + needle.len();
            let right_ok = end == cur.len() || cur.as_bytes()[end] == b' ';
            if left_ok && right_ok {
                found = Some((abs, end));
                break;
            }
            start = abs + 1;
        }
        if let Some((s, e)) = found {
            cur.replace_range(s..e, " ");
        } else {
            break;
        }
    }
    cur.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Match contiguous title words, keeping the source byte offsets. A title
/// cannot absorb an intervening claim, even in mixed-script text.
fn title_span(prefix: &str, title: &str) -> Option<(usize, usize)> {
    let mut tokens = title.split_whitespace().rev();
    let mut expected = tokens.next()?;
    let mut end = None;
    let is_word = |c: char| c.is_alphanumeric() || c == '’' || c == '\'';
    let mut rest = prefix;
    while !rest.is_empty() {
        rest = rest.trim_end_matches(|c| !is_word(c));
        let word_end = rest.len();
        rest = rest.trim_end_matches(is_word);
        let start = rest.len();
        let word = &prefix[start..word_end];
        if has_unrecognized_letters(word) || normalize_latin(word) != expected {
            if end.is_some() {
                return None;
            }
            continue;
        }
        let last = *end.get_or_insert(start + word.len());
        let Some(next) = tokens.next() else {
            return Some((start, last));
        };
        expected = next;
    }
    None
}

fn find_nearest_quran_ref<'a>(
    input: &str,
    line_index: &LineIndex,
    start: usize,
    end: usize,
    refs: &'a [crate::citation::ExtractedQuranCitation],
) -> Option<&'a crate::citation::ExtractedQuranCitation> {
    let span_line = line_index.line_col(input, start).0;
    let mut best_key: Option<(u8, usize)> = None;
    let mut tied: Vec<&'a crate::citation::ExtractedQuranCitation> = Vec::new();
    for q in refs {
        let dist = if q.end <= start {
            start - q.end
        } else {
            q.start.saturating_sub(end)
        };
        if dist > 160 {
            continue;
        }
        let qline = line_index.line_col(input, q.start).0;
        let tier = if qline == span_line {
            0
        } else if q.end <= start {
            1
        } else {
            2
        };
        let key = (tier, dist);
        match best_key {
            None => {
                best_key = Some(key);
                tied.push(q);
            }
            Some(bk) if key < bk => {
                best_key = Some(key);
                tied.clear();
                tied.push(q);
            }
            Some(bk) if key == bk => tied.push(q),
            _ => {}
        }
    }
    if !tied.is_empty()
        && tied
            .windows(2)
            .all(|w| (w[0].surah, w[0].ayah_start) == (w[1].surah, w[1].ayah_start))
    {
        Some(tied[0])
    } else {
        None
    }
}

fn find_nearest_hadith_ref<'a>(
    input: &str,
    line_index: &LineIndex,
    start: usize,
    end: usize,
    refs: &'a [crate::citation::ExtractedHadithCitation],
) -> Option<&'a crate::citation::ExtractedHadithCitation> {
    let span_line = line_index.line_col(input, start).0;
    let mut best_key: Option<(u8, usize)> = None;
    let mut tied: Vec<&'a crate::citation::ExtractedHadithCitation> = Vec::new();
    for h in refs {
        let dist = if h.end <= start {
            start - h.end
        } else {
            h.start.saturating_sub(end)
        };
        if dist > 160 {
            continue;
        }
        let hline = line_index.line_col(input, h.start).0;
        let tier = if hline == span_line {
            0
        } else if h.end <= start {
            1
        } else {
            2
        };
        let key = (tier, dist);
        match best_key {
            None => {
                best_key = Some(key);
                tied.push(h);
            }
            Some(bk) if key < bk => {
                best_key = Some(key);
                tied.clear();
                tied.push(h);
            }
            Some(bk) if key == bk => tied.push(h),
            _ => {}
        }
    }
    if !tied.is_empty()
        && tied.windows(2).all(|w| {
            (
                w[0].collection_id.as_str(),
                w[0].number_raw.as_str(),
                w[0].scheme,
            ) == (
                w[1].collection_id.as_str(),
                w[1].number_raw.as_str(),
                w[1].scheme,
            )
        })
    {
        Some(tied[0])
    } else {
        None
    }
}

fn effective_prox_dist(
    input: &str,
    a_start: usize,
    a_end: usize,
    b_start: usize,
    b_end: usize,
) -> Option<usize> {
    let raw_dist = if b_end <= a_start {
        a_start - b_end
    } else {
        b_start.saturating_sub(a_end)
    };
    if raw_dist > 160 {
        return None;
    }
    let gap = if b_end <= a_start {
        &input[b_end..a_start]
    } else if a_end <= b_start {
        &input[a_end..b_start]
    } else {
        ""
    };
    // Ignore trailing sentence period / bidi marks adjacent to carved boundary when checking symmetry
    let effective = gap
        .bytes()
        .zip(
            gap.char_indices()
                .map(|(_, c)| c)
                .chain(std::iter::repeat(' ')),
        )
        .count();
    let _ = effective;
    let sym_len: usize = gap
        .chars()
        .filter(|&c| {
            !matches!(
                c,
                '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '.'
            )
        })
        .map(char::len_utf8)
        .sum();
    Some(sym_len)
}

fn subtract_citation_spans<'a>(
    input: &'a str,
    raw_spans: Vec<(usize, usize, &'a str)>,
    exclusions: &[(usize, usize)],
) -> Vec<(usize, usize, &'a str)> {
    let mut merged: Vec<(usize, usize)> =
        exclusions.iter().copied().filter(|&(s, e)| s < e).collect();
    merged.sort_unstable();
    let mut compact: Vec<(usize, usize)> = Vec::with_capacity(merged.len());
    for (s, e) in merged {
        if let Some(last) = compact.last_mut() {
            if s <= last.1 {
                last.1 = last.1.max(e);
                continue;
            }
        }
        compact.push((s, e));
    }

    let is_trim_boundary_end = |c: char| {
        c.is_whitespace()
            || c.is_ascii_digit()
            || matches!(
                c,
                '٠'..='٩'
                    | '۰'..='۹'
                    | '.'
                    | ','
                    | ':'
                    | ';'
                    | '!'
                    | '?'
                    | '،'
                    | '؛'
                    | '؟'
                    | '('
                    | ')'
                    | '['
                    | ']'
                    | '{'
                    | '}'
                    | '«'
                    | '»'
                    | '“'
                    | '”'
                    | '"'
                    | '\''
                    | '-'
                    | '—'
                    | '–'
                    | '/'
                    | '\\'
                    | '*'
                    | '﴿'
                    | '﴾'
                    | '\u{200e}'
                    | '\u{200f}'
                    | '\u{202a}'..='\u{202e}'
                    | '\u{2066}'..='\u{2069}'
            )
    };

    let mut out = Vec::new();
    for (orig_s, orig_e, _) in raw_spans {
        let mut cur = orig_s;
        let mut parts: Vec<(usize, usize)> = Vec::new();
        for &(ex_s, ex_e) in &compact {
            if ex_e <= cur {
                continue;
            }
            if ex_s >= orig_e {
                break;
            }
            if ex_s > cur {
                parts.push((cur, ex_s.min(orig_e)));
            }
            cur = cur.max(ex_e);
            if cur >= orig_e {
                break;
            }
        }
        if cur < orig_e {
            parts.push((cur, orig_e));
        }

        for (mut ps, mut pe) in parts {
            while ps < pe {
                let c = input[ps..pe].chars().next().unwrap();
                if crate::normalize::is_arabic_letter(c) || c == '\u{FDF2}' {
                    break;
                }
                ps += c.len_utf8();
            }
            while pe > ps {
                let c = input[ps..pe].chars().next_back().unwrap();
                if is_trim_boundary_end(c) {
                    pe -= c.len_utf8();
                } else {
                    break;
                }
            }
            if ps >= pe {
                continue;
            }
            let letter_count: usize = input[ps..pe]
                .chars()
                .map(|c| {
                    if c == '\u{FDF2}' {
                        4
                    } else if crate::normalize::is_arabic_letter(c) {
                        1
                    } else {
                        0
                    }
                })
                .sum();
            if letter_count >= 2 {
                out.push((ps, pe, &input[ps..pe]));
            }
        }
    }
    out
}

fn parse_ref_range(s: &str) -> Option<(u16, u16, u16)> {
    let (surah_s, ayah_part) = s.split_once(':')?;
    let surah = surah_s.trim().parse::<u16>().ok()?;
    if let Some((a1, a2)) = ayah_part.split_once('-') {
        Some((surah, a1.trim().parse().ok()?, a2.trim().parse().ok()?))
    } else {
        let a = ayah_part.trim().parse::<u16>().ok()?;
        Some((surah, a, a))
    }
}

fn floor_utf8(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}
