use std::collections::HashMap;

use crate::fuzzy::{ascii_trigrams, best_word_window_match};
use crate::normalize::{normalize_arabic, normalize_arabic_imla_tolerant, normalize_latin};
use crate::phonetic::{
    arabic_to_skeleton, latin_to_skeleton, phonetic_similarity, phonetic_substring_similarity,
};
use crate::types::{
    Advisory, HadithCollection, MathurDua, QuranVerse, SahihHadith, SurahMeta, WordDiff,
};

const QURAN_TSV_ZLIB: &[u8] = include_bytes!("../assets/quran.tsv.zlib");
const SAHIH_HADITH_ZLIB: &[u8] = include_bytes!("../assets/sahih_hadith.tsv.zlib");
const SURAH_META_JSON: &str = include_str!(concat!(env!("OUT_DIR"), "/surah_meta.json"));
const CORE_DUAS_JSON: &str = include_str!(concat!(env!("OUT_DIR"), "/core_duas.json"));
const COLLECTIONS_JSON: &str = include_str!(concat!(env!("OUT_DIR"), "/hadith_collections.json"));
const ADVISORIES_JSON: &str = include_str!(concat!(env!("OUT_DIR"), "/advisories.json"));

#[derive(Debug, Clone)]
pub struct IndexedVerse {
    pub verse: QuranVerse,
    pub norm_ar: String,
    pub imla_ar: String,
    pub skeleton: String,
}

