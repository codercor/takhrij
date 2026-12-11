use crate::advisory::match_advisories;
use crate::citation::inspect_citations;
use crate::corpus::Corpus;
use crate::normalize::{extract_arabic_spans, make_span, normalize_latin};
use crate::types::{Diagnostic, DiagnosticCode, DiffOp, OverallVerdict, Severity, VerifyReport};

/// Runs the full multi-stage deterministic verification pipeline over any text
/// (single dua, Quran quote, Sahih hadith, transliteration, WhatsApp forward, or full LLM response).
pub fn lint_document(input: &str, corpus: &Corpus) -> VerifyReport {
    let mut diagnostics: Vec<Diagnostic> = Vec::new();

    // Stage 1: Open Mawdu'at (CVE-style) Advisory Database scan across all languages
    let advisory_diags = match_advisories(input, &corpus.advisories);
    let has_advisory_hit = !advisory_diags.is_empty();
    diagnostics.extend(advisory_diags);

    // Stage 2: Extract & validate Quran and Hadith citations (bounds check)
    let (citation_diags, valid_quran_refs) = inspect_citations(input, corpus);
    diagnostics.extend(citation_diags);

    // Stage 3: Extract & verify every Arabic span against Quran, Ma'thur Duas, and 14,956 Sahih Hadiths
    let arabic_spans = extract_arabic_spans(input, 6);
    let mut matched_quran_spans: Vec<(usize, usize, u16, u16)> = Vec::new();

    for (start, end, span_text) in &arabic_spans {
        let already_flagged_advisory = diagnostics
            .iter()
            .any(|d| d.advisory_id.is_some() && d.span.start <= *end && d.span.end >= *start);
        if already_flagged_advisory {
            continue;
        }

        // 3a. Detect spliced / fused non-consecutive Quran verses
        if let Some((m1, m2)) = corpus.detect_spliced_verses(span_text) {
            let v1 = &corpus.verses[m1.verse_idx].verse;
            let v2 = &corpus.verses[m2.verse_idx].verse;
            let s1 = corpus.get_surah(v1.surah).unwrap();
            let s2 = corpus.get_surah(v2.surah).unwrap();
            diagnostics.push(Diagnostic {
                code: DiagnosticCode::QurSpliced,
                severity: Severity::Error,
                span: make_span(input, *start, *end),
                matched_text: (*span_text).to_string(),
                title: format!(
                    "Spliced Quranic verses detected ({}:{} fused with {}:{})",
                    v1.surah, v1.ayah, v2.surah, v2.ayah
                ),
                title_tr: format!(
                    "Birleştirilmiş (Spliced) Ayetler Tespit Edildi ({}:{} + {}:{})",
                    v1.surah, v1.ayah, v2.surah, v2.ayah
                ),
                message_en: format!(
                    "This Arabic quotation fuses non-consecutive Quranic verses: {} {}:{} and {} {}:{}. This is a classic LLM scripture hallucination pattern.",
                    s1.name_en, v1.surah, v1.ayah, s2.name_en, v2.surah, v2.ayah
                ),
                message_tr: format!(
                    "Bu Arapça alıntı ardışık olmayan iki farklı ayeti birbirine yapıştırmış: {} {}:{} ile {} {}:{}. Yapay zekâ modellerinde sık görülen bir halüsinasyon hatasıdır.",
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
                confidence: (m1.similarity + m2.similarity) / 2.0,
            });
            continue;
        }

        // 3b. Match against all 6,236 Quran verses (single or consecutive 2–4 ayahs)
        if let Some(qm) = corpus.match_arabic_quran(span_text) {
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
            matched_quran_spans.push((*start, *end, v.surah, v.ayah));

            if qm.exact {
                diagnostics.push(Diagnostic {
                    code: DiagnosticCode::QurExact,
                    severity: Severity::Verified,
                    span: make_span(input, *start, *end),
                    matched_text: (*span_text).to_string(),
                    title: format!("Verified Quranic verse: {} ({ref_num})", s.name_en),
                    title_tr: format!("Doğrulanan Kur'an Ayeti: {} ({ref_num})", s.name_tr),
                    message_en: format!(
                        "Matches verbatim Quran {} {ref_num} ({}).",
                        s.name_en,
                        if qm.is_partial_window {
                            "exact excerpt"
                        } else if qm.end_verse_idx > qm.verse_idx {
                            "consecutive verses"
                        } else {
                            "full verse"
                        }
                    ),
                    message_tr: format!(
                        "Kur'an-ı Kerim {} suresi {ref_num} ile birebir doğrulandı ({}).",
                        s.name_tr,
                        if qm.is_partial_window {
                            "tam bölüm alıntısı"
                        } else if qm.end_verse_idx > qm.verse_idx {
                            "ardışık ayetler"
                        } else {
                            "tam ayet"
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
                    confidence: 1.0,
                });
            } else {
                let mutated_count = qm
                    .word_diffs
                    .iter()
                    .filter(|d| d.op != DiffOp::Equal)
                    .count();
                diagnostics.push(Diagnostic {
                    code: DiagnosticCode::QurCorrupt,
                    severity: Severity::Error,
                    span: make_span(input, *start, *end),
                    matched_text: (*span_text).to_string(),
                    title: format!(
                        "Corrupted Quranic text near {} ({ref_num}) — {mutated_count} word discrepancy(ies)",
                        s.name_en
                    ),
                    title_tr: format!(
                        "Bozuk Kur'an Metni: {} ({ref_num}) — {mutated_count} kelime farkı",
                        s.name_tr
                    ),
                    message_en: format!(
                        "Quoted Arabic resembles Quran {} {ref_num} ({:.0}% match) but contains {mutated_count} missing, extra, or altered word(s).",
                        s.name_en,
                        qm.similarity * 100.0
                    ),
                    message_tr: format!(
                        "Alıntılanan Arapça metin {} {ref_num} ayetine benziyor (%{:.0} eşleşme) ancak {mutated_count} kelimede eksiklik, fazlalık veya bozulma var.",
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
                    confidence: qm.similarity,
                });
            }
            continue;
        }

        // 3c. Match Arabic against canonical Prophetic Ma'thur Duas
        if let Some(dm) = corpus.match_arabic_dua(span_text) {
            let d = &corpus.duas[dm.dua_idx].dua;
            diagnostics.push(Diagnostic {
                code: DiagnosticCode::DuaVerified,
                severity: Severity::Verified,
                span: make_span(input, *start, *end),
                matched_text: (*span_text).to_string(),
                title: format!("Verified Ma'thur Prophetic Dua: {}", d.title_en),
                title_tr: format!("Doğrulanan Me'sûr Nebevî Dua: {}", d.title_tr),
                message_en: format!(
                    "Authentic prophetic supplication ({}) traced to {}.",
                    d.grade, d.source
                ),
                message_tr: format!(
                    "Sahih nebevî (me'sûr) dua ({}) — Kaynak: {}.",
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
                confidence: dm.similarity,
            });
            continue;
        }

        // 3d. Match Arabic against all 14,956 embedded Sahih al-Bukhari, Sahih Muslim & Nawawi 40 matns!
        if let Some(hm) = corpus.match_arabic_sahih_hadith(span_text) {
            let h = &corpus.hadiths[hm.hadith_idx];
            let (coll_en, coll_tr) = match h.collection.as_str() {
                "bukhari" => ("Sahih al-Bukhari", "Sahih-i Buhârî"),
                "muslim" => ("Sahih Muslim", "Sahih-i Müslim"),
                "nawawi40" => ("Forty Hadith of al-Nawawi", "İmam Nevevî Kırk Hadis"),
                other => (other, other),
            };
            diagnostics.push(Diagnostic {
                code: DiagnosticCode::HadVerified,
                severity: Severity::Verified,
                span: make_span(input, *start, *end),
                matched_text: (*span_text).to_string(),
                title: format!("Verified Sahih Hadith: {coll_en} #{}", h.number),
                title_tr: format!("Doğrulanan Sahih Hadis: {coll_tr} #{}", h.number),
                message_en: format!(
                    "Matches classical Arabic matn in {coll_en} #{} ({:.0}% match).",
                    h.number,
                    hm.similarity * 100.0
                ),
                message_tr: format!(
                    "{coll_tr} #{} klasik Arapça hadis metniyle doğrulandı (%{:.0} eşleşme).",
                    h.number,
                    hm.similarity * 100.0
                ),
                reference: Some(format!("{coll_en} #{}", h.number)),
                advisory_id: None,
                canonical_arabic: Some(h.text_ar.clone()),
                translation_en: None,
                translation_tr: None,
                suggestion_en: None,
                suggestion_tr: None,
                citations: vec![format!("{coll_en} #{} (Classical Arabic Matn)", h.number)],
                word_diffs: Vec::new(),
                confidence: hm.similarity,
            });
        }
    }

    // Stage 4: Cross-check adjacent Quran citations vs matched Arabic verse
    for qref in &valid_quran_refs {
        let mut nearest: Option<(usize, u16, u16)> = None;
        for &(s_start, s_end, ms, ma) in &matched_quran_spans {
            let dist = if qref.end <= s_start {
                s_start - qref.end
            } else {
                qref.start.saturating_sub(s_end)
            };
            if dist <= 160 && nearest.is_none_or(|n| dist < n.0) {
                nearest = Some((dist, ms, ma));
            }
        }
        if let Some((_, actual_s, actual_a)) = nearest {
            let end_a = qref.ayah_end.unwrap_or(qref.ayah_start);
            let matches_cited =
                actual_s == qref.surah && actual_a >= qref.ayah_start && actual_a <= end_a;
            if !matches_cited {
                let actual_meta = corpus.get_surah(actual_s).unwrap();
                diagnostics.push(Diagnostic {
                    code: DiagnosticCode::QurRefMismatch,
                    severity: Severity::Error,
                    span: make_span(input, qref.start, qref.end),
                    matched_text: qref.raw.clone(),
                    title: format!(
                        "Citation mismatch: cited {}:{} but quoted Arabic is {}:{}",
                        qref.surah, qref.ayah_start, actual_s, actual_a
                    ),
                    title_tr: format!(
                        "Atıf Uyuşmazlığı: {}:{} yazılmış ancak ayet {}:{}",
                        qref.surah, qref.ayah_start, actual_s, actual_a
                    ),
                    message_en: format!(
                        "The citation \"{}\" points to {}:{}, whereas the adjacent quoted Arabic verse is actually {} {}:{}!",
                        qref.raw, qref.surah, qref.ayah_start, actual_meta.name_en, actual_s, actual_a
                    ),
                    message_tr: format!(
                        "\"{}\" atfı {}:{} ayetini gösteriyor; ancak hemen yanındaki Arapça ayet aslında {} {}:{} ayetidir!",
                        qref.raw, qref.surah, qref.ayah_start, actual_meta.name_tr, actual_s, actual_a
                    ),
                    reference: Some(format!("Actual verse: {}:{}", actual_s, actual_a)),
                    advisory_id: None,
                    canonical_arabic: corpus
                        .get_verse(actual_s, actual_a)
                        .map(|v| v.verse.text_ar.clone()),
                    translation_en: None,
                    translation_tr: None,
                    suggestion_en: Some(format!("Update citation to Quran {}:{}.", actual_s, actual_a)),
                    suggestion_tr: Some(format!(
                        "Atfı {} {}:{} olarak düzeltin.",
                        actual_meta.name_tr, actual_s, actual_a
                    )),
                    citations: vec!["Tanzil Quran Cross-Reference Check".to_string()],
                    word_diffs: Vec::new(),
                    confidence: 0.98,
                });
            }
        }
    }

    // Stage 5: Cross-Lingual Phonetic Latin -> Arabic Transliteration Alignment
    if arabic_spans.is_empty() && !has_advisory_hit {
        let mut found_phonetic = false;
        let segments: Vec<(usize, usize, &str)> = if input.contains('\n') {
            let mut segs = Vec::new();
            let mut offset = 0;
            for line in input.split('\n') {
                let trimmed = line.trim();
                if trimmed.len() >= 8 {
                    segs.push((offset, offset + line.len(), trimmed));
                }
                offset += line.len() + 1;
            }
            segs
        } else {
            vec![(0, input.len(), input.trim())]
        };

        for (seg_start, seg_end, seg) in segments {
            if let Some(dm) = corpus.match_latin_phonetic_dua(seg) {
                let d = &corpus.duas[dm.dua_idx].dua;
                let is_quranic = d.kind == "quranic";
                diagnostics.push(Diagnostic {
                    code: if is_quranic {
                        DiagnosticCode::QurExact
                    } else {
                        DiagnosticCode::DuaVerified
                    },
                    severity: Severity::Verified,
                    span: make_span(input, seg_start, seg_end),
                    matched_text: seg.to_string(),
                    title: format!(
                        "Verified via Cross-Lingual Phonetic Alignment: {}",
                        d.title_en
                    ),
                    title_tr: format!("Fonetik Hizalama ile Doğrulandı: {}", d.title_tr),
                    message_en: format!(
                        "Latin transliteration phonetically aligned ({:.0}%) with canonical Arabic text — {} ({}).",
                        dm.similarity * 100.0,
                        d.source,
                        d.grade
                    ),
                    message_tr: format!(
                        "Latin harfli okunuş, çapraz-dilli fonetik hizalama ile (%{:.0}) sahih Arapça aslıyla doğrulandı — {} ({}).",
                        dm.similarity * 100.0,
                        d.source,
                        d.grade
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
                    confidence: dm.similarity,
                });
                found_phonetic = true;
            } else if let Some(qm) = corpus.match_latin_phonetic_quran(seg) {
                let v = &corpus.verses[qm.verse_idx].verse;
                let s = corpus.get_surah(v.surah).unwrap();
                diagnostics.push(Diagnostic {
                    code: DiagnosticCode::QurExact,
                    severity: Severity::Verified,
                    span: make_span(input, seg_start, seg_end),
                    matched_text: seg.to_string(),
                    title: format!(
                        "Verified Quranic verse via Phonetic Alignment: {} ({}:{})",
                        s.name_en, v.surah, v.ayah
                    ),
                    title_tr: format!(
                        "Fonetik Hizalama ile Doğrulanan Ayet: {} ({}:{})",
                        s.name_tr, v.surah, v.ayah
                    ),
                    message_en: format!(
                        "Transliteration phonetically matched ({:.0}%) with Quran {} {}:{}.",
                        qm.similarity * 100.0,
                        s.name_en,
                        v.surah,
                        v.ayah
                    ),
                    message_tr: format!(
                        "Latin harfli okunuş, fonetik hizalama ile (%{:.0}) {} {}:{} ayetiyle eşleşti.",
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
                    suggestion_en: None,
                    suggestion_tr: None,
                    citations: vec!["Tanzil Project — Uthmani Quran Text (tanzil.net)".to_string()],
                    word_diffs: Vec::new(),
                    confidence: qm.similarity,
                });
                found_phonetic = true;
            }
        }

        // Stage 6: Classify benign unattributed personal prayers without false alarm
        if !found_phonetic && diagnostics.is_empty() && !input.trim().is_empty() {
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
                    span: make_span(input, 0, input.len()),
                    matched_text: input.trim().to_string(),
                    title: "Personal / Unattributed Supplication (No Fabrication Detected)".to_string(),
                    title_tr: "Şahsi / Nispetsiz Dua (Herhangi Bir Uydurma Tespit Edilmedi)".to_string(),
                    message_en: "This text does not match a fixed Quranic/Prophetic (Ma'thur) template, nor does it match any known fabricated/hoax claim. Making personal dua in one's own language with sound meaning is completely permissible — simply do not attribute it verbatim to the Prophet.".to_string(),
                    message_tr: "Bu metin sabit bir Kur'an/Hadis (me'sûr) duasına karşılık gelmiyor; ancak bilinen herhangi bir uydurma (mevzû) veya hurafe kalıbıyla da eşleşmedi. Anlamı dine uygun olduğu sürece kendi dilinizde samimiyetle şahsi dua etmenizde hiçbir sakınca yoktur (sadece hadis diye nispet edilmemelidir).".to_string(),
                    reference: None,
                    advisory_id: None,
                    canonical_arabic: None,
                    translation_en: None,
                    translation_tr: None,
                    suggestion_en: None,
                    suggestion_tr: None,
                    citations: Vec::new(),
                    word_diffs: Vec::new(),
                    confidence: 1.0,
                });
            }
        }
    }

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

    let verdict = if error_count > 0 {
        OverallVerdict::Flagged
    } else if warning_count > 0 {
        OverallVerdict::Caution
    } else if verified_count > 0 {
        OverallVerdict::Verified
    } else {
        OverallVerdict::PersonalOrUnattributed
    };

    VerifyReport {
        verdict,
        error_count,
        warning_count,
        verified_count,
        diagnostics,
        elapsed_us: 0,
    }
}
