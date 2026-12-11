use regex_lite::Regex;
use std::sync::OnceLock;

use crate::corpus::Corpus;
use crate::normalize::{make_span, normalize_latin};
use crate::types::{Diagnostic, DiagnosticCode, Severity};

#[derive(Debug, Clone)]
pub struct ExtractedQuranCitation {
    pub surah: u16,
    pub ayah_start: u16,
    pub ayah_end: Option<u16>,
    pub start: usize,
    pub end: usize,
    pub raw: String,
}

fn re_numeric_quran() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // Matches e.g. "Quran 2:255", "Kur'an 67:16-17", "Surah 2:201", "(2:255)", "Q 3:173"
        // Deliberately avoids matching timestamps like "02:51:13" or "2026:01" via boundary checks
        Regex::new(
            r"(?i)(?:(?:kur'?an|kuran|quran|surah|sura|sure|q\.?)\s+[A-Za-zÇçĞğİıÖöŞşÜüÂâÎîÛû\-'\s]{0,22}?)?\b([1-9][0-9]{0,2})\s*:\s*([1-9][0-9]{0,2})(?:\s*[-–]\s*([1-9][0-9]{0,2}))?\b",
        )
        .expect("valid numeric quran regex")
    })
}

fn re_named_quran() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // Matches "Bakara 255", "Bakara suresi 295. ayet", "Al-Baqarah 255", "Mülk 16-17", "Surah Al-Mulk 16"
        Regex::new(
            r"(?i)(?:surah|sura|sûre|sure)?\s*([A-Za-zÇçĞğİıÖöŞşÜüÂâÎîÛû'\-]{3,24})(?:\s+(?:suresi|sûresi|sura|surah))?[,\s]+(?:ayet\s+)?([1-9][0-9]{0,2})(?:\s*[-–]\s*([1-9][0-9]{0,2}))?(?:\.\s*ayet)?\b",
        )
        .expect("valid named quran regex")
    })
}

fn re_hadith_citation() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)\b((?:sahih[\s\-]+(?:al[\s\-]+|i[\s\-]+)?)?(?:bukhari|buhari|buhârî|muslim|müslim)|(?:sunan|sünen[\s\-]+i|jami'?)\s+(?:abi\s+dawud|abu\s+dawud|ebu\s+davud|ebû\s+dâvûd|at[\s\-]+tirmidhi|tirmidhi|tirmizi|tirmizî|an[\s\-]+nasa'?i|nasai|nesai|nesâî|ibn\s+majah?|ibn\s+m[aâ]ce)|(?:abi\s+dawud|abu\s+dawud|ebu\s+davud|ebû\s+dâvûd|tirmidhi|tirmizi|tirmizî|an[\s\-]+nasa'?i|nasai|nesai|nesâî|ibn\s+majah?|ibn\s+m[aâ]ce|muwatta|muvatta|musnad\s+ahmad|müsned|riyad\s+as[\s\-]+salihin|riyaz[uü]s\s+salihin|hisn\s+al[\s\-]+muslim|h[ıi]sn[uü]l\s+m[uü]slim))[,:\s#]+(?:hadith\s+|hadis\s+|no\.?\s*|#)?([0-9]{1,6})\b",
        )
        .expect("valid hadith regex")
    })
}