#[derive(Debug, Clone)]
pub struct IndexedDua {
    pub dua: MathurDua,
    pub norm_ar: String,
    pub imla_ar: String,
    pub skeleton_ar: String,
    pub translit_skeletons: Vec<String>,
    pub norm_translit: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct QuranMatch {
    pub verse_idx: usize,
    pub end_verse_idx: usize,
    pub similarity: f32,
    pub exact: bool,
    pub is_partial_window: bool,
    pub word_diffs: Vec<WordDiff>,
}

#[derive(Debug, Clone)]
pub struct DuaMatch {
    pub dua_idx: usize,
    pub similarity: f32,
    pub via_phonetic: bool,
}

#[derive(Debug, Clone)]
pub struct HadithMatch {
    pub hadith_idx: usize,
    pub similarity: f32,
}

pub struct Corpus {
    pub surahs: Vec<SurahMeta>,
    pub verses: Vec<IndexedVerse>,
    /// `(surah, ayah) -> verse_idx`
    pub verse_lookup: HashMap<(u16, u16), usize>,
    /// `normalized arabic word -> list of verse indices`
    pub ar_word_index: HashMap<String, Vec<u32>>,
    /// `phonetic 3-gram -> list of verse indices`
    pub quran_phonetic_index: HashMap<[u8; 3], Vec<u32>>,
    /// Short Quran verse indices (`skeleton.len() <= 14`) for fast short-verse phonetic matching
    pub short_quran_indices: Vec<usize>,
    /// 14,956 public-domain classical Arabic Sahih Hadiths (Bukhari, Muslim, Nawawi 40)
    pub hadiths: Vec<SahihHadith>,
    /// `(collection_id, number) -> hadith_idx`
    pub hadith_lookup: HashMap<(String, u32), usize>,
    /// Lean distinctive Arabic word index over Sahih Hadiths (stop words excluded)
    pub hadith_word_index: HashMap<String, Vec<u32>>,
    pub duas: Vec<IndexedDua>,
    pub collections: Vec<HadithCollection>,
    pub advisories: Vec<Advisory>,
    /// `normalized alias -> surah index (1..=114)`
    pub surah_alias_map: HashMap<String, u16>,
    /// `normalized alias -> collection idx`
    pub collection_alias_map: HashMap<String, usize>,
}

impl Corpus {
    pub fn load_embedded() -> Self {
        let surahs: Vec<SurahMeta> =
            serde_json::from_str(SURAH_META_JSON).expect("valid embedded surah_meta.json");
        let collections: Vec<HadithCollection> =
            serde_json::from_str(COLLECTIONS_JSON).expect("valid embedded hadith_collections.json");
        let advisories: Vec<Advisory> =
            serde_json::from_str(ADVISORIES_JSON).expect("valid embedded advisories.json");
        let mut raw_duas: Vec<MathurDua> =
            serde_json::from_str(CORE_DUAS_JSON).expect("valid embedded core_duas.json");

        // Decompress Tanzil Quran TSV
        let raw_bytes = miniz_oxide::inflate::decompress_to_vec_zlib(QURAN_TSV_ZLIB)
            .expect("valid zlib quran.tsv.zlib");
        let raw_text = String::from_utf8(raw_bytes).expect("valid UTF-8 quran.tsv");

        let mut verses = Vec::with_capacity(6236);
        let mut verse_lookup = HashMap::with_capacity(6236);
        let mut ar_word_index: HashMap<String, Vec<u32>> = HashMap::with_capacity(20_000);
        let mut quran_phonetic_index: HashMap<[u8; 3], Vec<u32>> = HashMap::with_capacity(6_000);
        let mut short_quran_indices: Vec<usize> = Vec::with_capacity(400);

        for line in raw_text.lines() {
            if line.is_empty() {
                continue;
            }
            let mut parts = line.splitn(5, '\t');
            let Some(s_str) = parts.next() else { continue };
            let Some(a_str) = parts.next() else { continue };
            let Some(ar) = parts.next() else { continue };
            let Some(en) = parts.next() else { continue };
            let Some(tr) = parts.next() else { continue };

            let Ok(surah) = s_str.parse::<u16>() else {
                continue;
            };
            let Ok(ayah) = a_str.parse::<u16>() else {
                continue;
            };

            // Tanzil prepends the Basmalah to ayah 1 of surahs 2..=114 (except surah 9).
            // Strip it ONLY from the search index keys (keeping `verse.text_ar` 100% verbatim)
            // so quoting e.g. 112:1-3 or 108:1-2 without Basmalah matches cleanly and doesn't
            // flood the inverted index with 112 duplicate Basmalah postings.
            let mut norm_ar = normalize_arabic(ar);
            let mut imla_ar = normalize_arabic_imla_tolerant(ar);
            if ayah == 1 && surah != 1 && surah != 9 {
                if let Some(rest) = norm_ar.strip_prefix("بسم الله الرحمن الرحيم ")
                {
                    norm_ar = rest.to_string();
                }
                if let Some(rest) = imla_ar.strip_prefix("بسم الله الرحمن الرحيم ")
                {
                    imla_ar = rest.to_string();
                }
            }
            let skeleton = arabic_to_skeleton(&imla_ar);
            let idx = verses.len();

            // Index distinctive Arabic tokens (skip ultra-common 1-char particles)
            let mut seen_words = Vec::new();
            for w in imla_ar.split_whitespace() {
                if w.chars().count() >= 2 && !seen_words.contains(&w) {
                    seen_words.push(w);
                    ar_word_index
                        .entry(w.to_string())
                        .or_default()
                        .push(idx as u32);
                }
            }

            // Index unique phonetic trigrams per verse
            let mut trigrams = ascii_trigrams(&skeleton);
            trigrams.sort_unstable();
            trigrams.dedup();
            for tg in trigrams {
                quran_phonetic_index.entry(tg).or_default().push(idx as u32);
            }

            if skeleton.len() <= 14 && skeleton.len() >= 5 {
                short_quran_indices.push(idx);
            }
            verse_lookup.insert((surah, ayah), idx);
            verses.push(IndexedVerse {
                verse: QuranVerse {
                    surah,
                    ayah,
                    text_ar: ar.to_string(),
                    text_en: en.to_string(),
                    text_tr: tr.to_string(),
                },
                norm_ar,
                imla_ar,
                skeleton,
            });
        }

        // Hydrate Quranic duas directly from verbatim Tanzil Quran text!
        let mut duas = Vec::with_capacity(raw_duas.len());
        for d in &mut raw_duas {
            if d.arabic.is_empty() {
                if let Some(qref) = &d.quran_ref {
                    if let Some((s, a)) = parse_simple_ref(qref) {
                        if let Some(&vidx) = verse_lookup.get(&(s, a)) {
                            d.arabic = verses[vidx].verse.text_ar.clone();
                        }
                    }
                }
            }
            let norm_ar = normalize_arabic(&d.arabic);
            let imla_ar = normalize_arabic_imla_tolerant(&d.arabic);
            let skeleton_ar = arabic_to_skeleton(&d.arabic);
            let translit_skeletons = d
                .transliterations
                .iter()
                .map(|t| latin_to_skeleton(t))
                .collect();
            let norm_translit = d
                .transliterations
                .iter()
                .map(|t| normalize_latin(t))
                .collect();

            duas.push(IndexedDua {
                dua: d.clone(),
                norm_ar,
                imla_ar,
                skeleton_ar,
                translit_skeletons,
                norm_translit,
            });
        }

        // Build Surah alias lookup table
        let mut surah_alias_map = HashMap::new();
        for s in &surahs {
            for alias in &s.aliases {
                let norm_lat = normalize_latin(alias);
                if !norm_lat.is_empty() {
                    surah_alias_map.insert(norm_lat, s.index);
                }
                let norm_ar = normalize_arabic(alias);
                if !norm_ar.is_empty() {
                    surah_alias_map.insert(norm_ar, s.index);
                }
            }
            surah_alias_map.insert(normalize_latin(&s.name_tr), s.index);
            surah_alias_map.insert(normalize_latin(&s.name_en), s.index);
            surah_alias_map.insert(normalize_arabic(&s.name_ar), s.index);
        }

        // Build Hadith Collection alias lookup table
        let mut collection_alias_map = HashMap::new();
        for (i, c) in collections.iter().enumerate() {
            for alias in &c.aliases {
                let norm_lat = normalize_latin(alias);
                if !norm_lat.is_empty() {
                    collection_alias_map.insert(norm_lat, i);
                }
                let norm_ar = normalize_arabic(alias);
                if !norm_ar.is_empty() {
                    collection_alias_map.insert(norm_ar, i);
                }
            }
        }

        // Decompress & lean-index 14,956 classical Arabic Sahih Hadiths (Bukhari, Muslim, Nawawi 40)
        let hadith_bytes = miniz_oxide::inflate::decompress_to_vec_zlib(SAHIH_HADITH_ZLIB)
            .expect("valid zlib sahih_hadith.tsv.zlib");
        let hadith_raw = String::from_utf8(hadith_bytes).expect("valid UTF-8 sahih_hadith.tsv");
        let mut hadiths = Vec::with_capacity(15_000);
        let mut hadith_lookup = HashMap::with_capacity(15_000);
        let mut hadith_word_index: HashMap<String, Vec<u32>> = HashMap::with_capacity(35_000);

        for line in hadith_raw.lines() {
            if line.is_empty() {
                continue;
            }
            let mut parts = line.splitn(3, '\t');
            let Some(coll) = parts.next() else { continue };
            let Some(num_s) = parts.next() else { continue };
            let Some(text_ar) = parts.next() else {
                continue;
            };
            let Ok(number) = num_s.parse::<u32>() else {
                continue;
            };
            let hidx = hadiths.len();
            let norm = normalize_arabic(text_ar);
            let mut seen_toks: Vec<&str> = Vec::new();
            for w in norm.split_whitespace() {
                if w.chars().count() >= 3 && !is_arabic_stop_word(w) && !seen_toks.contains(&w) {
                    seen_toks.push(w);
                    hadith_word_index
                        .entry(w.to_string())
                        .or_default()
                        .push(hidx as u32);
                }
            }
            hadith_lookup.insert((coll.to_string(), number), hidx);
            hadiths.push(SahihHadith {
                collection: coll.to_string(),
                number,
                text_ar: text_ar.to_string(),
            });
        }

        Self {
            surahs,
            verses,
            verse_lookup,
            ar_word_index,
            quran_phonetic_index,
            short_quran_indices,
            hadiths,
            hadith_lookup,
            hadith_word_index,
            duas,
            collections,
            advisories,
            surah_alias_map,
            collection_alias_map,
        }
    }

