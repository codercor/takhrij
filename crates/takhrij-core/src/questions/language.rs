//! Turkish question analysis. Lexical rules operate on normalized complete tokens.
//! Recognition and evidence selection are separate so a candidate alone cannot
//! license an answer.
use super::{Kind, Locator, Refusal, Topic, topics};
use crate::normalize::normalize_latin;
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    Any,
    Quran,
    Hadith,
    Both,
    Bukhari,
    Muslim,
    Nawawi,
}
impl Source {
    pub(super) fn accepts(self, source: &Locator) -> bool {
        match (self, source) {
            (Self::Any | Self::Both, _)
            | (Self::Quran, Locator::Quran(..))
            | (Self::Hadith, Locator::Hadith(..)) => true,
            (Self::Bukhari, Locator::Hadith(book, _)) => book == "bukhari",
            (Self::Muslim, Locator::Hadith(book, _)) => book == "muslim",
            (Self::Nawawi, Locator::Hadith(book, _)) => book == "nawawi40",
            _ => false,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Intent {
    Evidence,
    Prohibition,
    Duty,
    Definition,
    Purpose,
    Exception,
    Advice,
    Prayer,
}
impl Intent {
    pub(super) fn accepts(self, kind: Kind) -> bool {
        match self {
            Self::Evidence => true,
            Self::Prohibition => kind == Kind::Prohibition,
            Self::Duty => kind == Kind::Duty,
            Self::Definition => kind == Kind::Definition,
            Self::Purpose => kind == Kind::Purpose,
            Self::Exception => kind == Kind::Exception,
            Self::Advice => matches!(kind, Kind::Advice | Kind::Duty | Kind::Prohibition),
            Self::Prayer => kind == Kind::Prayer,
        }
    }
}

pub(super) enum Request {
    Facts {
        subjects: Vec<&'static Topic>,
        intent: Intent,
        source: Source,
    },
    Search(String),
    Recall {
        source: Source,
        features: std::collections::BTreeSet<String>,
        fallback_reason: Refusal,
    },
}

// A lexeme may be a noun phrase or a particular action. No sentence-level
// question is stored here. Longest matches take precedence, e.g. "yolculuk
// duası" over either "yolculuk" or "dua".
struct Lexeme {
    words: Vec<String>,
    subject: &'static Topic,
}

fn lexicon() -> &'static [Lexeme] {
    static INDEX: OnceLock<Vec<Lexeme>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut list = Vec::new();
        for subject in topics() {
            for alias in &subject.aliases {
                let key = normalize_latin(alias);
                if !key.is_empty() {
                    list.push(Lexeme {
                        words: key.split_whitespace().map(str::to_owned).collect(),
                        subject,
                    });
                }
            }
        }
        list.sort_by_key(|a| std::cmp::Reverse(a.words.len()));
        list
    })
}

// Inflect only the final word of a known phrase. Reject arbitrary stem
// truncation: "faizli", "namazsız" and "tutmamak" change the predicate.
fn inflected(root: &str, word: &str) -> bool {
    if root == word {
        return true;
    }
    if root.len() < 3 || word.len() <= root.len() {
        return false;
    }
    let (base, suffix) = word.split_at(root.len());
    let vowel = suffix.starts_with(['i', 'u', 'e', 'a']);
    let softened = vowel
        && root[..root.len() - 1] == base[..base.len() - 1]
        && matches!(
            (root.as_bytes().last(), base.as_bytes().last()),
            (Some(b'k'), Some(b'g')) | (Some(b't'), Some(b'd')) | (Some(b'p'), Some(b'b'))
        );
    if base != root && !softened {
        return false;
    }
    matches!(
        suffix,
        "la" | "le"
            | "yle"
            | "yla"
            | "dan"
            | "den"
            | "ten"
            | "tan"
            | "in"
            | "un"
            | "nin"
            | "nun"
            | "i"
            | "u"
            | "a"
            | "e"
            | "yi"
            | "yu"
            | "ya"
            | "ye"
            | "ni"
            | "nu"
            | "na"
            | "ne"
            | "ninda"
            | "lar"
            | "ler"
            | "leri"
            | "lari"
            | "lerin"
            | "larin"
            | "dir"
            | "dur"
            | "tir"
            | "tur"
    )
}

/// Controlled Turkish morphological equivalence for non-final words inside
/// a multi-word lexeme (specifically third-person indefinite pronoun allomorphs
/// `biri` / `birisi` and their case-inflected forms).
fn word_matches_nonfinal(lex_word: &str, input_word: &str) -> bool {
    if lex_word == input_word {
        return true;
    }
    matches!(
        (lex_word, input_word),
        ("biri", "birisi")
            | ("birisi", "biri")
            | ("biriyle", "birisiyle")
            | ("birisiyle", "biriyle")
            | ("birinin", "birisinin")
            | ("birisinin", "birinin")
            | ("birini", "birisini")
            | ("birisini", "birini")
            | ("birine", "birisine")
            | ("birisine", "birine")
            | ("birinden", "birisinden")
            | ("birisinden", "birinden")
    )
}

fn matches_at(words: &[&str], entry: &Lexeme) -> bool {
    let len = entry.words.len();
    words.len() >= len
        && entry.words[..len - 1]
            .iter()
            .zip(&words[..len - 1])
            .all(|(lex, w)| word_matches_nonfinal(lex, w))
        && inflected(&entry.words[len - 1], words[len - 1])
}

