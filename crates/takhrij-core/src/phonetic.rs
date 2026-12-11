//! Cross-Lingual Phonetic Consonantal Skeleton Aligner
//!
//! Maps both Arabic script AND messy Turkish / English / Indonesian Latin
//! transliterations (e.g., "Rabbena atina fiddünya", "Hasbinallah ve nimel vekil",
//! "Allahumma anta rabbi la ilaha illa anta") into the SAME compact ASCII
//! phonetic skeleton so deterministic edit-distance alignment works across scripts
//! without any neural model weights.

use crate::normalize::{is_arabic_ignorable, normalize_latin};

/// Maps normalized/raw Arabic script into a compact phonetic consonantal skeleton.
///
/// Key cross-lingual design choices:
/// - `ث / س / ص` -> `s` (Turkish writes all three as `s`; English `th` maps to `s`)
/// - `ش` -> `S` (Turkish `ş`, English `sh` -> `S`)
/// - `ذ / ز / ظ / ض` -> `z` (weighted DP gives low substitution penalty `d <-> z` for `ض/ذ`)
/// - `ج` -> `j` (Turkish `c`, English `j` -> `j`)
/// - `ح / ه / خ` -> `h` (Turkish writes all three as `h`; English `kh` -> `h`)
/// - `ق / ك` -> `k` (Turkish writes both as `k`; English `q/k` -> `k`)
/// - `ت / ط` -> `t` (`ة` mapped to `t` with low deletion penalty in weighted DP)
/// - `و` -> `w` (Turkish `v`, English `w` -> `w`; dropped when acting purely as a long vowel inside a word? Kept selectively.)
/// - `ع / ا / ء / ى` -> omitted (Turkish drops `ع` and vowel length markers)
/// - Definite article `ال` before sun letters (`ت ث د ذ ر ز س ش ص ض ط ظ ل ن`) assimilates its `ل` cleanly!
/// - Consecutive identical skeleton symbols are collapsed (absorbs shaddah & assimilation).
pub fn arabic_to_skeleton(input: &str) -> String {
    let mut out = String::with_capacity(input.len() / 2);

    for raw_word in input.split_whitespace() {
        let chars: Vec<char> = raw_word
            .chars()
            .filter(|&c| !is_arabic_ignorable(c))
            .collect();
        if chars.is_empty() {
            continue;
        }

        // Handle special word "الله" / "اللهم" / "لله" / "بالله" / "تالله" / "والله"
        let word_str: String = chars
            .iter()
            .map(|&c| match c {
                'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
                'ى' | 'ی' | 'ئ' => 'ي',
                'ة' | 'ہ' => 'ة',
                'ک' => 'ك',
                other => other,
            })
            .collect();

        if word_str == "الله" {
            push_collapsed(&mut out, 'l');
            push_collapsed(&mut out, 'h');
            continue;
        }
        if word_str == "اللهم" {
            push_collapsed(&mut out, 'l');
            push_collapsed(&mut out, 'h');
            push_collapsed(&mut out, 'm');
            continue;
        }
        if word_str == "لله" {
            push_collapsed(&mut out, 'l');
            push_collapsed(&mut out, 'h');
            continue;
        }
        if word_str == "بالله" {
            push_collapsed(&mut out, 'b');
            push_collapsed(&mut out, 'l');
            push_collapsed(&mut out, 'h');
            continue;
        }
        if word_str == "والله" {
            push_collapsed(&mut out, 'w');
            push_collapsed(&mut out, 'l');
            push_collapsed(&mut out, 'h');
            continue;
        }

        let norm_chars: Vec<char> = word_str.chars().collect();
        let len = norm_chars.len();
        let mut i = 0;

        while i < len {
            let c = norm_chars[i];

            // Skip definite article "ال" when followed by a sun letter (shamsiyya assimilation)
            // e.g. الدنيا -> دنيا, النار -> نار, الرحمن -> رحمن, الصراط -> صراط
            if i == 0
                && len >= 3
                && c == 'ا'
                && norm_chars[1] == 'ل'
                && is_sun_letter(norm_chars[2])
            {
                i = 2;
                continue;
            }
            // Attached preposition + al + sun letter (بالنار، للناس، والضحى، فالصالحات)
            if i == 1
                && len >= 4
                && matches!(norm_chars[0], 'ب' | 'و' | 'ف' | 'ك' | 'ل')
                && c == 'ا'
                && norm_chars[2] == 'ل'
                && is_sun_letter(norm_chars[3])
            {
                i = 3;
                continue;
            }
            // لل + sun letter (للناس -> ل + ناس)
            if i == 0
                && len >= 3
                && c == 'ل'
                && norm_chars[1] == 'ل'
                && is_sun_letter(norm_chars[2])
            {
                push_collapsed(&mut out, 'l');
                i = 2;
                continue;
            }

            // Distinguish consonantal و/ي from long vowels (medial/final mater lectionis):
            // Keep و when standalone ("و"), word-initial ("وقنا", "وهو"), or adjacent to alef.
            // Drop medial/final و/ي when acting as long vowels u/i (e.g. قلوب, عظيم, رسول, دنيا).
            let mapped = match c {
                'ب' => Some('b'),
                'ت' | 'ط' => Some('t'),
                'ة' => None, // Pause/construct varies widely in transliteration; omitting stabilizes alignment
                'ث' | 'س' | 'ص' => Some('s'),
                'ش' => Some('S'),
                'ج' => Some('j'),
                'ح' | 'ه' | 'خ' => Some('h'),
                'د' => Some('d'),
                'ذ' | 'ز' | 'ظ' | 'ض' => Some('z'),
                'ر' => Some('r'),
                'غ' => Some('g'),
                'ف' => Some('f'),
                'ق' | 'ك' => Some('k'),
                'ل' => Some('l'),
                'م' => Some('m'),
                'ن' => Some('n'),
                'و' | 'ؤ' => {
                    // Consonantal waw: standalone, word-initial, or followed by a long alef/final-like vowel
                    if len == 1 || i == 0 || (i + 1 < len && norm_chars[i + 1] == 'ا') {
                        Some('w')
                    } else {
                        None
                    }
                }
                'ي' => {
                    // Consonantal ya: word-initial (يا، يغفر، يوم) or before alef (الدنيا، إياك)
                    if i == 0 || (i + 1 < len && norm_chars[i + 1] == 'ا') {
                        Some('y')
                    } else {
                        None
                    }
                }
                // Vowel carriers & pharyngeals omitted in Turkish transliteration
                'ا' | 'ع' | 'ء' => None,
                _ => None,
            };

            if let Some(sym) = mapped {
                push_collapsed(&mut out, sym);
            }
            i += 1;
        }
    }

    out
}

