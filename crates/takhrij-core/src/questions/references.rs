//! Whole-request grammar for source lookups. Only known grammatical wrappers
//! are consumed. Citation parsing and bounds checks belong to the verifier.

use super::Locator;
use crate::TakhrijEngine;
use crate::citation::inspect_citations;
use crate::normalize::{LineIndex, convert_arabic_indic_digits, normalize_latin};

const TRANSLATION: &[&str] = &[
    "meal",
    "meali",
    "mealini",
    "tercume",
    "tercumesi",
    "tercumesini",
    "ceviri",
    "cevirisi",
    "cevirisini",
    "turkcesi",
    "turkcesini",
    "turkce",
    "anlami",
    "anlamini",
];

pub(super) fn wants_translation(raw: &str) -> bool {
    normalize_latin(raw)
        .split_whitespace()
        .any(|w| TRANSLATION.contains(&w))
}

pub(super) fn parse(engine: &TakhrijEngine, raw: &str) -> Option<Vec<Locator>> {
    let raw = raw.trim().trim_end_matches(['?', '.', '!']).trim();
    let (digits, _) = convert_arabic_indic_digits(raw);
    let tokens: Vec<_> = digits.split_whitespace().collect();
    // Fold only words that could be part of a Turkish request. In particular
    // never turn a number, a range or a punctuation-delimited claim into one.
    let folded: Vec<_> = tokens
        .iter()
        .map(|w| {
            if w.chars()
                .all(|c| c.is_alphabetic() || matches!(c, '\'' | '’'))
                || (w.contains('-') && normalize_latin(w) == "kuran i")
            {
                normalize_latin(w)
            } else {
                w.to_string()
            }
        })
        .collect();
    let keys: Vec<_> = folded.iter().map(String::as_str).collect();
    let body = match keys.as_slice() {
        ["lutfen", "bana", rest @ ..] | ["bana", "lutfen", rest @ ..] => rest,
        ["lutfen" | "bana", rest @ ..] => rest,
        rest => rest,
    };
    let (body, mut quran) = match body {
        [
            "kuran i" | "kurani" | "kuran",
            "kerim" | "kerimde" | "kerimin",
            rest @ ..,
        ]
        | ["kuranda" | "kuranin" | "kuran" | "quran", rest @ ..] => (rest, true),
        rest => (rest, false),
    };
    let start = keys.len() - body.len();
    let body = body.strip_suffix(&["lutfen"]).unwrap_or(body);
    let body = match body {
        [
            rest @ ..,
            "ne",
            "diyor" | "anlatiyor" | "yaziyor" | "deniyor" | "geciyor",
        ] => rest,
        [rest @ .., "okur" | "bulur", "musun" | "musunuz"] => rest,
        [
            rest @ ..,
            "getirir" | "acar" | "verir" | "gosterir" | "paylasir" | "yazar" | "getirebilir"
            | "verebilir" | "gosterebilir" | "paylasabilir" | "yazabilir" | "okuyabilir",
            "misin" | "misiniz",
        ] => rest,
        [
            rest @ ..,
            "oku" | "ac" | "goster" | "getir" | "paylas" | "ver" | "yaz" | "nedir" | "ne",
        ] => rest,
        rest => rest,
    };
    let body = match body {
        [rest @ .., "turkce", w] if TRANSLATION.contains(w) => rest,
        [rest @ .., "arapca", "metni" | "metnini"] => rest,
        [
            rest @ ..,
            "metni" | "metnini" | "arapca" | "arapcasi" | "arapcasini" | "asli" | "aslini",
        ] => rest,
        [rest @ .., w] if TRANSLATION.contains(w) => rest,
        rest => rest,
    };
    let (body, hadith) = match body {
        [
            rest @ ..,
            "ayet" | "ayetin" | "ayette" | "ayeti" | "ayetini" | "ayetinin" | "ayetinde"
            | "ayetler" | "ayetleri" | "ayetlerini" | "ayetlerinin" | "ayetlerinde",
        ] => {
            quran = true;
            (rest, false)
        }
        [
            rest @ ..,
            "hadis" | "hadisin" | "hadiste" | "hadisi" | "hadisini" | "hadisinin" | "hadisinde",
        ] => (rest, true),
        rest => (rest, false),
    };
    let body = body.strip_suffix(&["numarali"]).unwrap_or(body);
    let (number, prefix) = body.split_last()?;
    let mut words = tokens[start..start + prefix.len()].to_vec();
    if matches!(prefix.last(), Some(&"suresinin" | &"suresinde" | &"suresi")) {
        words.pop();
        quran = true;
    }
    if quran && hadith {
        return None;
    }
    if let Some(name) = words.last_mut() {
        *name = strip_case(name, false);
    }
    let original = tokens[start + prefix.len()];
    words.push(match *number {
        "ilk" | "birinci" => "1",
        "ikinci" => "2",
        "ucuncu" => "3",
        "dorduncu" => "4",
        "besinci" => "5",
        "altinci" => "6",
        "yedinci" => "7",
        "sekizinci" => "8",
        "dokuzuncu" => "9",
        "onuncu" => "10",
        _ if original.bytes().any(|b| b.is_ascii_digit()) => {
            strip_case(original.strip_suffix('.').unwrap_or(original), true)
        }
        _ => return None,
    });
    let mut citation = words.join(" ").replace('’', "'");
    // An isolated number pair in the lookup field is an explicit request.
    // The prose verifier requires separate context for the same notation.
    if citation.starts_with(|c: char| c.is_ascii_digit()) && citation.contains([':', '/']) {
        citation.insert_str(0, "Quran ");
    }
    let (diagnostics, verses, hadiths) =
        inspect_citations(&citation, &engine.corpus, &LineIndex::new(&citation));
    if !diagnostics.is_empty() {
        return None;
    }
    match (&verses[..], &hadiths[..]) {
        ([v], []) if !hadith && v.raw == citation => {
            let last = v.ayah_end.unwrap_or(v.ayah_start);
            if last.checked_sub(v.ayah_start)? >= 10 {
                return None;
            }
            Some(
                (v.ayah_start..=last)
                    .map(|a| Locator::Quran(v.surah, a))
                    .collect(),
            )
        }
        ([], [h]) if !quran && h.raw == citation => Some(vec![Locator::Hadith(
            h.collection_id.clone(),
            h.number_raw.clone(),
        )]),
        _ => None,
    }
}