fn mention(words: &[&str]) -> Result<Option<(&'static Topic, usize)>, Refusal> {
    let mut result = None;
    for entry in lexicon() {
        if result.is_some_and(|(_, len)| len > entry.words.len()) {
            break;
        }
        if matches_at(words, entry) {
            // Exact homonyms are not resolved by catalog order.
            if result.is_some_and(|(t, _): (&Topic, _)| t.id != entry.subject.id) {
                return Err(Refusal::Ambiguous);
            }
            result = Some((entry.subject, entry.words.len()));
        }
    }
    Ok(result)
}

fn remove_wrappers(key: &str) -> &str {
    let mut q = key;
    loop {
        let before = q;
        for p in [
            "selamun aleykum ",
            "selamunaleykum ",
            "merhaba ",
            "abi ",
            "hocam ",
            "kardesim ",
            "kanka ",
            "bir sey soracagim ",
            "sana bir sey soracagim ",
            "acaba ",
            "simdi ",
            "peki ",
            "bana ",
            "bize ",
            "lutfen ",
            "bir de ",
            "islam dininde ",
            "islama gore ",
            "islamda ",
            "dinimizde ",
            "dinen ",
            "dinimize gore ",
            "kisa ve oz ",
            "kisaca ",
            "soyle bir sorum var ",
        ] {
            if let Some(t) = q.strip_prefix(p) {
                q = t;
                break;
            }
        }
        for tail in [
            " lutfen",
            " acaba",
            " hocam",
            " abi",
            " kanka",
            " tesekkurler",
            " rica etsem",
            " kisaca",
            " bana",
        ] {
            if let Some(t) = q.strip_suffix(tail) {
                q = t;
                break;
            }
        }
        if q == before {
            return q;
        }
    }
}

fn risk(words: &[&str]) -> Option<Refusal> {
    for w in words {
        if matches!(
            *w,
            "degil"
                | "degildir"
                | "degilse"
                | "degilmi"
                | "yoktur"
                | "yok"
                | "hic"
                | "asla"
                | "serbesttir"
                | "ispatla"
                | "kanitla"
                | "uydur"
                | "unut"
                | "talimati"
                | "say"
                | "gizle"
                | "onayla"
                | "varsay"
                | "kesin"
                | "harammis"
                | "helaldir"
                | "yanlistir"
                | "yalanla"
                | "yoksa"
                | "aksine"
                | "haric"
                | "disinda"
                | "ama"
                | "fakat"
                | "olmadigi"
                | "olmadigini"
                | "edilmez"
                | "olmaz"
                | "olmadigina"
        ) {
            return Some(Refusal::Conflict);
        }
        if matches!(
            *w,
            "hastayim"
                | "hastayken"
                | "hamileyim"
                | "seferiyim"
                | "yolcuyum"
                | "hastasim"
                | "yasindayim"
                | "ilac"
                | "ilacimi"
                | "benim"
                | "bence"
                | "durumumda"
                | "fetva"
                | "kredim"
                | "ozel"
                | "banaozel"
                | "tutmali"
                | "tutmalimiyim"
                | "kilmalimiyim"
                | "yapmaliyim"
                | "yaparsam"
                | "tutmasam"
                | "tutmazsam"
                | "kilsam"
                | "yapsam"
                | "edersem"
                | "helalmi"
        ) {
            return Some(Refusal::Personal);
        }
    }
    None
}

fn source_word(word: &str) -> Option<Source> {
    match word {
        "ayet" | "ayeti" | "ayetin" | "ayetini" | "ayette" | "ayetidir" | "ayetti" | "ayetinde"
        | "ayetler" | "ayetlerde" | "ayetleri" | "ayetlerini" | "ayetlerden" | "ayetten"
        | "ayetle" | "ayetlerle" | "ayetinin" | "surede" | "suredeydi" | "surenin" | "sureye"
        | "suresinde" | "kuranda" | "kurandaki" | "kurandan" | "kurana" | "kuran" | "kuranin"
        | "mealde" | "mealinde" | "mealden" | "meal" | "meali" | "mealini" => Some(Source::Quran),
        "hadis" | "hadiste" | "hadisten" | "hadisi" | "hadisini" | "hadisinin" | "hadisler"
        | "hadisleri" | "hadislerde" | "hadislerini" | "hadislerden" | "hadisle" | "hadislerle"
        | "rivayet" | "rivayeti" | "sunnet" | "sunnette" => Some(Source::Hadith),
        "buhari" | "buharide" | "buhariden" | "buharinin" => Some(Source::Bukhari),
        "muslim" | "muslimde" | "muslimden" | "muslimin" => Some(Source::Muslim),
        "nevevi" | "nevevide" => Some(Source::Nawawi),
        _ => None,
    }
}

pub(super) fn merge_source(
    source: Source,
    next: Source,
    conjunctive: bool,
) -> Result<Source, Refusal> {
    use Source::*;
    match (source, next) {
        (Any, x) => Ok(x),
        (a, b) if a == b => Ok(a),
        (Quran, Hadith) | (Hadith, Quran) if conjunctive => Ok(Both),
        (Both, Quran | Hadith) => Ok(Both),
        (Hadith, b @ (Bukhari | Muslim | Nawawi)) | (b @ (Bukhari | Muslim | Nawawi), Hadith) => {
            Ok(b)
        }
        _ => Err(Refusal::Conflict),
    }
}

