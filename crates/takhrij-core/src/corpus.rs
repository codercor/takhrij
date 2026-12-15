use std::collections::{HashMap, HashSet};

use crate::fuzzy::{ascii_trigrams, best_word_window_match};
use crate::normalize::{
    has_quran_harakat_conflict, normalize_arabic, normalize_arabic_imla_tolerant, normalize_latin,
};
use crate::phonetic::{
    arabic_to_skeleton, latin_to_skeleton, phonetic_similarity, phonetic_substring_similarity,
};
use crate::types::{
    Advisory, DiffOp, HadithCollection, HadithNumberScheme, MathurDua, QuranVerse, SahihHadith,
    SurahMeta, WordDiff,
};

pub(crate) const QURAN_TSV_ZLIB: &[u8] = include_bytes!("../assets/quran.tsv.zlib");
pub(crate) const SAHIH_HADITH_ZLIB: &[u8] = include_bytes!("../assets/sahih_hadith.tsv.zlib");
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
    pub norm_titles: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct QuranMatch {
    pub verse_idx: usize,
    pub end_verse_idx: usize,
    pub similarity: f32,
    pub exact: bool,
    pub is_partial_window: bool,
    pub context_omitted: bool,
    pub harakat_conflict: bool,
    pub word_diffs: Vec<WordDiff>,
}

#[derive(Debug, Clone)]
pub struct ExactQuranResult {
    pub best: QuranMatch,
    /// True only when EVERY applicable exact candidate conflicts with explicit input vocalization
    pub all_conflict_harakat: bool,
    pub alternative_references: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct DuaMatch {
    pub dua_idx: usize,
    pub similarity: f32,
    pub exact: bool,
    pub is_partial_window: bool,
    pub context_omitted: bool,
    pub via_phonetic: bool,
    pub word_diffs: Vec<WordDiff>,
}

#[derive(Debug, Clone)]
pub struct HadithMatch {
    pub hadith_idx: usize,
    pub similarity: f32,
    pub exact: bool,
    pub is_partial_window: bool,
    pub context_omitted: bool,
    pub word_diffs: Vec<WordDiff>,
    pub alternative_references: Vec<String>,
    /// All matching hadith indices for exact matn (for accurate citation cross-checking)
    pub all_matched_indices: Vec<usize>,
}

pub struct Corpus {
    pub surahs: Vec<SurahMeta>,
    pub verses: Vec<IndexedVerse>,
    /// `(surah, ayah) -> verse_idx`
    pub verse_lookup: HashMap<(u16, u16), usize>,
    /// Exact normalized full-verse lookup (`imla_ar -> sorted Vec<verse_idx>`)
    pub quran_exact_imla: HashMap<String, Vec<usize>>,
    /// Exact raw-normalized full-verse lookup (`norm_ar -> sorted Vec<verse_idx>`)
    pub quran_exact_norm: HashMap<String, Vec<usize>>,
    /// First `imla_ar` word of every verse -> sorted `Vec<verse_idx>` (for lossless multi-verse exact match)
    pub quran_first_word: HashMap<String, Vec<usize>>,
    /// `normalized arabic word -> sorted list of verse indices`
    pub ar_word_index: HashMap<String, Vec<u32>>,
    /// `phonetic 3-gram -> sorted list of verse indices`
    pub quran_phonetic_index: HashMap<[u8; 3], Vec<u32>>,
    /// Short Quran verse indices (`skeleton.len() <= 14 && >= 5`) for fast short-verse phonetic matching
    pub short_quran_indices: Vec<usize>,
    /// 14,982 lossless public-domain classical Arabic Hadiths (Bukhari, Muslim, Nawawi 40)
    pub hadiths: Vec<SahihHadith>,
    /// `(collection_id, hadith_number) -> sorted Vec<hadith_idx>` (sequential numbering)
    pub hadith_seq_lookup: HashMap<(String, String), Vec<usize>>,
    /// `(collection_id, arabic_number or integer stem) -> sorted Vec<hadith_idx>` (Arabic edition numbering)
    pub hadith_arabic_lookup: HashMap<(String, String), Vec<usize>>,
    /// Lean distinctive Arabic word index over all 14,982 Hadiths (stop words excluded)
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

        // 1. Decompress Tanzil Quran TSV
        let raw_bytes = miniz_oxide::inflate::decompress_to_vec_zlib(QURAN_TSV_ZLIB)
            .expect("valid zlib quran.tsv.zlib");
        let raw_text = String::from_utf8(raw_bytes).expect("valid UTF-8 quran.tsv");

        let mut verses = Vec::with_capacity(6236);
        let mut verse_lookup = HashMap::with_capacity(6236);
        let mut quran_exact_imla: HashMap<String, Vec<usize>> = HashMap::with_capacity(6236);
        let mut quran_exact_norm: HashMap<String, Vec<usize>> = HashMap::with_capacity(6236);
        let mut quran_first_word: HashMap<String, Vec<usize>> = HashMap::with_capacity(3000);
        let mut ar_word_index: HashMap<String, Vec<u32>> = HashMap::with_capacity(20_000);
        let mut quran_phonetic_index: HashMap<[u8; 3], Vec<u32>> = HashMap::with_capacity(6_000);
        let mut short_quran_indices: Vec<usize> = Vec::with_capacity(450);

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

            quran_exact_imla
                .entry(imla_ar.clone())
                .or_default()
                .push(idx);
            quran_exact_norm
                .entry(norm_ar.clone())
                .or_default()
                .push(idx);
            if let Some(first_w) = imla_ar.split_whitespace().next() {
                quran_first_word
                    .entry(first_w.to_string())
                    .or_default()
                    .push(idx);
            }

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

        // 2. Hydrate Quranic duas directly from verbatim Tanzil Quran text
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
            let norm_titles = d.titles.iter().map(|t| normalize_latin(t)).collect();

            duas.push(IndexedDua {
                dua: d.clone(),
                norm_ar,
                imla_ar,
                skeleton_ar,
                translit_skeletons,
                norm_translit,
                norm_titles,
            });
        }