    pub fn get_hadith(&self, collection_query: &str, number: u32) -> Option<&SahihHadith> {
        let norm = normalize_latin(collection_query);
        let coll_id = if let Some(&cidx) = self.collection_alias_map.get(&norm) {
            self.collections[cidx].id.as_str()
        } else {
            collection_query.trim()
        };
        self.hadith_lookup
            .get(&(coll_id.to_string(), number))
            .map(|&i| &self.hadiths[i])
    }

    /// Searches all 14,956 embedded Sahih al-Bukhari, Sahih Muslim, and Nawawi 40 Arabic matns.
    pub fn match_arabic_sahih_hadith(&self, raw_arabic: &str) -> Option<HadithMatch> {
        let norm = normalize_arabic(raw_arabic);
        let qwords: Vec<&str> = norm.split_whitespace().collect();
        if qwords.len() < 3 {
            return None;
        }
        let distinctive: Vec<&str> = qwords
            .iter()
            .copied()
            .filter(|w| w.chars().count() >= 3 && !is_arabic_stop_word(w))
            .collect();
        if distinctive.len() < 2 {
            return None;
        }

        let mut scores: HashMap<u32, u32> = HashMap::new();
        for &w in &distinctive {
            if let Some(postings) = self.hadith_word_index.get(w) {
                if postings.len() > 2500 {
                    continue;
                }
                let weight = if postings.len() < 30 {
                    5
                } else if postings.len() < 200 {
                    3
                } else {
                    1
                };
                for &hidx in postings {
                    *scores.entry(hidx).or_insert(0) += weight;
                }
            }
        }
        if scores.is_empty() {
            return None;
        }

        let mut candidates: Vec<(u32, u32)> = scores.into_iter().collect();
        candidates.sort_unstable_by_key(|a| std::cmp::Reverse(a.1));
        candidates.truncate(12);

        let mut best: Option<HadithMatch> = None;
        for (hidx, _) in candidates {
            let h = &self.hadiths[hidx as usize];
            let hnorm = normalize_arabic(&h.text_ar);
            if hnorm.contains(&norm) {
                // Prefer Bukhari / Nawawi40 cleanly on exact matn match
                return Some(HadithMatch {
                    hadith_idx: hidx as usize,
                    similarity: 1.0,
                });
            }
            let hwords: Vec<&str> = hnorm.split_whitespace().collect();
            let (sim, _, _, _) = best_word_window_match(&hwords, &qwords);
            if sim >= 0.80 && best.as_ref().is_none_or(|b| sim > b.similarity) {
                best = Some(HadithMatch {
                    hadith_idx: hidx as usize,
                    similarity: sim,
                });
            }
        }
        best
    }