#[inline]
fn is_sun_letter(c: char) -> bool {
    matches!(
        c,
        'ت' | 'ث' | 'د' | 'ذ' | 'ر' | 'ز' | 'س' | 'ش' | 'ص' | 'ض' | 'ط' | 'ظ' | 'ل' | 'ن'
    )
}

/// Maps Turkish, English, or Indonesian Latin transliterations of Arabic into
/// the exact same phonetic consonantal skeleton produced by `arabic_to_skeleton`.
pub fn latin_to_skeleton(input: &str) -> String {
    let folded = normalize_latin(input);
    let mut out = String::with_capacity(folded.len() / 2);

    // Pre-pass: keep originalTurkish `ş` / `ğ` / `ç` distinction before full ASCII fold!
    // We re-scan `input` directly with Turkish-aware rules so `ş` -> `S` is NEVER lost!
    let mut chars_buf: Vec<char> = Vec::with_capacity(input.len());
    for c in input.chars() {
        match c {
            'Ş' | 'ş' | 'š' | 'Š' => chars_buf.push('Ş'),
            'Ğ' | 'ğ' => chars_buf.push('Ğ'),
            'Ç' | 'ç' => chars_buf.push('Ç'),
            'İ' | 'I' | 'ı' | 'î' | 'Î' | 'í' => chars_buf.push('i'),
            'Ü' | 'ü' | 'û' | 'Û' | 'ú' => chars_buf.push('u'),
            'Ö' | 'ö' | 'ô' | 'Ô' | 'ó' => chars_buf.push('o'),
            'Â' | 'â' | 'á' | 'ā' => chars_buf.push('a'),
            'ê' | 'Ê' | 'é' => chars_buf.push('e'),
            'ḥ' | 'Ḥ' => chars_buf.push('h'),
            'ṣ' | 'Ṣ' => chars_buf.push('s'),
            'ḍ' | 'Ḍ' => chars_buf.push('z'),
            'ṭ' | 'Ṭ' => chars_buf.push('t'),
            'ẓ' | 'Ẓ' => chars_buf.push('z'),
            'a'..='z' => chars_buf.push(c),
            'A'..='Z' => chars_buf.push(c.to_ascii_lowercase()),
            '\'' | '’' | '‘' | '`' | 'ʿ' | 'ʾ' => {} // elide glottal apostrophes
            _ => chars_buf.push(' '),
        }
    }

    let cleaned: String = chars_buf.into_iter().collect();

    for word in cleaned.split_whitespace() {
        // Common Turkish/English assimilation prefixes: "fiddunya" -> "fi" + "dunya", "ves" / "vet" / "vez"
        let bytes: Vec<char> = word.chars().collect();
        let len = bytes.len();
        let mut i = 0;

        // Handle Turkish/English common feminine ending -ten/-tun/-tin (haseneten, rahmeten, sinetun)
        // where Arabic ta marbuta is dropped in skeleton
        let effective_len = if len >= 6
            && (word.ends_with("eten")
                || word.ends_with("atan")
                || word.ends_with("etun")
                || word.ends_with("atun")
                || word.ends_with("etin")
                || word.ends_with("atin"))
        {
            len - 3 // drop -ten/-tan/-tun
        } else if len >= 6 && (word.ends_with("eti") || word.ends_with("ati")) {
            len - 2 // drop -ti (ahireti -> ahire)
        } else {
            len
        };

        while i < effective_len {
            let c = bytes[i];
            let next = bytes.get(i + 1).copied();

            // Strip standalone/prefix Arabic definite article "al"/"el" before sun-like consonant
            if i == 0
                && effective_len >= 4
                && matches!(c, 'a' | 'e')
                && next == Some('l')
                && matches!(
                    bytes.get(i + 2),
                    Some('t' | 's' | 'Ş' | 'd' | 'z' | 'r' | 'n' | 'l')
                )
            {
                // Keep 'l' for "allah" / "allahumme"
                if word.starts_with("allah") {
                    i += 1;
                    continue;
                }
                i += 2;
                continue;
            }

            // Digraphs first!
            match (c, next) {
                ('s', Some('h')) => {
                    push_collapsed(&mut out, 'S');
                    i += 2;
                    continue;
                }
                ('k', Some('h')) | ('c', Some('h')) => {
                    push_collapsed(&mut out, 'h');
                    i += 2;
                    continue;
                }
                ('g', Some('h')) => {
                    push_collapsed(&mut out, 'g');
                    i += 2;
                    continue;
                }
                ('t', Some('h')) => {
                    push_collapsed(&mut out, 's');
                    i += 2;
                    continue;
                }
                ('d', Some('h')) | ('z', Some('h')) => {
                    push_collapsed(&mut out, 'z');
                    i += 2;
                    continue;
                }
                ('d', Some('j')) => {
                    push_collapsed(&mut out, 'j');
                    i += 2;
                    continue;
                }
                _ => {}
            }

            let sym = match c {
                'b' | 'p' => Some('b'),
                't' => Some('t'),
                's' => Some('s'),
                'Ş' => Some('S'),
                'c' | 'j' | 'Ç' => Some('j'),
                'h' => Some('h'),
                'd' => Some('d'),
                'z' => Some('z'),
                'r' => Some('r'),
                'g' | 'Ğ' => Some('g'),
                'f' => Some('f'),
                'q' | 'k' => Some('k'),
                'l' => Some('l'),
                'm' => Some('m'),
                'n' => Some('n'),
                'w' | 'v' => {
                    // Consonantal w/v (ve, wa, vekil, wakil, tevekkeltu, nevm -> keep initial or standalone)
                    if effective_len <= 3 || i == 0 || matches!(next, Some('a' | 'e' | 'i' | 'u')) {
                        Some('w')
                    } else {
                        None
                    }
                }
                'y' => {
                    // Keep y at start of word (ya, yedurru, yessir) or before a/e (dunya, ahyana, iyyake)
                    if i == 0 || matches!(next, Some('a' | 'e' | 'u')) {
                        Some('y')
                    } else {
                        None
                    }
                }
                // Vowels omitted in consonantal skeleton
                'a' | 'e' | 'i' | 'o' | 'u' => None,
                _ => None,
            };

            if let Some(s) = sym {
                push_collapsed(&mut out, s);
            }
            i += 1;
        }
    }

    out
}