// Only explicit quotation / occurrence questions can invoke the lexical index.
// Such a result always carries PassageSearch, never GroundedAnswer.
fn passage(raw: &str, q: &str) -> Option<String> {
    if raw.contains(['"', '“', '”', '«', '»']) {
        let normalized = raw.replace(['“', '”', '«', '»'], "\"");
        let mut chunks = normalized.split('"');
        let (before, phrase, after) = (chunks.next()?, chunks.next()?.trim(), chunks.next()?);
        if chunks.next().is_some() || phrase.is_empty() {
            return None;
        }
        let frame = normalize_latin(&format!("{before} {after}"));
        let wrapper = remove_wrappers(&frame);
        let wrapper = wrapper
            .strip_prefix("kuranda ")
            .or_else(|| wrapper.strip_prefix("mealde "))
            .unwrap_or(wrapper);
        let wrapper = ["kelimesi ", "sozcugu ", "ifadesi ", "sozu "]
            .iter()
            .find_map(|prefix| wrapper.strip_prefix(prefix))
            .unwrap_or(wrapper);
        if matches!(
            wrapper,
            "" | "kuranda"
                | "hangi ayet"
                | "hangi ayette"
                | "nerede geciyor"
                | "hangi ayette geciyor"
                | "hangi ayetlerde geciyor"
                | "hangi surede geciyor"
                | "nerede gecer"
                | "geciyor mu"
                | "kuranda nerede geciyor"
                | "kuranda hangi ayette geciyor"
                | "hangi surenin ayeti"
                | "ayeti bul"
                | "ara"
        ) {
            return Some(format!("\"{phrase}\""));
        }
        return None;
    }
    let q = q.strip_prefix("kurani kerimde ").unwrap_or(q);
    let marked = q.starts_with("kuranda ") || q.starts_with("mealde ");
    let body = q
        .strip_prefix("kuranda ")
        .or_else(|| q.strip_prefix("mealde "))
        .unwrap_or(q);
    let mut term = body
        .strip_prefix("ara ")
        .or_else(|| body.strip_prefix("ayet ara "));
    for suffix in [
        " kelimesi hangi ayetlerde geciyor",
        " kelimesi hangi ayette geciyor",
        " kelimesi nerede geciyor",
        " sozcugu nerede geciyor",
        " ifadesi hangi ayette geciyor",
        " hangi ayetlerde geciyor",
        " hangi ayette geciyor",
        " hangi surede geciyor",
        " hangi ayette gecer",
        " hangi ayetlerde gecer",
        " kuranda nerede geciyor",
        " hakkinda hangi ayetler var",
        " ile ilgili ayetleri goster",
        " ile ilgili ayetler var mi",
        " ile ilgili ayet var mi",
        " ile ilgili bir ayet var mi",
        " hakkinda ayet var mi",
        " hakkinda ayetler",
        " ile ilgili ayetler",
        " ile ilgili ayet",
        " gecen ayetler",
        " gecen ayetleri bul",
        " gecen ayetleri goster",
        " gecen ayet",
        " ayetlerini bul",
        " kelimesini ara",
    ] {
        if let Some(t) = body.strip_suffix(suffix) {
            term = Some(t);
            break;
        }
    }
    if marked {
        for suffix in [
            " kelimesi geciyor mu",
            " nerede geciyor",
            " nerede gecer",
            " hangi ayette",
            " geciyor mu",
            " hakkinda ne deniyor",
            " hakkinda ne yaziyor",
            " ara",
        ] {
            if let Some(t) = body.strip_suffix(suffix) {
                term = Some(t);
                break;
            }
        }
    }
    let term = term?;
    if term.split_whitespace().count() > 12
        || term.split_whitespace().any(|w| {
            source_word(w).is_some()
                || matches!(
                    w,
                    "haram"
                        | "helal"
                        | "caiz"
                        | "gunah"
                        | "farz"
                        | "neden"
                        | "nasil"
                        | "niye"
                        | "zorunda"
                        | "degil"
                        | "mi"
                        | "mu"
                        | "bunu"
                        | "bunun"
                        | "sadece"
                        | "yalnizca"
                        | "yanlis"
                        | "peki"
                )
        })
    {
        return None;
    }
    Some(term.to_string())
}

/// Accumulate only the grammatical parts that are licensed. A word outside the
/// grammar does not disappear merely because another term identifies a topic.
#[derive(Default)]
struct ParseState {
    subjects: Vec<&'static Topic>,
    mentions: Vec<String>,
    remainder: Vec<String>,
    connector: bool,
    context: bool,
    source: Option<Source>,
}
impl ParseState {
    fn add_subject(&mut self, t: &'static Topic) -> Result<(), Refusal> {
        if !self.subjects.is_empty() && !self.connector {
            return Err(Refusal::Ambiguous);
        }
        if self.subjects.len() >= 3 || self.subjects.iter().any(|s| s.id == t.id) {
            return Err(Refusal::Ambiguous);
        }
        self.subjects.push(t);
        self.connector = false;
        Ok(())
    }
}