    pub fn get_verse(&self, surah: u16, ayah: u16) -> Option<&IndexedVerse> {
        self.verse_lookup
            .get(&(surah, ayah))
            .map(|&i| &self.verses[i])
    }

    pub fn get_surah(&self, surah: u16) -> Option<&SurahMeta> {
        if surah == 0 || (surah as usize) > self.surahs.len() {
            return None;
        }
        Some(&self.surahs[(surah - 1) as usize])
    }

    /// Searches all 6,236 Quran verses (including consecutive multi-verse spans up to 4 ayahs!)
    /// for an Arabic span, returning best exact or fuzzy match.
    pub fn match_arabic_quran(&self, raw_arabic: &str) -> Option<QuranMatch> {
        let query_imla = normalize_arabic_imla_tolerant(raw_arabic);
        let query_words: Vec<&str> = query_imla.split_whitespace().collect();
        if query_words.len() < 2 {
            return None;
        }
        let query_norm = normalize_arabic(raw_arabic);

        // Tally candidate verses using inverted Arabic word index
        let mut scores: HashMap<u32, u32> = HashMap::new();
        for &w in &query_words {
            if let Some(postings) = self.ar_word_index.get(w) {
                let weight = if postings.len() < 20 {
                    4
                } else if postings.len() < 120 {
                    2
                } else {
                    1
                };
                for &vidx in postings {
                    *scores.entry(vidx).or_insert(0) += weight;
                }
            }
        }

        if scores.is_empty() {
            return None;
        }

        let mut candidates: Vec<(u32, u32)> = scores.into_iter().collect();
        candidates.sort_unstable_by_key(|a| std::cmp::Reverse(a.1));
        candidates.truncate(14);

        // Pass 1: Fast exact single-verse or exact consecutive multi-verse check
        for &(vidx, _) in &candidates {
            let start_idx = vidx as usize;
            let iv = &self.verses[start_idx];

            if iv.imla_ar == query_imla || iv.norm_ar == query_norm {
                return Some(QuranMatch {
                    verse_idx: start_idx,
                    end_verse_idx: start_idx,
                    similarity: 1.0,
                    exact: true,
                    is_partial_window: false,
                    word_diffs: Vec::new(),
                });
            }

            let canon_words: Vec<&str> = iv.imla_ar.split_whitespace().collect();
            if query_words.len() >= 3
                && canon_words.len() >= query_words.len()
                && canon_words
                    .windows(query_words.len())
                    .any(|w| w == query_words.as_slice())
            {
                return Some(QuranMatch {
                    verse_idx: start_idx,
                    end_verse_idx: start_idx,
                    similarity: 1.0,
                    exact: true,
                    is_partial_window: true,
                    word_diffs: Vec::new(),
                });
            }

            // Consecutive multi-verse concatenation (e.g. 20:25-26, 1:2-4, 112:1-3)
            if canon_words.len() < query_words.len() {
                let mut combined_words = canon_words;
                let surah = iv.verse.surah;
                for step in 1..=3 {
                    let next_idx = start_idx + step;
                    if next_idx >= self.verses.len() || self.verses[next_idx].verse.surah != surah {
                        break;
                    }
                    combined_words.extend(self.verses[next_idx].imla_ar.split_whitespace());
                    if combined_words.as_slice() == query_words.as_slice() {
                        return Some(QuranMatch {
                            verse_idx: start_idx,
                            end_verse_idx: next_idx,
                            similarity: 1.0,
                            exact: true,
                            is_partial_window: false,
                            word_diffs: Vec::new(),
                        });
                    }
                    if combined_words.len() >= query_words.len() + 4 {
                        break;
                    }
                }
            }
        }

        // Pass 2: Fuzzy word-window & multi-verse alignment on top 8 candidates
        // Also seed 1–2 preceding verses in the same surah so if a user/LLM corrupts the
        // *opening* verse of a multi-verse quote (e.g., 1:2-4 or 112:1-3), the rarer uncorrupted
        // words in ayah 2/3 still anchor the multi-verse alignment!
        let mut fuzzy_starts: Vec<usize> = Vec::with_capacity(20);
        for &(vidx, _) in candidates.iter().take(8) {
            let idx = vidx as usize;
            if !fuzzy_starts.contains(&idx) {
                fuzzy_starts.push(idx);
            }
            let surah = self.verses[idx].verse.surah;
            for back in 1..=2 {
                if idx >= back && self.verses[idx - back].verse.surah == surah {
                    let prev = idx - back;
                    if !fuzzy_starts.contains(&prev) {
                        fuzzy_starts.push(prev);
                    }
                }
            }
        }

        let mut best: Option<QuranMatch> = None;
        for start_idx in fuzzy_starts {
            let iv = &self.verses[start_idx];
            let canon_words: Vec<&str> = iv.imla_ar.split_whitespace().collect();

            // Single-verse alignment
            let (sim, start, end, diffs) = best_word_window_match(&canon_words, &query_words);
            let is_partial = start > 0 || end < canon_words.len();
            if best.as_ref().is_none_or(|b| sim > b.similarity) {
                best = Some(QuranMatch {
                    verse_idx: start_idx,
                    end_verse_idx: start_idx,
                    similarity: sim,
                    exact: sim >= 0.999,
                    is_partial_window: is_partial,
                    word_diffs: diffs,
                });
            }

            // Multi-verse consecutive alignment (catches corruptions inside 2–4 consecutive ayahs!)
            if canon_words.len() < query_words.len() {
                let mut combined_words = canon_words;
                let surah = iv.verse.surah;
                for step in 1..=3 {
                    let next_idx = start_idx + step;
                    if next_idx >= self.verses.len() || self.verses[next_idx].verse.surah != surah {
                        break;
                    }
                    combined_words.extend(self.verses[next_idx].imla_ar.split_whitespace());
                    if combined_words.len() + 2 >= query_words.len() {
                        let (msim, mstart, mend, mdiffs) =
                            best_word_window_match(&combined_words, &query_words);
                        if best.as_ref().is_none_or(|b| msim > b.similarity) {
                            best = Some(QuranMatch {
                                verse_idx: start_idx,
                                end_verse_idx: next_idx,
                                similarity: msim,
                                exact: msim >= 0.999,
                                is_partial_window: mstart > 0 || mend < combined_words.len(),
                                word_diffs: mdiffs,
                            });
                        }
                    }
                    if combined_words.len() >= query_words.len() + 4 {
                        break;
                    }
                }
            }
        }

        best.filter(|m| m.similarity >= 0.62)
    }

