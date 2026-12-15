//! Passage recall from a description, independent of topic resolution.
//! A match is a candidate text, never a judgment. Every content feature must
//! occur in the same source. Negation, unlicensed modality and edition filters
//! must not be lost as stop words.
use super::{Locator, TakhrijEngine, language::Source, topics};
use crate::normalize::normalize_latin;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

struct Document {
    locator: Locator,
    terms: BTreeSet<String>,
    summary: BTreeSet<String>,
}

struct Index {
    docs: Vec<Document>,
    postings: BTreeMap<String, Vec<usize>>,
}

impl Index {
    fn build(engine: &TakhrijEngine) -> Self {
        let mut docs = Vec::<Document>::new();
        let mut ids = BTreeMap::new();
        for verse in &engine.corpus.verses {
            let v = &verse.verse;
            let loc = Locator::Quran(v.surah, v.ayah);
            let normalized = normalize_latin(&v.text_tr);
            ids.insert(loc.clone(), docs.len());
            docs.push(Document {
                locator: loc,
                terms: concepts(&normalized),
                summary: BTreeSet::new(),
            });
        }
        // A Turkish descriptor of an Arabic hadith comes only from a sourced
        // fact whose quote is present in the exact edition. Never index prompts.
        for t in topics().iter().filter(|t| t.id == t.family()) {
            for fact in &t.facts {
                let mut records = vec![];
                if engine
                    .append_evidence(fact.source.clone(), &mut records)
                    .is_none()
                    || records.len() != 1
                {
                    continue;
                }
                let item = &records[0];
                if item.locator != fact.source
                    || fact.anchor.is_empty()
                    || !item
                        .translation_tr
                        .as_ref()
                        .unwrap_or(&item.arabic)
                        .contains(&fact.anchor)
                {
                    continue;
                }
                let id = *ids.entry(fact.source.clone()).or_insert_with(|| {
                    let idx = docs.len();
                    docs.push(Document {
                        locator: fact.source.clone(),
                        terms: BTreeSet::new(),
                        summary: BTreeSet::new(),
                    });
                    idx
                });
                let features = concepts(&normalize_latin(&fact.text));
                docs[id].terms.extend(features.iter().cloned());
                docs[id].summary.extend(features);
            }
        }
        let mut postings = BTreeMap::<String, Vec<usize>>::new();
        for (i, d) in docs.iter().enumerate() {
            for term in &d.terms {
                postings.entry(term.clone()).or_default().push(i);
            }
        }
        Self { docs, postings }
    }
}