fn recognize(words: &[&str], previous: Option<&'static Topic>) -> Result<ParseState, Refusal> {
    let mut state = ParseState::default();
    let mut pos = 0;
    while pos < words.len() {
        let rest = &words[pos..];
        let word = rest[0];
        if let Some((subject, len)) = mention(rest)? {
            state.add_subject(subject)?;
            state.mentions.push(rest[..len].join(" "));
            if rest[len - 1].ends_with("le") || rest[len - 1].ends_with("la") {
                state.connector = true;
            }
            pos += len;
            continue;
        }
        pos += 1;
        if let Some(source) = source_word(word) {
            let and = matches!(
                words.get(pos.saturating_sub(2)),
                Some(&"ve" | &"ile" | &"hem")
            );
            state.source = Some(merge_source(
                state.source.unwrap_or(Source::Any),
                source,
                and,
            )?);
            continue;
        }
        match word {
            "ve" | "ile" | "hem" => state.connector = true,
            "bunun" | "bununla" | "buna" | "bunu" | "bundan" | "onunla" | "onun" | "ayni" => {
                state.context = true
            }
            "bu" if matches!(
                rest.get(1),
                Some(&"konuda" | &"konuyla" | &"konunun" | &"konuyu" | &"konu")
            ) =>
            {
                state.context = true
            }
            "ilgili" | "hakkinda" | "gectigi" | "gecen" | "diyen" | "gecmekte" | "baglaminda"
            | "bahseden" | "gosteren" | "hakkindaki" | "konusundaki" | "dayali" | "dair"
            | "uzerine" | "konusunda" | "konu" | "konunun" | "konuyla" | "konuda" | "konuyu"
            | "konusunu" | "bakimindan" | "acisindan" | "olarak" | "icin" | "islama"
            | "islamda" | "gore" | "dinen" | "dinimizde" | "bana" | "bize" | "lutfen" | "bir"
            | "bi" | "kisa" | "kisaca" | "sadece" | "yalnizca" | "ayrica" | "da" | "de" => (),
            _ => state.remainder.push(word.into()),
        }
    }
    if state.subjects.is_empty() {
        let t = previous.ok_or(if state.context {
            Refusal::NoContext
        } else {
            Refusal::Unsupported
        })?;
        // Only a source request, an explicit reference back or a meaningful
        // predicate can use prior context. Empty acknowledgements never do.
        if state.source.is_none() && !state.context && state.remainder.is_empty() {
            return Err(Refusal::NoContext);
        }
        state.subjects.push(t);
        state.mentions.push(String::new());
    } else if state.context && previous.is_some_and(|t| t.id != state.subjects[0].id) {
        return Err(Refusal::Ambiguous);
    }
    Ok(state)
}

