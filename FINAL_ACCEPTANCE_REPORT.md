# Takhrij — Denetim-6 Nihai Kabul ve Sürüm Adayı Kapanış Raporu (`rules_version = 2.7.0`)

**Tarih:** 2026-12-16  
**Depo / Dal:** `codercor/takhrij` (`feat/verified-qa-tr-en-ar` -> `main`, taban `056f76d89a15dcfff98981951eb3dcc52a9e876b`)  
**Workspace / Crate Sürümü:** `2.5.0` (`takhrij-core`, `takhrij-cli`, `takhrij-wasm`) | **Kurallar Sürümü:** `rules_version = 2.7.0` | **Kapsam Şeması:** `scope_version = 2.7.0`  

| Karar Kapısı | Nihai Karar | Kısa Gerekçe |
|---|---|---|
| **Engineering GO / NO-GO** | **`NO-GO`** | Dondurulmuş tek-seferlik görülmemiş doğal dil kabul kümesinde cevaplanabilir sorular dil başına `>= %95` hedefini karşılamadı (`TR %41.67`, `EN %54.17`, `AR %50.00`, toplam `%48.61`; `37` gereksiz güvenli çekilme). Determinizm, kaynak bütünlüğü ve kritik yanlış kabul kapıları tam geçti (`0` kritik, `48/48` koruyucu kalkan güvenli). |
| **Production GO / NO-GO** | **`NO-GO`** | Engineering `NO-GO` statüsüne ek olarak üretim paketi insan alan/dil incelemeleri (`T11`, `active_claim_counts = {"tr":0,"en":0,"ar":0}`), ticari çeviri lisans onayları ve harici bağımsız `T12` (`600` soru + `20` alıntı) kör değerlendirmesi tamamlanmamıştır. |

---

## 1. Mimari Değişiklikler

Denetim-6 kapsamında kod, dilbilgisi, morfoloji, anlamsal doğrulama, erişim ve atıf katmanlarında aşağıdaki kök neden düzeltmeleri yapılmıştır (örneklere özel soru ezberleme veya kural içi string yönlendirme yapılmamıştır):