// Roots with spelling alternations and near-synonyms used in source searches.
// These only suggest passages. They cannot license the normative-answer path.
const ROOTS: &[&[&str]] = &[
    &["giybet", "dedikodu", "cekistir", "cekistirme"],
    &["oruc", "orucu"],
    &["niyet", "niyetli"],
    &["amel", "eylem"],
    &["emir", "emr", "emred", "emri", "emre"],
    &["alisveris", "ticaret"],
    &["faiz", "riba"],
    &["icki", "alkol", "sarap"],
    &["anne", "ana", "ebeveyn"],
    &["baba", "peder"],
    &["merhamet", "acimak", "sefkat", "aci", "merhametli"],
    &[
        "sabir",
        "sabr",
        "sabred",
        "sabret",
        "sabreden",
        "sabredenler",
    ],
    &["yardim", "medet", "destek", "yardimlas"],
    &["dua", "yakar", "duasi", "duay", "dualar", "duam"],
    &["emanet"],
    &["ehil", "ehli", "ehline", "layik"],
    &["rahmet"],
    &["umit", "umut", "umid", "umud"],
    &["kolaylik", "kolaylig"],
    &[
        "zorluk",
        "gucluk",
        "zorlug",
        "guclug",
        "zorlastir",
        "mesakkat",
    ],
    &["musa"],
    &["dil", "dilim", "dili", "dilin"],
    &["coz", "cozul", "cozsun"],
    &["kardes", "kardeslik"],
    &["duzelt", "baristir", "islah"],
    &["mumin", "inanan"],
    &["borc", "borclu"],
    &["sure", "zaman", "muhlet", "vade"],
    &["darlik", "darlig", "zorlani", "sikinti", "darda", "zorda"],
    &["yazi", "yaziy", "kaydet", "yazil", "yazili", "kayda"],
    &["ofke", "kizgin", "sinirlen"],
    &["affet", "affed", "bagisla"],
    &["insan", "kisi", "kimse", "birbirleri"],
    &["sahit", "tanik", "sahitlik"],
    &["dusmanlik", "kin"],
    &["topluluk", "kavm", "kavim", "toplulug"],
    &["adalet", "adil", "dogru", "adaletli"],
    &["abdest"],
    &["yika", "yikan"],
    &["zikr", "zikir", "zikre", "anmak", "anil", "anma"],
    &["kalp", "kalb", "gonul", "gonl", "kalbi", "yurek"],
    &["huzur", "tatmin", "sukun", "mutmain"],
    &["ilim", "ilm", "bilgi", "ilmi", "ilmim"],
    &["artir", "arttir", "cogalt"],
    &["ev", "evin", "evler", "evine"],
    &["gir", "girme", "giri", "gird"],
    &["selam"],
    &["fasik", "fasig"],
    &["haber"],
    &["arastir", "incele", "sorustur"],
    &[
        "tani",
        "tanis",
        "taniyalim",
        "tanima",
        "taninmas",
        "taninmasi",
        "taninir",
        "taniy",
        "taniyin",
    ],
    &["millet", "ulus"],
    &["kabile"],
    &["ayir", "ayril", "ayri", "boldu"],
    &["cagri", "cagir", "cagr", "ezan"],
    &["birak", "terket"],
    &["ogren", "aramak", "arayan"],
    &["ogret"],
    &["hayirli"],
    &["komsu"],
    &["eziyet", "incit", "uzme", "zarar"],
    &["misafir", "konuk"],
    &["ikram", "agirla"],
    &["guclu", "kuvvetli", "pehlivan"],
    &["suphe", "subhe", "suphel"],
    &["kolaylastir"],
    &["nasihat", "ogut"],
    &["cennet"],
    &["yol", "yola", "yolun", "yolu"],
    &["sev", "sevdig", "sevme", "istemekle", "istedig"],
    &["dinde", "din", "dinin", "dini"],
    &["zekat"],
    &["namaz"],
    &["yut", "yutma", "yutar", "yutup"],
    &["kumar"],
    &["uzak", "kacin", "sakin", "uzaklas"],
    &["kurani", "kuran"],
    &["israf"],
    &["kibir", "kibr"],
    &["surekli", "devamli"],
    &["musluman"],
    &["iftira"],
    &["guven", "emin", "guvende"],
    &["kal", "kalan", "kalir"],
    &["tanimak", "taniyi"],
    &["ayni", "esit"],
    &["zinaya", "zina", "zinay"],
    &["yaklas"],
    &["ilmimiz"],
    &["tevbe", "tovbe"],
    &["kesmeme", "kesmemey", "kesmey", "kesmesin"],
    &["getir", "getird", "getirinc"],
    &["dogruluk", "dogrulug"],
    &[
        "takma", "takmay", "takar", "takilan", "cagirmay", "cagrilma",
    ],
    &[
        "verme", "vermek", "vermes", "vermen", "veril", "vererek", "verir", "teslim",
    ],
    &["gecir", "gecirmek", "geciril"],
    &["istek", "istey", "isteme"],
    &["bulun", "bulmas", "buldug"],
    &["duyulan", "duydug"],
    &["engellememe", "engellemem", "verilmeme", "sevketmesin"],
    &["hakim", "tutan", "tutabil"],
    &["git", "giren", "cikan", "giden"],
    &["zor", "guclugun"],
    &["tekrar", "tekrarla"],
    &["nimet", "nimetler"],
    &["kalici"],
    &["adim", "adimlar"],
    &["helal", "helalin"],
    &["haram", "haramin"],
    &["sey", "seyler"],
    &["kapali", "gizli"],
    &["sukret", "sukur", "sukr"],
    &["ibadet", "kulluk"],
    &["herkes", "insanlarin"],
    &["izin", "izni", "musade"],
    &["bil", "bilen", "bilmek"],
    &["soyle", "soyleme", "demek"],
    &["bagis", "affetme"],
    &["bagislanma", "magfiret"],
    &["cocuk", "evlat", "cocug"],
];