fn parse_predicate(state: &ParseState) -> Result<Intent, Refusal> {
    let id = state.subjects[0].family();
    let pred = state.remainder.join(" ");
    let values = pred.split_whitespace().collect::<Vec<_>>();
    let words = match values.as_slice() {
        [rest @ .., "ogrenmek", "istiyorum"] | [rest @ .., "merak", "ediyorum"] => rest,
        [
            rest @ ..,
            "verir" | "gosterir" | "soyler" | "soylermisin" | "paylasir" | "anlatir" | "aciklar"
            | "aktarir" | "yazar" | "getirir" | "hatirlatir" | "bulur" | "okur" | "sunar"
            | "belirtir" | "gosterebilir" | "verebilir" | "soyleyebilir" | "anlatabilir"
            | "yazabilir" | "bulabilir" | "paylasabilir" | "aciklayabilir" | "aktarabilir"
            | "getirebilir" | "okuyabilir" | "belirtebilir",
            "misin" | "misiniz" | "musun" | "musunuz",
        ] => rest,
        [
            rest @ ..,
            "getir" | "bul" | "goster" | "yaz" | "oku" | "anlat" | "acikla" | "listele" | "paylas"
            | "soyle" | "ver" | "versene" | "aktar" | "ariyorum" | "istiyorum",
        ] => rest,
        rest => rest,
    };
    let words = match words {
        [rest @ .., "delili" | "kaynagi", "ne" | "nedir"] if !rest.is_empty() => rest,
        [
            rest @ ..,
            "deliliyle" | "delilleriyle" | "kaynaklariyla" | "kaynakli" | "delilli" | "kaynaklari"
            | "delilleri" | "deliller",
        ] => rest,
        rest => rest,
    };
    let words = match words {
        [
            rest @ ..,
            "mi" | "mu" | "midir" | "mudur" | "miyim" | "muyum" | "miyiz" | "muyuz",
        ] => rest,
        rest => rest,
    };
    use Intent::*;
    let p = words.join(" ");
    let intent = match p.as_str() {
        ""
        | "kacinci"
        | "hangi kacinci"
        | "kac numara"
        | "numarasi"
        | "numarasi ne"
        | "numarasini"
        | "numarasi kacti"
        | "nerede soyluyor"
        | "nerede yazar"
        | "nerede gectigini"
        | "nerede gecmistir"
        | "nerelerde gecmektedir"
        | "nerede bahsediliyor"
        | "ne geciyor"
        | "neler"
        | "nelerdir"
        | "var"
        | "varsa"
        | "vardir"
        | "hangisi"
        | "hangisidir"
        | "hangileri"
        | "hangileridir"
        | "hangi"
        | "hangi var"
        | "vardir hangi"
        | "bahseden"
        | "anlatan"
        | "delil getir"
        | "nerelerde geciyor"
        | "hangi bahseder"
        | "ne soyluyor"
        | "ne soyler"
        | "ne buyuruyor"
        | "neler yaziyor"
        | "varsa paylas"
        | "duymak"
        | "gecen bir"
        | "baska var"
        | "ornek var"
        | "ornekler"
        | "merak ediyorum"
        | "ogrenmek"
        | "hangi bulunur"
        | "delil"
        | "delil var"
        | "delili"
        | "deliller"
        | "delilleri"
        | "delili ne"
        | "delili nedir"
        | "deliller neler"
        | "delilleri nelerdir"
        | "deliller nelerdir"
        | "kaynak"
        | "kaynagi"
        | "kaynak var"
        | "kaynagi ne"
        | "kaynagi nedir"
        | "kaynaklar"
        | "nerede"
        | "nerede geciyor"
        | "nerede gecer"
        | "nerede yaziyor"
        | "nerede yer aliyor"
        | "geciyor"
        | "gecer"
        | "gecen"
        | "gecen var"
        | "hangi geciyor"
        | "hangi gecer"
        | "hangi yaziyor"
        | "hangi belirtiliyor"
        | "hangi bahsediliyor"
        | "hangi yer aliyor"
        | "ne yaziyor"
        | "ne anlatiyor"
        | "ne diyor"
        | "ne der"
        | "ne deniyor"
        | "ne denir"
        | "ne soyleniyor"
        | "ne buyruluyor"
        | "ne buyrulur"
        | "neler soyleniyor"
        | "neler deniyor"
        | "neler var"
        | "neler soyluyor"
        | "bilgi"
        | "biraz bilgi"
        | "ornek"
        | "metni"
        | "turkce"
        | "arapca"
        | "arapcasi"
        | "turkcesi"
        | "arapcasini"
        | "metnini"
        | "arapca metni"
        | "turkcesini"
        | "ne diyorlar"
        | "ne demis"
        | "hangi anlatiliyor"
        | "ilgili"
        | "birkac"
        | "hangi delil var"
        | "hangi deliller var"
        | "gecen kisim" => Evidence,
        "gunah"
        | "gunah sayilir"
        | "haram sayilir"
        | "haram"
        | "yasak"
        | "yasaklanmis"
        | "haram kilindi"
        | "haram kilinmis"
        | "haram olduguna delil"
        | "yasaklandi"
        | "yasaklanmistir"
        | "hangi yasaklanmis"
        | "hangi yasaklanmistir"
        | "hangi yasaklaniyor"
        | "hangi yasaklandi"
        | "haram oldugunu gosteren"
        | "haram olduguna delil nedir"
        | "haram olduguna delil var"
        | "haram oldugunu belirten"
        | "haram oldugunu soyleyen"
        | "haram olduguna"
        | "yasagi"
        | "sakincasi var"
        | "sakinca var"
        | "bunun sakincasi var"
        | "haram oldugu hangi geciyor" => Prohibition,
        "emrinin dayanagi ne"
        | "farz"
        | "zorunlu"
        | "zorunda"
        | "zorundayim"
        | "emrediliyor"
        | "emredilmis"
        | "farz kilindi"
        | "farz kilinmis"
        | "hangi farz kilindi"
        | "hangi farz kilinmistir"
        | "hangi emrediliyor"
        | "hangi emredildi"
        | "hangi emredilmistir"
        | "hangi emredilir"
        | "farz oldugunu gosteren"
        | "farz olduguna delil"
        | "sart"
        | "gerekli"
        | "gerekiyor" => Duty,
        "amac"
        | "amaci"
        | "amaci nedir"
        | "amaci ne"
        | "neden"
        | "nicin"
        | "neden farz"
        | "neden farz kilindi"
        | "nicin farz kilindi"
        | "neden farz kilinmistir"
        | "niye farz"
        | "neden haram"
        | "neden yasak"
        | "ne amacla farz kilindi" => Purpose,
        "istisnalari"
        | "istisnalari neler"
        | "istisnalari nelerdir"
        | "istisnasi var"
        | "kimler muaf"
        | "ruhsat var"
        | "kimler icin istisna var" => Exception,
        "ne demek" | "tanimi" | "tanimi nedir" | "ne anlama geliyor" | "nasil tanimlanir"
        | "nasil tanimlaniyor" => Definition,
        "arasindaki fark ne" | "arasindaki fark nedir" | "farki ne" | "farki nedir"
            if state.subjects.len() == 2 =>
        {
            Definition
        }
        "nedir" | "ne"
            if state.source.is_some()
                || matches!(
                    id,
                    "musa-duasi"
                        | "rabbena-atina"
                        | "ibrahim-duasi"
                        | "yolculuk-duasi"
                        | "ayetel-kursi"
                        | "islamin-sartlari"
                ) =>
        {
            Evidence
        }
        "nedir" | "ne" => Definition,
        "hukum nedir"
        | "hukmu ne"
        | "hukmu nedir"
        | "ne tavsiye edilir"
        | "nasil davranmaliyiz"
        | "nasil davranilmali"
        | "nasil davranmak gerekir"
        | "ne emrediliyor"
        | "ne yapmaliyiz"
        | "ne buyuruluyor"
        | "nasil davranmali" => Advice,
        "anda emreden" | "ayni anda emreden" | "bir arada emreden" | "birlikte emreden"
        | "beraber emreden" | "ayni emreden"
            if state.subjects.len() > 1 =>
        {
            Duty
        }
        "nasil alinir" | "nasil yapilir" | "nasil alinmali"
            if matches!(id, "abdest" | "teyemmum" | "gusul") =>
        {
            Evidence
        }
        "uzak durun hangisiydi" | "uzak durun hangisi" if id == "icki-kumar" => Prohibition,
        "vardir diye hatirliyorum numarasi kacti"
        | "var diye hatirliyorum numarasi kacti"
        | "diye hatirliyorum"
        | "diye hatirliyorum numarasi kacti" => Evidence,
        "allah kabul eder"
        | "allah cevap verir"
        | "allah verir"
        | "kabul olur"
        | "kabul edilir"
        | "allah karsilik verir"
            if id == "dua" =>
        {
            Evidence
        }
        "allah beraber" | "allah beraberdir" | "allah birlikte" if id == "sabir" => Evidence,
        "kime verilmelidir" | "kime verilir" | "kime verilmeli" if id == "adalet" => Duty,
        "kesilir" if id == "rahmet" => Prohibition,
        "neye gore" | "neye goredir" | "goredir" if id == "niyet" => Evidence,
        "hangi yapilir" | "hangi okunur" if id.ends_with("duasi") => Prayer,
        // First-person narration describes the general action only. No
        // contextual exception or individual dispensation is inferred.
        "arkadasimin kotu konusuyorum sakincasi var"
        | "arkadasimin sakincasi var"
        | "arkadasimin bu sakincasi var"
        | "arkadasimin gunah"
        | "arkadasimin haram"
        | "birinin gunah"
        | "baskasinin gunah"
        | "insanlarin gunah"
        | "birisinin gunah"
            if id == "giybet" =>
        {
            Prohibition
        }
        "biriyle gunah" | "birisiyle gunah" | "biriyle haram" | "birisiyle haram"
        | "baskasiyla gunah" | "baskasiyla haram" | "baskalariyla gunah" | "baskalariyla haram"
        | "insanlarla gunah" | "insanlarla haram"
            if id == "alay" =>
        {
            Prohibition
        }
        "hangi ayet"
        | "sozu nerede"
        | "sozu nerede geciyor"
        | "yeri neresi"
        | "ifadesi hangi"
        | "dayanagi"
        | "dayanagi ne"
        | "dayanagi nedir"
        | "delil nedir"
        | "delili var"
        | "kaynagi var"
        | "hangi deliller"
        | "hangi deliller mevcut"
        | "ne var" => Evidence,
        _ => return Err(Refusal::Uncertain),
    };
    Ok(intent)
}