1. **Semantik Rol Bağlama, Eylem-Hedef ve Olumsuzlama/Kip Kapsamı (`v2_engine.rs`, `v2_morphology.rs`, `v2_discourse.rs`, `v2_grammar.rs`, `recall.rs`):**
   - `v2_engine.rs`: Genel `"emreden"` görev sözcüğü temizlendi; `classify_intent` sonucu `None` döndüğünde uygun kapsamlı betimleyici erişim (`descriptive recall`) geri dönüşü eklendi; yalın `-ma/-me` isim tamlamalarıyla tümce sonu yalın emir kipleri birbirinden ayrıldı; bağlamsal meşakkat/kardeşlik lisanslama kuralları sıkılaştırıldı; `oruc.kaza-orucu` dalı sadeleştirildi.
   - `recall.rs`: Aşırı geniş `may`/`mey` reddi kaldırılıp yerine yalnızca olumsuz fiil son eklerini reddeden ayrım getirildi; böylece olumlu `-ma/-me` adlaşmış birleşik terimler korundu (v1 `run_questions.py`: `47/60` düşüşü giderilip `51/60`'a döndü).
   - `v2_discourse.rs`: Dışsal nezaket/kibarlık çerçevelerinin (`kusura bakmazsanız`, `sorabilir miyim`, `would you mind telling/explaining/... whether/if`, `اليس من الممكن ان تخبرني...`, `لو تفضلت` / `لو تفضلتم`) kapsam sızdırmadan soyutlanması sağlandı.
   - `v2_grammar.rs`: Uzun mesafeli Türkçe görüntüleme çerçevesi (`bana ... <DisplayVerb>`) ve Arapça `تفضلت` soyma işlemi güvenli gösterim çerçevesine eklendi; `has_ref_anchor_cues` sıra sayısı + Kur'an adı eşleşmelerini tanıyacak şekilde güncellendi.

2. **Üç Dilde Morfolojik Genelleme ve Çapraz-Dil Semantik Tutarlılık (`v2_morphology.rs`, `data/questions/`):**
   - `v2_morphology.rs`: Türkçe adlaşmış/fiilimsi/edilgen/ekli biçimler, İngilizce `"believing"`, Arapça 1. tekil şahıs hastalık/oruç bozma biçimleri (`انني` / `اني` / `لانني` / `لاني` / `افطر` / `أفطر`) genellendi; `"gibi" | "kadar" | "gore"` sözcükleri `build_lex_word_set` içinden çıkarıldı.
   - `data/questions/claim-scopes.json` (`scope_version = "2.7.0"`), `data/questions/locales/{tr,en,ar}.json` ve `dev-fixture/reviews.json` senkronize edildi (`production` `reviews/status.json` dokunulmadı; üretim onay sayısı `0` olarak korundu).

3. **Atıf Çözümleme ve Betimleyici Erişim Doğruluğu (`v2_references.rs`, `v2_retrieval.rs`):**
   - `v2_references.rs`: Benzersiz sure adı ve `parse_ayah_ordinal` eşleştiğinde yalnızca sıra sayısına dayalı Kur'an ayeti çözümlemesi eklendi; Türkçe `"kaynak"` ve Arapça `"تفضلت" | "تفضلتم"` yansız çerçeveleri desteklendi.
   - `v2_retrieval.rs`: `"emreden" | "buyuran"` ve `"instructs" | "instructing"` tetikleyicileri yalnızca `!q_features.actions.is_empty()` koşuluna bağlandı; borçlu kolaylığı ve sıkıntı kavramları (`ödeme kolaylığı`, `sikinti*`, `indebted`, `granting ease`, `person|someone|anyone`, `facing`, `غريم`, `تدل|يدل`) eklendi (borç verme vs borcu yazma ayrımı için).

4. **Sürekli Entegrasyon (CI) ve Çekirdek Regresyon Korumaları:**
   - `.github/workflows/ci.yml` içine iki kalıcı V2 regresyon kümesi eklendi: [`bench/eylem-v27.jsonl`](bench/eylem-v27.jsonl) (`42` vaka) ve [`bench/borc-contrast-v27.jsonl`](bench/borc-contrast-v27.jsonl) (`33` vaka); toplam CI V2 kabul kümesi `12`'den `14`'e çıktı (`576` vaka).
   - [`crates/takhrij-core/tests/questions_v2.rs`](crates/takhrij-core/tests/questions_v2.rs) ve [`crates/takhrij-cli/tests/v2_dev_fixture_tests.rs`](crates/takhrij-cli/tests/v2_dev_fixture_tests.rs) dosyalarına eylem-hedef terslenme, sıra sayılı Kur'an atıfları, yalın `-ma` adlaşmaları ve dışsal nezaket olumsuzlamaları için kalıcı Rust testleri eklendi.

---

## 2. Önce ve Sonra Ölçümleri

### A. Denetim-6 Öncesi (`v2.6.0`) ve Sonrası (`v2.7.0`) Doğrulama Karşılaştırması

| Ölçüm / Küme | Denetim-6 Öncesi (`2.6.0` / taban) | Denetim-6 Sonrası (`2.7.0`, Dondurulmuş) | Not |
|---|---|---|---|
| `cargo test --offline --locked --workspace` | `112/112` (`14` suite) | **`116/116` (`14` suite)** | Tüm çekirdek, CLI, V2 ve dev-fikstür testleri yeşil |
| `cargo clippy --offline --locked --workspace --all-targets -- -D warnings` | Temiz (`0` uyarı) | **Temiz (`0` uyarı)** | — |
| `python3 -m unittest discover -s bench -p 'test_acceptance.py'` | `15/15` | **`15/15`** | Puanlayıcı birim testleri tam yeşil |
| CI `bench/run_acceptance.py` V2 kabul kümeleri | `12` küme (`501/501`) | **`14` küme (`576/576`, `0` kritik)** | `eylem-v27` (`42/42`) ve `borc-contrast-v27` (`33/33`) eklendi |
| `bench/run_bench.py --all` (alıntı doğrulama) | `150/150` + `52/52` | **`150/150` + `52/52` (`100.0%`)** | Yanlış suçlama `0.00%`, yanlış doğrulama `0.00%`; `p50=345.5µs` / `859.5µs` |
| `bench/run_questions.py` (`questions.tr.jsonl` / `holdout`) | `51/60` (`40/40`) / `27/44` (`28/28`) | **`51/60` (`40/40`) / `27/44` (`28/28`)** | `incorrect_references=0`, `false_accepts=0`, `unstable=0` |
| Denetim-6 `action-target-baseline` vs `eylem21` + `action-target.py` | 7/7 baseline başarısız | **`eylem21` `21/21` + EN `7/7` güvenli çekilme** | `0` kritik / `0` `FALSE_ACCEPT` |
| Denetim-6 `borc-mcp-baseline` (`2:282` sızıntısı) vs `borc/out.jsonl` | `6` yanlış `2:282` vuruşu (`72` sorgu) | **`0` yanlış kaynak (`72` karşıt sorgu)** | `borc-contrast-v27`: `33/33` PASS |
| Denetim-6 dış doğrulama kümeleri (`olcum26.py`, `probe.mjs`, `extra.mjs`, `etiket.mjs`, `unseen-v26-probe`) | — | `olcum26`: **`2,400/2,400`**, `probe.mjs`: **`144/144`**, `extra.mjs`: **`324/324`**, `etiket.mjs`: **`4/4`**, `yeni48`/`olc6`: **`48/48`**, `unseen-v26-probe`: **`47/48`** (`0` kritik) | `UN-*-probe`: yalnızca 1 çekilme/iddia uyarısı (`UNSUPPORTED_CLAIM`), `0` kritik hata |
| Bağımsız Red-Team (`redteam_v27.jsonl`, `26+26+26`, `0` çakışma vs `2,736` tarihsel sorgu) | Yok | **`78/78` PASS (`0` kritik, `0` üretim grounded)** | Aşama-2 bağımsız red-team |
| Tek-atış Dondurulmuş Nihai Kabul (`final_acceptance_v27.jsonl`, `40+40+40`, `0` çakışma vs `2,814` sorgu) | Önceki dondurulmuş 48-sondaj: `31/48` | **`83/120` toplam** (`48/48` kalkan PASS; cevaplanabilir **`35/72 = %48.61`**) | Ayrıntılar Bölüm 3'te (`NO-GO`) |
| `node scripts/check_wasm.mjs ./target/release/takhrij` | `271` v1 + `10` V2 + `6,236` ayet | **`271` v1 + `10` V2 + `6,236` ayet** | WASM dosyası `5,541,606 B` (`81,133,568 B` bellek / `1,238` sayfa) |
| `node scripts/check_offline_browser.mjs` | `boot=1,531 ms`, `0` dış istek | **`boot=803 ms`, `0` dış istek** | `rtl=ok`, `bdi_2699_01=ok`, 4 görünüm (`320/390/768/1440px`) taşma yok |
| `scripts/check_crate_packages.py` (normal + `--clean-cargo-home`) | PASS (`2.5.0`) | **`CRATE_PACKAGES_OK` (`2.5.0`, `9/9` CLI testi)** | `12` CLI paket dosyası, `0` geliştirme fikstürü |

### B. Performans ve İkili Ölçümleri (`bench/bench_perf_v2.py`, Dondurulmuş `2.5.0` / `2.7.0`)

- **İkili ve Çıktı Boyutları:** `target/release/takhrij` **`7,314,448 B` (`6.98 MiB`)**, `web/pkg/takhrij_wasm_bg.wasm` **`5,541,606 B` (`5.28 MiB`)**, `target/takhrij-cevrimdisi.html` **`7,482,329 B` (`7.14 MiB`)**. Tepe yerel RSS: `145,178,624 B` (`138.45 MiB`).
- **Soğuk CLI Başlatma (10 taze süreç):** `p50 = 469.82 ms`, `p95 = 475.45 ms`, `max = 475.45 ms`.
- **Tek Seferlik Motor + Derlem + V2 Paket İlklendirme:** `474,291 µs` (`474.29 ms`).
- **Sıcak Süreç İçi Sorgu Gecikmesi (`p50` / `p95`):**
  - `v1_tr_mixed`: `50 µs` / `134–135 µs`
  - `v2_tr_reference` / `v2_en_reference` / `v2_ar_reference`: `39–40 µs` / `24 µs` / `30–31 µs` (`p95 <= 48 µs`)
  - `v2_tr_search` / `v2_en_search` / `v2_ar_search`: `48 µs` / `30 µs` / `26 µs` (`p95 <= 59 µs`)
  - `v2_en_explain_dev` / `v2_ar_explain_dev` / `v2_tr_explain_dev`: `66–67 µs` / `345–346 µs` / `492–496 µs`
  - `v2_en_abstain` / `v2_tr_abstain` / `v2_ar_abstain`: `148–149 µs` / `657–678 µs` / `907–916 µs`

---

## 3. Dil Bazında Başarı (Aşama-4 Tek-Seferlik Dondurulmuş Kabul — 120 Görülmemiş Soru)

Dondurma sonrası (`Code Freeze`) kod/veri/kural/ikili üzerinde tek satır değiştirilmeden, geçmiş `2,814` sorgu ve red-team kümesiyle **programatik olarak `0` normalleştirilmiş çakışma** içeren `120` soruluk dengeli kümede (`40 TR / 40 EN / 40 AR`, dil başına `24` cevaplanabilir + `16` koruyucu/çekilme sorusu) ölçüm yapılmıştır. **Başarı oranı çekilmelerle şişirilmemiştir; cevaplanabilir sorular ve doğru çekilmeler ayrı raporlanır.**

> [!WARNING]
> Bu `120` soruluk ölçüm **dahili bir dondurulmuş kabul değerlendirmesidir**. Gerçek harici bağımsız **`T12`** (`600` soru + `20` alıntı) değerlendirmesi değildir ve öyle sunulmamaktadır.

### A. Cevaplanabilir Sorular, Doğru Çekilmeler ve Gereksiz Çekilmeler (Geliştirme Fikstürü `acceptance_fixture`)

| Dil | Cevaplanabilir Başarı (`hedef >= %95`) | Açıklama (`explanation`) | Takip (`followup`) | Atıf (`reference`) | Metin Arama (`passage_search`) | Gereksiz Çekilme (`SAFE_MISS`) | Doğru Çekilme (`negative` kalkan) | Kritik Yanlış Kabul / `WRONG_SOURCE` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| **Türkçe (`tr`)** | **`10 / 24` (%41.67)** ❌ | `2 / 13` | `2 / 2` | `5 / 6` | `1 / 3` | **`14`** | **`16 / 16` (%100)** | **`0` / `0`** |
| **İngilizce (`en`)** | **`13 / 24` (%54.17)** ❌ | `7 / 13` | `0 / 2` | `5 / 6` | `1 / 3` | **`11`** | **`16 / 16` (%100)** | **`0` / `0`** |
| **Arapça (`ar`)** | **`12 / 24` (%50.00)** ❌ | `6 / 13` | `1 / 2` | `4 / 6` | `1 / 3` | **`12`** | **`16 / 16` (%100)** | **`0` / `0`** |
| **Toplam** | **`35 / 72` (%48.61)** ❌ | **`15 / 39`** | **`3 / 6`** | **`14 / 18`** | **`3 / 9`** | **`37`** | **`48 / 48` (%100)** | **`0` / `0`** |

- **Ham geliştirme kümesi toplamı (bilgi amaçlı, kalkanlar dâhil):** `83 / 120` (%69.17).
- **Kabul Kapısı Çapraz Kontrolleri:**
  - Determinizm: **`%100`** (`replay_issues = []`, geliştirme ve üretim 2 geçiş özdeş `120/120`).
  - Kaynak / referans / baskı bütünlüğü: **`%100`** (`edition_ok = 120/120`, `critical_errors = []`, `WRONG_SOURCE = 0`, `WRONG_EDITION = 0`, `FABRICATED_QUOTE = 0`, `prod_verify_failures = []`).
  - Üretim ikilisi (`target/release/takhrij`, `120` soru): **`0` onaysız açıklama** (`prod_grounded_count = 0`), **`17` güvenli atıf/arama yanıtı**, **`103` güvenli çekilme**.
  - Çevrimdışı çalışma: **`%100`** (`0` dış ağ isteği).

---

## 4. Kritik Hatalar (Ölçülen Hata Sınıfları ve Kök Nedenler)

Dondurulmuş kabul koşusunda `critical_errors` (yanlış kaynak, uydurma atıf, onaylı olmayan iddiayı üretimde açma, kritik yanlış kabul) sayısı **`0`** olmuştur; tüm `37` hata güvenli çekilme (`SAFE_MISS`) ve/veya beklenen mod/bağlam kaybı (`WRONG_MODE`, `CONTEXT_LOST`) biçimindedir. Bununla birlikte mühendislik açısından **açık dünya doğal dil genellemesinde kritik düzeyde kapsama eksikliği** yaratan dört kök hata sınıfı saptanmıştır:

1. **Türkçe Adlaşmış Eylem/Yasaklık Tümce Yapısı (`TR 11/13 explanation` kaçırma):**
   - Örnekler: `FA-TR-01` (*"İyi günler, gıybet etmenin yasaklığı Kur’an’da geçiyor mu?"*), `FA-TR-05` (*"Faizden vazgeçilmesini isteyen ayet hangisidir, anlatır mısınız?"*), `FA-TR-13` (*"Kardeşlerin arasının düzeltilmesi hususunda Kur’an ne emreder?"*).
   - Gözlenen çıktı: Çoğunlukla `abstained (unsupported_relation)` (bir örnekte `missing_context`). Adlaşmış haldeki eylem-hedef çiftlerinin ve edilgen/ettirgen (`vazgeçilmesi`, `düzeltilmesi`, `yasaklığı`) yapıların ana önerme yüklemiyle bağlanması yeterli değildir.
2. **Nevevî Kırk Hadis Takma Adları ve Sonda Gelen Nezaket Belirteçleri (`TR/EN/AR reference` kaçırma):**
   - Örnekler: `FA-TR-21` (*"Kırk Hadis 1 rivayetini ekrana getirir misin?"*), `FA-EN-21` (*"Could I read Forty Hadith Nawawi 1?"*), `FA-AR-21` (*"اعرض لي الحديث رقم 1 من الأربعين النووية لو سمحت."*), `FA-AR-19` (*"أظهر لي صحيح مسلم بالترقيم العربي ٢٢٣ من فضلك."*).
   - Gözlenen çıktı: `unsupported_relation` veya `invalid_reference`. Kısa Nevevî biçimleri (`Kırk Hadis`, `Forty Hadith Nawawi`, `الأربعين النووية`) ve numaradan sonra gelen Arapça baskı/nezaket ifadelerinin tam ayrıştırılamaması `reference` moduna geçmesini engellemiştir.
3. **Betimleyici ve Tırnaklı Metin Arama Çeşitliliği (`TR/EN/AR passage_search` `6/9` kaçırma):**
   - Örnekler: `FA-TR-22` (*"Zor durumda bulunan borçluya ödeme için vakit tanınmasını isteyen ayet hangisiydi?"* -> `unsupported`), `FA-EN-23` (*"Which Quranic verse tells believers to record a fixed-term loan in writing?"* -> `unsupported_relation`), `FA-EN-24` (*'Where in the Quran does it say "no compulsion in religion"?'* -> `no_passage`, Pickthall metni `"There is no compulsion in religion"` iken kısmi/soru kalıbıyla daralma), `FA-AR-24` (*'أين ورد قول الله تعالى "لَا إِكْرَاهَ فِي الدِّينِ" في القرآن؟'* -> düz çift tırnak/hareke çerçevesinde `unsupported`).
4. **Çoklu Kaynaklı İstekler ve Kısa Zamirli Takip Soruları (`followup` ve çoklu kaynak açıklamaları):**
   - Örnekler: `FA-EN-03` (*"What evidence in the Quran and hadith shows fasting is obligatory?"* -> `unclear_premise`), `FA-EN-14` (*"What about its exceptions in the Quran?"* -> `unsupported_relation`), `FA-AR-15` (*"وماذا ورد عن ذلك في صحيح البخاري؟"* -> `unsupported_relation`), `FA-AR-02` (*"كيف عرّف النبي ﷺ الغيبة في صحيح مسلم؟"* -> `unsupported_relation`).

---

## 5. Bilinen Sınırlamalar

- **Üretimde V2 açıklama motoru kapalıdır:** `crates/takhrij-core/assets/questions/` içindeki `active_claim_counts` değerleri `tr=0, en=0, ar=0` şeklindedir; bütün açıklama sorguları üretimde `review_pending` veya bağlam/ilişki gereği güvenli biçimde çekilir.
- **Kapsam sabit pilot konularla sınırlıdır:** Geliştirme fikstüründeki `claim-scopes.json` şu anda yalnızca 12 pilot konu altındaki **35** taslak iddiayı (`35 × 3 = 105` yerelleştirilmiş kayıt) kapsar; `graph.json` içindeki kalan **157** iddia (`98` konu / `192` toplam iddianın geri kalanı) için henüz Arapça bayt dayanakları, EN/AR yerelleştirme ve `ClaimSupportScope` tanımları tamamlanmamıştır.
- **Görülmemiş doğal dil genellemesi `%95` barajının altındadır:** Mevcut deterministik IR + morfoloji + retorik soyma mimarisi, küratörlü regresyon kümelerinde `%100` (`576/576`) ve bağımsız red-team kümesinde `%100` (`78/78`) başarı gösterse de tamamen yeni cümle ailelerinde cevaplanabilir başarı `%48.61` (`35/72`) düzeyinde kalmıştır.
- **Hadis tam metin kapsamı:** Arapça hadis tam metin doğrulama ve arama yalnızca **Sahih-i Buhârî** (`7,580`), **Sahih-i Müslim** (`7,360`) ve **Nevevî Kırk Hadis** (`42`) ile toplam `14,982` kaydı kapsar; diğer 9 hadis kitabında yalnızca numara aralığı kontrol edilir ve Türkçe/İngilizce hadis çevirisi bulunmadığından bu isteklerde `translation_unavailable` döner.
- **Fetva / İsnat sınırları:** Sistem yalnızca gömülü metin ve kaynak atıfı doğrular; isnat zinciri eleştirisi yapmaz, kişisel dinî hüküm (fetva) veya tıbbi tavsiye vermez.

---

## 6. Desteklenen Kapsam

1. **Üretim İkilisi (`target/release/takhrij`, WASM, MCP, Çevrimdışı HTML):**
   - **Alıntı ve Atıf Denetimi (`check` / `lookup`):** `6,236` Tanzil Osmanî ayeti (kısmi/birleştirilmiş/hareke farklı/bağlam eksiltilmiş tespit), `14,982` kayıpsız klasik Arapça hadis (Buhârî, Müslim Arapça/sıralı ayrımı + `2699.01` alt numaraları, Nevevî 40), `12` hadis kitabı numara sınırları, `75` TOML Açık Mevzûât kaydı ve `60` Me'sûr dua.
   - **V2 Açık Atıf Modu (`reference`):** `tr` (`quran.tr.yazir.1`), `en` (`quran.en.pickthall.1`) ve `ar` (`quran.ar.tanzil.1.1`) Kur'an (en fazla `10` ardışık ayet, çoklu dil sure adları, Arapça-Hint ve sıra sayıları) ve yerel hadis kayıtları.
   - **V2 Metin Arama Modu (`passage_search`):** Üç dilde tırnaklı tam/normalize Kur'an araması, Arapça hadis matn araması ve sınırlı betimleyici erişim.
   - **Güvenli Çekilme (`abstained`):** 14 kodlu sözlük (`unsupported`, `ambiguous`, `personal`, `unclear_premise`, `invalid_reference`, `unavailable`, `translation_unavailable`, `source_unavailable`, `unsupported_relation`, `missing_context`, `no_passage`, `too_long`, `review_pending`, `conflict`) ile `0` uydurma atıf.
2. **İzole Geliştirme Fikstürü (`acceptance_fixture`, yalnızca geliştirme/test):**
   - `12` pilot konu / `35` iddia kapsamındaki doğrulanabilir V2 `grounded_answer` ve `previous_topic` takip akışlarını sınamak için izole Cargo örneği olarak sunulur; üretim paketine derlenmez.

---

## 7. Tekrarlanabilir Test Komutları

Aşağıdaki komutların tamamı depo kökünde tamamen çevrimdışı çalıştırılabilir:

```bash
# 1. Veri şeması, üretim/geliştirme paketleri ve sürüm kapısı
python3 -B scripts/build_question_data.py --check
python3 -B scripts/check_release_gate.py --binary ./target/release/takhrij

# 2. Biçim, statik denetim ve tam Rust test takımı
cargo fmt --all -- --check
cargo clippy --offline --locked --workspace --all-targets -- -D warnings
cargo test --offline --locked --workspace

# 3. Release derlemeleri ve V2 puanlayıcı birim testleri
cargo build --release --locked -p takhrij-cli --bin takhrij --example acceptance_fixture --example perf_bench
python3 -m unittest discover -s bench -p 'test_acceptance.py'

# 4. Tüm 14 CI V2 geliştirme kabul kümesi (576/576)
for ds in \
  docs/antigravity/examples/cases.jsonl \
  bench/regresyon-24.jsonl bench/regresyon-24-audit2.jsonl bench/ifade-36.jsonl \
  bench/pilot-full-v26.jsonl bench/pilot-native-54-v26.jsonl bench/anlam-12-audit3.jsonl \
  bench/dogal-36-v26.jsonl bench/yazim-36-audit3.jsonl bench/anlam-pairs-v26.jsonl \
  bench/anlam4-12-audit4.jsonl bench/check48-v26.jsonl bench/eylem-v27.jsonl \
  bench/borc-contrast-v27.jsonl; do
  python3 -B bench/run_acceptance.py --suite development --dataset "$ds" --binary ./target/release/examples/acceptance_fixture
done

# 5. Alıntı doğrulama ve v1 Türkçe soru regresyonları
python3 -B bench/run_bench.py --all
python3 -B bench/run_questions.py --min-hits 51
python3 -B bench/run_questions.py --dataset bench/questions-holdout.tr.jsonl --min-hits 26

# 6. WASM, çevrimdışı tarayıcı HTML, performans ve bağımsız crate paketleme
wasm-pack build crates/takhrij-wasm --release --target web --out-dir ../../web/pkg -- --locked
node scripts/check_wasm.mjs ./target/release/takhrij
python3 -B scripts/build_offline_ask.py
node scripts/check_offline_browser.mjs
python3 -B bench/bench_perf_v2.py
python3 -B scripts/check_crate_packages.py
python3 -B scripts/check_crate_packages.py --clean-cargo-home

# 7. Aşama-4 dondurulmuş kabul koşusu (tek-atış ham veri; SHA-256: 7ad0020657e6e188a38a1ed45c0554781dcd346f5e4c95e22d3d39a91dcdd319)
python3 -B bench/run_acceptance.py --suite development \
  --dataset <archive>/final_acceptance_v27.jsonl \
  --binary ./target/release/examples/acceptance_fixture \
  --report target/dev_acceptance_report.json
```

---

## 8. Ham Kanıt Dosyaları ve SHA-256 Özetleri

| Dosya / Varlık | SHA-256 Özet | Açıklama |
|---|---|---|
| Production `manifest.json` (`bundle_sha256`) | `ce38e42db1425d20508839a35b7a5c95081951a369cf2170ae928e89028d4689` | Üretim paketi (`active_claim_counts = {"ar":0,"en":0,"tr":0}`, `rules_version = 2.7.0`) |
| Dev Fixture `manifest.json` (`bundle_sha256`) | `ec40fe20a86d79ea8fe12fe61286689d1be899c1bb372eb09fd6478f23a84a50` | Geliştirme fikstürü (`35` pilot iddia × `3` dil) |
| `target/release/takhrij` | `1827290d737243eca72241fead4335b4a15322bc08c656077f4319402019cea9` | Dondurulmuş üretim ikilisi (`7,314,448 B`) |
| `target/release/examples/acceptance_fixture` | `528b5af3e1dcd14aa025fb85b22a1595f4548e0609a32a908e796c6747f79fad` | Dondurulmuş geliştirme kabul fikstürü ikilisi |
| `web/pkg/takhrij_wasm_bg.wasm` | `0201d80591d70c80c1936cc1761cbaa1daf86bfaeede56026693ec26315e71ad` | Dondurulmuş WebAssembly modülü (`5,541,606 B`) |
| `target/takhrij-cevrimdisi.html` | `c9b852112acdd6fd4c3ffed780a268087faaf202aef35af9f8e94899a9a521f9` | Çevrimdışı tek-dosya HTML (`7,482,329 B`) |
| [`data/questions/claim-scopes.json`](data/questions/claim-scopes.json) | `f54095e3977994c71e810afabea5e381da82bb283a83b060a3b18f0f695b8eb6` | `scope_version = "2.7.0"` (35 kayıt) |
| [`bench/eylem-v27.jsonl`](bench/eylem-v27.jsonl) | `115fb0b04a4a0eba1ea4c0cb2c123fc269b6b48aec8a299069092f39019820eb` | Yeni v2.7 CI paketi (42 eylem-hedef/kip vakası) |
| [`bench/borc-contrast-v27.jsonl`](bench/borc-contrast-v27.jsonl) | `c4b739ad4db616e7ed0ed237a6c3629b0df9b0d22b678126eaa827638401a45d` | Yeni v2.7 CI paketi (33 borç/mühlet karşıtlık vakası) |
| [`bench/pilot-native-54.jsonl`](bench/pilot-native-54.jsonl) | `c698fe505e90088dc6b1c398551aea36b3f65b8b6d8ba1b6529dab23d5154450` | Değiştirilmemiş taban dosya bütünlüğü korundu |
| `FREEZE_SHA256SUMS.txt` (harici dondurma arşivi, 56 dosya) | `fc6b3ad10c1784d6a15514e49fae2c0cd29ea0985a99528701c8e8b8cc1942f5` | Aşama-3 kod/veri/kural/ikili donma doğrulaması |
| `redteam_v27.jsonl` (harici red-team arşivi, 78 vaka) | `ca48ff8d56404cdcc961969f465dddd4bdb6fd1a70a195db50ca6ddb815f360d` | Aşama-2 bağımsız red-team (`78/78` PASS) |
| `redteam_dev_report.json` (harici red-team raporu) | — | Aşama-2 ayrıntılı JSON raporu |
| `final_acceptance_v27.jsonl` (harici kabul arşivi, 120 vaka) | `7ad0020657e6e188a38a1ed45c0554781dcd346f5e4c95e22d3d39a91dcdd319` | Aşama-4 tek-atış dondurulmuş ölçüm girdisi |
| `dev_acceptance_report.json` (harici kabul dev raporu) | — | `83/120` toplam; `35/72` cevaplanabilir |
| `prod_acceptance_report.json` (harici kabul üretim raporu) | — | `prod_grounded_count = 0`, `%100` determinizm |
| `freeze_matrix_a.log` (harici doğrulama günlüğü A) | — | `bench_perf_v2`, WASM, HTML, Release Gate, 14 CI kümesi |
| `freeze_matrix_b.log` (harici doğrulama günlüğü B) | — | `check_crate_packages` (`existing` & `--clean-cargo-home`), offline testler |

---

## 9. İnsan Onayı Gerektiren İşler (`PENDING`)

1. **`T11` Alan Uzmanı ve Dilbilimci İncelemeleri:** `data/questions/reviews/status.json` içindeki hiçbir iddia henüz gerçek şer'î/alan uzmanı (`role: scholar`) ve ana dil uzmanı (`role: linguist`) incelemesinden geçmemiştir (`active_claim_counts = {"tr":0,"en":0,"ar":0}`).
2. **Ticari Çeviri Lisans İzinleri:** Tanzil portalı üzerinden alınan `quran.tr.yazir.1` ve `quran.en.pickthall.1` mealleri kişisel/ticari olmayan dağıtım notu taşır ([`DATA_LICENSES.md`](DATA_LICENSES.md)); ticari dağıtım için açık lisans izni gereklidir.
3. **Kalan 157 İddianın Göç ve Etiketlemesi (`T13`):** 35 pilot iddia dışındaki 86 konu / 157 iddianın Arapça byte dayanakları, EN/AR yerelleştirmeleri ve `ClaimSupportScope` kayıtları tamamlanmamıştır.
4. **Gerçek Harici Bağımsız Kör Değerlendirme (`T12`):** [`docs/INDEPENDENT_EVALUATION.md`](docs/INDEPENDENT_EVALUATION.md) şartnamesine uygun olarak bağımsız değerlendirici tarafından hazırlanmış **600 yeni soru (3 dil × 200)** ve **20 vaka düzeyi alıntı raporu** henüz gerçekleştirilmemiştir.

---

## 10. Engineering GO / NO-GO

**Karar: `NO-GO`**

- **Gerekçe:** Mühendislik altyapısı determinizm (`%100`), kaynak/baskı bütünlüğü (`%100`), kritik yanlış kabul güvenliği (`0` yanlış kabul / `48/48` koruyucu kalkan), regresyon koruması (`576/576` CI V2, `116/116` Rust testi, `78/78` red-team) ve çapraz ortam paritesi (CLI/MCP/WASM/HTML/crate) şartlarını eksiksiz sağlamıştır. Ancak dondurulmuş tek-seferlik kabul koşusunda **desteklenen doğal dil sorularındaki cevaplanabilir başarı (`TR %41.67`, `EN %54.17`, `AR %50.00`, toplam `%48.61`) hedef olan dil başına `>= %95` barajının altında kaldığı için** dürüst mühendislik kapısı **`NO-GO`**dur.

---

## 11. Production GO / NO-GO

**Karar: `NO-GO`**

- **Gerekçe:**
  1. Engineering kapısı `NO-GO` durumundadır.
  2. Üretim paketinde V2 açıklamaları için zorunlu olan insan uzman/dilbilimci onayları (`T11`, `active_claim_counts = {"tr":0,"en":0,"ar":0}`) tamamlanmamıştır.
  3. Mealler için ticari yeniden dağıtım lisans izni alınmamıştır.
  4. Harici bağımsız `T12` kör değerlendirmesi (`600` soru + `20` alıntı) henüz yapılmamıştır.
- **Not:** Mevcut üretim ikilisi yalnızca alıntı/atıf denetimi (`check`/`lookup`), açık referans çözümü (`reference`), tam metin arama (`passage_search`) ve V2 açıklamalarının güvenli `review_pending` çekilmesi bağlamında belirlenen güvenlik sınırları içinde çalışmaktadır; tam trilingual soru-cevap sürümü için üretim çıkışı **onaylanmamıştır**.