// Parse the complete tail. A matching stem alone would incorrectly collapse
// sabırsızlık into sabır and huzursuz into huzur. Do not discard negation.
fn inflection(tail: &str) -> bool {
    fn nominal(tail: &str) -> bool {
        let singular = tail
            .strip_prefix("ler")
            .or_else(|| tail.strip_prefix("lar"))
            .unwrap_or(tail);
        [
            "", "im", "um", "imiz", "umuz", "in", "un", "iniz", "unuz", "i", "u", "si", "su",
        ]
        .iter()
        .any(|suffix| {
            singular.strip_prefix(suffix).is_some_and(|case| {
                matches!(
                    case,
                    "" | "dan"
                        | "den"
                        | "ndan"
                        | "nden"
                        | "tan"
                        | "ten"
                        | "da"
                        | "de"
                        | "nda"
                        | "nde"
                        | "ta"
                        | "te"
                        | "la"
                        | "le"
                        | "yla"
                        | "yle"
                        | "a"
                        | "e"
                        | "ya"
                        | "ye"
                        | "na"
                        | "ne"
                        | "yi"
                        | "yu"
                        | "ni"
                        | "nu"
                        | "nin"
                        | "nun"
                        | "in"
                        | "un"
                        | "dir"
                        | "dur"
                        | "tir"
                        | "tur"
                        | "ken"
                        | "sa"
                        | "se"
                        | "ysa"
                        | "yse"
                )
            })
        })
    }
    // Do NOT strip verbal negation suffixes (`-mayın/-meyin`, `-mamak`, `-mamasını`, etc.)
    // onto positive stems; negated forms must keep their distinct negative morphology.
    if tail.starts_with("mayin")
        || tail.starts_with("meyin")
        || tail.starts_with("mayip")
        || tail.starts_with("meyip")
        || tail.starts_with("mayan")
        || tail.starts_with("meyen")
        || tail.starts_with("mayacak")
        || tail.starts_with("meyecek")
        || tail.starts_with("mayacag")
        || tail.starts_with("meyeceg")
        || tail.starts_with("mayiz")
        || tail.starts_with("meyiz")
        || tail.starts_with("mayalim")
        || tail.starts_with("meyelim")
        || tail.starts_with("mam")
        || tail.starts_with("mem")
        || tail.starts_with("maz")
        || tail.starts_with("mez")
        || tail.starts_with("nmam")
        || tail.starts_with("nmem")
        || tail.starts_with("nmay")
        || tail.starts_with("nmey")
        || tail.starts_with("ilmam")
        || tail.starts_with("ilmem")
        || tail.starts_with("ulmam")
        || tail.starts_with("ulmem")
        || matches!(tail, "ma" | "me" | "ilma" | "ilme" | "ulma" | "ulme")
    {
        return false;
    }
    nominal(tail)
        || matches!(
            tail,
            "ir" | "ur"
                | "ar"
                | "er"
                | "r"
                | "iyor"
                | "uyor"
                | "yor"
                | "arak"
                | "erek"
                | "ip"
                | "up"
                | "yip"
                | "yup"
                | "sin"
                | "sun"
                | "in"
                | "un"
                | "ince"
                | "inca"
                | "yince"
                | "yinca"
                | "dik"
                | "duk"
                | "di"
                | "du"
                | "ti"
                | "tu"
        )
        || [
            "li", "lu", "lik", "luk", "lig", "lug", "en", "an", "yen", "yan", "acak", "ecek",
            "dig", "dug", "tig", "tug", "mak", "mek", "il", "ul", "mis", "mus", "ilen", "ulan",
            "ilin", "ulun", "ildig", "uldug", "acag", "eceg", "yacag", "yeceg", "landig", "lendig",
            "ildigi", "ulmasi", "ilmasi", "ilmasini", "ulmasini", "acaklar", "ecekler",
        ]
        .iter()
        .any(|suffix| tail.strip_prefix(suffix).is_some_and(nominal))
        || ["ilma", "ilme", "ulma", "ulme", "inma", "inme", "ma", "me"]
            .iter()
            .any(|suffix| {
                tail.strip_prefix(suffix).is_some_and(|rest| {
                    !rest.is_empty()
                        && !rest.starts_with("ma")
                        && !rest.starts_with("me")
                        && nominal(rest)
                })
            })
}