fn strip_case(word: &str, numeric: bool) -> &str {
    let (stem, suffix) = if let Some(parts) = word.rsplit_once(['\'', '’']) {
        parts
    } else if numeric {
        // Accept informal "255te" and "255inci". Keep single letters intact
        // because they can identify a specific hadith variant.
        let stem = word.trim_end_matches(char::is_alphabetic);
        let suffix = &word[stem.len()..];
        if !stem.ends_with(|c: char| c.is_ascii_digit()) || suffix.chars().count() < 2 {
            return word;
        }
        (stem, suffix)
    } else {
        return word;
    };
    if stem.is_empty() || !suffix.chars().all(char::is_alphabetic) {
        return word;
    }
    let suffix = normalize_latin(suffix);
    if matches!(
        suffix.as_str(),
        "nin" | "nun" | "in" | "un" | "da" | "de" | "ta" | "te"
    ) || (numeric
        && matches!(
            suffix.as_str(),
            "i" | "u" | "yi" | "yu" | "inci" | "uncu" | "nci" | "ncu"
        ))
    {
        stem
    } else {
        word
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turkish_source_requests_use_exact_locators() {
        let engine = TakhrijEngine::global();
        for question in [
            "Bana Bakara suresinin 255. ayetini okur musun?",
            "Kur’an’da Bakara 255’te ne yazıyor?",
            "Bakara’nın 255. ayetinin meali ne?",
            "Lütfen Bakara Sûresi ٢٥٥'inci ayetinİ göster.",
            "2:255'in Türkçe meali nedir?",
            "Bakara 255te ne yazıyor?",
            "Kur'an-ı Kerim'de Bakara 255’in anlamını paylaşabilir misin?",
            "Bakara suresinin 255inci ayetini okuyabilir misiniz?",
            "Bakara suresi 255. ayetin Arapçasını ver.",
        ] {
            assert_eq!(
                parse(engine, question),
                Some(vec![Locator::Quran(2, 255)]),
                "{question}"
            );
        }
        for question in [
            "Buhari’nin ilk hadisini getirir misin?",
            "Sahih-i Buhârî'nin 1. hadisinin Arapça metni nedir?",
            "Buhari'nin birinci hadisinin aslını gösterir misin?",
            "Buhari 1. hadisin Türkçe çevirisi nedir?",
        ] {
            assert_eq!(
                parse(engine, question),
                Some(vec![Locator::Hadith("bukhari".into(), "1".into())]),
                "{question}"
            );
        }
        assert_eq!(
            parse(engine, "Müslim 2699.01'de ne yazıyor?"),
            Some(vec![Locator::Hadith("muslim".into(), "2699.01".into())])
        );
        assert_eq!(parse(engine, "3/4"), Some(vec![Locator::Quran(3, 4)]));
        assert_eq!(
            parse(engine, "Bakara suresinin 1-10. ayetlerini göster")
                .unwrap()
                .len(),
            10
        );
    }

    #[test]
    fn malformed_qualified_and_mixed_requests_abstain() {
        let engine = TakhrijEngine::global();
        for question in [
            "Bana Bakara 2/255'in tefsirini getirir misin?",
            "Kur’an’da Buhari 1 ne diyor?",
            "Buhari suresinin 1. ayeti",
            "Bakara 255. hadisini göster",
            "Bakara suresi 112:1 ne diyor?",
            "İftira Bakara 255 ne diyor?",
            "Bana Bakara 255 ve 256'yı getir",
            "Bakara 255'te ne yazıyor ve doğru mu?",
            "Bana sadece bir kısmını göster Bakara 255",
            "2:1-11",
            "2:10-1",
            "3/4/2026",
            "2:65537",
            "2:1-65537",
            "Buhari 4294967297",
            "Buhari 1 doğru mu?",
            "Bakara 1. ayet tefsiri",
            "Bakara 255inci veya 256ncı ayeti göster",
            "Bakara 255 değil 254'ü göster",
            "Kur'an-ı Kerim'de Buhari'nin ilk hadisi nedir?",
            "Buhari 1'deki iddia doğru mu?",
            "Buhari -ilk hadisi",
        ] {
            assert!(parse(engine, question).is_none(), "{question}");
        }
        assert!(wants_translation("Buhârî 13'ün Türkçesini getirir misin?"));
        assert!(!wants_translation("Buhârî 13'ün Arapçasını getirir misin?"));
    }
}
