//! Lexical passage search in the bundled Turkish translation. Search results
//! locate text. They do not establish the truth of the user's proposition.
use std::collections::HashMap;
use std::sync::OnceLock;

use crate::TakhrijEngine;
use crate::normalize::normalize_latin;

// One shared index over the immutable embedded edition. Store positions so
// all terms must appear close together, even in very long verses.
struct Index {
    texts: Vec<String>,
    postings: HashMap<String, Vec<(usize, usize)>>,
}

impl Index {
    fn build(engine: &TakhrijEngine) -> Self {
        let mut postings = HashMap::<String, Vec<(usize, usize)>>::new();
        let mut texts = Vec::with_capacity(engine.corpus.verses.len());
        for (id, verse) in engine.corpus.verses.iter().enumerate() {
            let text = normalize_latin(&verse.verse.text_tr);
            for (pos, word) in text.split_whitespace().enumerate() {
                for form in forms(word) {
                    postings.entry(form).or_default().push((id, pos));
                }
            }
            texts.push(text);
        }
        Self { texts, postings }
    }

    fn positions(&self, term: &str) -> Vec<(usize, usize)> {
        let mut hits = Vec::new();
        for form in forms(term) {
            if let Some(list) = self.postings.get(&form) {
                hits.extend_from_slice(list);
            }
        }
        hits.sort_unstable();
        hits.dedup();
        hits
    }
}

// Turkish nominal endings after ASCII folding. Only strip one known ending,
// never arbitrary prefixes or negative verb suffixes such as -ma/-me.
fn forms(word: &str) -> Vec<String> {
    let mut out = vec![word.to_owned()];
    for suffix in [
        "larin", "lerin", "larda", "lerde", "lardan", "lerden", "lari", "leri", "lara", "lere",
        "lar", "ler", "dan", "den", "tan", "ten", "nin", "nun", "yla", "yle", "na", "ne", "da",
        "de", "ta", "te", "la", "le", "yi", "yu", "ya", "ye", "in", "un", "si", "su", "i", "u",
        "a", "e",
    ] {
        if let Some(base) = word.strip_suffix(suffix).filter(|s| s.len() >= 3) {
            out.push(base.to_owned());
            if suffix.starts_with(['a', 'e', 'i', 'u']) {
                // örümceğin → örümcek, kitabı → kitap
                let hard = match base.as_bytes().last() {
                    Some(b'g') => 'k',
                    Some(b'b') => 'p',
                    Some(b'd') => 't',
                    _ => continue,
                };
                out.push(format!("{}{hard}", &base[..base.len() - 1]));
            }
        }
    }
    // The Yazır translation uses the older forms “Tîn'e ve Zeytun'a”.
    for form in &mut out {
        match form.as_str() {
            "tin" => *form = "incir".into(),
            "zeytun" => *form = "zeytin".into(),
            _ => {}
        }
    }
    out
}

fn requires_phrase(word: &str) -> bool {
    ["degil", "yok", "olma", "haram", "helal", "yasak", "farz"]
        .iter()
        .any(|prefix| word.starts_with(prefix))
        || matches!(word, "asla" | "hic" | "hicbir" | "hayir")
}