fn lemma(word: &str) -> String {
    static ROOT_INDEX: OnceLock<BTreeMap<&str, &str>> = OnceLock::new();
    let roots = ROOT_INDEX.get_or_init(|| {
        let mut r = BTreeMap::new();
        for group in ROOTS {
            for &member in *group {
                r.entry(member).or_insert(group[0]);
            }
        }
        r
    });
    // normalize_latin produces ASCII. Very short words are exact-only.
    for i in (3..=word.len().min(20)).rev() {
        if let Some(canonical) = roots.get(&word[..i]) {
            if (i >= 4 && inflection(&word[i..]))
                || i == word.len()
                || matches!(
                    &word[i..],
                    "i" | "in"
                        | "ini"
                        | "ler"
                        | "leri"
                        | "lerim"
                        | "li"
                        | "un"
                        | "una"
                        | "la"
                        | "le"
                        | "iyle"
                        | "inde"
                        | "de"
                        | "den"
                        | "si"
                        | "sini"
                        | "lar"
                        | "lari"
                        | "da"
                        | "dan"
                )
            {
                return (*canonical).into();
            }
        }
    }
    for suffix in [
        "larindan", "lerinden", "larinin", "lerinin", "larini", "lerini", "larina", "lerine",
        "larin", "lerin", "lari", "leri", "larla", "lerle", "lardan", "lerden", "lar", "ler",
        "nun", "nin", "ini", "unu", "na", "ne", "dan", "den", "tan", "ten", "yi", "yu", "si", "su",
        "in", "un", "la", "le", "da", "de", "ni", "nu", "i", "u", "a", "e",
    ] {
        if let Some(base) = word.strip_suffix(suffix).filter(|s| s.len() >= 4) {
            return roots.get(base).copied().unwrap_or(base).to_owned();
        }
    }
    word.to_owned()
}
fn concepts(query: &str) -> BTreeSet<String> {
    // Multiword predicates are folded before individual nominal variants.
    let canonical = query
        .replace("cekistirmeyin", "cekistirmesin")
        .replace("incitmemek", "incitmeme")
        .replace("eziyet etmemesini", "incitmeme")
        .replace("zor durumda", "darlik")
        .replace("darlik icindeyse", "darlik")
        .replace("darlik icindeki", "darlik")
        .replace("darlikysa", "darlik")
        .replace("kayit altina almak", "kaydet")
        .replace("kayit altina", "kaydet")
        .replace("uzak dur", "kacin")
        .replace("zarar gormedigi", "guven")
        .replace("kotu lakap tak", "kotu lakap")
        .replace("elinden ve dilinden", "elinden dilinden")
        .replace("yola cikan", "yola giren")
        .replace("zaman tani", "sure tani")
        .replace("vakit tani", "sure tani")
        .replace("muhlet tani", "sure tani")
        .replace("vakit ver", "sure tani")
        .replace("muhlet ver", "sure tani")
        .replace("zorda kal", "darlik")
        .replace("kendi aleyhine", "aleyhine")
        .replace("kendini tutan", "kendine hakim")
        .replace("zorlastirmayin", "zorluk cikarmama");
    canonical
        .split_whitespace()
        .filter(|w| {
            !matches!(
                *w,
                "bir"
                    | "ve"
                    | "ile"
                    | "ki"
                    | "de"
                    | "da"
                    | "icin"
                    | "bu"
                    | "ne"
                    | "gibi"
                    | "olan"
                    | "o"
                    | "birinin"
                    | "birini"
                    | "birisi"
                    | "insanlarin"
                    | "ona"
                    | "kendisi"
                    | "kendi"
                    | "kendine"
                    | "kendini"
                    | "birbirine"
                    | "allah"
                    | "allahin"
                    | "allahi"
                    | "allaha"
                    | "rabbim"
                    | "hz"
                    | "en"
                    | "ayni"
                    | "asil"
                    | "bile"
                    | "olsun"
                    | "olsa"
                    | "olarak"
                    | "kisi"
                    | "kisiye"
                    | "biri"
                    | "birbirimizi"
                    | "onlar"
                    | "sey"
                    | "arada"
                    | "anda"
                    | "sonra"
                    | "zaman"
                    | "kisiyle"
                    | "diye"
                    | "durun"
                    | "etmek"
                    | "etmekle"
                    | "etsin"
                    | "ettigi"
                    | "olunca"
                    | "alirken"
                    | "kilarak"
                    | "aninda"
                    | "ovuldugu"
                    | "soyleniyor"
                    | "uzuvlarin"
                    | "baskalarina"
                    | "durumdaysa"
                    | "oldugu"
                    | "birbirini"
            )
        })
        .filter(|w| !w.starts_with("oldug"))
        .map(lemma)
        .collect()
}