    /// Detects LLM "verse splicing" — when an Arabic span fuses two or more non-consecutive
    /// Quranic verses together (testing 1/3, 1/2, 2/3, and 1/4..3/4 split boundaries).
    pub fn detect_spliced_verses(&self, raw_arabic: &str) -> Option<(QuranMatch, QuranMatch)> {
        let norm = normalize_arabic_imla_tolerant(raw_arabic);
        let words: Vec<&str> = norm.split_whitespace().collect();
        if words.len() < 8 {
            return None;
        }

        // First verify the span is NOT simply one valid single or consecutive multi-verse quote
        if let Some(whole) = self.match_arabic_quran(raw_arabic) {
            if whole.similarity >= 0.78 {
                return None;
            }
        }

        let mut split_points = vec![
            words.len() / 2,
            words.len() / 3,
            (words.len() * 2) / 3,
            words.len() / 4,
            (words.len() * 3) / 4,
        ];
        split_points.sort_unstable();
        split_points.dedup();

        for split in split_points {
            if split < 4 || words.len() - split < 4 {
                continue;
            }
            let first_half = words[..split].join(" ");
            let second_half = words[split..].join(" ");

            let (Some(m1), Some(m2)) = (
                self.match_arabic_quran(&first_half),
                self.match_arabic_quran(&second_half),
            ) else {
                continue;
            };

            if m1.verse_idx != m2.verse_idx && m1.similarity >= 0.78 && m2.similarity >= 0.78 {
                let v1 = &self.verses[m1.end_verse_idx].verse;
                let v2 = &self.verses[m2.verse_idx].verse;
                let consecutive = v1.surah == v2.surah && v2.ayah == v1.ayah + 1;
                if !consecutive {
                    return Some((m1, m2));
                }
            }
        }

        // Also catch 3+ verse hallucination salads by comparing the opening 4 words vs closing 5 words
        if words.len() >= 11 {
            let head = words[..4].join(" ");
            let tail = words[words.len().saturating_sub(5)..].join(" ");
            if let (Some(m1), Some(m2)) = (
                self.match_arabic_quran(&head),
                self.match_arabic_quran(&tail),
            ) {
                let v1 = &self.verses[m1.end_verse_idx].verse;
                let v2 = &self.verses[m2.verse_idx].verse;
                let nearby_consecutive =
                    v1.surah == v2.surah && v2.ayah >= v1.ayah && v2.ayah <= v1.ayah + 4;
                if m1.similarity >= 0.85 && m2.similarity >= 0.85 && !nearby_consecutive {
                    return Some((m1, m2));
                }
            }
        }
        None
    }