/// Extracts and validates all Quran and Hadith citations in `input`.
/// Returns both generated diagnostics and valid extracted Quran citations (for cross-checking
/// against adjacent Arabic verse spans!).
pub fn inspect_citations(
    input: &str,
    corpus: &Corpus,
) -> (Vec<Diagnostic>, Vec<ExtractedQuranCitation>) {
    let mut diagnostics = Vec::new();
    let mut quran_refs = Vec::new();
    let mut seen_spans: Vec<(usize, usize)> = Vec::new();

    // 1. Hadith citation bounds validation (run first so "Muslim 2721" isn't misread)
    for caps in re_hadith_citation().captures_iter(input) {
        let full = caps.get(0).unwrap();
        let coll_raw = caps.get(1).unwrap().as_str();
        let num_str = caps.get(2).unwrap().as_str();
        let Ok(num) = num_str.parse::<u32>() else {
            continue;
        };

        let norm_coll = normalize_latin(coll_raw);
        let Some(&cidx) = corpus.collection_alias_map.get(&norm_coll) else {
            continue;
        };
        let coll = &corpus.collections[cidx];
        seen_spans.push((full.start(), full.end()));

        if num == 0 || num > coll.hard_max {
            diagnostics.push(Diagnostic {
                code: DiagnosticCode::HadFakeRef,
                severity: Severity::Error,
                span: make_span(input, full.start(), full.end()),
                matched_text: full.as_str().to_string(),
                title: format!("Impossible Hadith citation: {} #{num}", coll.name),
                title_tr: format!("İmkânsız Hadis Atfı: {} #{num}", coll.name_tr),
                message_en: format!(
                    "\"{}\" cites hadith #{num}, which exceeds the maximum canonical numbering of {} ({} hadiths; upper edition bound {}). Likely an LLM-hallucinated or fabricated citation.",
                    full.as_str(),
                    coll.name,
                    coll.soft_max,
                    coll.hard_max
                ),
                message_tr: format!(
                    "\"{}\" atfı #{num} numarasını gösteriyor; ancak {} koleksiyonunun en yüksek standart hadis numarası {} (baskı üst sınırı {}). Muhtemelen LLM halüsinasyonu veya hatalı/uydurma referans.",
                    full.as_str(),
                    coll.name_tr,
                    coll.soft_max,
                    coll.hard_max
                ),
                reference: Some(format!("{} (valid range: 1..={})", coll.name, coll.soft_max)),
                advisory_id: None,
                canonical_arabic: None,
                translation_en: None,
                translation_tr: None,
                suggestion_en: Some(format!(
                    "Verify the exact hadith text and number against a canonical edition of {} (1..={}).",
                    coll.name, coll.soft_max
                )),
                suggestion_tr: Some(format!(
                    "Hadis metnini ve numarasını {} muteber baskısından (1..={}) kontrol edin.",
                    coll.name_tr, coll.soft_max
                )),
                citations: vec![format!("{} — {}", coll.name, coll.author)],
                word_diffs: Vec::new(),
                confidence: 0.99,
            });
        } else if num > coll.soft_max {
            diagnostics.push(Diagnostic {
                code: DiagnosticCode::HadEditionWarn,
                severity: Severity::Warning,
                span: make_span(input, full.start(), full.end()),
                matched_text: full.as_str().to_string(),
                title: format!("Edition-dependent Hadith number: {} #{num}", coll.name),
                title_tr: format!("Baskıya Bağlı Hadis Numarası: {} #{num}", coll.name_tr),
                message_en: format!(
                    "Hadith #{num} in {} exceeds standard Abdul-Baqi/core numbering ({}) and relies on an alternate sequential print edition (up to {}). Verify the exact edition.",
                    coll.name, coll.soft_max, coll.hard_max
                ),
                message_tr: format!(
                    "{} #{num} numarası standart çekirdek numaralandırmanın ({}) üzerindedir; farklı bir matbu/dijital baskı numaralandırmasına (üst sınır {}) dayanıyor olabilir. Baskıyı teyit edin.",
                    coll.name_tr, coll.soft_max, coll.hard_max
                ),
                reference: Some(format!("{} #{num}", coll.name)),
                advisory_id: None,
                canonical_arabic: None,
                translation_en: None,
                translation_tr: None,
                suggestion_en: None,
                suggestion_tr: None,
                citations: vec![format!("{} — {}", coll.name, coll.author)],
                word_diffs: Vec::new(),
                confidence: 0.85,
            });
        }
    }

    // 2. Named Surah + Ayah citations ("Bakara 255", "Bakara suresi 295", "Al-Mulk 16-17")
    for caps in re_named_quran().captures_iter(input) {
        let full = caps.get(0).unwrap();
        if overlaps_any(full.start(), full.end(), &seen_spans) {
            continue;
        }
        let surah_raw = caps.get(1).unwrap().as_str();
        let norm_s = normalize_latin(surah_raw);
        // Ignore generic words like "saat", "adet", "yil", "hadis"
        let Some(&surah_num) = corpus.surah_alias_map.get(&norm_s) else {
            continue;
        };
        let Ok(ayah_start) = caps.get(2).unwrap().as_str().parse::<u16>() else {
            continue;
        };
        let ayah_end = caps.get(3).and_then(|m| m.as_str().parse::<u16>().ok());

        seen_spans.push((full.start(), full.end()));
        validate_quran_ref(
            input,
            corpus,
            surah_num,
            ayah_start,
            ayah_end,
            full.start(),
            full.end(),
            full.as_str(),
            &mut diagnostics,
            &mut quran_refs,
        );
    }

    // 3. Numeric `S:A` Quran citations ("2:255", "67:16-17", "115:1")
    for caps in re_numeric_quran().captures_iter(input) {
        let full = caps.get(0).unwrap();
        if overlaps_any(full.start(), full.end(), &seen_spans) {
            continue;
        }
        // Skip timestamps like "12:30:45" (`:` followed by digit) or URLs ("http://...:8080")
        if input.as_bytes().get(full.end()) == Some(&b':')
            && input
                .as_bytes()
                .get(full.end() + 1)
                .is_some_and(u8::is_ascii_digit)
        {
            continue;
        }
        if full.start() >= 4 && input[..full.start()].ends_with("://") {
            continue;
        }
        let Ok(surah_num) = caps.get(1).unwrap().as_str().parse::<u16>() else {
            continue;
        };
        let Ok(ayah_start) = caps.get(2).unwrap().as_str().parse::<u16>() else {
            continue;
        };
        let ayah_end = caps.get(3).and_then(|m| m.as_str().parse::<u16>().ok());

        // Require Quranic context if it looks like a clock time (e.g., "09:30" or "14:00")
        let raw_s = full.as_str();
        let has_explicit_prefix = raw_s.to_lowercase().contains("quran")
            || raw_s.to_lowercase().contains("kur")
            || raw_s.to_lowercase().contains("sur")
            || raw_s.starts_with('Q')
            || raw_s.starts_with('q');

        // Also treat "(2:255)" or "67:16-17" or out-of-clock ayah (>59) as Quranic context
        let wrapped_in_parens = full.start() > 0
            && input.as_bytes()[full.start() - 1] == b'('
            && input.as_bytes().get(full.end()) == Some(&b')');

        if !has_explicit_prefix
            && !wrapped_in_parens
            && ayah_end.is_none()
            && surah_num <= 23
            && ayah_start <= 59
        {
            // Only accept bare `12:30` if input contains religious context keywords or Arabic
            let lower = normalize_latin(input);
            let religious_ctx = lower.contains("ayet")
                || lower.contains("ayah")
                || lower.contains("verse")
                || lower.contains("sure")
                || lower.contains("surah")
                || lower.contains("quran")
                || lower.contains("kuran")
                || lower.contains("dua")
                || input.chars().any(crate::normalize::is_arabic_char);
            if !religious_ctx {
                continue;
            }
        }

        seen_spans.push((full.start(), full.end()));
        validate_quran_ref(
            input,
            corpus,
            surah_num,
            ayah_start,
            ayah_end,
            full.start(),
            full.end(),
            raw_s,
            &mut diagnostics,
            &mut quran_refs,
        );
    }

    (diagnostics, quran_refs)
}