#[inline]
fn push_collapsed(buf: &mut String, sym: char) {
    if buf.as_bytes().last().copied() != Some(sym as u8) {
        buf.push(sym);
    }
}

/// Weighted Levenshtein similarity in `[0.0, 1.0]` tailored for Arabic/Latin phonetic skeletons.
///
/// Accounts for systematic Turkish/English transliteration divergences:
/// - `d <-> z` (Arabic `ض / ذ` rendered as `d` in some words, `z` in others): cost 0.25
/// - `h <-> k` (Arabic `خ` occasionally `k` or `h`): cost 0.35
/// - `g <-> k` (Arabic `غ / ق` confusion): cost 0.35
/// - `t <-> d` (Arabic `ط / ض` confusion): cost 0.35
/// - `w <-> b` or `y` glide insertion/deletion: cost 0.45
/// - `t` or `n` insertion/deletion (ta marbuta / tanween endings): cost 0.45
pub fn phonetic_similarity(a: &str, b: &str) -> f32 {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let m = ab.len();
    let n = bb.len();
    if m == 0 || n == 0 {
        return 0.0;
    }
    if ab == bb {
        return 1.0;
    }

    // Fast length-ratio bound
    let max_len = m.max(n) as f32;
    let min_len = m.min(n) as f32;
    if min_len / max_len < 0.45 {
        return 0.0;
    }

    let mut prev = vec![0.0f32; n + 1];
    let mut curr = vec![0.0f32; n + 1];

    for j in 1..=n {
        prev[j] = prev[j - 1] + indel_cost(bb[j - 1]);
    }

    for i in 1..=m {
        curr[0] = prev[0] + indel_cost(ab[i - 1]);
        let ca = ab[i - 1];
        for j in 1..=n {
            let cb = bb[j - 1];
            let sub = prev[j - 1] + subst_cost(ca, cb);
            let del = prev[j] + indel_cost(ca);
            let ins = curr[j - 1] + indel_cost(cb);
            curr[j] = sub.min(del).min(ins);
        }
        std::mem::swap(&mut prev, &mut curr);
    }

    let dist = prev[n];
    (1.0 - dist / max_len).clamp(0.0, 1.0)
}