    /// Matches an Arabic span against canonical Prophetic Ma'thur duas.
    pub fn match_arabic_dua(&self, raw_arabic: &str) -> Option<DuaMatch> {
        let query_imla = normalize_arabic_imla_tolerant(raw_arabic);
        let qwords: Vec<&str> = query_imla.split_whitespace().collect();
        if qwords.len() < 3 {
            return None;
        }

        let mut best: Option<DuaMatch> = None;
        for (idx, d) in self.duas.iter().enumerate() {
            if d.dua.kind != "prophetic" {
                continue;
            }
            let cwords: Vec<&str> = d.imla_ar.split_whitespace().collect();
            let (sim, _, _, _) = best_word_window_match(&cwords, &qwords);
            if sim >= 0.72 && best.as_ref().is_none_or(|b| sim > b.similarity) {
                best = Some(DuaMatch {
                    dua_idx: idx,
                    similarity: sim,
                    via_phonetic: false,
                });
            }
        }
        best
    }

    /// Cross-lingual phonetic matching: aligns messy Turkish / English / Indonesian Latin
    /// transliteration directly against canonical Ma'thur Duas AND all 6,236 Quran verses!
    pub fn match_latin_phonetic_dua(&self, latin_text: &str) -> Option<DuaMatch> {
        let norm_lat = normalize_latin(latin_text);
        if norm_lat.len() < 10 {
            return None;
        }
        let query_skel = latin_to_skeleton(latin_text);
        if query_skel.len() < 8 {
            return None;
        }

        let mut best: Option<DuaMatch> = None;

        for (idx, d) in self.duas.iter().enumerate() {
            // 1. Direct normalized transliteration phrase substring hit (e.g. "seyyidul istigfar")
            for nt in &d.norm_translit {
                if nt.len() >= 10
                    && (norm_lat.contains(nt.as_str()) || nt.contains(norm_lat.as_str()))
                {
                    let ratio = (nt.len().min(norm_lat.len()) as f32)
                        / (nt.len().max(norm_lat.len()) as f32);
                    let score = (0.88 + 0.12 * ratio).min(1.0);
                    if best.as_ref().is_none_or(|b| score > b.similarity) {
                        best = Some(DuaMatch {
                            dua_idx: idx,
                            similarity: score,
                            via_phonetic: true,
                        });
                    }
                }
            }

            // 2. Phonetic consonantal skeleton alignment directly against canonical ARABIC text!
            let sim_ar = phonetic_similarity(&query_skel, &d.skeleton_ar)
                .max(phonetic_substring_similarity(&query_skel, &d.skeleton_ar));
            // Guard against tiny query matching huge dua accidentally
            let length_ok = query_skel.len() >= 11 || (query_skel.len() * 2 >= d.skeleton_ar.len());
            if length_ok && sim_ar >= 0.78 && best.as_ref().is_none_or(|b| sim_ar > b.similarity) {
                best = Some(DuaMatch {
                    dua_idx: idx,
                    similarity: sim_ar,
                    via_phonetic: true,
                });
            }

            // 3. Phonetic skeleton alignment against curated transliterations
            for ts in &d.translit_skeletons {
                if ts.len() < 8 {
                    continue;
                }
                let sim_t = phonetic_similarity(&query_skel, ts).max(if query_skel.len() >= 12 {
                    phonetic_substring_similarity(&query_skel, ts)
                } else {
                    0.0
                });
                if sim_t >= 0.80 && best.as_ref().is_none_or(|b| sim_t > b.similarity) {
                    best = Some(DuaMatch {
                        dua_idx: idx,
                        similarity: sim_t,
                        via_phonetic: true,
                    });
                }
            }
        }

        best
    }

