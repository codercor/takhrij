//! `takhrij-core` — Cross-lingual deterministic verification engine for Quranic verses,
//! canonical Ma'thur duas, Hadith citations, and the Open Mawdu'at Advisory Database.
//!
//! Zero external model weights, zero network calls, native + WebAssembly ready.

pub mod advisory;
pub mod citation;
pub mod corpus;
pub mod fuzzy;
pub mod linter;
pub mod normalize;
pub mod phonetic;
pub mod types;

use std::sync::OnceLock;

use crate::corpus::Corpus;
use crate::normalize::normalize_latin;
use crate::types::{
    Advisory, CorpusStats, MathurDua, QuranVerse, SahihHadith, SurahMeta, VerifyReport,
};

/// Primary entry point for all native, CLI, MCP, and WASM consumers.
pub struct TakhrijEngine {
    corpus: Corpus,
}

impl TakhrijEngine {
    /// Initializes a new engine from the embedded, SHA-256-verified corpus & advisory DB.
    pub fn new() -> Self {
        Self {
            corpus: Corpus::load_embedded(),
        }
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

    /// Looks up a classical public-domain Arabic Sahih Hadith from Bukhari, Muslim, or Nawawi 40.
    pub fn lookup_hadith(&self, collection: &str, number: u32) -> Option<&SahihHadith> {
        self.corpus.get_hadith(collection, number)
    }

    /// Looks up surah metadata by number (`1..=114`) or multilingual name/alias.
    pub fn lookup_surah(&self, query: &str) -> Option<&SurahMeta> {
        if let Ok(n) = query.trim().parse::<u16>() {
            return self.corpus.get_surah(n);
        }
        let norm = normalize_latin(query);
        let s = *self.corpus.surah_alias_map.get(&norm)?;
        self.corpus.get_surah(s)
    }

    /// Searches canonical Ma'thur Duas by occasion, title, meaning, or phonetic transliteration.
    pub fn search_mathur(&self, query: &str) -> Vec<&MathurDua> {
        let q = normalize_latin(query);
        if q.is_empty() {
            return self.corpus.duas.iter().map(|d| &d.dua).collect();
        }
        let mut hits: Vec<(f32, &MathurDua)> = Vec::new();
        for indexed in &self.corpus.duas {
            let d = &indexed.dua;
            let hay = normalize_latin(&format!(
                "{} {} {} {} {} {}",
                d.title_en,
                d.title_tr,
                d.meaning_en,
                d.meaning_tr,
                d.source,
                d.occasion.join(" ")
            ));
            let mut score = 0.0f32;
            if hay.contains(&q) {
                score = 1.0;
            } else {
                let q_words: Vec<&str> = q.split_whitespace().collect();
                let matched = q_words.iter().filter(|&&w| hay.contains(w)).count();
                if matched > 0 {
                    score = (matched as f32) / (q_words.len() as f32);
                }
            }
            // Also boost phonetic transliteration match
            if let Some(dm) = self.corpus.match_latin_phonetic_dua(query) {
                if self.corpus.duas[dm.dua_idx].dua.id == d.id {
                    score = score.max(dm.similarity + 0.2);
                }
            }
            if score >= 0.5 {
                hits.push((score, d));
            }
        }
        hits.sort_by(|a, b| b.0.total_cmp(&a.0));
        hits.into_iter().map(|(_, d)| d).collect()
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
