use crate::types::Span;

/// Normalized Arabic text paired with a byte-offset table back to the original string.
#[derive(Debug, Clone)]
pub struct NormalizedArabic {
    pub text: String,
    /// For each char in `text`, the starting UTF-8 byte offset in the input string.
    pub orig_byte_offsets: Vec<usize>,
}

/// Precomputed line-start byte offsets for O(log N) boundary-safe `Span` construction.
#[derive(Debug, Clone)]
pub struct LineIndex {
    line_starts: Vec<usize>,
}

impl LineIndex {
    pub fn new(source: &str) -> Self {
        let mut line_starts = vec![0usize];
        for (i, b) in source.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(i + 1);
            }
        }
        Self { line_starts }
    }

    pub fn line_col(&self, source: &str, byte_idx: usize) -> (usize, usize) {
        let clamped = floor_char_boundary(source, byte_idx);
        let line_idx = match self.line_starts.binary_search(&clamped) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        let line_start = self.line_starts[line_idx];
        let col = source[line_start..clamped].chars().count() + 1;
        (line_idx + 1, col)
    }

    pub fn make_span(&self, source: &str, start: usize, end: usize) -> Span {
        let clamped_start = floor_char_boundary(source, start);
        let clamped_end = floor_char_boundary(source, end.max(clamped_start));
        let (line, column) = self.line_col(source, clamped_start);
        let (end_line, end_column) = self.line_col(source, clamped_end);
        Span {
            start: clamped_start,
            end: clamped_end,
            line,
            column,
            end_line,
            end_column,
        }
    }
}