    /// Cross-lingual phonetic search over ALL 6,236 Quran verses via 3-gram phonetic index
    /// (plus high-precision short-verse full matching for iconic 3–5 word verses like 112:1, 1:2).
    pub fn match_latin_phonetic_quran(&self, latin_text: &str) -> Option<QuranMatch> {
        let query_skel = latin_to_skeleton(latin_text);
        if query_skel.len() < 6 {
            return None;
        }

        // Short-verse full match path (e.g. "Kul huvallahu ehad", "Allahu samed")
        // Strict full-verse threshold (>= 0.88) prevents false positives on random Turkish/English words!
        if query_skel.len() < 12 {
            let word_count = latin_text.split_whitespace().count();
            if word_count < 2 {
                return None;
            }
            let mut best: Option<QuranMatch> = None;
            for &vidx in &self.short_quran_indices {
                let iv = &self.verses[vidx];
                let sim = phonetic_similarity(&query_skel, &iv.skeleton);
                if sim >= 0.88 && best.as_ref().is_none_or(|b| sim > b.similarity) {
                    best = Some(QuranMatch {
                        verse_idx: vidx,
                        end_verse_idx: vidx,
                        similarity: sim,
                        exact: false,
                        is_partial_window: false,
                        word_diffs: Vec::new(),
                    });
                }
            }
            return best;
        }

        let mut trigrams = ascii_trigrams(&query_skel);
        trigrams.sort_unstable();
        trigrams.dedup();
        if trigrams.len() < 6 {
            return None;
        }

        let mut scores: HashMap<u32, u32> = HashMap::new();
        for tg in &trigrams {
            if let Some(postings) = self.quran_phonetic_index.get(tg) {
                if postings.len() > 800 {
                    continue; // Skip hyper-frequent trigrams
                }
                for &vidx in postings {
                    *scores.entry(vidx).or_insert(0) += 1;
                }
            }
        }

        let mut candidates: Vec<(u32, u32)> = scores.into_iter().collect();
        candidates.sort_unstable_by_key(|a| std::cmp::Reverse(a.1));
        candidates.truncate(8);

        let mut best: Option<QuranMatch> = None;
        for (vidx, _) in candidates {
            let iv = &self.verses[vidx as usize];
            if iv.skeleton.len() > query_skel.len() * 4 {
                continue;
            }
            let sim_full = phonetic_similarity(&query_skel, &iv.skeleton);
            let sim_sub = if query_skel.len() >= 14 {
                phonetic_substring_similarity(&query_skel, &iv.skeleton) * 0.96
            } else {
                0.0
            };
            let sim = sim_full.max(sim_sub);
            if sim >= 0.80 && best.as_ref().is_none_or(|b| sim > b.similarity) {
                best = Some(QuranMatch {
                    verse_idx: vidx as usize,
                    end_verse_idx: vidx as usize,
                    similarity: sim,
                    exact: false,
                    is_partial_window: sim_sub > sim_full,
                    word_diffs: Vec::new(),
                });
            }
        }
        best
    }
}

fn parse_simple_ref(s: &str) -> Option<(u16, u16)> {
    let mut parts = s.split(':');
    let surah = parts.next()?.trim().parse::<u16>().ok()?;
    let ayah = parts.next()?.trim().parse::<u16>().ok()?;
    Some((surah, ayah))
}

#[inline]
fn is_arabic_stop_word(w: &str) -> bool {
    matches!(
        w,
        "قال"
            | "كان"
            | "علي"
            | "الي"
            | "عنه"
            | "عنها"
            | "الله"
            | "رسول"
            | "النبي"
            | "صلي"
            | "عليه"
            | "وسلم"
            | "فقال"
            | "قالت"
            | "انها"
            | "انه"
            | "الذي"
            | "التي"
            | "الذين"
            | "هذا"
            | "هذه"
            | "ذلك"
            | "حتي"
            | "اذا"
            | "عند"
            | "منه"
            | "فيها"
            | "فيه"
            | "كانوا"
            | "يقول"
            | "حدثنا"
            | "اخبرنا"
            | "سمعت"
            | "رضي"
            | "تعالي"
    )
}