// The folded index only finds candidates. Literal requests additionally have
// to match the original Turkish spelling, including internal apostrophes.
fn literal_words(s: &str) -> Vec<String> {
    s.replace(['’', '‘'], "'")
        .replace('İ', "i")
        .replace('I', "ı")
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .map(|w| w.trim_matches('\''))
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

pub(super) fn search(engine: &TakhrijEngine, query: &str) -> Vec<(u16, u16)> {
    static INDEX: OnceLock<Index> = OnceLock::new();
    if query.len() > 512 || query.chars().any(|c| c.is_numeric()) {
        return Vec::new();
    }
    let normalized = normalize_latin(query);
    let terms: Vec<_> = normalized
        .split_whitespace()
        .filter(|word| !matches!(*word, "ve" | "ile" | "bir" | "da" | "de" | "ki"))
        .collect();
    if terms.is_empty() || terms.len() > 32 || terms.iter().all(|t| t.len() < 3) {
        return Vec::new();
    }
    let literal = query
        .contains(['"', '“', '”', '«', '»'])
        .then(|| literal_words(query));
    let phrase_only = literal.is_some() || terms.iter().any(|term| requires_phrase(term));
    let index = INDEX.get_or_init(|| Index::build(engine));
    let lists: Vec<_> = terms.iter().map(|term| index.positions(term)).collect();
    let rarest = lists.iter().min_by_key(|hits| hits.len()).unwrap();
    // Require a discriminating term. An exact multiword quotation may
    // contain only common words.
    if rarest.is_empty() || (rarest.len() > index.texts.len() / 10 && terms.len() < 3) {
        return Vec::new();
    }

    let full: Vec<_> = normalized.split_whitespace().collect();
    let mut ranked = Vec::new();
    for group in rarest.chunk_by(|a, b| a.0 == b.0) {
        let id = group[0].0;
        let words: Vec<_> = index.texts[id].split_whitespace().collect();
        let exact = words.windows(full.len()).any(|window| window == full);
        if !exact && (phrase_only || rarest.len() > index.texts.len() / 10) {
            continue;
        }
        if let Some(phrase) = &literal {
            let original = literal_words(&engine.corpus.verses[id].verse.text_tr);
            if phrase.is_empty() || !original.windows(phrase.len()).any(|w| w == phrase) {
                continue;
            }
        }
        let mut last = 0;
        let mut first = usize::MAX;
        let mut literal = 0;
        let mut ordered = true;
        for (i, hits) in lists.iter().enumerate() {
            let from = hits.partition_point(|&(v, _)| v < id);
            let in_verse = hits[from..].iter().take_while(|&&(v, _)| v == id);
            let Some(&(_, pos)) = in_verse
                .min_by_key(|&&(_, pos)| (words[pos] != terms[i], pos.abs_diff(group[0].1)))
            else {
                first = usize::MAX;
                break;
            };
            literal += usize::from(words[pos] == terms[i]);
            ordered &= i == 0 || pos > last;
            first = first.min(pos);
            last = last.max(pos);
        }
        if first == usize::MAX || (!exact && last - first > terms.len() + 8) {
            continue;
        }
        let quality = (exact, ordered, literal);
        ranked.push((std::cmp::Reverse(quality), last - first, id));
    }
    ranked.sort_unstable();
    ranked
        .into_iter()
        .take(5)
        .map(|(_, _, id)| {
            let v = &engine.corpus.verses[id].verse;
            (v.surah, v.ayah)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_passages_beyond_the_question_catalog() {
        let engine = TakhrijEngine::global();
        for (query, expected) in [
            ("ÖRÜMCEK", (29, 41)),
            ("örümceğin yuvası", (29, 41)),
            ("bal arısı", (16, 68)),
            ("karıncalar", (27, 18)),
            ("Zülkarneyn", (18, 83)),
            ("incir ve zeytin", (95, 1)),
            ("denizler", (81, 6)),
            ("demir", (18, 96)),
        ] {
            let hits = search(engine, query);
            assert!(hits.contains(&expected), "{query}: {hits:?}");
            assert_eq!(hits, search(engine, query));
            assert!(hits.len() <= 5);
        }
    }

    #[test]
    fn exact_phrases_preserve_order_and_polarity() {
        let engine = TakhrijEngine::global();
        assert_eq!(search(engine, "“dinde zorlama yoktur”"), [(2, 256)]);
        assert_eq!(
            search(engine, "sabır ve namazla yardım isteyin")[0],
            (2, 153)
        );
        assert!(search(engine, "“zorlama dinde yoktur”").is_empty());
        assert!(search(engine, "dinde zorlama yok değildir").is_empty());
        assert!(search(engine, "faiz helal").is_empty());
        assert!(search(engine, "“yas”").is_empty());
        assert!(search(engine, "“yaş”").contains(&(6, 59)));
        assert!(search(engine, "“bal”").iter().all(|(s, _)| *s != 37));
        assert!(search(engine, "“Ba’l”").contains(&(37, 125)));
    }

    #[test]
    fn ambiguous_or_incomplete_matches_abstain() {
        let engine = TakhrijEngine::global();
        for query in [
            "",
            "ve bir",
            "Allah",
            "karınca kriptopara",
            "bal arısı 404",
            "🌿",
        ] {
            assert!(search(engine, query).is_empty(), "{query}");
        }
        assert!(search(engine, &"bal ".repeat(1000)).is_empty());
    }
}
