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

## Neleri Doğrular? (v2.0.0)

- **Kur'an-ı Kerim (6.236 / 6.236 ayet):** Tanzil Osmanî asıl metniyle tam eşleşme, 10 ayete kadar ardışık alıntı, kelime bazlı bozulma diff'i (`QUR-CORRUPT`), ayet yapıştırma tespiti (`QUR-SPLICED`), muhafazakâr hareke kontrolü (`QUR-HARAKAT-DIFF`) ve eksik olumsuzluk/bağlam uyarısı (`CONTEXT-OMITTED`).
- **Klasik Arapça Hadisler (14.982 eksiksiz kayıt):** Sahih-i Buhârî (7.580), Sahih-i Müslim (7.360, hem `arabic_number` hem sıralı `hadith_number` korunur) ve Nevevî Kırk Hadis (42). Değiştirilmiş metinler asla `verified` dönmez (`HAD-CORRUPT` uyarısı ve diff verir); sade sened/ravi zincirleri doğrulanmaz.
- **Kaynak Atfı & Sınır Kontrolü:** 12 hadis koleksiyonu ve 114 sure (Arapça/Türkçe/İngilizce ve Arapça-Hint rakamları `٢:٢٩٥`) için sınır ve çapraz uyuşmazlık denetimi; `80:443`, `blood pressure 120:80`, `src/lib.rs:123:45` gibi metinlerde sıfır yanlış alarm.
- **Açık Mevzûât Kayıt Defteri (75 TOML):** Cümle düzeyinde bağlam analizi; reddiye cümleleri (`Kenzü'l-Arş duası uydurmadır`) bilgi (`MWD-MENTION`) olarak ayrılırken, uydurmayı savunan veya zincir paylaşım isteyen ifadeler işaretlenir.
- **Latin Okunuş Fonetik Hizalama:** Türkçe/İngilizce/Endonezce Latin okunuşlar (`Rabbena atina...`, `Kul huvallahu ehad`) kesin doğrulama değil **`suggested_match`** (`PHONETIC-MATCH`) olarak Arapça aslıyla birlikte önerilir.
- **Şahsi Dualar:** Nispetsiz kişisel Türkçe dualar (`Allah'ım aileme sağlık ver`) asla hatalı işaretlenmez.

## Kapsam ve Sınırlar

`takhrij` yalnızca metin ve kaynak doğrulaması yapar; dinî hüküm (fetva) vermez. Tam metin Arapça hadis araması Buhârî, Müslim ve Nevevî Kırk Hadis ile sınırlıdır (diğer 9 koleksiyonda yalnızca numara aralığı kontrol edilir). Ayrıntılı ölçümler için [bench/RESULTS.md](bench/RESULTS.md) ve veri lisansları için [DATA_LICENSES.md](DATA_LICENSES.md) dosyalarına bakın.

MCP Registry kimliği: `mcp-name: io.github.codercor/takhrij`