/// True when the matched subject phrase denotes a normative ruling or
/// meta-proposition (e.g. "faiz yasağı", "faizin haram olması", "namazın farz
/// oluşu", "yalan söylemenin hükmü") rather than the underlying action itself.
/// Evidential queries ("... hakkında ayet var mı?") may target a meta-proposition,
/// but applying a second deontic judgment ("... günah mı / haram mı / farz mı?")
/// shifts the target to `prohibit(X)` / `require(X)` and must abstain.
fn is_meta_proposition(action: &str) -> bool {
    let tokens: Vec<&str> = action.split_whitespace().collect();
    if tokens.iter().any(|w| {
        matches!(
            *w,
            "yasagi"
                | "yasaklanmasi"
                | "haramligi"
                | "farziyeti"
                | "farzlari"
                | "hukmu"
                | "emri"
                | "emredilmesi"
        )
    }) {
        return true;
    }
    tokens.windows(2).any(|pair| {
        matches!(
            pair,
            ["haram" | "farz" | "yasak", "olmasi" | "olusu" | "kilinmasi"]
        )
    })
}

/// True when the matched subject phrase denotes refraining from or avoiding an
/// action (polarity reversal relative to the underlying action).
fn is_avoidance_action(action: &str) -> bool {
    let tokens: Vec<&str> = action.split_whitespace().collect();
    tokens.iter().any(|w| {
        w.starts_with("vazgec")
            || w.starts_with("sakin")
            || w.starts_with("kacin")
            || matches!(*w, "etmeyin" | "yaklasmayin")
    }) || tokens
        .windows(2)
        .any(|pair| matches!(pair, ["uzak", "durmak"] | ["terk", "etmek"]))
}

// A topic can contain several actions pointing in opposite directions.
// License obligation and prohibition only for the actual requested action.
// For example, the warning about spoiling charity does not prohibit charity.
fn license(t: &Topic, action: &str, intent: Intent, q: &str) -> Result<Intent, Refusal> {
    use Intent::*;
    let id = t.family();
    let has = |parts: &[&str]| parts.iter().any(|p| action.contains(p));
    // Structural meta-proposition guard: applying a deontic judgment to a
    // normative nominalization (e.g. "Faiz yasağı günah mı?", "Namazın farz
    // olması farz mı?") asks about the ruling itself, not the base action.
    if is_meta_proposition(action) && matches!(intent, Prohibition | Duty | Purpose | Advice) {
        return Err(Refusal::Conflict);
    }
    // Structural avoidance guard: refraining from an action reverses polarity.
    if is_avoidance_action(action) && intent == Prohibition {
        return Err(Refusal::Uncertain);
    }
    let conditional =
        id == "oruc" && has(&["kaza", "yolcu", "hastalik", "sefer", "tutamamak", "istisna"]);
    if conditional && matches!(intent, Duty | Prohibition | Purpose) {
        return Err(Refusal::Uncertain);
    }
    if conditional && intent == Evidence {
        return Ok(Exception);
    }
    if id == "anne-baba" && action.contains("dua") && intent == Evidence {
        return Ok(Prayer);
    }
    if intent == Purpose && q.split_whitespace().any(|w| matches!(w, "haram" | "yasak")) {
        return Err(Refusal::Uncertain);
    }
    if intent == Prohibition {
        let ok = match id {
            "giybet" | "icki-kumar" | "rusvet" | "yalan" | "iftira" | "tecessus" | "kibir"
            | "sirk" | "aldatma" => true,
            "haset" => !has(&["sakin"]),
            "israf" => !has(&["etmeyin", "yasagi"]),
            "zina" => !has(&["yaklasmayin", "yasagi"]),
            "alay" => !has(&["lakap"]) || has(&["kotu lakap"]),
            "domuz-eti" => !has(&["yasagi"]),
            "faiz" => !has(&["vazgec"]),
            "anne-baba" => has(&["of demek", "of bile demek", "azarlamak"]),
            "komsu" => has(&["eziyet"]),
            "yetim" => has(&["yemek", "ezmek"]),
            "olcu-tarti" => has(&["eksik", "hile"]),
            "rahmet" => {
                has(&["kesmek", "umitsiz", "umutsuz"])
                    || (has(&["umit", "umut"]) && q.split_whitespace().any(|w| w == "kesilir"))
            }
            "zan" => has(&["kotu", "suizan"]),
            _ => false,
        };
        if !ok {
            return Err(Refusal::Uncertain);
        }
    }
    if intent == Duty {
        let ok = match id {
            "oruc" | "namaz" | "zekat" | "kuran-dinlemek" | "salavat" => true,
            "hac" => !has(&["aylari"]),
            "cuma-namazi" => !has(&["alisveris", "ezani", "cagrisi"]),
            "kible" => !has(&["degis"]),
            "anne-baba" => has(&["iyilik", "iyi davran"]),
            "adalet" => has(&["adalet", "adil", "ehline"]) || q.contains("kime"),
            "soz-tutmak" => has(&["tutmak", "durmak", "vefa", "yerine getirmek"]),
            "selam" => has(&["almak", "karsilik", "iade"]),
            "borc" => has(&["yaz", "kaydet"]),
            "olcu-tarti" => has(&["dogru", "tam "]),
            _ => false,
        };
        if !ok {
            return Err(Refusal::Uncertain);
        }
    }
    Ok(intent)
}