#[allow(clippy::too_many_arguments)]
fn validate_quran_ref(
    input: &str,
    corpus: &Corpus,
    surah: u16,
    ayah_start: u16,
    ayah_end: Option<u16>,
    start: usize,
    end: usize,
    raw: &str,
    diagnostics: &mut Vec<Diagnostic>,
    quran_refs: &mut Vec<ExtractedQuranCitation>,
) {
    let Some(meta) = corpus.get_surah(surah) else {
        diagnostics.push(Diagnostic {
            code: DiagnosticCode::QurInvalidRef,
            severity: Severity::Error,
            span: make_span(input, start, end),
            matched_text: raw.to_string(),
            title: format!("Invalid Quran Surah number: {surah}"),
            title_tr: format!("Geçersiz Sure Numarası: {surah}"),
            message_en: format!(
                "Citation \"{raw}\" references Surah #{surah}, but the Quran has exactly 114 surahs (1..=114)."
            ),
            message_tr: format!(
                "\"{raw}\" atfı #{surah}. sureyi gösteriyor; ancak Kur'an-ı Kerim'de toplam 114 sure vardır (1..=114)."
            ),
            reference: Some(format!("{surah}:{ayah_start}")),
            advisory_id: None,
            canonical_arabic: None,
            translation_en: None,
            translation_tr: None,
            suggestion_en: Some("Check the surah number (1..=114).".to_string()),
            suggestion_tr: Some("Sure numarasını kontrol edin (1..=114).".to_string()),
            citations: vec!["Tanzil Quran Metadata (114 Surahs, 6,236 Verses)".to_string()],
            word_diffs: Vec::new(),
            confidence: 1.0,
        });
        return;
    };

    let check_ayah = ayah_end.unwrap_or(ayah_start);
    if ayah_start == 0
        || ayah_start > meta.ayas
        || check_ayah > meta.ayas
        || check_ayah < ayah_start
    {
        diagnostics.push(Diagnostic {
            code: DiagnosticCode::QurInvalidRef,
            severity: Severity::Error,
            span: make_span(input, start, end),
            matched_text: raw.to_string(),
            title: format!(
                "Out-of-bounds Ayah in {} ({surah}:{check_ayah} > {})",
                meta.name_en, meta.ayas
            ),
            title_tr: format!(
                "{} Suresinde Sınır Dışı Ayet ({surah}:{check_ayah} > {})",
                meta.name_tr, meta.ayas
            ),
            message_en: format!(
                "Citation \"{raw}\" references verse {check_ayah} of Surah {} ({}), which has only {} verses.",
                meta.name_en, meta.name_ar, meta.ayas
            ),
            message_tr: format!(
                "\"{raw}\" atfı {} suresinin ({}) {check_ayah}. ayetini gösteriyor; ancak bu sure toplam {} ayettir.",
                meta.name_tr, meta.name_ar, meta.ayas
            ),
            reference: Some(format!("{} (1..={})", meta.name_en, meta.ayas)),
            advisory_id: None,
            canonical_arabic: None,
            translation_en: None,
            translation_tr: None,
            suggestion_en: Some(format!(
                "Surah {} contains verses 1 through {}.",
                meta.name_en, meta.ayas
            )),
            suggestion_tr: Some(format!(
                "{} suresi 1 ile {} arasındaki ayetlerden oluşur.",
                meta.name_tr, meta.ayas
            )),
            citations: vec!["Tanzil Quran Metadata".to_string()],
            word_diffs: Vec::new(),
            confidence: 1.0,
        });
        return;
    }

    quran_refs.push(ExtractedQuranCitation {
        surah,
        ayah_start,
        ayah_end,
        start,
        end,
        raw: raw.to_string(),
    });
}

fn overlaps_any(start: usize, end: usize, spans: &[(usize, usize)]) -> bool {
    spans.iter().any(|&(s, e)| start < e && end > s)
}