fn wrapper(w: &str) -> bool {
    matches!(
        w,
        "lutfen"
            | "bana"
            | "bize"
            | "hani"
            | "acaba"
            | "ya"
            | "ayet"
            | "sure"
            | "surede"
            | "hadis"
            | "kacinci"
            | "hangisi"
            | "hangisiydi"
            | "hangi"
            | "hangisidir"
            | "nedir"
            | "nerede"
            | "neredeydi"
            | "neresinde"
            | "gecer"
            | "geciyor"
            | "gecen"
            | "gectigi"
            | "gecmekte"
            | "geciyordu"
            | "yaziyor"
            | "goster"
            | "gosterir"
            | "bul"
            | "bulur"
            | "ver"
            | "verir"
            | "versene"
            | "aktar"
            | "yaz"
            | "getir"
            | "oku"
            | "hatirlatir"
            | "hatirliyorum"
            | "misin"
            | "misiniz"
            | "musun"
            | "musunuz"
            | "mi"
            | "mu"
            | "kim"
            | "neresi"
            | "soyler"
            | "soyleyen"
            | "soyluyor"
            | "diyen"
            | "diyor"
            | "denilen"
            | "denen"
            | "deniyor"
            | "bildiren"
            | "buyuran"
            | "anlatan"
            | "soz"
            | "eden"
            | "edene"
            | "edilen"
            | "edilmesi"
            | "edilmesinden"
            | "bahseden"
            | "bahsediliyor"
            | "hakkinda"
            | "ilgili"
            | "alakali"
            | "olarak"
            | "dair"
            | "sahih"
            | "rivayet"
            | "ifadesi"
            | "anlamindaki"
            | "ararsan"
            | "ariyorum"
            | "vardi"
            | "var"
            | "yazili"
            | "varmi"
            | "kac"
            | "kacti"
            | "sozunun"
            | "sozu"
            | "arapcasini"
            | "metnini"
            | "metni"
            | "meali"
            | "dayanagi"
            | "delili"
            | "kaynak"
            | "kaynagi"
            | "kaynagini"
            | "no"
            | "sun"
            | "iceriyor"
            | "anlatiliyor"
            | "iliskisi"
            | "iliskisini"
            | "birlikte"
            | "ikisi"
            | "konusunda"
            | "ait"
            | "biraz"
            | "zikrediliyor"
            | "isteyen"
            | "kalan"
            | "gosterebilir"
            | "paylasir"
            | "yazar"
            | "verebilir"
            | "soyleyebilir"
    ) || w.starts_with("numara")
        || w.starts_with("rivayet")
}