/// Semi-global phonetic alignment: finds best similarity of `query` as a contiguous
/// substring of `target` (critical when a user pastes only the first part of a long verse/dua!).
pub fn phonetic_substring_similarity(query: &str, target: &str) -> f32 {
    let qb = query.as_bytes();
    let tb = target.as_bytes();
    let m = qb.len();
    let n = tb.len();
    if m < 6 || n < 6 {
        return 0.0;
    }
    if m > n + n / 3 {
        return phonetic_similarity(query, target);
    }

    // Standard semi-global DP: free start gap in `target`, free end gap in `target`
    let mut prev = vec![0.0f32; n + 1];
    let mut curr = vec![0.0f32; n + 1];

    for i in 1..=m {
        curr[0] = prev[0] + indel_cost(qb[i - 1]);
        let ca = qb[i - 1];
        for j in 1..=n {
            let cb = tb[j - 1];
            let sub = prev[j - 1] + subst_cost(ca, cb);
            let del = prev[j] + indel_cost(ca);
            let ins = curr[j - 1] + indel_cost(cb);
            curr[j] = sub.min(del).min(ins);
        }
        std::mem::swap(&mut prev, &mut curr);
    }

    let best_dist = prev.into_iter().fold(f32::INFINITY, f32::min);
    (1.0 - best_dist / (m as f32)).clamp(0.0, 1.0)
}

