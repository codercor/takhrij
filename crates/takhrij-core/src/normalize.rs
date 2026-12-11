use crate::types::Span;

/// Normalized Arabic text paired with a byte-offset table back to the original string.
#[derive(Debug, Clone)]
pub struct NormalizedArabic {
    pub text: String,
    /// For each char in `text`, the starting UTF-8 byte offset in the input string.
    pub orig_byte_offsets: Vec<usize>,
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
    matches!(u, 0x0621..=0x063A | 0x0641..=0x064A | 0x0671 | 0x06A9 | 0x06CC | 0x06C1 | 0x06BE)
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
        // Drop standalone hamza only if it's purely orthographic? Keep 'ء' for words like ماء/دعاء
        c if is_arabic_letter(c) => Some(c),
        c if c.is_whitespace() => Some(' '),
        _ => None,
    }
}

/// Normalizes Arabic text while tracking exact byte offsets into the source string.
/// Collapses consecutive spaces and trims leading/trailing whitespace.
pub fn normalize_arabic_with_offsets(input: &str) -> NormalizedArabic {
    let mut text = String::with_capacity(input.len());
    let mut offsets = Vec::with_capacity(input.len() / 2);
    let mut last_was_space = true;

    for (byte_idx, c) in input.char_indices() {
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
/// quotations in standard Arabic keyboard spelling match Tanzil Uthmani cleanly:
/// - Expands Uthmani dagger-alef (`U+0670`) to full `ا` (e.g. `ٱلْعَٰلَمِينَ` -> `العالمين`,
///   `ٱلسَّلَٰمُ` -> `السلام`, `ٱلسَّمَٰوَٰتِ` -> `السماوات`, `ٱلْكِتَٰبُ` -> `الكتاب`),
///   except for the small closed set of Arabic words that omit alef in standard Imlai
///   (`الله`, `الرحمن`, `اله`, `ذلك`, `هذا`, `هذه`, `هؤلاء`, `لكن`, `اولئك`, `طه`).
/// - Maps Uthmani waw-for-alef spellings (`الصلوة` -> `الصلاة`, `الزكوة`, `الحيوة`).
pub fn normalize_arabic_imla_tolerant(input: &str) -> String {
    let mut expanded = String::with_capacity(input.len());
    for raw_word in input.split_whitespace() {
        if !expanded.is_empty() {
            expanded.push(' ');
        }
        // Check stripped form against the closed Imlai alef-omitting list
        let stripped = normalize_arabic(raw_word);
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
                // Skip dagger alef on omitted-alef words OR when sitting directly over alif maqsura `ىٰ`
                // (e.g. مُوسَىٰ / عَلَىٰ / هُدًى) or directly after `ا`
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
            // Apostrophes inside Arabic transliterations (in'am, ra'd, al-'arsh, kur'an): skip without breaking word!
            '\'' | '’' | '‘' | '`' | 'ʿ' | 'ʾ' => continue,
            // Hyphens become space so "al-baqarah" and "al baqarah" match identically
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

/// Computes 1-based line and column for a UTF-8 byte span inside `source`.
pub fn make_span(source: &str, start: usize, end: usize) -> Span {
    let clamped_start = start.min(source.len());
    let clamped_end = end.clamp(clamped_start, source.len());
    let prefix = &source[..clamped_start];
    let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
    let last_nl = prefix.rfind('\n').map(|i| i + 1).unwrap_or(0);
    let column = prefix[last_nl..].chars().count() + 1;
    Span {
        start: clamped_start,
        end: clamped_end,
        line,
        column,
    }
}

/// Extracts contiguous Arabic text spans (with at least `min_arabic_chars` Arabic letters)
/// from a mixed-language document (e.g. a ChatGPT Markdown response).
pub fn extract_arabic_spans(source: &str, min_arabic_chars: usize) -> Vec<(usize, usize, &str)> {
    let mut spans = Vec::new();
    let mut current_start: Option<usize> = None;
    let mut last_arabic_end: usize = 0;
    let mut arabic_count: usize = 0;
    let mut non_arabic_gap: usize = 0;

    for (idx, c) in source.char_indices() {
        let char_end = idx + c.len_utf8();
        if is_arabic_char(c) {
            if current_start.is_none() {
                current_start = Some(idx);
                arabic_count = 0;
            }
            if is_arabic_letter(c) {
                arabic_count += 1;
            }
            last_arabic_end = char_end;
            non_arabic_gap = 0;
        } else if current_start.is_some() {
            // Allow spaces, punctuation, Quranic decorative brackets ﴿ ﴾, quotes inside an Arabic span
            let allowed_bridge = matches!(
                c,
                ' ' | '\t'
                    | '،'
                    | '؛'
                    | '؟'
                    | '«'
                    | '»'
                    | '﴿'
                    | '﴾'
                    | '('
                    | ')'
                    | '.'
                    | ','
                    | '-'
                    | '"'
                    | '\''
                    | '*'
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