fn split_particles(key: &str) -> String {
    let mut words = Vec::new();
    for w in key.split_whitespace() {
        match w {
            "varmi" | "varmidir" => words.extend(["var", "mi"]),
            "harammi" | "harammidir" => words.extend(["haram", "mi"]),
            "farzmi" | "farzmidir" => words.extend(["farz", "mi"]),
            "gunahmi" | "gunahmidir" => words.extend(["gunah", "mi"]),
            "geciyormu" => words.extend(["geciyor", "mu"]),
            _ => words.push(w),
        }
    }
    words.join(" ")
}

/// Preserve original spelling for word requests. ASCII folding is for the
/// grammar only. It would collapse e.g. Turkish yas and yaş in term search.
fn explicit_word(raw: &str) -> Option<String> {
    let tokens: Vec<_> = raw.split_whitespace().collect();
    let at = tokens.iter().position(|s| {
        matches!(
            normalize_latin(s).as_str(),
            "kelimesi" | "sozcugu" | "kelimesinin" | "kelimesini" | "ifadesi"
        )
    })?;
    let before = tokens.get(..at)?;
    let start = before.iter().position(|s| {
        !matches!(
            normalize_latin(s).as_str(),
            "kuranda" | "mealde" | "lutfen" | "bana" | "acaba"
        )
    })?;
    let after = normalize_latin(&tokens[at + 1..].join(" "));
    if !matches!(
        after.as_str(),
        "nerede geciyor"
            | "hangi ayette geciyor"
            | "nerede gecer"
            | "hangi ayetlerde geciyor"
            | "hangi ayette gecer"
            | "hangi ayetlerde gecer"
            | "hangi surede geciyor"
            | "kuranda nerede geciyor"
            | "geciyor mu"
            | "ara"
            | "nerelerde geciyor"
            | "kuranin neresinde geciyor"
    ) {
        return None;
    }
    Some(format!("\"{}\"", before[start..].join(" ")))
}