#[inline]
fn subst_cost(a: u8, b: u8) -> f32 {
    if a == b {
        return 0.0;
    }
    match (a.min(b), a.max(b)) {
        (b'd', b'z') => 0.25, // ض / ذ rendered d vs z
        (b's', b'z') => 0.35, // ذ / ث / س confusion
        (b'S', b's') => 0.30, // ş dropped to s on ASCII keyboards!
        (b'g', b'k') => 0.35, // غ / ق / g
        (b'h', b'k') => 0.35, // خ rendered kh vs k vs h
        (b'd', b't') => 0.35, // ط / ت / د
        (b'l', b'r') => 0.65,
        _ => 1.0,
    }
}

#[inline]
fn indel_cost(c: u8) -> f32 {
    match c {
        b'w' | b'y' | b'h' => 0.45, // Glides & weak h / hamza / vowel transitions
        b't' | b'n' | b'l' => 0.65, // Ta marbuta, tanween, definite article assimilation
        _ => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hasbunallah_matches_across_arabic_turkish_english() {
        let ar = arabic_to_skeleton("حَسْبُنَا ٱللَّهُ وَنِعْمَ ٱلْوَكِيلُ");
        let tr = latin_to_skeleton("Hasbinallah ve nimel vekil");
        let en = latin_to_skeleton("Hasbunallahu wa ni'mal wakil");

        let sim_tr = phonetic_similarity(&tr, &ar);
        let sim_en = phonetic_similarity(&en, &ar);
        assert!(sim_tr >= 0.90, "TR vs AR too low: {sim_tr} ({tr} vs {ar})");
        assert!(sim_en >= 0.90, "EN vs AR too low: {sim_en} ({en} vs {ar})");
    }

    #[test]
    fn yunus_dua_matches_across_scripts() {
        let ar = arabic_to_skeleton("لَّآ إِلَٰهَ إِلَّآ أَنتَ سُبْحَٰنَكَ إِنِّى كُنتُ مِنَ ٱلظَّٰلِمِينَ");
        let tr = latin_to_skeleton("La ilahe illa ente subhaneke inni kuntu minez zalimin");
        let en = latin_to_skeleton("La ilaha illa anta subhanaka inni kuntu minaz-zalimin");

        assert!(phonetic_similarity(&tr, &ar) >= 0.88, "{tr} vs {ar}");
        assert!(phonetic_similarity(&en, &ar) >= 0.88, "{en} vs {ar}");
    }

    #[test]
    fn rabbana_atina_matches_across_scripts() {
        let ar = arabic_to_skeleton("رَبَّنَآ ءَاتِنَا فِى ٱلدُّنْيَا حَسَنَةً وَفِى ٱلْءَاخِرَةِ حَسَنَةً وَقِنَا عَذَابَ ٱلنَّارِ");
        let tr = latin_to_skeleton(
            "Rabbena atina fiddünya haseneten ve fil ahireti haseneten ve kina azabennar",
        );
        let sim = phonetic_similarity(&tr, &ar);
        assert!(
            sim >= 0.85,
            "Rabbana TR vs AR too low: {sim} ({tr} vs {ar})"
        );
    }

    #[test]
    fn sayyid_al_istighfar_partial_matches_via_substring() {
        let ar = arabic_to_skeleton(
            "اللَّهُمَّ أَنْتَ رَبِّي لَا إِلَهَ إِلَّا أَنْتَ خَلَقْتَنِي وَأَنَا عَبْدُكَ وَأَنَا عَلَى عَهْدِكَ وَوَعْدِكَ مَا اسْتَطَعْتُ",
        );
        let tr =
            latin_to_skeleton("Allahümme ente rabbi la ilahe illa ente halakteni ve ene abduke");
        let sim = phonetic_substring_similarity(&tr, &ar);
        assert!(
            sim >= 0.85,
            "Istighfar TR vs AR too low: {sim} ({tr} vs {ar})"
        );
    }
}