/// MSRV-1.85-safe floor char boundary helper.
#[inline]
pub fn floor_char_boundary(s: &str, mut idx: usize) -> usize {
    idx = idx.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

/// Returns true if `c` is an Arabic diacritic, Quranic annotation sign, tatweel,
/// or zero-width invisible character that should be stripped during orthography normalization.
#[inline]
pub fn is_arabic_ignorable(c: char) -> bool {
    let u = c as u32;
    matches!(
        u,
        0x0610..=0x061A // Arabic honorifics/marks
            | 0x0640 // Tatweel / Kashida
            | 0x064B..=0x065F // Tashkeel (fatha, damma, kasra, shadda, sukun, etc.)
            | 0x0670 // Superscript Alef (Dagger Alef)
            | 0x06D6..=0x06ED // Quranic pause/annotation marks (waqf, sajda, small letters)
            | 0x08D3..=0x08FF // Extended Arabic Quranic marks
            | 0x200B..=0x200F // Zero-width joiners/direction marks
            | 0xFEFF // BOM
    )
}

#[inline]
pub fn is_arabic_letter(c: char) -> bool {
    let u = c as u32;
    matches!(
        u,
        0x0621..=0x063A | 0x0641..=0x064A | 0x0671 | 0x06A9 | 0x06CC | 0x06C1 | 0x06BE | 0xFDF2
    )
}

#[inline]
pub fn is_arabic_char(c: char) -> bool {
    let u = c as u32;
    matches!(
        u,
        0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF
    )
}

/// Normalizes a single Arabic letter to its canonical comparison form:
/// - Alef variants (أ إ آ ٱ) -> ا
/// - Alif maqsura / Persian yeh (ى ی ئ) -> ي
/// - Ta marbuta / Urdu heh (ة ہ ھ) -> ه
/// - Waw with hamza (ؤ) -> و
/// - Persian kaf (ک) -> ك
#[inline]
pub fn normalize_arabic_char(c: char) -> Option<char> {
    if is_arabic_ignorable(c) {
        return None;
    }
    match c {
        'أ' | 'إ' | 'آ' | 'ٱ' | 'ٲ' | 'ٳ' => Some('ا'),
        'ى' | 'ی' | 'ئ' | 'ے' => Some('ي'),
        'ة' | 'ہ' | 'ھ' => Some('ه'),
        'ؤ' => Some('و'),
        'ک' => Some('ك'),
        c if is_arabic_letter(c) && c != '\u{FDF2}' => Some(c),
        c if c.is_whitespace() => Some(' '),
        _ => None,
    }
}

/// Normalizes Arabic text while tracking exact byte offsets into the source string.
/// Expands the Allah ligature `U+FDF2` (`ﷲ`) into `الله`, collapses consecutive spaces,
/// and trims leading/trailing whitespace.
pub fn normalize_arabic_with_offsets(input: &str) -> NormalizedArabic {
    let mut text = String::with_capacity(input.len());
    let mut offsets = Vec::with_capacity(input.len() / 2);
    let mut last_was_space = true;

    for (byte_idx, c) in input.char_indices() {
        if c == '\u{FDF2}' {
            for ch in ['ا', 'ل', 'ل', 'ه'] {
                text.push(ch);
                offsets.push(byte_idx);
            }
            last_was_space = false;
            continue;
        }
        if let Some(norm) = normalize_arabic_char(c) {
            if norm == ' ' {
                if !last_was_space {
                    text.push(' ');
                    offsets.push(byte_idx);
                    last_was_space = true;
                }
            } else {
                text.push(norm);
                offsets.push(byte_idx);
                last_was_space = false;
            }
        }
    }

    if text.ends_with(' ') {
        text.pop();
        offsets.pop();
    }

    NormalizedArabic {
        text,
        orig_byte_offsets: offsets,
    }
}

/// Fast convenience wrapper returning only normalized Arabic text.
pub fn normalize_arabic(input: &str) -> String {
    normalize_arabic_with_offsets(input).text
}

/// Normalizes Uthmani Quranic script into modern Imlai-compatible Arabic so user/LLM
/// quotations in standard Arabic keyboard spelling match Tanzil Uthmani cleanly.
pub fn normalize_arabic_imla_tolerant(input: &str) -> String {
    let pre = if input.contains('\u{FDF2}') {
        std::borrow::Cow::Owned(input.replace('\u{FDF2}', "الله"))
    } else {
        std::borrow::Cow::Borrowed(input)
    };
    let mut expanded = String::with_capacity(pre.len());
    for raw_word in pre.split_whitespace() {
        let stripped = normalize_arabic(raw_word);
        if stripped.is_empty() {
            continue;
        }
        if !expanded.is_empty() {
            expanded.push(' ');
        }
        let omit_dagger = matches!(
            stripped.as_str(),
            "الله"
                | "لله"
                | "بالله"
                | "والله"
                | "تالله"
                | "فالله"
                | "اللهم"
                | "الرحمن"
                | "رحمن"
                | "اله"
                | "الها"
                | "الهكم"
                | "الهنا"
                | "الهك"
                | "الهي"
                | "ذلك"
                | "ذلكم"
                | "ذلكما"
                | "فذلك"
                | "وذالك"
                | "وذلك"
                | "بذلك"
                | "كذلك"
                | "هذا"
                | "هذه"
                | "هذان"
                | "هذين"
                | "هؤلاء"
                | "هولاء"
                | "فهذا"
                | "وهذا"
                | "بهذا"
                | "لكن"
                | "ولكن"
                | "لكنه"
                | "لكنهم"
                | "اوليك"
                | "واوليك"
                | "فاوليك"
                | "طه"
        );

        let mut word_buf = String::with_capacity(raw_word.len());
        let chars: Vec<char> = raw_word.chars().collect();
        for (idx, &c) in chars.iter().enumerate() {
            if c == '\u{0670}' {
                let prev = idx.checked_sub(1).and_then(|p| chars.get(p)).copied();
                let is_on_maqsura_or_alef =
                    matches!(prev, Some('ى' | 'ا' | 'أ' | 'إ' | 'آ' | 'ٱ' | 'و'));
                if !omit_dagger && !is_on_maqsura_or_alef {
                    word_buf.push('ا');
                }
                continue;
            }
            if c == 'ء' {
                let next_letter = chars[idx + 1..]
                    .iter()
                    .copied()
                    .find(|&ch| !is_arabic_ignorable(ch));
                match next_letter {
                    Some('ا') => continue,
                    Some('أ' | 'إ' | 'آ') => {
                        word_buf.push('ا');
                        continue;
                    }
                    _ => {}
                }
            }
            if let Some(norm) = normalize_arabic_char(c) {
                if norm != ' ' {
                    word_buf.push(norm);
                }
            }
        }

        let mapped = match word_buf.as_str() {
            "الصلوه" | "الصلواه" => "الصلاه",
            "صلوه" | "صلواه" => "صلاه",
            "الزكوه" | "الزكواه" => "الزكاه",
            "زكوه" => "زكاه",
            "الحيوه" | "الحيواه" => "الحياه",
            "حيوه" => "حياه",
            "الرحمان" => "الرحمن",
            "ذالك" => "ذلك",
            "هاذا" => "هذا",
            "الاه" => "اله",
            "لاكن" => "لكن",
            "اولائك" | "اولئك" => "اوليك",
            "ياايها" => "يايها",
            "قرانا" | "قرءانا" => "قرانا",
            other => other,
        };
        expanded.push_str(mapped);
    }
    expanded
}

/// Conservative Quran vocalization (harakat) conflict detector.
///
/// Compares explicitly supplied short vowels (fatha `U+064E`, damma `U+064F`, kasra `U+0650`)
/// against the bundled Tanzil Uthmani reference on unambiguously aligned 1-to-1 base letters only.
/// Ignores missing marks, ambiguous alignments (e.g. Uthmani vs Imlai letter counts),
/// dagger alif, recitation annotations, tanwin, shadda, and sukun.
pub fn has_quran_harakat_conflict(input: &str, canonical_uthmani: &str) -> bool {
    let has_short_vowel = input
        .chars()
        .any(|c| matches!(c, '\u{064E}' | '\u{064F}' | '\u{0650}'));
    if !has_short_vowel {
        return false;
    }

    let in_pre = if input.contains('\u{FDF2}') {
        input.replace('\u{FDF2}', "الله")
    } else {
        input.to_string()
    };
    let in_tokens: Vec<(&str, String)> = in_pre
        .split_whitespace()
        .map(|w| (w, normalize_arabic_imla_tolerant(w)))
        .filter(|(_, n)| !n.is_empty())
        .collect();
    let canon_tokens: Vec<(&str, String)> = canonical_uthmani
        .split_whitespace()
        .map(|w| (w, normalize_arabic_imla_tolerant(w)))
        .filter(|(_, n)| !n.is_empty())
        .collect();

    if in_tokens.is_empty() || canon_tokens.is_empty() {
        return false;
    }

    // Strip leading Basmala from input if canonical does not start with it (or vice versa)
    let in_slice = strip_leading_basmala_tokens(&in_tokens);
    let canon_slice = strip_leading_basmala_tokens(&canon_tokens);

    // Try aligned contiguous window on full tokens first, then on Basmala-stripped tokens
    let check_slices = |a: &[(&str, String)], b: &[(&str, String)]| -> Option<bool> {
        if a.is_empty() || a.len() > b.len() {
            return None;
        }
        let mut found_alignment = false;
        let mut all_conflict = true;
        for start in 0..=(b.len() - a.len()) {
            let matches_norm = a
                .iter()
                .zip(&b[start..start + a.len()])
                .all(|((_, na), (_, nb))| na == nb);
            if !matches_norm {
                continue;
            }
            found_alignment = true;
            let mut this_conflict = false;
            for ((raw_in, _), (raw_canon, _)) in a.iter().zip(&b[start..start + a.len()]) {
                if word_harakat_conflicts(raw_in, raw_canon) {
                    this_conflict = true;
                    break;
                }
            }
            if !this_conflict {
                all_conflict = false;
                break;
            }
        }
        if found_alignment {
            Some(all_conflict)
        } else {
            None
        }
    };

    if let Some(res) = check_slices(&in_tokens, &canon_tokens) {
        return res;
    }
    if let Some(res) = check_slices(in_slice, canon_slice) {
        return res;
    }
    false
}

fn strip_leading_basmala_tokens<'a>(tokens: &'a [(&'a str, String)]) -> &'a [(&'a str, String)] {
    if tokens.len() > 4
        && tokens[0].1 == "بسم"
        && tokens[1].1 == "الله"
        && tokens[2].1 == "الرحمن"
        && tokens[3].1 == "الرحيم"
    {
        &tokens[4..]
    } else {
        tokens
    }
}

fn extract_base_vowels(word: &str) -> Vec<(char, Option<u8>)> {
    let mut seq: Vec<(char, Option<u8>)> = Vec::new();
    for c in word.chars() {
        match c {
            '\u{064E}' => {
                if let Some(last) = seq.last_mut() {
                    last.1 = Some(1); // Fatha
                }
            }
            '\u{064F}' => {
                if let Some(last) = seq.last_mut() {
                    last.1 = Some(2); // Damma
                }
            }
            '\u{0650}' => {
                if let Some(last) = seq.last_mut() {
                    last.1 = Some(3); // Kasra
                }
            }
            // Ignore tanwin, shadda, sukun, dagger alif, waqf, tatweel, etc.
            ch if is_arabic_ignorable(ch) => {}
            ch => {
                if let Some(base) = normalize_arabic_char(ch) {
                    if base != ' ' {
                        seq.push((base, None));
                    }
                }
            }
        }
    }
    seq
}

fn word_harakat_conflicts(raw_in: &str, raw_canon: &str) -> bool {
    let in_seq = extract_base_vowels(raw_in);
    let canon_seq = extract_base_vowels(raw_canon);
    if in_seq.is_empty() || in_seq.len() != canon_seq.len() {
        return false;
    }
    if !in_seq
        .iter()
        .zip(&canon_seq)
        .all(|((b1, _), (b2, _))| b1 == b2)
    {
        return false;
    }
    for ((_, v_in), (_, v_canon)) in in_seq.iter().zip(&canon_seq) {
        if let (Some(a), Some(b)) = (v_in, v_canon) {
            if a != b {
                return true;
            }
        }
    }
    false
}

/// Converts Arabic-Indic (`٠-٩`) and Extended Arabic-Indic (`۰-۹`) digits into ASCII `0-9`,
/// returning the converted string plus a byte-offset table mapping each byte of the output
/// back to its starting UTF-8 byte offset in `input` (with a trailing sentinel `input.len()`).
pub fn convert_arabic_indic_digits(input: &str) -> (String, Vec<usize>) {
    let mut out = String::with_capacity(input.len());
    let mut byte_map = Vec::with_capacity(input.len() + 1);

    for (orig_idx, c) in input.char_indices() {
        let mapped = match c {
            '\u{0660}'..='\u{0669}' => {
                char::from_u32(('0' as u32) + (c as u32 - 0x0660)).unwrap_or(c)
            }
            '\u{06F0}'..='\u{06F9}' => {
                char::from_u32(('0' as u32) + (c as u32 - 0x06F0)).unwrap_or(c)
            }
            other => other,
        };
        let mut buf = [0u8; 4];
        let encoded = mapped.encode_utf8(&mut buf);
        for _ in 0..encoded.len() {
            byte_map.push(orig_idx);
        }
        out.push_str(encoded);
    }
    byte_map.push(input.len());
    (out, byte_map)
}

/// Turkish + English + general Latin ASCII folding & lowercasing.
/// Preserves single spaces between alphanumeric tokens.
pub fn normalize_latin(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last_was_space = true;

    for c in input.chars() {
        let folded = match c {
            'İ' | 'I' | 'ı' | 'î' | 'Î' | 'í' | 'ï' | 'ì' => Some('i'),
            'Ş' | 'ş' | 'š' | 'Š' => Some('s'),
            'Ğ' | 'ğ' => Some('g'),
            'Ü' | 'ü' | 'û' | 'Û' | 'ú' | 'ù' => Some('u'),
            'Ö' | 'ö' | 'ô' | 'Ô' | 'ó' | 'ò' => Some('o'),
            'Ç' | 'ç' => Some('c'),
            'Â' | 'â' | 'á' | 'à' | 'ä' | 'ā' | 'Ā' => Some('a'),
            'ê' | 'Ê' | 'é' | 'è' | 'ë' => Some('e'),
            'ḥ' | 'Ḥ' => Some('h'),
            'ṣ' | 'Ṣ' => Some('s'),
            'ḍ' | 'Ḍ' => Some('d'),
            'ṭ' | 'Ṭ' => Some('t'),
            'ẓ' | 'Ẓ' => Some('z'),
            'a'..='z' | '0'..='9' => Some(c),
            'A'..='Z' => Some(c.to_ascii_lowercase()),
            '\u{0660}'..='\u{0669}' => char::from_u32(('0' as u32) + (c as u32 - 0x0660)),
            '\u{06F0}'..='\u{06F9}' => char::from_u32(('0' as u32) + (c as u32 - 0x06F0)),
            // Apostrophes inside Arabic transliterations (in'am, ra'd, al-'arsh, kur'an): skip without breaking word
            '\'' | '’' | '‘' | '`' | 'ʿ' | 'ʾ' => continue,
            '-' | '_' | '/' | ':' | ';' | ',' | '.' | '!' | '?' | '(' | ')' | '[' | ']' | '"'
            | '“' | '”' | '\n' | '\r' | '\t' | ' ' => Some(' '),
            _ => Some(' '),
        };

        if let Some(ch) = folded {
            if ch == ' ' {
                if !last_was_space {
                    out.push(' ');
                    last_was_space = true;
                }
            } else {
                out.push(ch);
                last_was_space = false;
            }
        }
    }

    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Computes 1-based line and column (start + end) for a UTF-8 byte span inside `source`.
pub fn make_span(source: &str, start: usize, end: usize) -> Span {
    LineIndex::new(source).make_span(source, start, end)
}

/// Only allow a complete introductory formula. Other languages in the
/// remaining text are checked independently by the caller.
pub(crate) fn is_arabic_framing(text: &str) -> bool {
    let normalized = normalize_arabic(text);
    let mut words = normalized.split_whitespace().peekable();
    while let Some(verb) = words.next() {
        if !matches!(verb, "قال" | "وقال" | "يقول" | "ويقول") {
            return false;
        }
        let named = words.next_if_eq(&"الله").is_some();
        match words.peek() {
            Some(&"تعالي") => {
                words.next();
            }
            Some(&"عز") => {
                words.next();
                if words.next() != Some("وجل") {
                    return false;
                }
            }
            Some(&"سبحانه") => {
                words.next();
                words.next_if_eq(&"وتعالي");
            }
            _ if named => {}
            _ => return false,
        }
    }
    true
}

/// Returns true only for neutral standalone source/reference label prefixes in Arabic
/// (`المصدر` / `مصدر` / `المرجع` / `مرجع`) separating a verified quotation from its citation.
pub(crate) fn is_arabic_source_label(text: &str) -> bool {
    matches!(
        normalize_arabic(text).as_str(),
        "المصدر" | "مصدر" | "المرجع" | "مرجع"
    )
}

/// Extracts contiguous Arabic text spans (with at least `min_arabic_chars` Arabic letters)
/// from a mixed-language document (e.g. a ChatGPT Markdown response).
pub fn extract_arabic_spans(source: &str, min_arabic_chars: usize) -> Vec<(usize, usize, &str)> {
    let mut spans = Vec::new();
    let mut current_start: Option<usize> = None;
    let mut last_arabic_end: usize = 0;
    let mut arabic_count: usize = 0;
    let mut non_arabic_gap: usize = 0;
    let mut intro_possible = false;

    for (idx, c) in source.char_indices() {
        let char_end = idx + c.len_utf8();
        // The ornamental brackets and Arabic-Indic digits are inside the
        // Arabic Unicode blocks. Treat them as boundaries before testing
        // script membership, so neither captions nor numbers enter the quote.
        let boundary = matches!(
            c,
            '﴿' | '﴾' | '«' | '»' | '“' | '”' | '٠'..='٩' | '۰'..='۹'
        );
        if let Some(start) = current_start {
            // Preserve punctuation inside hadith records. A colon or comma
            // only separates a known lead-in, never an arbitrary sentence.
            if intro_possible
                && arabic_count > 0
                && matches!(
                    c,
                    '﴿' | '«' | '“' | ':' | '،' | '؛' | ',' | '(' | '"' | '\n'
                )
            {
                // Check at most once per span, including in long prose
                // with many commas.
                intro_possible = false;
                if is_arabic_framing(&source[start..idx])
                    || is_arabic_source_label(&source[start..idx])
                {
                    current_start = None;
                    arabic_count = 0;
                    non_arabic_gap = 0;
                    continue;
                }
            }
        }
        if !boundary && is_arabic_char(c) {
            if current_start.is_none() {
                current_start = Some(idx);
                arabic_count = 0;
                intro_possible = true;
            }
            if c == '\u{FDF2}' {
                arabic_count += 4;
            } else if is_arabic_letter(c) {
                arabic_count += 1;
            }
            last_arabic_end = char_end;
            non_arabic_gap = 0;
        } else if current_start.is_some() {
            let allowed_bridge = matches!(
                c,
                ' ' | '\t'
                    | '('
                    | ')'
                    | ':'
                    | '.'
                    | ','
                    | '-'
                    | '"'
                    | '\''
                    | '*'
                    | '\u{200f}'
                    | '\u{200e}'
            );
            if allowed_bridge && non_arabic_gap < 6 {
                non_arabic_gap += 1;
            } else {
                if let Some(st) = current_start {
                    if arabic_count >= min_arabic_chars {
                        spans.push((st, last_arabic_end, &source[st..last_arabic_end]));
                    }
                }
                current_start = None;
                arabic_count = 0;
                non_arabic_gap = 0;
            }
        }
    }

    if let Some(st) = current_start {
        if arabic_count >= min_arabic_chars {
            spans.push((st, last_arabic_end, &source[st..last_arabic_end]));
        }
    }

    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_uthmani_tashkeel_and_maps_offsets() {
        let s = "بِسْمِ ٱللَّهِ ٱلرَّحْمَٰنِ ٱلرَّحِيمِ";
        let n = normalize_arabic_with_offsets(s);
        assert_eq!(n.text, "بسم الله الرحمن الرحيم");
        assert_eq!(n.text.chars().count(), n.orig_byte_offsets.len());
    }

    #[test]
    fn expands_allah_ligature() {
        assert_eq!(
            normalize_arabic("بسم ﷲ الرحمن الرحيم"),
            "بسم الله الرحمن الرحيم"
        );
        assert_eq!(
            normalize_arabic_imla_tolerant("بسم ﷲ الرحمن الرحيم"),
            "بسم الله الرحمن الرحيم"
        );
    }

    #[test]
    fn conservative_harakat_conflict_catches_anamtu_and_allows_unvocalized() {
        let canon = "صِرَٰطَ ٱلَّذِينَ أَنْعَمْتَ عَلَيْهِمْ غَيْرِ ٱلْمَغْضُوبِ عَلَيْهِمْ وَلَا ٱلضَّآلِّينَ";
        assert!(has_quran_harakat_conflict(
            "صراط الذين أنعمتُ عليهم غير المغضوب عليهم ولا الضالين",
            canon
        ));
        assert!(!has_quran_harakat_conflict(
            "صراط الذين أنعمتَ عليهم غير المغضوب عليهم ولا الضالين",
            canon
        ));
        assert!(!has_quran_harakat_conflict(
            "صراط الذين انعمت عليهم غير المغضوب عليهم ولا الضالين",
            canon
        ));
    }

    #[test]
    fn folds_turkish_latin_cleanly() {
        assert_eq!(
            normalize_latin("İlim Çin'de de olsa, arayınız! (Âl-i İmrân)"),
            "ilim cinde de olsa arayiniz al i imran"
        );
    }

    #[test]
    fn extracts_arabic_spans_from_mixed_markdown() {
        let doc = "Here is Ayat al-Kursi: **ٱللَّهُ لَآ إِلَٰهَ إِلَّا هُوَ** and then English text.";
        let spans = extract_arabic_spans(doc, 6);
        assert_eq!(spans.len(), 1);
        assert!(spans[0].2.contains("ٱللَّهُ"));
    }
}