pub(super) fn query(key: &str) -> Option<(Source, BTreeSet<String>)> {
    let mut source = Source::Any;
    let mut content = Vec::new();
    let mut recall = false;
    // Contrast between two classes is a subject; never remove an individual
    // halal/haram predicate from a question.
    let contrasts =
        key.contains("helal belli") && key.contains("haram belli") && key.contains("supheli");
    for w in key.split_whitespace() {
        // Turkish privative suffixes survive nominal inflection and can
        // reverse a description even when the rest matches a known passage.
        if w.len() > 5 && (w[3..].contains("siz") || w[3..].contains("suz")) {
            return None;
        }
        if (!contrasts && matches!(w, "haram" | "helal"))
            || matches!(
                w,
                "farz"
                    | "caiz"
                    | "yasak"
                    | "yasagi"
                    | "yasaklanmasi"
                    | "haramligi"
                    | "farziyeti"
                    | "gunah"
                    | "sevap"
                    | "kesin"
                    | "kisisel"
                    | "degil"
                    | "fetva"
                    | "neden"
                    | "nasil"
                    | "onceki"
                    | "ben"
                    | "benim"
                    | "bence"
                    | "sadece"
                    | "zorunlu"
                    | "karsi"
                    | "reddet"
                    | "aksine"
                    | "aksini"
                    | "haric"
                    | "yok"
                    | "hic"
                    | "asla"
                    | "baska"
                    | "sahte"
            )
            || w.starts_with("olmad")
            || w.starts_with("degil")
            || w.starts_with("garanti")
            || w.starts_with("emret")
            || w.starts_with("emred")
            || w.starts_with("yapma")
        {
            return None;
        }
        let s = if w.starts_with("ayet")
            || w.starts_with("surede")
            || w.starts_with("sureye")
            || matches!(
                w,
                "kuranda" | "kurandaki" | "kurandan" | "kuranin" | "mealde"
            ) {
            Some(Source::Quran)
        } else if w.starts_with("buhari") {
            Some(Source::Bukhari)
        } else if w.starts_with("muslim") {
            Some(Source::Muslim)
        } else if w.starts_with("hadis") || w.starts_with("rivayet") {
            Some(Source::Hadith)
        } else {
            None
        };
        if let Some(next) = s {
            source = super::language::merge_source(source, next, false).ok()?;
            recall = true;
        } else if !wrapper(w) {
            content.push(w);
        }
        if matches!(
            w,
            "nerede" | "geciyor" | "gectigi" | "hatirliyorum" | "kaynagi" | "numarasi" | "dayanagi"
        ) {
            recall = true;
        }
    }
    if !recall {
        return None;
    }
    if source == Source::Any {
        source = Source::Quran;
    }
    let mut terms = concepts(&content.join(" "));
    if terms.len() >= 3 {
        terms.remove("etme");
    }
    // Universal predicates change scope and cannot be downgraded to keywords.
    if terms.contains("her") {
        return None;
    }
    if terms.len() < 2 || terms.len() > 14 || terms.iter().any(|w| w.is_empty()) {
        return None;
    }
    Some((source, terms))
}

/// Intersect posting lists first. Prefer a unique precise record. No answer
/// on a tie or if an informative word could not be grounded.
pub(super) fn search_features(
    engine: &TakhrijEngine,
    source: Source,
    features: &BTreeSet<String>,
) -> Option<Locator> {
    static INDEX: OnceLock<Index> = OnceLock::new();
    let index = INDEX.get_or_init(|| Index::build(engine));
    let candidates = features
        .iter()
        .map(|f| index.postings.get(f))
        .collect::<Option<Vec<_>>>()?;
    let seed = candidates.iter().min_by_key(|v| v.len())?;
    if seed.len() > 140 {
        return None;
    }
    let mut matches = Vec::new();
    for &id in seed.iter() {
        let d = &index.docs[id];
        if !source.accepts(&d.locator) || !features.is_subset(&d.terms) {
            continue;
        }
        let score = (
            features.intersection(&d.summary).count(),
            std::cmp::Reverse(d.terms.len()),
        );
        matches.push((score, id));
    }
    matches.sort_unstable_by(|a, b| b.cmp(a));
    let (score, id) = *matches.first()?;
    if matches.len() > 1 && matches[1].0.0 == score.0 {
        return None;
    }
    Some(index.docs[id].locator.clone())
}
