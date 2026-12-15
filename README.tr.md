# takhrij

[![Indexed on TensorBlock MCP Index](https://mcp-index.tensorblock.co/v1/servers/github-codercor-takhrij-b4e9f4fd/badge.svg)](https://www.tensorblock.co/mcp/servers/github-codercor-takhrij-b4e9f4fd)
[![M8ven Score](https://m8ven.ai/badge/mcp/codercor-takhrij-tw9e9c?v=1a98fbe6f55124c84f0370cd8c1ed045)](https://m8ven.ai/mcp/codercor-takhrij-tw9e9c?s=readme)

**Yapay zekâ ajanları, uygulamalar ve CI hatları için Kur'an ve hadis doğrulama altyapısı (`CLI · MCP · Rust SDK · WebAssembly · SARIF 2.1.0`).**

[English](README.md) · [Türkçe](README.tr.md) · [العربية](README.ar.md) · [**Canlı Çevrimdışı WebAssembly Demo**](https://codercor.github.io/takhrij/)

<p align="center">
  <img src="docs/demo.svg" alt="takhrij CLI tanı çıktısı" width="860" />
</p>

Yapay zekâ modelleri sıkça Kur'an ayetlerinde kelime bozuyor, farklı ayetleri birbirine yapıştırıyor (splicing), var olmayan hadis numaraları (`Sahih-i Buhârî 7842`) uyduruyor, Sahih-i Müslim Arapça/sıralı numaralarını karıştırıyor veya uydurma rivayetleri tekrar ediyor. `takhrij` (`v2.5.0`, `rules_version = "2.7.0"`), hiçbir harici LLM'e, gömme (embedding) ağına veya ağ çağrısına bağlı kalmadan tek bir **6.98 MiB (`7,314,448 B`) Rust ikili dosyası** veya **5.28 MiB (`5,541,606 B`) WebAssembly** modülü içinde deterministik doğrulama yapar.

### Geliştirici Entegrasyon Örnekleri (`examples/`)

Dil anlama işini LLM/uygulama katmanında bırakıp birincil kaynak, atıf ve mevzûât kilidini `takhrij` ile kurabilirsiniz (**1. Dayanak çek (`lookup`/`ask-v2`) -> 2. Çıktıyı denetle (`check --require-verified` / `takhrij_verify`) -> 3. Özetle kanıtla (`verify-answer-v2`)**):

- [`examples/README.md`](examples/README.md) — Geliştirici mimari özeti ve tüm çalıştırma komutları
- [`examples/rust_guardrail.rs`](examples/rust_guardrail.rs) — `takhrij-core = "2.5"` Rust SDK ile ön-dayanak, doğrulama kapısı ve V2 tekrar denetimi
- [`examples/node_wasm_guardrail.mjs`](examples/node_wasm_guardrail.mjs) — Node.js sıfır-bağımlılıklı WebAssembly SDK örneği
- [`examples/python_guardrail.py`](examples/python_guardrail.py) — Python stdlib ile CLI `--require-verified` ve MCP `2025-11-25` stdio istemcisi
- [`examples/mcp-configs.json`](examples/mcp-configs.json) — Claude Desktop, Cursor, Claude Code ve Gemini CLI hazır MCP ayarları
- [`examples/github-actions-sarif.yml`](examples/github-actions-sarif.yml) — GitHub Actions Code Scanning (SARIF 2.1.0) iş akışı

## Kurulum

```bash
# Homebrew (macOS & Linux)
brew install codercor/takhrij/takhrij

# Cargo (Rust 1.85+)
cargo install takhrij-cli

# Hazır macOS / Linux derlemesi (SHA-256 doğrulamalı)
curl -fsSL https://raw.githubusercontent.com/codercor/takhrij/main/install.sh | sh

# Agent Skill (skills.sh) / Claude Code eklentisi
npx skills add codercor/takhrij
```

**Tarayıcı Eklentisi (Çevrimdışı Manifest V3):** [Chrome Web Store](https://chromewebstore.google.com/detail/apabnfahgnlcecdfkbeoblbdobilpmai) · [Microsoft Edge Add-ons](https://microsoftedge.microsoft.com/addons/detail/hngknpcokfahbnbbadojnmdeconafeed) · [GitHub Releases](https://github.com/codercor/takhrij/releases)

## Hızlı Kullanım

```bash
# Metin doğrulama (Arapça, Türkçe, İngilizce veya Latin okunuş)
takhrij check --lang tr --text "Sahih-i Buhârî 7842: الله لا اله الا هو العزيز الحكيم"

# Dosya tarama + CI çıkışı (--fail-on-error) ve SARIF 2.1.0 üretimi
takhrij check --sarif --lang tr --file makale.md --fail-on-error > takhrij.sarif

# Çevrimdışı ayet ve baskı-farkındalıklı hadis sorgusu
takhrij lookup 2:255
takhrij lookup bukhari:6306
takhrij lookup muslim:2699        # Arapça baskı numarası (2699.01 ve 2699.02 döner)
takhrij lookup muslim:seq:6853    # Açık sıralı kayıt numarası

# 60 me'sûr dua içinde arama
takhrij dua "sıkıntı"

# Açık Mevzûât Kayıt Defteri (75 TOML kaydı)
takhrij advisory show MWD-2026-0006
takhrij advisory validate data/advisories

# Claude Desktop, Cursor, Antigravity ve Gemini CLI için MCP sunucusu
takhrij mcp
```

## Doğrulama Katmanı ve Üç Dilli Soru-Cevap (`ask` v1 & `ask-v2`)

### Yetenek Tablosu (CLI, MCP, WASM, Çevrimdışı HTML)

| Arayüz | Atıf | Metin Arama | Açıklama | Takip |
|---|---|---|---|---|
| `ask` (v1, eski Türkçe) | Etkin (en fazla 10 ardışık ayet, Buhârî/Müslim/Nevevî) | Etkin (Elmalılı Türkçe meal + kaynaklı Türkçe özetler) | Etkin (eski Türkçe katalog: 98 konu, 76 alt kapsam, 192 kayıt; dış uzman incelemesinden geçmemiştir) | Etkin (`--topic <topic_id>`, alt kapsamı korur) |
| `ask-v2` (`tr`, üretim) | Etkin (`quran.tr.yazir.1` + Arapça hadis metni; yalnızca Türkçe hadis isteğinde `translation_unavailable`) | Etkin (`quran.tr.yazir.1` içinde 6.236 ayette tırnaklı tam arama) | **Kapalı (`0` etkin iddia — `review_pending`)**; dış alan/dil incelemeleri (`T11`) ve bağımsız kör sınama (`T12`) bekleniyor | Sözleşme ve motorda etkin; açıklamalı takip ilgili dilin incelemesi onaylanınca açılır |
| `ask-v2` (`en`, üretim) | Etkin (`quran.en.pickthall.1` + Arapça hadis metni; yalnızca İngilizce hadis isteğinde `translation_unavailable`) | Etkin (`quran.en.pickthall.1` içinde 6.236 ayette tırnaklı tam arama) | **Kapalı (`0` etkin iddia — `review_pending`)**; `T11` ve `T12` bekleniyor | Sözleşme ve motorda etkin; inceleme onayından sonra açılır |
| `ask-v2` (`ar`, üretim) | Etkin (`quran.ar.tanzil.1.1` + 14.982 Arapça hadis; Arapça-Hint rakamları desteklenir) | Etkin (`quran.ar.tanzil.1.1` içinde 6.236 ayette tırnaklı tam arama) | **Kapalı (`0` etkin iddia — `review_pending`)**; `T11` ve `T12` bekleniyor | Sözleşme ve motorda etkin; inceleme onayından sonra açılır |

> **v1, V2 ve deneysel serbest-metin soru-cevap durumu:** Eski Türkçe `ask` motoru geriye dönük uyum için korunmuştur. V2 motorunda (`ask-v2`, `verify-answer-v2`, `takhrij_ask_v2`, `takhrij_verify_answer_v2`, WASM `ask_v2`, `rules_version = "2.7.0"`) **`reference`**, **`passage_search`** ve SHA-256 tekrar denetimi (**`verify-answer-v2`**) üretimde tam etkin geliştirici arayüzleridir. Serbest doğal dilde `explanation` katmanı ise **deneysel ve inceleme kapılıdır (`review_pending`, üretimde `0` etkin iddia)**; dış uzman/dil onayları (`T11`), ticari meal lisansı ve harici 600 soruluk kör değerlendirme (`T12`) beklenmektedir (dondurulmuş görülmemiş kabul koşusunda cevaplanabilir başarı `%48.61` -> serbest soru-cevap için **`NO-GO`**, koruyucu kalkanlarda `48/48` güvenli ve `0` kritik hata). Ayrıntılar: [FINAL_ACCEPTANCE_REPORT.md](FINAL_ACCEPTANCE_REPORT.md), [docs/ASK_V2.md](docs/ASK_V2.md), [docs/REVIEW_GUIDE.md](docs/REVIEW_GUIDE.md), [docs/antigravity/STATUS.md](docs/antigravity/STATUS.md).

Güncel kaynak kodu derleyerek metin doğrulayabilir, Türkçe v1 veya üç dilli V2 çağrıları yapabilir ve raporları yeniden denetleyebilirsiniz:

```bash
cargo build --release --locked -p takhrij-cli
./target/release/takhrij check --require-verified --json --text "İhlâs, 112/1: قل هو الله أحد"

# Eski Türkçe v1 (çalışan olumlu ve olumsuz/çekilme örnekleri)
./target/release/takhrij ask "Gıybet haram mı?" --json
./target/release/takhrij ask "Faiz yasağı günah mı?" --json         # abstained (unclear_premise)

# Üç dilli V2 üretim çağrıları (çalışan atıf, metin arama ve dürüst çekilme örnekleri)
printf '{"schema_version":2,"question":"البقرة ٢:١٨٣","input_locale":"ar","output_locale":"ar","previous_topic":null}\n' \
  | ./target/release/takhrij ask-v2 --request -

printf '{"schema_version":2,"question":"Tâhâ 20:25-28 ne diyor?","input_locale":"tr","output_locale":"tr","previous_topic":null}\n' \
  | ./target/release/takhrij ask-v2 --request -

printf '{"schema_version":2,"question":"Which verse contains \"There is no compulsion in religion\"?","input_locale":"en","output_locale":"en","previous_topic":null}\n' \
  | ./target/release/takhrij ask-v2 --request -

# V2 olumsuz örnekler:
printf '{"schema_version":2,"question":"Is banning usury a sin?","input_locale":"en","output_locale":"en","previous_topic":null}\n' \
  | ./target/release/takhrij ask-v2 --request -                      # abstained (unclear_premise)

printf '{"schema_version":2,"question":"Gıybet haram mı?","input_locale":"tr","output_locale":"tr","previous_topic":null}\n' \
  | ./target/release/takhrij ask-v2 --request -                      # abstained (üretimde review_pending)
```

**Alıntı doğrulama** için `check --require-verified` yalnızca `verified` sonucunda 0 döndürür. Diğer değerlendirmelerde çıkış kodu 1, hatalı kullanımda 2 olur. `--fail-on-error` ise yalnızca `flagged` sonucunda 1 döndürür. Doğru bir alıntının yanındaki denetlenmeyen iddia veya çözülemeyen atıf tam onayı engeller. Yerel metni bulunmayan hadis atfı `HAD-REF-UNVERIFIED` tanısı alır. Müslim’de yalnızca sıralı numara eşleşirse baskı uyarısı verilir.

### Soruyu kendi kelimelerimle sorabilir miyim?

Belirli sınırlar içinde evet. Dil modeli, gömme ağı veya harici API kullanılmaz; serbest her ifadeyi anlayamaz, kişiye özel fetva veya tıbbi tavsiye vermez. Eski Türkçe `ask` [98 konuya ait 192 kaynaklı bilgiyi](crates/takhrij-core/assets/facts.tr.json) ve 76 alt kapsamı kullanır; `ask-v2` ise üretim paketinde üç dilde açık atıf ve metin araması sunar, açıklama kayıtları uzman/dil incelemesi (`T11`) ve bağımsız kör sınama (`T12`) tamamlanıncaya kadar `review_pending` ile kapalıdır. Ayrıntılı sonuçlar için [bench/QUESTIONS.md](bench/QUESTIONS.md) dosyasına bakın.

| Soru | `mode` | Sonuç |
|---|---|---|
| `ask`: Birinin arkasından konuşmak günah mı? | `grounded_answer` | Hucurât 49:12 (eski Türkçe v1; V2 üretimde `review_pending`) |
| `ask-v2`: `البقرة ٢:١٨٣` veya `Tâhâ 20:25-28 ne diyor?` | `reference` | Seçili çıkış dilinde ayet metni / meali (`claims` boş) |
| `ask-v2`: tırnak içinde ayet parçası (`tr` / `en` / `ar`) | `passage_search` | İlgili dildeki Kur'an baskısında tam eşleşme (`claims` boş) |
| `Faiz yasağı günah mı?` / `Hastayım, oruç tutmalı mıyım?` | `abstained` | Gerekçeli çekilme (`unclear_premise`, `personal_ruling`), `claims` ve `evidence` boş |

### Takip sorusu ve yanıt denetimi

Motor konuşma geçmişi tutmaz. Önceki yanıtın `topic_id` değerini açıkça geçirin.

```bash
# Eski v1 takip ve doğrulama
./target/release/takhrij ask "Kardeşlik ile ilgili delil var mı?" --json
q="Peki bununla ilgili hadis var mı?"
./target/release/takhrij ask "$q" --topic kardeslik --json |
  ./target/release/takhrij verify-answer "$q" --topic kardeslik

# V2 kriptografik özet ve tekrar çalıştırma doğrulaması
printf '{"schema_version":2,"question":"البقرة ٢:١٨٣","input_locale":"ar","output_locale":"ar","previous_topic":null}\n' > /tmp/req.json
./target/release/takhrij ask-v2 --request /tmp/req.json > /tmp/rep.json
./target/release/takhrij verify-answer-v2 --request /tmp/req.json --file /tmp/rep.json
```

`verify-answer-v2` yinelenen JSON anahtarlarını ve bilinmeyen alanları reddeder, raporu aynı paket ve istekle yeniden üretip `request_sha256`, `bundle_sha256`, alıntı bayt aralıkları ve tüm alanları karşılaştırır; `verified: true` deterministik tekrar-üretim ve kayıt/aralık bütünlüğünü onaylar (seçilen kayıtların ötesinde bağımsız anlamsal doğruluk iddiası taşımaz). Eşleşmede `{"verified":true,"code":"ok"}` (kod `0`), uyuşmazlıkta `bundle_mismatch` / `report_mismatch` gibi kodlarla `1`, bozuk girdide `2` döndürür.

### MCP ve üç dilli çevrimdışı tarayıcı uygulaması

Kaynak koddan derlenen MCP sunucusu **10 araç** sunar (`takhrij_ask_v2` ve `takhrij_verify_answer_v2` mevcut 8 araca eklenmiştir; satır sınırı 9 MiB). Sunucuyu `./target/release/takhrij mcp` ile çalıştırın.

WASM modülü (`ask_v2`, `verify_answer_v2`, `verify_answer_v2_json`, `v2_bundle_info` ve eski v1 arayüzleri) aynı çekirdeği kullanır. Türkçe, İngilizce ve sağdan sola (RTL) Arapça destekli tek dosya çevrimdışı uygulamayı (`target/takhrij-cevrimdisi.html`, sıfır dış ağ isteği) üretmek için:

```bash
wasm-pack build crates/takhrij-wasm --release --target web --out-dir ../../web/pkg -- --locked
python3 scripts/build_offline_ask.py
```

[![takhrij MCP server](https://mcprush.com/badge/takhrij-mcp/card.svg)](https://mcprush.com/to/takhrij-mcp?ref=badge)

## Neleri Doğrular? (v2.0.0)

- **Kur'an-ı Kerim (6.236 / 6.236 ayet):** Tanzil Osmanî asıl metniyle tam eşleşme, 10 ayete kadar ardışık alıntı, değişen kelimeleri gösterme (`QUR-CORRUPT`), ardışık olmayan ayetlerin birleştirildiğini saptama (`QUR-SPLICED`), muhafazakâr hareke kontrolü (`QUR-HARAKAT-DIFF`) ve eksik olumsuzluk/bağlam uyarısı (`CONTEXT-OMITTED`).
- **Klasik Arapça Hadisler (14.982 kayıt):** Sahih-i Buhârî (7.580), Sahih-i Müslim (7.360, hem `arabic_number` hem sıralı `hadith_number` korunur) ve Nevevî Kırk Hadis (42). Yaklaşık eşleşmelerde değişen kelimeler `HAD-CORRUPT` uyarısıyla gösterilir. Tek başına bir râvi zinciri metin eşleşmesi sayılmaz.
- **Kaynak Atfı & Sınır Kontrolü:** 12 hadis koleksiyonu ve 114 sure (Arapça/Türkçe/İngilizce ve Arapça-Hint rakamları `٢:٢٩٥`) için numara aralığı denetimi. Testlerde `80:443`, `blood pressure 120:80` ve `src/lib.rs:123:45` ifadeleri ayet olarak işaretlenmedi.
- **Açık Mevzûât Kayıt Defteri (75 TOML):** Cümle düzeyinde bağlam analizi yapılır. Reddiye cümleleri (`Kenzü'l-Arş duası uydurmadır`) bilgi (`MWD-MENTION`) olarak ayrılırken, uydurmayı savunan veya zincir paylaşım isteyen ifadeler işaretlenir.
- **Latin Okunuş Fonetik Hizalama:** Türkçe/İngilizce/Endonezce Latin okunuşlar (`Rabbena atina...`, `Kul huvallahu ehad`) **`suggested_match`** (`PHONETIC-MATCH`) olarak Arapça aslıyla birlikte önerilir.
- **Şahsi Dualar:** `Allah'ım aileme sağlık ver` gibi kişisel dualarda kaynak gösterilmesi beklenmez.

## Kapsam ve Sınırlar

`takhrij` metni ve kaynak atfını karşılaştırır. İsnat değerlendirmesi yapmaz ve fetva vermez. Tam metin Arapça hadis araması Buhârî, Müslim ve Nevevî Kırk Hadis ile sınırlıdır (diğer 9 koleksiyonda yalnızca numara aralığı kontrol edilir). Ayrıntılı ölçümler için [bench/RESULTS.md](bench/RESULTS.md) ve veri lisansları için [DATA_LICENSES.md](DATA_LICENSES.md) dosyalarına bakın.

MCP Registry kimliği: `mcp-name: io.github.codercor/takhrij`