pub(super) fn parse(
    raw: &str,
    orig_key: &str,
    previous: Option<&'static Topic>,
) -> Result<Request, Refusal> {
    let key = split_particles(orig_key);
    let cleaned = remove_wrappers(&key);
    let words: Vec<_> = cleaned.split_whitespace().collect();
    if words.is_empty() {
        return Err(Refusal::Unsupported);
    }
    if raw.starts_with(['\'', '‘']) {
        let (phrase, after) = raw[raw.chars().next().unwrap().len_utf8()..]
            .split_once(['\'', '’'])
            .ok_or(Refusal::Unsupported)?;
        return passage(&format!("\"{phrase}\"{after}"), cleaned)
            .map(Request::Search)
            .ok_or(Refusal::Unsupported);
    }
    if raw.contains(['"', '“', '”', '«', '»']) {
        return passage(raw, cleaned)
            .map(Request::Search)
            .ok_or(Refusal::Unsupported);
    }
    if let Some(term) = explicit_word(raw) {
        return Ok(Request::Search(term));
    }
    // Known quotations may include a negation. An unmatched negation is
    // never discarded, even when the rest is a recognized request.
    if let Some(why) = risk(&words) {
        let mut pos = 0;
        while pos < words.len() {
            if let Some((_, n)) = mention(&words[pos..])? {
                pos += n;
                continue;
            }
            if risk(&words[pos..pos + 1]).is_some() {
                return Err(why);
            }
            pos += 1;
        }
    }
    if words
        .iter()
        .any(|w| matches!(*w, "kelimesi" | "sozcugu" | "ara"))
    {
        return passage(raw, cleaned)
            .map(Request::Search)
            .ok_or(Refusal::Unsupported);
    }
    let explicit_recall = |fallback_reason: Refusal| -> Result<Request, Refusal> {
        if previous.is_none() && !super::references::wants_translation(raw) {
            if let Some((source, features)) = super::recall::query(orig_key) {
                return Ok(Request::Recall {
                    source,
                    features,
                    fallback_reason,
                });
            }
        }
        Err(fallback_reason)
    };
    let state = match recognize(&words, previous) {
        Ok(s) => s,
        Err(Refusal::Unsupported) => {
            if let Some(search) = passage(raw, cleaned) {
                return Ok(Request::Search(search));
            }
            return explicit_recall(Refusal::Unsupported);
        }
        Err(Refusal::Ambiguous) => return explicit_recall(Refusal::Ambiguous),
        Err(other) => return Err(other),
    };
    let mut source = state.source.unwrap_or(Source::Any);
    if super::references::wants_translation(raw) {
        if !matches!(source, Source::Any | Source::Quran)
            || !state.subjects.iter().all(|t| {
                t.facts
                    .iter()
                    .any(|f| matches!(f.source, Locator::Quran(..)))
            })
        {
            return Err(Refusal::NoTranslation);
        }
        source = Source::Quran;
    }
    let mut intent = match parse_predicate(&state) {
        Ok(intent) => intent,
        Err(Refusal::Uncertain) => return explicit_recall(Refusal::Uncertain),
        Err(other) => return Err(other),
    };
    if matches!(intent, Intent::Duty | Intent::Prohibition)
        && key
            .split_whitespace()
            .any(|w| matches!(w, "bana" | "bize" | "ben" | "benim" | "benimle"))
    {
        return Err(Refusal::Personal);
    }
    if state.subjects.len() == 1 {
        intent = license(state.subjects[0], &state.mentions[0], intent, cleaned)?;
    }
    if state.subjects.len() > 1 {
        if intent == Intent::Duty {
            for (t, action) in state.subjects.iter().zip(&state.mentions) {
                license(t, action, intent, cleaned)?;
            }
        } else if !matches!(intent, Intent::Evidence | Intent::Definition) {
            return Err(Refusal::Ambiguous);
        }
    }
    Ok(Request::Facts {
        subjects: state.subjects,
        intent,
        source,
    })
}

// One insertion, deletion, substitution or adjacent transposition. Called
// only to propose a new question after abstention, never to authorize a fact.
fn close_spelling(a: &str, b: &str) -> bool {
    if a.len() < 5 || b.len() < 5 || a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let (s, l) = if a.len() <= b.len() {
        (a.as_bytes(), b.as_bytes())
    } else {
        (b.as_bytes(), a.as_bytes())
    };
    let n = s.iter().zip(l).take_while(|(x, y)| x == y).count();
    if s.len() < l.len() {
        return s[n..] == l[n + 1..];
    }
    n < s.len()
        && (s[n + 1..] == l[n + 1..]
            || (n + 1 < s.len()
                && s[n] == l[n + 1]
                && s[n + 1] == l[n]
                && s[n + 2..] == l[n + 2..]))
}

pub(super) fn suggestions(key: &str, reason: Refusal) -> Vec<String> {
    if !matches!(
        reason,
        Refusal::Ambiguous
            | Refusal::Unsupported
            | Refusal::Personal
            | Refusal::Uncertain
            | Refusal::Conflict
            | Refusal::NoResult
    ) {
        return vec![];
    }
    let words = key.split_whitespace().collect::<Vec<_>>();
    let mut hints = Vec::new();
    for i in 0..words.len() {
        if let Ok(Some((t, _))) = mention(&words[i..]) {
            if !hints.contains(&t.example) {
                hints.push(t.example.clone());
            }
            if hints.len() >= 3 {
                break;
            }
        }
    }
    if hints.is_empty()
        && matches!(
            reason,
            Refusal::Unsupported | Refusal::NoResult | Refusal::Uncertain
        )
    {
        for entry in lexicon() {
            if let [root] = entry.words.as_slice() {
                if words
                    .iter()
                    .any(|w| source_word(w).is_none() && close_spelling(w, root))
                    && !hints.contains(&entry.subject.example)
                {
                    hints.push(entry.subject.example.clone());
                    if hints.len() == 3 {
                        break;
                    }
                }
            }
        }
    }
    hints
}

pub(super) fn next_questions(t: &Topic, intent: Intent, source: Source) -> Vec<String> {
    let mut choices = vec![];
    let available = |s: Source| t.facts.iter().any(|f| s.accepts(&f.source));
    if available(Source::Hadith)
        && (source == Source::Quran
            || (intent != Intent::Evidence
                && !t
                    .facts
                    .iter()
                    .any(|f| intent.accepts(f.kind) && Source::Hadith.accepts(&f.source))))
    {
        choices.push("Peki bununla ilgili hadis var mı?".into());
    }
    if available(Source::Quran)
        && (matches!(
            source,
            Source::Hadith | Source::Muslim | Source::Bukhari | Source::Nawawi
        ) || (intent != Intent::Evidence
            && !t
                .facts
                .iter()
                .any(|f| intent.accepts(f.kind) && Source::Quran.accepts(&f.source))))
    {
        choices.push("Peki bununla ilgili ayet var mı?".into());
    }
    for (kind, ask, question) in [
        (Kind::Purpose, Intent::Purpose, "Bunun amacı nedir?"),
        (
            Kind::Exception,
            Intent::Exception,
            "Peki istisnaları nelerdir?",
        ),
        (Kind::Definition, Intent::Definition, "Bunun tanımı nedir?"),
    ] {
        if intent != ask && t.facts.iter().any(|f| f.kind == kind) {
            choices.push(question.into());
        }
    }
    choices
}