        // 3. Build Surah alias lookup table (Latin & Arabic)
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
            let name_ar_norm = normalize_arabic(&s.name_ar);
            if !name_ar_norm.is_empty() {
                surah_alias_map.insert(name_ar_norm.clone(), s.index);
                if let Some(stripped) = name_ar_norm.strip_prefix("ال") {
                    if stripped.chars().count() >= 2 {
                        surah_alias_map
                            .entry(stripped.to_string())
                            .or_insert(s.index);
                    }
                }
            }
        }

        // 4. Build Hadith Collection alias lookup table (Latin & Arabic)
        let mut collection_alias_map = HashMap::new();
        for (i, c) in collections.iter().enumerate() {
            collection_alias_map.insert(normalize_latin(&c.id), i);
            collection_alias_map.insert(normalize_latin(&c.name), i);
            collection_alias_map.insert(normalize_latin(&c.name_tr), i);
            let name_ar_norm = normalize_arabic(&c.name_ar);
            if !name_ar_norm.is_empty() {
                collection_alias_map.insert(name_ar_norm, i);
            }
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

        // 5. Decompress & index all 14,982 lossless classical Arabic Hadiths
        let hadith_bytes = miniz_oxide::inflate::decompress_to_vec_zlib(SAHIH_HADITH_ZLIB)
            .expect("valid zlib sahih_hadith.tsv.zlib");
        let hadith_raw = String::from_utf8(hadith_bytes).expect("valid UTF-8 sahih_hadith.tsv");
        let mut hadiths = Vec::with_capacity(15_000);
        let mut hadith_seq_lookup: HashMap<(String, String), Vec<usize>> =
            HashMap::with_capacity(15_000);
        let mut hadith_arabic_lookup: HashMap<(String, String), Vec<usize>> =
            HashMap::with_capacity(16_000);
        let mut hadith_word_index: HashMap<String, Vec<u32>> = HashMap::with_capacity(60_000);

        for line in hadith_raw.lines() {
            if line.is_empty() {
                continue;
            }
            let mut parts = line.splitn(4, '\t');
            let Some(coll) = parts.next() else { continue };
            let Some(seq_raw) = parts.next() else {
                continue;
            };
            let Some(ar_num_raw) = parts.next() else {
                continue;
            };
            let Some(text_raw) = parts.next() else {
                continue;
            };

            let hadith_number = unescape_tsv(seq_raw);
            let arabic_number = unescape_tsv(ar_num_raw);
            let text_ar = unescape_tsv(text_raw);
            let hidx = hadiths.len();

            let norm = normalize_arabic(&text_ar);
            let mut seen_toks: HashSet<&str> = HashSet::new();
            for w in norm.split_whitespace() {
                if w.chars().count() >= 3 && !is_arabic_stop_word(w) && seen_toks.insert(w) {
                    hadith_word_index
                        .entry(w.to_string())
                        .or_default()
                        .push(hidx as u32);
                }
            }

            if !hadith_number.is_empty() {
                hadith_seq_lookup
                    .entry((coll.to_string(), hadith_number.clone()))
                    .or_default()
                    .push(hidx);
            }
            if !arabic_number.is_empty() {
                hadith_arabic_lookup
                    .entry((coll.to_string(), arabic_number.clone()))
                    .or_default()
                    .push(hidx);
                if let Some((stem, _)) = arabic_number.split_once('.') {
                    if !stem.is_empty() {
                        hadith_arabic_lookup
                            .entry((coll.to_string(), stem.to_string()))
                            .or_default()
                            .push(hidx);
                    }
                }
            }

            hadiths.push(SahihHadith {
                collection: coll.to_string(),
                hadith_number,
                arabic_number,
                text_ar,
            });
        }

        Self {
            surahs,
            verses,
            verse_lookup,
            quran_exact_imla,
            quran_exact_norm,
            quran_first_word,
            ar_word_index,
            quran_phonetic_index,
            short_quran_indices,
            hadiths,
            hadith_seq_lookup,
            hadith_arabic_lookup,
            hadith_word_index,
            duas,
            collections,
            advisories,
            surah_alias_map,
            collection_alias_map,
        }
    }

    pub fn resolve_collection_id<'a>(&'a self, collection_query: &'a str) -> &'a str {
        let norm_lat = normalize_latin(collection_query);
        if let Some(&cidx) = self.collection_alias_map.get(&norm_lat) {
            return self.collections[cidx].id.as_str();
        }
        let norm_ar = normalize_arabic(collection_query);
        if let Some(&cidx) = self.collection_alias_map.get(&norm_ar) {
            return self.collections[cidx].id.as_str();
        }
        collection_query.trim()
    }

    /// Edition-aware lossless hadith lookup returning ALL matching records in deterministic order.
    /// Never silently switches between Arabic edition numbering and sequential numbering.
    pub fn lookup_hadith_records(
        &self,
        collection_query: &str,
        number_query: &str,
        scheme: HadithNumberScheme,
    ) -> Vec<&SahihHadith> {
        let coll_id = self.resolve_collection_id(collection_query);
        let num = number_query.trim();
        if num.is_empty() {
            return Vec::new();
        }
        let effective = match scheme {
            HadithNumberScheme::Default => {
                if coll_id == "muslim" {
                    HadithNumberScheme::Arabic
                } else {
                    HadithNumberScheme::Sequential
                }
            }
            other => other,
        };

        let key = (coll_id.to_string(), num.to_string());
        let indices = match effective {
            HadithNumberScheme::Arabic => self.hadith_arabic_lookup.get(&key),
            HadithNumberScheme::Sequential | HadithNumberScheme::Default => {
                self.hadith_seq_lookup.get(&key)
            }
        };

        indices
            .map(|list| list.iter().map(|&i| &self.hadiths[i]).collect())
            .unwrap_or_default()
    }

    pub fn get_hadith(&self, collection_query: &str, number_query: &str) -> Option<&SahihHadith> {
        self.lookup_hadith_records(collection_query, number_query, HadithNumberScheme::Default)
            .into_iter()
            .next()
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

    /// Exact-first deterministic search across all 6,236 Quran verses (single, multi-verse up to 10 ayahs,
    /// and contiguous excerpts >= 3 words). Handles Basmala symmetrically, preserves alternative
    /// references, checks omitted context, and respects bound citations & conservative harakat conflicts.
    pub fn find_exact_quran_matches(
        &self,
        raw_arabic: &str,
        bound_surah_ayah: Option<(u16, u16)>,
    ) -> Option<ExactQuranResult> {
        let query_imla = normalize_arabic_imla_tolerant(raw_arabic);
        let query_norm = normalize_arabic(raw_arabic);
        if query_imla.is_empty() {
            return None;
        }

        // Build query variants: full normalized + (if longer than basmala and prefixed by it) stripped basmala
        let mut variants: Vec<(String, String, bool)> =
            vec![(query_imla.clone(), query_norm.clone(), false)];
        if query_imla != "بسم الله الرحمن الرحيم" {
            if let Some(rest_imla) = query_imla.strip_prefix("بسم الله الرحمن الرحيم ")
            {
                let rest_norm = query_norm
                    .strip_prefix("بسم الله الرحمن الرحيم ")
                    .unwrap_or(rest_imla);
                if !rest_imla.is_empty() {
                    variants.push((rest_imla.to_string(), rest_norm.to_string(), true));
                }
            }
        }

        let mut candidates: Vec<QuranMatch> = Vec::new();
        let mut seen_ranges: HashSet<(usize, usize)> = HashSet::new();

        for (q_imla, q_norm, stripped_basmala) in &variants {
            let qwords: Vec<&str> = q_imla.split_whitespace().collect();
            if qwords.is_empty() {
                continue;
            }

            // 1. Exact single-verse full match (O(1) HashMap, covers ALL 6,236 verses including 1-word verses!)
            let mut single_hits: Vec<usize> = Vec::new();
            if let Some(list) = self.quran_exact_imla.get(q_imla) {
                single_hits.extend_from_slice(list);
            }
            if let Some(list) = self.quran_exact_norm.get(q_norm) {
                single_hits.extend_from_slice(list);
            }
            single_hits.sort_unstable();
            single_hits.dedup();
            for vidx in single_hits {
                let v = &self.verses[vidx].verse;
                if *stripped_basmala && !(v.ayah == 1 && v.surah != 1 && v.surah != 9) {
                    continue;
                }
                if seen_ranges.insert((vidx, vidx)) {
                    let hc = has_quran_harakat_conflict(raw_arabic, &v.text_ar);
                    candidates.push(QuranMatch {
                        verse_idx: vidx,
                        end_verse_idx: vidx,
                        similarity: 1.0,
                        exact: true,
                        is_partial_window: false,
                        context_omitted: false,
                        harakat_conflict: hc,
                        word_diffs: Vec::new(),
                    });
                }
            }

            // 2. Exact consecutive multi-verse full match (up to 10 ayahs — fixes 7-verse Al-Fatiha!)
            if qwords.len() >= 2 {
                if let Some(starts) = self.quran_first_word.get(qwords[0]) {
                    for &start_idx in starts {
                        let start_v = &self.verses[start_idx];
                        if *stripped_basmala
                            && !(start_v.verse.ayah == 1
                                && start_v.verse.surah != 1
                                && start_v.verse.surah != 9)
                        {
                            continue;
                        }
                        let mut combined: Vec<&str> = start_v.imla_ar.split_whitespace().collect();
                        if combined.len() >= qwords.len() {
                            continue;
                        }
                        let surah = start_v.verse.surah;
                        for step in 1..=9 {
                            let next_idx = start_idx + step;
                            if next_idx >= self.verses.len()
                                || self.verses[next_idx].verse.surah != surah
                            {
                                break;
                            }
                            combined.extend(self.verses[next_idx].imla_ar.split_whitespace());
                            if combined.len() == qwords.len() {
                                if combined.as_slice() == qwords.as_slice()
                                    && seen_ranges.insert((start_idx, next_idx))
                                {
                                    let canon_ar = join_verse_ar(&self.verses, start_idx, next_idx);
                                    let hc = has_quran_harakat_conflict(raw_arabic, &canon_ar);
                                    candidates.push(QuranMatch {
                                        verse_idx: start_idx,
                                        end_verse_idx: next_idx,
                                        similarity: 1.0,
                                        exact: true,
                                        is_partial_window: false,
                                        context_omitted: false,
                                        harakat_conflict: hc,
                                        word_diffs: Vec::new(),
                                    });
                                }
                                break;
                            }
                            if combined.len() > qwords.len() {
                                break;
                            }
                        }
                    }
                }
            }

            // 3. Exact single-verse & consecutive multi-verse contiguous excerpt (requires >= 3 words!)
            if qwords.len() >= 3 {
                // Find rarest indexed query token for lossless candidate retrieval (ZERO truncation!)
                let mut rarest_postings: Option<&Vec<u32>> = None;
                for &w in &qwords {
                    if let Some(p) = self.ar_word_index.get(w) {
                        if rarest_postings.is_none_or(|cur| p.len() < cur.len()) {
                            rarest_postings = Some(p);
                        }
                    }
                }
                if let Some(postings) = rarest_postings {
                    for &vidx_u32 in postings {
                        let vidx = vidx_u32 as usize;
                        let iv = &self.verses[vidx];
                        let canon_words: Vec<&str> = iv.imla_ar.split_whitespace().collect();

                        // Single-verse contiguous excerpt
                        if canon_words.len() > qwords.len() {
                            if let Some(pos) = canon_words
                                .windows(qwords.len())
                                .position(|w| w == qwords.as_slice())
                            {
                                if seen_ranges.insert((vidx, vidx)) {
                                    let ctx_om =
                                        is_context_omitted(&canon_words, pos, qwords.len());
                                    let hc =
                                        has_quran_harakat_conflict(raw_arabic, &iv.verse.text_ar);
                                    candidates.push(QuranMatch {
                                        verse_idx: vidx,
                                        end_verse_idx: vidx,
                                        similarity: 1.0,
                                        exact: true,
                                        is_partial_window: true,
                                        context_omitted: ctx_om,
                                        harakat_conflict: hc,
                                        word_diffs: Vec::new(),
                                    });
                                }
                            }
                        }

                        // Multi-verse excerpt (e.g. "رب اشرح لي صدري ويسر لي امري" -> 20:25-26, NEVER 20:27!)
                        // Only check starting at vidx or vidx-1 (same surah) when qwords[0] is in that verse.
                        let surah = iv.verse.surah;
                        let start_candidates: [Option<usize>; 2] = [
                            Some(vidx),
                            if vidx > 0 && self.verses[vidx - 1].verse.surah == surah {
                                Some(vidx - 1)
                            } else {
                                None
                            },
                        ];
                        for start_idx in start_candidates.into_iter().flatten() {
                            let first_words: Vec<&str> =
                                self.verses[start_idx].imla_ar.split_whitespace().collect();
                            if !first_words.contains(&qwords[0]) {
                                continue;
                            }
                            let mut combined: Vec<&str> = Vec::with_capacity(qwords.len() + 24);
                            let mut boundaries: Vec<(usize, usize, usize)> = Vec::new();
                            for step in 0..6 {
                                let cur_idx = start_idx + step;
                                if cur_idx >= self.verses.len()
                                    || self.verses[cur_idx].verse.surah != surah
                                {
                                    break;
                                }
                                let w_start = combined.len();
                                combined.extend(self.verses[cur_idx].imla_ar.split_whitespace());
                                let w_end = combined.len();
                                boundaries.push((cur_idx, w_start, w_end));

                                if step >= 1 && combined.len() >= qwords.len() {
                                    if let Some(pos) = combined
                                        .windows(qwords.len())
                                        .position(|w| w == qwords.as_slice())
                                    {
                                        let win_end = pos + qwords.len();
                                        let first_v = boundaries
                                            .iter()
                                            .find(|&&(_, s, e)| pos < e && win_end > s)
                                            .map(|&(vi, _, _)| vi)
                                            .unwrap_or(start_idx);
                                        let last_v = boundaries
                                            .iter()
                                            .rev()
                                            .find(|&&(_, s, e)| pos < e && win_end > s)
                                            .map(|&(vi, _, _)| vi)
                                            .unwrap_or(cur_idx);
                                        if seen_ranges.insert((first_v, last_v)) {
                                            let full_cover = pos == 0 && win_end == combined.len();
                                            let ctx_om = !full_cover
                                                && is_context_omitted(&combined, pos, qwords.len());
                                            let canon_ar =
                                                join_verse_ar(&self.verses, first_v, last_v);
                                            let hc =
                                                has_quran_harakat_conflict(raw_arabic, &canon_ar);
                                            candidates.push(QuranMatch {
                                                verse_idx: first_v,
                                                end_verse_idx: last_v,
                                                similarity: 1.0,
                                                exact: true,
                                                is_partial_window: !full_cover,
                                                context_omitted: ctx_om,
                                                harakat_conflict: hc,
                                                word_diffs: Vec::new(),
                                            });
                                        }
                                        break;
                                    }
                                }
                                if combined.len() >= qwords.len() + first_words.len() + 4 {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }

        if candidates.is_empty() {
            return None;
        }

        let matches_bound = |m: &QuranMatch| -> bool {
            let Some((bs, ba)) = bound_surah_ayah else {
                return false;
            };
            let v_s = &self.verses[m.verse_idx].verse;
            let v_e = &self.verses[m.end_verse_idx].verse;
            v_s.surah == bs && ba >= v_s.ayah && ba <= v_e.ayah
        };

        // Harakat rule: warn ONLY if EVERY applicable candidate conflicts (respecting bound citation!)
        let bound_candidates: Vec<&QuranMatch> =
            candidates.iter().filter(|m| matches_bound(m)).collect();
        let applicable = if !bound_candidates.is_empty() {
            bound_candidates
        } else {
            candidates.iter().collect()
        };
        let all_conflict_harakat = applicable.iter().all(|m| m.harakat_conflict);

        // Deterministic canonical ranking
        candidates.sort_by(|a, b| {
            let a_bound = matches_bound(a);
            let b_bound = matches_bound(b);
            b_bound
                .cmp(&a_bound)
                .then_with(|| a.harakat_conflict.cmp(&b.harakat_conflict))
                .then_with(|| a.is_partial_window.cmp(&b.is_partial_window))
                .then_with(|| a.context_omitted.cmp(&b.context_omitted))
                .then_with(|| (a.end_verse_idx - a.verse_idx).cmp(&(b.end_verse_idx - b.verse_idx)))
                .then_with(|| a.verse_idx.cmp(&b.verse_idx))
                .then_with(|| a.end_verse_idx.cmp(&b.end_verse_idx))
        });

        let best = candidates[0].clone();
        let mut alt_refs = Vec::new();
        for c in candidates.iter().skip(1) {
            let vs = &self.verses[c.verse_idx].verse;
            let ve = &self.verses[c.end_verse_idx].verse;
            let sref = if c.end_verse_idx > c.verse_idx {
                format!("Quran {}:{}-{}", vs.surah, vs.ayah, ve.ayah)
            } else {
                format!("Quran {}:{}", vs.surah, vs.ayah)
            };
            if !alt_refs.contains(&sref) {
                alt_refs.push(sref);
                if alt_refs.len() >= 5 {
                    break;
                }
            }
        }

        Some(ExactQuranResult {
            best,
            all_conflict_harakat,
            alternative_references: alt_refs,
        })
    }

    /// Fuzzy Quran corruption detector (ONLY called when no exact match exists across any corpus).
    /// Requires `>= 4` words to prevent false accusations on short ordinary Arabic phrases.
    pub fn match_fuzzy_arabic_quran(&self, raw_arabic: &str) -> Option<QuranMatch> {
        let mut query_imla = normalize_arabic_imla_tolerant(raw_arabic);
        if query_imla != "بسم الله الرحمن الرحيم" {
            if let Some(rest) = query_imla.strip_prefix("بسم الله الرحمن الرحيم ")
            {
                query_imla = rest.to_string();
            }
        }
        let query_words: Vec<&str> = query_imla.split_whitespace().collect();
        if query_words.len() < 4 {
            return None;
        }

        let mut scores: HashMap<u32, u32> = HashMap::new();
        for &w in &query_words {
            if let Some(postings) = self.ar_word_index.get(w) {
                let weight = if postings.len() < 20 {
                    5
                } else if postings.len() < 120 {
                    3
                } else if postings.len() < 600 {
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
        candidates.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        candidates.truncate(14);

        let mut fuzzy_starts: Vec<usize> = Vec::with_capacity(28);
        for &(vidx, _) in candidates.iter().take(10) {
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
        fuzzy_starts.sort_unstable();

        let mut best: Option<QuranMatch> = None;
        for start_idx in fuzzy_starts {
            let iv = &self.verses[start_idx];
            let canon_words: Vec<&str> = iv.imla_ar.split_whitespace().collect();

            // Single-verse fuzzy alignment
            let (sim, start, end, diffs) = best_word_window_match(&canon_words, &query_words);
            let equal_count = diffs.iter().filter(|d| d.op == DiffOp::Equal).count();
            let is_partial = start > 0 || end < canon_words.len();
            if sim >= 0.72
                && equal_count >= 2
                && is_better_quran_fuzzy(&best, sim, is_partial, 0, start_idx)
            {
                best = Some(QuranMatch {
                    verse_idx: start_idx,
                    end_verse_idx: start_idx,
                    similarity: sim,
                    exact: false,
                    is_partial_window: is_partial,
                    context_omitted: false,
                    harakat_conflict: false,
                    word_diffs: diffs,
                });
            }

            // Consecutive multi-verse fuzzy alignment (up to 6 ayahs, trimmed to overlapped verses!)
            if canon_words.len() < query_words.len() {
                let mut combined_words = canon_words;
                let mut boundaries = vec![(start_idx, 0usize, combined_words.len())];
                let surah = iv.verse.surah;
                for step in 1..=5 {
                    let next_idx = start_idx + step;
                    if next_idx >= self.verses.len() || self.verses[next_idx].verse.surah != surah {
                        break;
                    }
                    let ws = combined_words.len();
                    combined_words.extend(self.verses[next_idx].imla_ar.split_whitespace());
                    boundaries.push((next_idx, ws, combined_words.len()));

                    if combined_words.len() + 2 >= query_words.len() {
                        let (msim, mstart, mend, mdiffs) =
                            best_word_window_match(&combined_words, &query_words);
                        let eq = mdiffs.iter().filter(|d| d.op == DiffOp::Equal).count();
                        if msim >= 0.72 && eq >= 2 {
                            let first_v = boundaries
                                .iter()
                                .find(|&&(_, s, e)| mstart < e && mend > s)
                                .map(|&(vi, _, _)| vi)
                                .unwrap_or(start_idx);
                            let last_v = boundaries
                                .iter()
                                .rev()
                                .find(|&&(_, s, e)| mstart < e && mend > s)
                                .map(|&(vi, _, _)| vi)
                                .unwrap_or(next_idx);
                            let mp = mstart > 0 || mend < combined_words.len();
                            if is_better_quran_fuzzy(&best, msim, mp, last_v - first_v, first_v) {
                                best = Some(QuranMatch {
                                    verse_idx: first_v,
                                    end_verse_idx: last_v,
                                    similarity: msim,
                                    exact: false,
                                    is_partial_window: mp,
                                    context_omitted: false,
                                    harakat_conflict: false,
                                    word_diffs: mdiffs,
                                });
                            }
                        }
                    }
                    if combined_words.len() >= query_words.len() + 4 {
                        break;
                    }
                }
            }
        }

        best
    }

    /// Detects LLM "verse splicing" — when an Arabic span fuses two or more non-consecutive
    /// Quranic verses together (minimum 6 words total, 3 words per side!).
    pub fn detect_spliced_verses(&self, raw_arabic: &str) -> Option<(QuranMatch, QuranMatch)> {
        let mut norm = normalize_arabic_imla_tolerant(raw_arabic);
        if norm != "بسم الله الرحمن الرحيم" {
            if let Some(rest) = norm.strip_prefix("بسم الله الرحمن الرحيم ") {
                norm = rest.to_string();
            }
        }
        let words: Vec<&str> = norm.split_whitespace().collect();
        if words.len() < 6 {
            return None;
        }

        // First verify the span is NOT already a valid single or consecutive multi-verse quote
        if self.find_exact_quran_matches(raw_arabic, None).is_some() {
            return None;
        }
        if let Some(whole) = self.match_fuzzy_arabic_quran(raw_arabic) {
            if whole.similarity >= 0.80 {
                return None;
            }
        }

        // Test split points cleanly (all splits for <= 24 words; sampled + boundary splits for longer)
        let mut split_points: Vec<usize> = if words.len() <= 24 {
            (3..=(words.len() - 3)).collect()
        } else {
            let mut sp = vec![
                3,
                4,
                5,
                words.len() / 4,
                words.len() / 3,
                words.len() / 2,
                (words.len() * 2) / 3,
                (words.len() * 3) / 4,
                words.len() - 5,
                words.len() - 4,
                words.len() - 3,
            ];
            sp.sort_unstable();
            sp.dedup();
            sp
        };
        split_points.retain(|&s| s >= 3 && words.len() - s >= 3);

        for split in split_points {
            let first_half = words[..split].join(" ");
            let second_half = words[split..].join(" ");

            let m1 = self
                .find_exact_quran_matches(&first_half, None)
                .map(|r| r.best)
                .or_else(|| self.match_fuzzy_arabic_quran(&first_half));
            let m2 = self
                .find_exact_quran_matches(&second_half, None)
                .map(|r| r.best)
                .or_else(|| self.match_fuzzy_arabic_quran(&second_half));

            let (Some(m1), Some(m2)) = (m1, m2) else {
                continue;
            };

            if m1.verse_idx != m2.verse_idx && m1.similarity >= 0.80 && m2.similarity >= 0.80 {
                let v1 = &self.verses[m1.end_verse_idx].verse;
                let v2 = &self.verses[m2.verse_idx].verse;
                let consecutive = v1.surah == v2.surah && v2.ayah == v1.ayah + 1;
                if !consecutive {
                    return Some((m1, m2));
                }
            }
        }

        // Also catch 3+ verse hallucination salads by comparing opening 4 words vs closing 5 words
        if words.len() >= 11 {
            let head = words[..4].join(" ");
            let tail = words[words.len().saturating_sub(5)..].join(" ");
            let m1 = self
                .find_exact_quran_matches(&head, None)
                .map(|r| r.best)
                .or_else(|| self.match_fuzzy_arabic_quran(&head));
            let m2 = self
                .find_exact_quran_matches(&tail, None)
                .map(|r| r.best)
                .or_else(|| self.match_fuzzy_arabic_quran(&tail));
            if let (Some(m1), Some(m2)) = (m1, m2) {
                let v1 = &self.verses[m1.end_verse_idx].verse;
                let v2 = &self.verses[m2.verse_idx].verse;
                let nearby_consecutive =
                    v1.surah == v2.surah && v2.ayah >= v1.ayah && v2.ayah <= v1.ayah + 9;
                if m1.similarity >= 0.85 && m2.similarity >= 0.85 && !nearby_consecutive {
                    return Some((m1, m2));
                }
            }
        }
        None
    }

    /// Exact-first match against curated Prophetic Ma'thur Duas (deterministic, never truncated).
    pub fn find_exact_arabic_dua(&self, raw_arabic: &str) -> Option<DuaMatch> {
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
            if cwords == qwords {
                return Some(DuaMatch {
                    dua_idx: idx,
                    similarity: 1.0,
                    exact: true,
                    is_partial_window: false,
                    context_omitted: false,
                    via_phonetic: false,
                    word_diffs: Vec::new(),
                });
            }
            if cwords.len() > qwords.len() {
                if let Some(pos) = cwords
                    .windows(qwords.len())
                    .position(|w| w == qwords.as_slice())
                {
                    let ctx_om = is_context_omitted(&cwords, pos, qwords.len());
                    if best.is_none() {
                        best = Some(DuaMatch {
                            dua_idx: idx,
                            similarity: 1.0,
                            exact: true,
                            is_partial_window: true,
                            context_omitted: ctx_om,
                            via_phonetic: false,
                            word_diffs: Vec::new(),
                        });
                    }
                }
            }
        }
        best
    }

    /// Fuzzy match against curated Prophetic Ma'thur Duas (ONLY for detecting textual alterations;
    /// NEVER produces `Verified`, always emits `DUA-CORRUPT` Warning with complete `word_diffs`).
    pub fn match_fuzzy_arabic_dua(&self, raw_arabic: &str) -> Option<DuaMatch> {
        let query_imla = normalize_arabic_imla_tolerant(raw_arabic);
        let qwords: Vec<&str> = query_imla.split_whitespace().collect();
        if qwords.len() < 4 {
            return None;
        }

        let mut best: Option<DuaMatch> = None;
        for (idx, d) in self.duas.iter().enumerate() {
            if d.dua.kind != "prophetic" {
                continue;
            }
            let cwords: Vec<&str> = d.imla_ar.split_whitespace().collect();
            let (sim, start, end, diffs) = best_word_window_match(&cwords, &qwords);
            let eq = diffs.iter().filter(|x| x.op == DiffOp::Equal).count();
            let has_diff = diffs.iter().any(|x| x.op != DiffOp::Equal);
            if (0.75..0.999).contains(&sim)
                && eq >= 2
                && has_diff
                && best.as_ref().is_none_or(|b| sim > b.similarity)
            {
                best = Some(DuaMatch {
                    dua_idx: idx,
                    similarity: sim,
                    exact: false,
                    is_partial_window: start > 0 || end < cwords.len(),
                    context_omitted: false,
                    via_phonetic: false,
                    word_diffs: diffs,
                });
            }
        }
        best
    }

    /// Exact-first deterministic search across all 14,982 lossless Bukhari, Muslim, and Nawawi 40 matns.
    /// Rejects pure narrator-chain (isnad) / blessing snippets and detects omitted preceding negation.
    pub fn find_exact_arabic_hadith(
        &self,
        raw_arabic: &str,
        bound_hadith: Option<(&str, &str)>,
    ) -> Option<HadithMatch> {
        self.find_exact_arabic_hadith_with_scheme(
            raw_arabic,
            bound_hadith.map(|(c, n)| (c, n, None)),
        )
    }

    pub fn find_exact_arabic_hadith_with_scheme(
        &self,
        raw_arabic: &str,
        bound_hadith: Option<(&str, &str, Option<HadithNumberScheme>)>,
    ) -> Option<HadithMatch> {
        let norm = normalize_arabic(raw_arabic);
        let qwords: Vec<&str> = norm.split_whitespace().collect();
        if qwords.len() < 3 || looks_like_pure_isnad_or_blessing(&qwords) {
            return None;
        }

        // Exact intersection over indexed distinctive tokens (ZERO truncation before exact check!)
        let mut posting_lists: Vec<&Vec<u32>> = Vec::new();
        for &w in &qwords {
            if w.chars().count() >= 3 && !is_arabic_stop_word(w) {
                let Some(postings) = self.hadith_word_index.get(w) else {
                    return None; // A distinctive query word does not occur in any embedded hadith!
                };
                posting_lists.push(postings);
            }
        }
        if posting_lists.is_empty() {
            return None;
        }
        posting_lists.sort_by_key(|p| p.len());

        // Intersect sorted posting lists starting from the smallest
        let mut candidates: Vec<u32> = posting_lists[0].clone();
        for plist in posting_lists.iter().skip(1) {
            candidates = intersect_sorted(&candidates, plist);
            if candidates.is_empty() {
                return None;
            }
        }

        let mut matches: Vec<(usize, bool, bool)> = Vec::new(); // (hidx, is_partial, context_omitted)
        let wa_first = if qwords.len() >= 4 && !qwords[0].starts_with('و') {
            Some(format!("و{}", qwords[0]))
        } else {
            None
        };
        for hidx_u32 in candidates {
            let hidx = hidx_u32 as usize;
            let hnorm = normalize_arabic(&self.hadiths[hidx].text_ar);
            let hwords: Vec<&str> = hnorm.split_whitespace().collect();
            if hwords.len() < qwords.len() {
                continue;
            }
            let found_pos = hwords.windows(qwords.len()).position(|w| {
                if w == qwords.as_slice() {
                    return true;
                }
                if let Some(ref wf) = wa_first {
                    w[0] == wf.as_str() && w[1..] == qwords[1..]
                } else {
                    false
                }
            });
            if let Some(pos) = found_pos {
                let is_partial = qwords.len() < hwords.len();
                let ctx_om = is_partial && is_context_omitted(&hwords, pos, qwords.len());
                matches.push((hidx, is_partial, ctx_om));
            }
        }
        if matches.is_empty() {
            return None;
        }

        let matches_bound = |hidx: usize| -> bool {
            let Some((bcoll, bnum, bscheme)) = bound_hadith else {
                return false;
            };
            let h = &self.hadiths[hidx];
            if h.collection != bcoll {
                return false;
            }
            let exact_ar_exists = self
                .hadith_arabic_lookup
                .get(&(bcoll.to_string(), bnum.trim().to_string()))
                .is_some_and(|ids| {
                    ids.iter()
                        .any(|&i| self.hadiths[i].arabic_number == bnum.trim())
                });
            hadith_matches_scheme_number(h, bnum, bscheme, exact_ar_exists)
        };

        // Deterministic ranking: bound citation > no omitted context > collection priority > hidx
        matches.sort_by(|a, b| {
            matches_bound(b.0)
                .cmp(&matches_bound(a.0))
                .then_with(|| a.2.cmp(&b.2))
                .then_with(|| {
                    collection_priority(&self.hadiths[a.0].collection)
                        .cmp(&collection_priority(&self.hadiths[b.0].collection))
                })
                .then_with(|| a.0.cmp(&b.0))
        });

        let (best_idx, is_partial, ctx_om) = matches[0];
        let all_matched_indices: Vec<usize> = matches.iter().map(|&(i, _, _)| i).collect();

        let mut alt_refs = Vec::new();
        let best_ref_key = format!(
            "{}:{}",
            self.hadiths[best_idx].collection,
            self.hadiths[best_idx].display_number()
        );
        for &(hidx, _, _) in matches.iter().skip(1) {
            let h = &self.hadiths[hidx];
            let key = format!("{}:{}", h.collection, h.display_number());
            if key == best_ref_key {
                continue;
            }
            let label = format!(
                "{} #{}",
                collection_label_en(&h.collection),
                h.display_number()
            );
            if !alt_refs.contains(&label) {
                alt_refs.push(label);
                if alt_refs.len() >= 5 {
                    break;
                }
            }
        }

        Some(HadithMatch {
            hadith_idx: best_idx,
            similarity: 1.0,
            exact: true,
            is_partial_window: is_partial,
            context_omitted: ctx_om,
            word_diffs: Vec::new(),
            alternative_references: alt_refs,
            all_matched_indices,
        })
    }

    /// Fuzzy Sahih Hadith alteration detector (ONLY when no exact match exists).
    /// Requires `>= 4` words, skips pure isnads, and NEVER produces `Verified` — emits `HAD-CORRUPT`.
    pub fn match_fuzzy_arabic_hadith(&self, raw_arabic: &str) -> Option<HadithMatch> {
        let norm = normalize_arabic(raw_arabic);
        let qwords: Vec<&str> = norm.split_whitespace().collect();
        if qwords.len() < 4 || looks_like_pure_isnad_or_blessing(&qwords) {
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
        candidates.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        candidates.truncate(24);

        let mut best: Option<HadithMatch> = None;
        for (hidx_u32, _) in candidates {
            let hidx = hidx_u32 as usize;
            let h = &self.hadiths[hidx];
            let hnorm = normalize_arabic(&h.text_ar);
            let hwords: Vec<&str> = hnorm.split_whitespace().collect();
            let (sim, start, end, diffs) = best_word_window_match(&hwords, &qwords);
            let eq_distinct = diffs
                .iter()
                .filter(|d| {
                    d.op == DiffOp::Equal
                        && d.expected
                            .as_deref()
                            .is_some_and(|w| w.chars().count() >= 3 && !is_arabic_stop_word(w))
                })
                .count();
            let has_diff = diffs.iter().any(|d| d.op != DiffOp::Equal);
            if (0.75..0.999).contains(&sim) && eq_distinct >= 2 && has_diff {
                let replace = match &best {
                    None => true,
                    Some(b) => {
                        let cmp = sim.total_cmp(&b.similarity);
                        cmp.is_gt()
                            || (cmp.is_eq()
                                && (collection_priority(&h.collection), hidx)
                                    < (
                                        collection_priority(&self.hadiths[b.hadith_idx].collection),
                                        b.hadith_idx,
                                    ))
                    }
                };
                if replace {
                    best = Some(HadithMatch {
                        hadith_idx: hidx,
                        similarity: sim,
                        exact: false,
                        is_partial_window: start > 0 || end < hwords.len(),
                        context_omitted: false,
                        word_diffs: diffs,
                        alternative_references: Vec::new(),
                        all_matched_indices: vec![hidx],
                    });
                }
            }
        }
        best
    }

    /// Cross-lingual phonetic matching against curated Ma'thur Duas.
    /// Deliberately excludes `titles` (like "Ayatul Kursi") so asking about a dua title never
    /// fires as a quotation match. Always marked `via_phonetic: true` (suggested match only).
    pub fn match_latin_phonetic_dua(&self, latin_text: &str) -> Option<DuaMatch> {
        let norm_lat = normalize_latin(latin_text);
        if norm_lat.len() < 10 {
            return None;
        }
        let query_skel = latin_to_skeleton(latin_text);

        let mut best: Option<DuaMatch> = None;

        for (idx, d) in self.duas.iter().enumerate() {
            // 1. Direct normalized transliteration phrase match (checked BEFORE skeleton length gate
            //    so short crisp duas like "rabbi zidni ilma" match cleanly!)
            for nt in &d.norm_translit {
                if nt.len() >= 10
                    && (norm_lat.contains(nt.as_str()) || nt.contains(norm_lat.as_str()))
                {
                    let ratio = (nt.len().min(norm_lat.len()) as f32)
                        / (nt.len().max(norm_lat.len()) as f32);
                    // Avoid tiny fragment matching huge dua accidentally
                    if norm_lat.len() < 12 && ratio < 0.70 {
                        continue;
                    }
                    let score = (0.88 + 0.12 * ratio).min(1.0);
                    if best.as_ref().is_none_or(|b| score > b.similarity) {
                        best = Some(DuaMatch {
                            dua_idx: idx,
                            similarity: score,
                            exact: false,
                            is_partial_window: false,
                            context_omitted: false,
                            via_phonetic: true,
                            word_diffs: Vec::new(),
                        });
                    }
                }
            }

            if query_skel.len() < 6 {
                continue;
            }

            // 2. Phonetic consonantal skeleton alignment directly against canonical ARABIC text
            let sim_ar = phonetic_similarity(&query_skel, &d.skeleton_ar)
                .max(phonetic_substring_similarity(&query_skel, &d.skeleton_ar));
            let length_ok = query_skel.len() >= 11 || (query_skel.len() * 2 >= d.skeleton_ar.len());
            if length_ok && sim_ar >= 0.78 && best.as_ref().is_none_or(|b| sim_ar > b.similarity) {
                best = Some(DuaMatch {
                    dua_idx: idx,
                    similarity: sim_ar,
                    exact: false,
                    is_partial_window: false,
                    context_omitted: false,
                    via_phonetic: true,
                    word_diffs: Vec::new(),
                });
            }

            // 3. Phonetic skeleton alignment against curated transliterations
            for ts in &d.translit_skeletons {
                if ts.len() < 6 {
                    continue;
                }
                let sim_t = phonetic_similarity(&query_skel, ts).max(if query_skel.len() >= 12 {
                    phonetic_substring_similarity(&query_skel, ts)
                } else {
                    0.0
                });
                let thresh = if query_skel.len() < 8 { 0.88 } else { 0.80 };
                if sim_t >= thresh && best.as_ref().is_none_or(|b| sim_t > b.similarity) {
                    best = Some(DuaMatch {
                        dua_idx: idx,
                        similarity: sim_t,
                        exact: false,
                        is_partial_window: false,
                        context_omitted: false,
                        via_phonetic: true,
                        word_diffs: Vec::new(),
                    });
                }
            }
        }

        best
    }

    /// Cross-lingual phonetic search over ALL 6,236 Quran verses via 3-gram phonetic index
    /// (plus high-precision short-verse matching for iconic short verses like 112:1, 112:2).
    pub fn match_latin_phonetic_quran(&self, latin_text: &str) -> Option<QuranMatch> {
        let query_skel = latin_to_skeleton(latin_text);
        if query_skel.len() < 5 {
            return None;
        }

        // Short-verse full match path (e.g. "Kul huvallahu ehad", "Allahu samed", "Kulhuvallahuehad")
        if query_skel.len() < 12 {
            let word_count = latin_text.split_whitespace().count();
            let min_sim = if query_skel.len() == 5 {
                if word_count < 2 {
                    return None;
                }
                0.92
            } else if word_count == 1 {
                if query_skel.len() < 7 {
                    return None;
                }
                0.92
            } else {
                0.88
            };

            let mut best: Option<QuranMatch> = None;
            for &vidx in &self.short_quran_indices {
                let iv = &self.verses[vidx];
                let sim = phonetic_similarity(&query_skel, &iv.skeleton);
                if sim >= min_sim && best.as_ref().is_none_or(|b| sim > b.similarity) {
                    best = Some(QuranMatch {
                        verse_idx: vidx,
                        end_verse_idx: vidx,
                        similarity: sim,
                        exact: false,
                        is_partial_window: false,
                        context_omitted: false,
                        harakat_conflict: false,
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
                    continue;
                }
                for &vidx in postings {
                    *scores.entry(vidx).or_insert(0) += 1;
                }
            }
        }

        let mut candidates: Vec<(u32, u32)> = scores.into_iter().collect();
        candidates.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        candidates.truncate(10);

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
                    context_omitted: false,
                    harakat_conflict: false,
                    word_diffs: Vec::new(),
                });
            }
        }
        best
    }
}

pub fn hadith_matches_number(h: &SahihHadith, query_num: &str) -> bool {
    let q = query_num.trim();
    if h.hadith_number == q || h.arabic_number == q {
        return true;
    }
    if let Some((stem, _)) = h.arabic_number.split_once('.') {
        if stem == q {
            return true;
        }
    }
    false
}

/// Scheme-aware hadith citation matcher shared across citation verification and V2 references.
/// When an explicit numbering scheme (`Sequential` vs `Arabic`) is given, never silently cross schemes;
/// and when an explicit `Arabic` integer matches an exact integer record (e.g. Muslim `48`), never
/// match its fractional sub-variants (`48.02`, `48.03`).
pub fn hadith_matches_scheme_number(
    h: &SahihHadith,
    query_num: &str,
    scheme: Option<HadithNumberScheme>,
    exact_arabic_exists: bool,
) -> bool {
    let q = query_num.trim();
    match scheme {
        Some(HadithNumberScheme::Sequential) => h.hadith_number == q,
        Some(HadithNumberScheme::Arabic) => {
            if h.arabic_number.is_empty() {
                return false;
            }
            if h.arabic_number == q {
                return true;
            }
            if !exact_arabic_exists && !q.contains('.') {
                if let Some((stem, _)) = h.arabic_number.split_once('.') {
                    return stem == q;
                }
            }
            false
        }
        None | Some(HadithNumberScheme::Default) => hadith_matches_number(h, q),
    }
}

pub fn collection_label_en(coll_id: &str) -> &str {
    match coll_id {
        "bukhari" => "Sahih al-Bukhari",
        "muslim" => "Sahih Muslim",
        "nawawi40" => "Forty Hadith of al-Nawawi",
        other => other,
    }
}

pub fn collection_label_tr(coll_id: &str) -> &str {
    match coll_id {
        "bukhari" => "Sahih-i Buhârî",
        "muslim" => "Sahih-i Müslim",
        "nawawi40" => "İmam Nevevî Kırk Hadis",
        other => other,
    }
}

fn collection_priority(coll_id: &str) -> u8 {
    match coll_id {
        "bukhari" => 0,
        "muslim" => 1,
        "nawawi40" => 2,
        _ => 3,
    }
}

fn join_verse_ar(verses: &[IndexedVerse], start: usize, end: usize) -> String {
    (start..=end)
        .map(|i| verses[i].verse.text_ar.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_better_quran_fuzzy(
    current: &Option<QuranMatch>,
    sim: f32,
    is_partial: bool,
    span_len: usize,
    verse_idx: usize,
) -> bool {
    match current {
        None => true,
        Some(b) => {
            let cmp = sim.total_cmp(&b.similarity);
            if cmp.is_gt() {
                true
            } else if cmp.is_lt() {
                false
            } else {
                (is_partial, span_len, verse_idx)
                    < (
                        b.is_partial_window,
                        b.end_verse_idx - b.verse_idx,
                        b.verse_idx,
                    )
            }
        }
    }
}

/// Checks if an exact excerpt omits an immediately preceding negation or a trailing qualifying
/// condition on a short prohibition/woe clause (e.g. `لا تقربوا الصلاة` omitting `وأنتم سكارى`).
/// Deliberately excludes `ما` (which is frequently relative, e.g. `هذا ما وعد الرحمن` 36:52).
fn is_context_omitted(full_words: &[&str], pos: usize, qlen: usize) -> bool {
    if pos > 0 {
        let prev = full_words[pos - 1];
        if matches!(
            prev,
            "لا" | "لم"
                | "لن"
                | "ليس"
                | "ليست"
                | "غير"
                | "فلا"
                | "ولا"
                | "ولم"
                | "ولن"
                | "فلم"
                | "فلن"
                | "بلا"
        ) {
            return true;
        }
    }
    if qlen <= 5 && pos + qlen < full_words.len() {
        let first = full_words[pos];
        let next_after = full_words[pos + qlen];
        if matches!(first, "لا" | "فلا" | "ولا" | "ويل" | "فويل")
            && matches!(next_after, "وانتم" | "الذين" | "الا" | "حتي" | "اذا")
        {
            return true;
        }
    }
    false
}

/// Rejects pure narrator chains (isnad), companion names, and standalone blessings so common
/// chains like `حدثنا عبد الله بن يوسف` (occurring in 347 Bukhari records) never trigger `HAD-VERIFIED`.
fn looks_like_pure_isnad_or_blessing(qwords: &[&str]) -> bool {
    let mut non_isnad_content = 0usize;
    for &w in qwords {
        if w.chars().count() < 3 || is_isnad_or_blessing_token(w) {
            continue;
        }
        non_isnad_content += 1;
    }
    if non_isnad_content < 2 {
        return true;
    }
    let starts_with_isnad = matches!(
        qwords.first().copied(),
        Some(
            "حدثنا"
                | "حدثني"
                | "وحدثنا"
                | "وحدثني"
                | "اخبرنا"
                | "اخبرني"
                | "انبانا"
                | "عن"
        )
    );
    starts_with_isnad && qwords.len() <= 7 && non_isnad_content < 3
}

#[inline]
fn is_isnad_or_blessing_token(w: &str) -> bool {
    is_arabic_stop_word(w)
        || matches!(
            w,
            "حدثني"
                | "وحدثنا"
                | "وحدثني"
                | "اخبرني"
                | "انبانا"
                | "ابن"
                | "ابي"
                | "ابو"
                | "عبد"
                | "يوسف"
                | "محمد"
                | "احمد"
                | "مالك"
                | "نافع"
                | "عمر"
                | "علي"
                | "عائشه"
                | "هريره"
                | "انس"
                | "سفيان"
                | "شعبه"
                | "الزهري"
                | "يحيي"
                | "سعيد"
                | "اسماعيل"
                | "ابراهيم"
                | "موسي"
                | "سليمان"
                | "الحسن"
                | "مسلم"
                | "البخاري"
                | "عنهم"
                | "عنهما"
                | "السلام"
                | "ورحمه"
                | "وبركاته"
                | "عليكم"
        )
}

fn intersect_sorted(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(a.len().min(b.len()));
    let (mut i, mut j) = (0usize, 0usize);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                out.push(a[i]);
                i += 1;
                j += 1;
            }
        }
    }
    out
}

/// Lossless single-pass TSV unescaper matching `scripts/build_compact_data.py::escape_tsv`.
pub fn unescape_tsv(s: &str) -> String {
    if !s.contains('\\') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('\\') => out.push('\\'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('n') => out.push('\n'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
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
