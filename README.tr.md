# takhrij

[![Indexed on TensorBlock MCP Index](https://mcp-index.tensorblock.co/v1/servers/github-codercor-takhrij-b4e9f4fd/badge.svg)](https://www.tensorblock.co/mcp/servers/github-codercor-takhrij-b4e9f4fd)

**Kur'an ve hadis alıntıları, kaynak atfı hataları ve bilinen mevzû/uydurma rivayetler için çevrimdışı, deterministik Rust doğrulama motoru.**

[English](README.md) · [Türkçe](README.tr.md) · [العربية](README.ar.md) · [**Canlı Çevrimdışı WebAssembly Demo**](https://codercor.github.io/takhrij/)

<p align="center">
  <img src="docs/demo.svg" alt="takhrij CLI tanı çıktısı" width="860" />
</p>

Yapay zekâ modelleri sıkça Kur'an ayetlerinde kelime bozuyor, farklı ayetleri birbirine yapıştırıyor (splicing), var olmayan hadis numaraları (`Sahih-i Buhârî 7842`) uyduruyor veya WhatsApp zincir hurafelerini tekrar ediyor. `takhrij`, hiçbir harici modele veya ağ çağrısına bağlı kalmadan tek bir **5.1 MB Rust ikili dosyası** veya **4.0 MB WebAssembly** modülü içinde yerel doğrulama yapar.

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

## Doğrulama katmanı ve Türkçe soru-cevap

Güncel kaynak kodu derleyerek metin doğrulayabilir, Türkçe soru sorabilir ve bir yanıtı yeniden denetleyebilirsiniz.

```bash
cargo build --release -p takhrij-cli
./target/release/takhrij check --require-verified --json --text "İhlâs, 112/1: قل هو الله أحد"
./target/release/takhrij ask "Gıybet haram mı?" --json
./target/release/takhrij ask "Kardeşlik ile ilgili delil var mı?"
./target/release/takhrij ask "Tâhâ 20:25-28 ne diyor?"
./target/release/takhrij ask "Müslim 2699"
```

**Alıntı doğrulama** için `check --require-verified` yalnızca `verified` sonucunda 0 döndürür. Diğer değerlendirmelerde çıkış kodu 1, hatalı kullanımda 2 olur. `--fail-on-error` ise yalnızca `flagged` sonucunda 1 döndürür. Doğru bir alıntının yanındaki denetlenmeyen iddia veya çözülemeyen atıf tam onayı engeller. Yerel metni bulunmayan hadis atfı `HAD-REF-UNVERIFIED` tanısı alır. Müslim’de yalnızca sıralı numara eşleşirse baskı uyarısı verilir.

### Soruyu kendi kelimelerimle sorabilir miyim?

Evet, belirli sınırlar içinde. `ask` Türkçedeki bazı ekleri, eş anlamlı ifadeleri, sorunun amacını ve istenen kaynak türünü kurallarla çözümler. [98 konuya ait 192 kaynaklı bilgi](crates/takhrij-core/assets/facts.tr.json) arasından uygun olanları seçer ve her birinin dayandığı alıntıyı yerel metinde kontrol eder. Dil modeli kullanmaz. Serbest Türkçedeki her ifadeyi anlayamaz, kişiye özel fetva veya tıbbi tavsiye vermez.

Bazı başlıklarda sorulan eylem kaynak seçimini daraltır. Örneğin kardeşlerin arasını düzeltme sorusunun devamında hadis isterseniz motor aynı alt konuyu korur. 76 alt kapsamın nasıl çalıştığını, [172 soruluk denemenin sonuçlarını ve sınırlarını](bench/QUESTIONS.md) inceleyebilirsiniz.

| Soru | `mode` | Sonuç |
|---|---|---|
| Birinin arkasından konuşmak günah mı? | `grounded_answer` | Hucurât 49:12 |
| Gıybet hakkında hadis var mı? | `grounded_answer` | Müslim 2589 |
| Tâhâ 20:25-28 ne diyor? | `reference` | Dört ayetin metni ve meali |
| `ara "karınca"` | `passage_search` | Elmalılı mealinde sözcük eşleşmesi, Neml 27:18 |
| Hastayım, oruç tutmalı mıyım? | `abstained` | Kişisel hüküm verilmez |

Bir ifadeyi tırnak içinde yazdığınızda motor Türkçe harfleri koruyarak mealde arar. Bir ayeti veya hadisi hatırladığınız kadarıyla tarif ettiğinizde meal ve kaynaklı Türkçe açıklamalar içinde arama yapabilir. Türkçe tarifi kayıtlı olmayan bir hadisin Arapça metnine kitap ve numarayla erişebilirsiniz.

`ask` hem `answered` hem de `abstained` için 0 döndürür. Uygulamada JSON çıktısının `status` ve `mode` alanlarına bakın.

- `grounded_answer` yanıtında `claims` dizisindeki her ifadenin `evidence_index` değeri, `evidence` içindeki delili gösterir. Numaralandırma sıfırdan başlar. Görünen `[1]` ilk delile karşılık gelir. `anchor`, ayetin Türkçe mealinden veya hadisin Arapça metninden aynen alınmış parçadır. `locator` kaynağın yerini belirtir.
- `reference` ve `passage_search` kaynak metinlerini getirir. Her ikisinde de `claims` boştur. Numarayla en fazla 10 ardışık ayet veya yerel bir hadis kaydı istenebilir. Müslim için varsayılan Arapça baskının eşleşen varyantları döner.
- `abstained` yanıtında `reason` gerekçeyi belirtir, `claims` ve `evidence` boştur. Bu sonuç, başka bir kaynakta delil bulunup bulunmadığını göstermez.

### Takip sorusu ve yanıt denetimi

Motor konuşma geçmişi tutmaz. Arayüz etkin konuyu ekranda gösterir. Komut satırında önceki yanıtın `topic_id` değerini varsa alt konusuyla birlikte aynen `--topic` ile verin. Aşağıda ilk soru `kardeslik` konusunu bulur. Takip sorusu yalnızca Buhârî 13’ü getirir.

```bash
./target/release/takhrij ask "Kardeşlik ile ilgili delil var mı?" --json
q="Peki bununla ilgili hadis var mı?"
./target/release/takhrij ask "$q" --topic kardeslik --json |
  ./target/release/takhrij verify-answer "$q" --topic kardeslik
```

`verify-answer` tam yanıtı standart girdiden veya `--file PATH` ile okur. Aynı soru ve bağlamla yanıtı yeniden üretip tüm alanları karşılaştırır. Eşleşen yanıtta `{"valid":true}` ve çıkış kodu 0 döner. Uyuşmazlıkta veya `abstained` sonucunda kod 1, hatalı girdide 2 olur. Bu denetim sonucun tekrar üretilebildiğini gösterir. İlk sorunun kimliğini veya dinî yorumun doğruluğunu kanıtlamaz.

### MCP ve tarayıcı

Kaynak koddan derlenen sürümde 8 MCP aracı vardır. `v2` etiketindeki 6 araca `takhrij_ask` ve `takhrij_verify_answer` eklenmiştir. Sunucuyu `./target/release/takhrij mcp` ile çalıştırın. Her iki araca da aynı `question` ve gerekiyorsa `previous_topic` değerlerini verin. Denetim için tam yanıt nesnesini `report` olarak ekleyin.

Tarayıcıda `ask_question`, `ask_followup`, `verify_answer` ve `list_questions` aynı motoru kullanır. Çevrimdışı uygulamayı oluşturmak için şu komutları çalıştırıp `target/takhrij-cevrimdisi.html` dosyasını açın.

```bash
wasm-pack build crates/takhrij-wasm --release --target web --out-dir ../../web/pkg
python3 scripts/build_offline_ask.py
```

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
