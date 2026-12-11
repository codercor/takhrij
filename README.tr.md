# takhrij (تخريج)

**Kur’an ayetleri (6.236), Sahih Hadis metinleri (14.956), Me’sûr (nebevî) dualar (60), hadis atıfları ve Açık Mevzûât (CVE) Kayıt Defteri (75) için çapraz-dilli, deterministik Rust doğrulama güvenlik duvarı.**

*Kutsal metinler, yapay zekâ çıktıları ve viral WhatsApp/sosyal medya paylaşımları için `clippy` + `osv-scanner` — 3.5 MB tek binary CLI, SARIF 2.1.0 CI tarayıcı, 6 araçlı stdio MCP sunucusu, Chrome/Edge eklentisi ve %100 çevrimdışı WebAssembly motoru.*

**Dil:** [English](README.md) · **Türkçe** · [العربية](README.ar.md) · **[Canlı Çevrimdışı Web Demo](https://codercor.github.io/takhrij/)**

<p align="center">
  <a href="https://codercor.github.io/takhrij/">
    <img src="web/share.jpg" alt="takhrij çevrimdışı Rust ve WebAssembly doğrulama motoru" width="900">
  </a>
</p>

---

## Neden `takhrij`?

Günümüzde dini bilgi kirliliği iki koldan hızla yayılıyor:
1. **Yapay Zekâ (LLM) Halüsinasyonları:** Dil modelleri Kur’an ayetlerinde kelime düşürüp/değiştirebiliyor, ardışık olmayan iki farklı ayeti birbirine yapıştırabiliyor, sure-ayet numarasını yanlış verebiliyor veya gerçekte var olmayan hadis numaraları (`Sahih-i Buhârî 7842` gibi — standart üst sınır `7563`) uydurabiliyor.
2. **Viral Uydurma Dualar ve Sahte Hadisler (Mevzûât):** WhatsApp, Instagram ve X’te *"10 kişiye göndermezsen..."* zincir mesajları, *"41 kere okuyanın tüm borçları kesin silinir"* formülleri ve hadis olmayan meşhur sözler — çoğu zaman Arapça değil, bozuk Latin harfli Türkçe/İngilizce okunuşlarla yayılıyor.

**`takhrij`**, başka bir LLM’i sarıp yeni halüsinasyon üretmek yerine, tamamı **saf Rust** ile yazılmış deterministik bir motorla milisaniyeler içinde kaynak ve metin doğrulaması yapar. **Model ağırlığı yok, internet çağrısı yok, halüsinasyon yok.**

---

## Öne Çıkan Mühendislik Özellikleri (`v1.0.0`)

1. **Osmanî ↔ İmlâî Arapça Normalizatör:** Harekeleri, tenvinleri ve gizli Unicode karakterlerini temizlerken orijinal UTF-8 byte konumlarını korur; Osmanî hat `U+0670` (çengel elif) ve `ءا`/`ـٔ` farklılıklarını modern klavye Arapçasına sorunsuz eşler (Tanzil kaynak metni %100 değiştirilmeden korunur).
2. **Çevrimdışı 14.956 Sahih Hadis Metni (Buhârî, Müslim, Nevevî 40):** Kamu malı klasik Arapça metinler üzerinde ters indeksle Arapça hadis doğrulaması (`HAD-VERIFIED`) ve çevrimdışı `takhrij lookup bukhari:6306` sorgulaması (`986.5 KB` sıkıştırılmış paket).
3. **Çapraz-Dilli Fonetik Latin → Arapça Hizalayıcı:** *"Kul huvallahu ehad"*, *"Hasbinallah ve nimel vekil"*, *"Rabbena atina fiddünya..."* gibi kısa veya uzun Türkçe/İngilizce Latin okunuşları şemsî harf kaynaşmalarını da çözerek Arapça aslıyla **aynı ASCII ünsüz iskeletinde** hizalar — sıfır AI modeliyle!
4. **Çoklu Ayet, Kelime Diff ve Birleştirilmiş Ayet (Splice) Tespiti:** 6.236 Kur’an ayeti üzerinde tek ayet, ayet bölümü ve 2–4 ardışık ayet alıntısını doğrular; bozulmuş kelimeleri `[hatalı]->[doğru]` şeklinde gösterir ve farklı surelerden yapıştırılan halüsinasyonları (`QUR-SPLICED`) yakalar.
5. **Açık Mevzûât (CVE Tarzı) Kayıt Defteri (75 Kayıt):** RustSec/OSV modelinden ilhamla `data/advisories/MWD-2026-0001.toml` .. `0075.toml` arasında **75 adet kaynaklı, topluluk PR’ına açık TOML kaydı** (Kenzü’l-Arş, Karınca Duası, Şahmeran, Şeyh Ahmed’in Vasiyeti, WhatsApp zincir duaları, *İlim Çin’de de olsa*, *Ramazan müjdeleme uydurması*, İsm-i Azam tılsımları vb.) — her biri klasik hadis münekkitleri ve/veya DİYK/TDV İA atıfları + sahih dua alternatifi içerir.
6. **Şahsi Dualara Saygılı Sıfır Yanlış Alarm:** *"Allah’ım aileme sağlık, huzur ve hayırlı iş nasip et"* gibi samimi şahsi Türkçe dualar asla "uydurma" diye işaretlenmez; dürüstçe `personal_or_unattributed` (`DUA-PERSONAL`) olarak sınıflandırılır (**%0.0 yanlış pozitif**).
7. **SARIF 2.1.0 CI + Chrome/Edge Eklentisi + 6 Araçlı MCP:** GitHub Code Scanning için `--sarif`, Claude/Cursor/Antigravity için `takhrij mcp`, tarayıcıda sağ-tık doğrulama için çevrimdışı Manifest V3 `extension/` paketi.

---

## Ölçülen Benchmark Sonuçları (`CrossLingual-Takhrij-Bench` — 150 Vaka)

| Kategori | Skor | Doğruluk |
|---|---:|---:|
| `corrupted_spliced_quran` (Bozuk/birleştirilmiş ayet & yanlış atıf) | 18 / 18 | **%100.0** |
| `fabricated_citations` (Uydurma hadis numarası / geçersiz ayet) | 16 / 16 | **%100.0** |
| `mawdu_and_hoaxes` (Viral TR/EN/AR uydurma dua & hadisler) | 50 / 50 | **%100.0** |
| `transliterated_authentic` (Türkçe/İngilizce Latin okunuşlu sahih dualar & kısa ayetler) | 24 / 24 | **%100.0** |
| `authentic_arabic` (Sahih Arapça ayetler & me’sûr dualar) | 14 / 14 | **%100.0** |
| `sahih_arabic_hadith` (Buhârî, Müslim, Nevevî 40 Arapça metinleri) | 12 / 12 | **%100.0** |
| `benign_personal_prayers` (Şahsi dualar — yanlış pozitif kontrolü) | 16 / 16 | **%100.0** |
| **Toplam** | **150 / 150** | **%100.0 (p50: 2.16 ms)** |

---

## Hızlı Kurulum

```bash
# 1. Tek komutta crates.io'dan kur (veya GitHub Releases'ten hazır binary indir)
cargo install takhrij-cli

# 2. Türkçe tanılama ile metin kontrol et
takhrij check --lang tr "Kenzü'l-Arş duasını taşıyana ateş dokunmaz"
takhrij check --lang tr "Kul huvallahu ehad"

# 3. Ayet veya Sahih Hadis sorgula (çevrimdışı)
takhrij lookup 67:16
takhrij lookup bukhari:6306

# 4. CI için SARIF 2.1.0 raporu üret
takhrij check --sarif --fail-on-error doc.md

# 5. MCP sunucusu olarak çalıştır (Claude Desktop / Cursor / Antigravity / OpenCode)
takhrij mcp
```

---

## Bilimsel Tarafsızlık ve Lisans

* `takhrij` mezhep veya itikadi ihtilaflarda taraf tutmaz; yalnızca **metin bütünlüğü, kaynak numara sınırları ve hadis usulü (tahriç) ittifaklarını** denetler.
* Kod **MIT** lisanslıdır ([`LICENSE`](LICENSE)). Kur’an Arapça metni [Tanzil Projesi](https://tanzil.net/) kaynaklıdır (CC BY 3.0, değiştirilmeden birebir); klasik Arapça hadis metinleri kamu malıdır. Tüm veri lisansları için [`DATA_LICENSES.md`](DATA_LICENSES.md) dosyasına bakın.
* Yeni bir viral uydurma dua/hadis kaydı eklemek için [`CONTRIBUTING.md`](CONTRIBUTING.md) rehberini izleyerek PR açabilirsiniz.
