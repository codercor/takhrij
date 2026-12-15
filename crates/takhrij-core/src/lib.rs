//! `takhrij-core` — Offline, deterministic Rust linter and reference engine for Quranic verses,
//! 14,982 classical Arabic hadiths, Ma'thur duas, citation checks, and the Open Mawdu'at Advisory Database.
//!
//! Zero external model weights, zero network calls, native + WebAssembly ready.

pub mod advisory;
pub mod citation;
pub mod corpus;
pub mod fuzzy;
pub mod linter;
pub mod normalize;
pub mod phonetic;
pub mod questions;
pub mod sha256;
pub mod types;

use std::sync::{Arc, OnceLock};

use crate::corpus::Corpus;
use crate::normalize::{normalize_arabic, normalize_latin};
use crate::questions::bundle::QuestionBundle;
use crate::types::{
    Advisory, CorpusStats, HadithNumberScheme, MathurDua, QuranVerse, SahihHadith, SurahMeta,
    VerifyReport,
};

/// Primary entry point for all native, CLI, MCP, and WASM consumers.
pub struct TakhrijEngine {
    corpus: Arc<Corpus>,
    question_bundle: Arc<QuestionBundle>,
}

impl TakhrijEngine {
    /// Initializes a new engine from the embedded, SHA-256-verified corpus & advisory DB.
    pub fn new() -> Self {
        Self {
            corpus: Self::shared_corpus(),
            question_bundle: QuestionBundle::embedded_arc(),
        }
    }

    fn shared_corpus() -> Arc<Corpus> {
        static CORPUS: OnceLock<Arc<Corpus>> = OnceLock::new();
        CORPUS
            .get_or_init(|| Arc::new(Corpus::load_embedded()))
            .clone()
    }

    /// Initializes an engine with a verified custom `QuestionBundle` (used by tests and
    /// isolated development fixture runners; production binaries always use the embedded bundle).
    pub fn with_question_bundle(bundle: QuestionBundle) -> Self {
        Self {
            corpus: Self::shared_corpus(),
            question_bundle: Arc::new(bundle),
        }
    }

    /// Returns the active verified immutable V2 question bundle snapshot.
    pub fn question_bundle(&self) -> &QuestionBundle {
        &self.question_bundle
    }

    /// Returns a shared lazily-initialized global engine instance.
    pub fn global() -> &'static Self {
        static ENGINE: OnceLock<TakhrijEngine> = OnceLock::new();
        ENGINE.get_or_init(TakhrijEngine::new)
    }

    /// Runs full verification/linting over any text (Arabic, Turkish, English, transliteration,
    /// WhatsApp forward, or full LLM Markdown response).
    pub fn verify(&self, input: &str) -> VerifyReport {
        #[cfg(not(target_arch = "wasm32"))]
        let started = std::time::Instant::now();

        #[cfg_attr(target_arch = "wasm32", allow(unused_mut))]
        let mut report = linter::lint_document(input, &self.corpus);

        #[cfg(not(target_arch = "wasm32"))]
        {
            report.elapsed_us = started.elapsed().as_micros() as u64;
        }
        report
    }

    /// Looks up a verbatim Tanzil Quran verse by `(surah, ayah)`.
    pub fn lookup_quran(&self, surah: u16, ayah: u16) -> Option<&QuranVerse> {
        self.corpus.get_verse(surah, ayah).map(|iv| &iv.verse)
    }

    /// Looks up all matching classical Arabic hadith records using the specified numbering scheme.
    ///
    /// For `muslim`, `HadithNumberScheme::Default` uses `arabic_number` (e.g. `"2699"` returns
    /// `2699.01` and `2699.02` in deterministic order). Pass `HadithNumberScheme::Sequential`
    /// to query sequential `hadith_number` explicitly (e.g. `"6853"`). Never silently switches schemes.
    pub fn lookup_hadith_records(
        &self,
        collection: &str,
        number: &str,
        scheme: HadithNumberScheme,
    ) -> Vec<&SahihHadith> {
        self.corpus
            .lookup_hadith_records(collection, number, scheme)
    }

    /// Convenience lookup returning the first matching classical Arabic hadith under the default scheme.
    pub fn lookup_hadith(&self, collection: &str, number: &str) -> Option<&SahihHadith> {
        self.corpus.get_hadith(collection, number)
    }

    /// Looks up surah metadata by number (`1..=114`) or multilingual name/alias (Latin or Arabic).
    pub fn lookup_surah(&self, query: &str) -> Option<&SurahMeta> {
        if let Ok(n) = query.trim().parse::<u16>() {
            return self.corpus.get_surah(n);
        }
        let norm_lat = normalize_latin(query);
        if let Some(&s) = self.corpus.surah_alias_map.get(&norm_lat) {
            return self.corpus.get_surah(s);
        }
        let norm_ar = normalize_arabic(query);
        let s = *self.corpus.surah_alias_map.get(&norm_ar)?;
        self.corpus.get_surah(s)
    }

    /// Searches canonical Ma'thur Duas by occasion, title, meaning, or phonetic transliteration.
    pub fn search_mathur(&self, query: &str) -> Vec<&MathurDua> {
        let q = normalize_latin(query);
        if q.is_empty() {
            return self.corpus.duas.iter().map(|d| &d.dua).collect();
        }
        // Hoist phonetic alignment outside the loop (O(1) instead of O(N^2)!)
        let phonetic_hit = self.corpus.match_latin_phonetic_dua(query);

        let mut hits: Vec<(f32, usize, &MathurDua)> = Vec::new();
        let q_words: Vec<&str> = q.split_whitespace().collect();

        for (idx, indexed) in self.corpus.duas.iter().enumerate() {
            let d = &indexed.dua;
            let hay = normalize_latin(&format!(
                "{} {} {} {} {} {} {}",
                d.title_en,
                d.title_tr,
                d.titles.join(" "),
                d.meaning_en,
                d.meaning_tr,
                d.source,
                d.occasion.join(" ")
            ));
            let mut score = 0.0f32;
            if indexed.norm_titles.iter().any(|t| t == &q) || hay.contains(&q) {
                score = 1.0;
            } else if !q_words.is_empty() {
                let matched = q_words.iter().filter(|&&w| hay.contains(w)).count();
                if matched > 0 {
                    score = (matched as f32) / (q_words.len() as f32);
                }
            }
            if let Some(ref dm) = phonetic_hit {
                if dm.dua_idx == idx {
                    score = score.max(dm.similarity + 0.2);
                }
            }
            if score >= 0.5 {
                hits.push((score, idx, d));
            }
        }
        hits.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        hits.into_iter().map(|(_, _, d)| d).collect()
    }

    /// Returns all compiled Open Mawdu'at advisories.
    pub fn advisories(&self) -> &[Advisory] {
        &self.corpus.advisories
    }

    /// Looks up a single advisory by ID (case-insensitive, e.g. `"MWD-2026-0006"`).
    pub fn get_advisory(&self, id: &str) -> Option<&Advisory> {
        let up = id.trim().to_ascii_uppercase();
        self.corpus.advisories.iter().find(|a| a.id == up)
    }

    /// Returns corpus and advisory database metrics.
    pub fn stats(&self) -> CorpusStats {
        CorpusStats {
            quran_verses: self.corpus.verses.len(),
            surahs: self.corpus.surahs.len(),
            sahih_hadiths: self.corpus.hadiths.len(),
            mathur_duas: self.corpus.duas.len(),
            hadith_collections: self.corpus.collections.len(),
            mawdu_advisories: self.corpus.advisories.len(),
            engine_version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }
}

impl Default for TakhrijEngine {
    fn default() -> Self {
        Self::new()
    }
}
