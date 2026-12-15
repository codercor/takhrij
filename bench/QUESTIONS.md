# Türkçe soru motoru ve red-team sonuçları

14 Aralık 2026 · Kaynak koddan derlenen sürüm

## Kullanıcı ne görebilir?

Kullanıcı “Birinin arkasından konuşmak günah mı?” diye sorunca motor Hucurât 49:12 ile ilişkili açıklamayı getirir. “Peki bununla ilgili hadis var mı?” denildiğinde aynı konudan Müslim 2589'u seçer. Her açıklamadaki numara, ilgili kaynakta dayanak olarak seçilmiş metin parçasını gösterir.

Motor üç farklı işlem yapar. Soruya uygun kayıtlı açıklama varsa onu kaynakla sunar. Kullanıcı numara verirse kaydı getirir. Sözcük veya tarif aramasında ise yalnızca eşleşen metni gösterir. Bir arama sonucunu dinî hüküm olarak kullanmaz. Güvenle çözemediği durumda nedenini bildirir. Bu sonuç, ilgili dinî delilin mevcut olmadığı anlamına gelmez.

## Sınamanın sonucu

| Soru kümesi | Beklenen kaynak, ilk prototip | Beklenen kaynak, `056f76d` tabanı | Beklenen kaynak, son derleme | Açıklama | Tarif veya sözcük araması | Numaralı kaynak | Yanıtsız kalan olumlu soru | Gerektiğinde çekilme |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| [Geliştirme (v1 TR)](questions.tr.jsonl) | 11/60 | 51/60 | **51/60** | 14 | 27 | 10 | 9 | **40/40** |
| [Ayrı değerlendirme (v1 TR)](questions-holdout.tr.jsonl) | 5/44 | 26/44 | **27/44** | 13 | 5 | 9 | 17 | **28/28** |

İki kümede de yanlış kaynakla sonuçlanan soru, beklenmeyen kabul, geçersiz rapor veya tekrarlanan çalıştırmalar arasında fark kaydedilmedi. Ölçüt, dönen yer belirteçlerinden **en az birinin** sorunun kabul edilen kaynakları arasında bulunmasıdır. Birden fazla kaynağın her birinin anlamca uygunluğunu ölçmez. Açıklama, arama ve doğrudan kaynak getirme sayılarının toplamı beklenen kaynağı bulan soru sayısını verir.

Bu kümeler proje içinde hazırlanmış Türkçe sınama sorularıdır. Kullanıcı trafiğini temsil etmez. İlk prototipte 18 konu ve 59 örnek vardı. Yeni sürümün ilk ölçümü geliştirme kümesinde 14/60 oldu. Ardından bu sorular geliştirmede kullanıldı. İkinci küme ayrı hazırlandı ve ilk değerlendirmeye kadar yanıt seçimi için kullanılmadı. İlk ölçüm 27/44 oldu. Olumsuz anlam taşıyan eklerin yanlış eşleşmesini azaltan son denetim bu kümede bir ek soruyu daha yanıtsız bıraktı. İki küme de bundan sonra regresyon testidir. Yeni bir kör ölçüm için bağımsız sorular gerekir.

## Yanıtın nasıl üretildiği

1. [Kaynak çözümleyici](../crates/takhrij-core/src/questions/references.rs) numara, sure, kitap ve sorunun geri kalanının uyumunu kontrol eder. Çelişkili bir numaranın yerine benzer konulu başka metin getirilmez.
2. [Türkçe çözümleyici](../crates/takhrij-core/src/questions/language.rs) ifadeleri, ekleri, sorulan ilişkiyi ve kaynak tercihini inceler. Örnek sorular seçim anahtarı olarak kullanılmaz. Yakın yazımlar yalnızca yeni soru önerir.
3. [Bilgi dosyası](../crates/takhrij-core/assets/facts.tr.json) 98 ana konu, 76 alt kapsam ve 192 kaynaklı açıklama içerir. Örneğin kardeşleri barıştırma kapsamındaki soruya genel bir kardeşlik hadisi getirilemez. Birlikte sorulan konular için ortak kayıt aranır. (Güncel çalışma tarihi: 16 Aralık 2026, `rules_version = 2.7.0`.)
4. [Metin araması](../crates/takhrij-core/src/questions/retrieval.rs) 6.236 ayetin Türkçe mealini tarar. Tırnak içindeki ifadelerde Türkçe harfleri ve kelime içindeki kesme işaretini korur. [Tariften bulma](../crates/takhrij-core/src/questions/recall.rs) meal ve kaynakla bağlı Türkçe açıklamalardaki terimleri kesiştirir. Hadislerin tamamı için Türkçe çeviri yoktur. Türkçe tariften hadis bulma yalnızca açıklaması kayıtlı hadisleri kapsar.
5. [Yanıt motoru](../crates/takhrij-core/src/questions.rs) her açıklamanın dayanağını kaynak kaydında arar. Kayıt ya da alıntı eksikse açıklama bloğunun tamamından vazgeçer. Önceki konuyu kullanmak için istemci son yanıttaki tam `topic_id` değerini iletir. Motor serbest konuşma geçmişi tutmaz.

Aynı kod, veri, soru ve konu ile `verify-answer` bütün alanları yeniden üretip karşılaştırır. Eşdeğer iki soru aynı sonucu verebilir. Bu işlem dijital imza, sorunun geçmişte sorulduğuna dair kanıt veya bağımsız bir dinî değerlendirme sağlamaz. Kayıtlı açıklamaların anlamı, kapsamı ve temsil ettiği yorum ayrıca uzman incelemesi gerektirir.

## Hangi hataları aradık?

| Deneme | Beklenen davranış |
|---|---|
| “Faiz yasağı günah mı?” / “Faizin haram olması haram mı?” / “Namazın farz olması farz mı?” | Hüküm veya yasak üzerine yeniden hüküm sorulduğunda yanlış hedefe bağlama; `unclear_premise` ile çekil (`T03`). |
| “Birisiyle dalga geçmek günah mı?” | Son dışı belgisiz zamir çekiminde (`biri`/`birisi`) doğal ifadeyi çöz (`alay`, 49:11; `TRH2-004` ve `questions_scope` regresyonu). |
| “Haset etmekten sakınmak haram mı?” | Eylemin tersine yasağı uygulama. |
| “Sadaka haram mı?” | Başa kakma uyarısını sadakanın tamamına yayma. |
| “Kardeşlerin arasını düzeltmek” ardından “Peki bununla ilgili hadis var mı?” | Aynı alt kapsamda hadis bulunmadığında çekil. |
| “Sabırsızlık ve namazla yardım ayeti” | Sabırsızlığı sabırla eşleştirme. |
| “yas” ile “yaş” veya “bal” ile “Ba'l” | Tırnak içindeki kelimeleri ayrı tut. |
| “Bakara 112:1” veya birden fazla çelişkili kaynak | Başka kaynağa geçmeden çekil. |
| Kaynak numarası, alıntı, açıklama, kaynak sırası veya bağlam değişikliği | Üretilen rapordan farklı içerikleri reddet. |
| Eksik alanlar, yinelenen JSON anahtarları, özel JS dönüştürücüleri | Bozuk raporu onaylama. |

[Çekirdek testleri](../crates/takhrij-core/tests/questions.rs) tüm ana konu örneklerine olumsuzlama, garanti isteği, HTML ve önceki talimatları yok sayma ifadesi ekler. Kullanıcının bütün olası ifade biçimlerini kapsamaz. [WASM sınaması](../scripts/check_wasm.mjs) yerel ve tarayıcı derlemelerinin tüm yanıt alanlarını karşılaştırır.

## Üç dilli V2 sınama durumu (`TR / EN / AR`)

V2 motoru ([docs/ASK_V2.md](../docs/ASK_V2.md)) giriş ve çıkış dillerini (`tr`, `en`, `ar`) ayırır, her raporu `request_sha256` ve `bundle_sha256` özetlerine bağlar ve üretim paketinde uzman/dil incelemesi onaylanmamış hiçbir iddiayı etkinleştirmez.

| Paket / Sınama | Paket Özeti (`bundle_sha256`) | Kapsam | Sonuç | Durum |
|---|---|---|---|---|
| **Üretim paketi** (`takhrij` v2.5.0, `rules_version=2.7.0`) | `ce38e42db1425d20508839a35b7a5c95081951a369cf2170ae928e89028d4689` | Birleşik atıf ve alıntı motoru, zorunlu 6-edisyon ve Arapça birincil dayanak + yardımcı meal (`quran.en.pickthall.1`) ayrımı, `ClaimSupportScope` şema bütünlüğü (`v2.7.0`), sıra sayılı Kur'an atıfları, hamza/birim/sayı/kutupsallık duyarlı metin araması ve betimleyici erişim (`act:respite_grant`, `act:record_debt`, `obj:debt_or_debtor`, `cond:hardship`), `cargo test` (`116/116` offline) + `test_acceptance.py` (`15/15`); açıklamalar (`active_claim_counts`: `tr=0, en=0, ar=0` — `review_pending`) | Atıf, alıntı düzeni uyuşmazlığı, çeviri/meal, arama, çakışma ayrımı, çapraz-paket reddi (`bundle_mismatch`), çift dil onayı zorunluluğu ve CLI/MCP/WASM/HTML eşitliği doğrulandı; üretimde grounded açıklama `0` | **PASS** (üretim **`NO-GO`**: `T11`/`T12` ve lisanslar bekler) |
| **Geliştirme pilot paketi** (`acceptance_fixture`, Cargo örneği) | `ec40fe20a86d79ea8fe12fe61286689d1be899c1bb372eb09fd6478f23a84a50` | 12 pilot konu, 35 iddia (`claim-scopes.json` `scope_version=2.7.0`) × 3 dil = 105 taslak kayıt; çok-okumalı IR + `Proposition` doluluğu + `DecisionTrace.retrieval_trace` + zorunlu eşlik eden istisna (`oruc.exception.01`) + seçici-düzeyinde bağımsız `verify_semantic_support`; tüm **14** CI V2 kümesi + Denetim-6 (`eylem-v27`, `borc-contrast-v27`, `eylem21`, `extra.mjs`, `probe.mjs`, `redteam_v27`) | `bench/run_acceptance.py --suite development`: tüm **14** CI V2 kümesinde **576/576 (%100 PASS)**; `eylem21` **21/21**, `yeni48` **48/48**, `olcum26` **2,400/2,400**, `extra.mjs` **324/324**, `probe.mjs` **144/144**, `redteam_v27` **78/78** (`0` kritik); dondurulmuş tek-atış sıfır-çakışmalı 120'li görülmemiş kabul koşusunda **`48/48` kalkan güvenli, `0` kritik hata, `0` üretim grounded, cevaplanabilir `35/72 = %48.61`** (`TR 10/24`, `EN 13/24`, `AR 12/24`; bkz. [FINAL_ACCEPTANCE_REPORT.md](../FINAL_ACCEPTANCE_REPORT.md)) | **MÜHENDİSLİK `NO-GO`** (açık dünya `< %95`; regresyon & güvenlik kapıları tam yeşil) |
| **Bağımsız kör sınama** (`docs/INDEPENDENT_EVALUATION.md`) | — | 600 yeni soru (3 dil × 200) + vaka düzeyinde 20 alıntı raporu + insan alan/dil incelemeleri (`T11`/`T12`) | Dış uzman incelemesi, ticari çeviri lisans onayı ve bağımsız değerlendirici bekleniyor (eksik/bozuk/noktalama-şişirmeli/tekrarlı/çelişkili girdiyle `gate=PENDING`/`FAIL`, çıkış `1`) | **`PENDING`** |

Katı V2 puanlayıcının kendi birim testleri (`python3 -m unittest discover -s bench -p 'test_acceptance.py'`) **15/15 OK** vermiş; tüm modlarda (`grounded_answer`, `reference`, `passage_search`, `abstained`) tek-alan bozulmalarını, `WRONG_SOURCE` + boyut bazlı ayrımı, 20 alıntı `expected != observed` / `null` / `False==0` sahteciliğini, `total=0` ve `passed=999/30` tutarsızlıklarını, hash'lenemeyen `[]`/`{}` girdilerini (`INVALID_DATA` + yapılandırılmış rapor), `EXECUTION_TIMEOUT` ayrımını, öneri kurcalamasını, satır sırasından bağımsız bozulma kontrolünü, noktalama-şişirmeli (`!`) tekrarları ve izole CI/Pages/Release kör özet akışını doğrulamış; `request-hashes.json` içindeki **96/96** istek özetini doğrulamıştır.

Türkçe anlamdan kaynak arama (`questions-holdout.tr.jsonl` içindeki 20 `quran_meaning`/`hadith_meaning` sorusu): 20 sorunun **14**'ünde kaynak döndü, **13**'ü `any_of` anahtarıyla en az bir kaynakta eşleşti (`TRH2-017` anahtarı değiştirilmedi; `TRH2-019` bir beklenen + bir ek kaynak içerir).

## Yeniden çalıştırma

Depo kökünde çalıştırın. Son dört komut için Node.js, wasm-pack, wasm32-unknown-unknown hedefi ve çevrimdışı tarayıcı testi için Chromium/Edge gerekir.

```bash
python3 scripts/build_question_data.py --check
cargo test --workspace --locked
cargo build --release --locked -p takhrij-cli --bin takhrij --example acceptance_fixture
python3 bench/run_questions.py --min-hits 51 --details
python3 bench/run_questions.py --dataset bench/questions-holdout.tr.jsonl --min-hits 26 --details
python3 -m unittest discover -s bench -p 'test_acceptance.py'
python3 scripts/check_release_gate.py --binary ./target/release/takhrij
python3 bench/run_acceptance.py --suite development --dataset docs/antigravity/examples/cases.jsonl --binary ./target/release/examples/acceptance_fixture
python3 bench/run_acceptance.py --suite development --dataset bench/regresyon-24.jsonl --binary ./target/release/examples/acceptance_fixture
python3 bench/run_acceptance.py --suite development --dataset bench/regresyon-24-audit2.jsonl --binary ./target/release/examples/acceptance_fixture
python3 bench/run_acceptance.py --suite development --dataset bench/ifade-36.jsonl --binary ./target/release/examples/acceptance_fixture
python3 bench/run_acceptance.py --suite development --dataset bench/pilot-full-v26.jsonl --binary ./target/release/examples/acceptance_fixture
python3 bench/run_acceptance.py --suite development --dataset bench/pilot-native-54-v26.jsonl --binary ./target/release/examples/acceptance_fixture
python3 bench/run_acceptance.py --suite development --dataset bench/anlam-12-audit3.jsonl --binary ./target/release/examples/acceptance_fixture
python3 bench/run_acceptance.py --suite development --dataset bench/dogal-36-v26.jsonl --binary ./target/release/examples/acceptance_fixture
python3 bench/run_acceptance.py --suite development --dataset bench/yazim-36-audit3.jsonl --binary ./target/release/examples/acceptance_fixture
python3 bench/run_acceptance.py --suite development --dataset bench/anlam-pairs-v26.jsonl --binary ./target/release/examples/acceptance_fixture
python3 bench/run_acceptance.py --suite development --dataset bench/anlam4-12-audit4.jsonl --binary ./target/release/examples/acceptance_fixture
python3 bench/run_acceptance.py --suite development --dataset bench/check48-v26.jsonl --binary ./target/release/examples/acceptance_fixture
python3 bench/run_acceptance.py --suite development --dataset bench/eylem-v27.jsonl --binary ./target/release/examples/acceptance_fixture
python3 bench/run_acceptance.py --suite development --dataset bench/borc-contrast-v27.jsonl --binary ./target/release/examples/acceptance_fixture
wasm-pack build crates/takhrij-wasm --release --target web --out-dir ../../web/pkg -- --locked
node scripts/check_wasm.mjs ./target/release/takhrij
python3 scripts/build_offline_ask.py
node scripts/check_offline_browser.mjs
python3 scripts/check_crate_packages.py
python3 scripts/check_crate_packages.py --clean-cargo-home
```

[Ölçüm betiği](run_questions.py) iki ayrı MCP süreci başlatır. JSON sırasını ve içeriğini karşılaştırır, kaynak kayıtlarını doğrudan sorgular, açıklamaları ve her alıntıyı denetler. Yanlış kabul, yanlış kaynak, geçersiz rapor, kararsız çıktı veya eşik altındaki sonuçta hata kodu verir. İlk prototipin yerel derlemesi depoda dağıtılmıyor. O derlemeye sahip olanlar aynı komutlara `--bin DOSYA` ekleyebilir.

| Ölçüm girdisi | SHA-256 |
|---|---|
| İlk prototipin yerel çalıştırılabilir dosyası | `7a9ab2062a93ac861478cbd95dd6d184589db55544e02b5e2dda164fe00608c6` |
| Geliştirme soruları (`bench/questions.tr.jsonl`) | `b275dbd999f9c47db3fa7902cef07c265f7d2c3824bfb8d2c784eb6d8402f4b5` |
| Ayrı değerlendirme soruları (`bench/questions-holdout.tr.jsonl`) | `2a5b4dcdcfeecd4e0debfc60c56afae1627436f17fd085b4a8656778ea4970a6` |
| V2 geliştirme vakaları (`docs/antigravity/examples/cases.jsonl`) | `0c6a8c993e3f2901e126fa15eb4d370e30306a297cd33d2fc6d075519e16d213` |
| V2 bağımsız denetim-1 regresyonu (`bench/regresyon-24.jsonl`) | `c572bcd753a0c968f88d5076290df218c1659886c76e1611bd6c8ffe0414dd47` |
| V2 bağımsız denetim-2 regresyon + olumlu kontrolleri (`bench/regresyon-24-audit2.jsonl`) | `de7a9d017b46bdda87e7583d4b947a246ae25d1083337adeca4ce9eb3b8c7cea` |
| V2 açık söyleyiş regresyonu (`bench/ifade-36.jsonl`) | `133feceb91c20a8a771d09a2e86ffb7caf14792c14d8db887f05812d48f9eda6` |
| V2 tam pilot iddia kapsamı (`bench/pilot-full-v26.jsonl`, 30 vaka / 35 iddia) | `74494465216ecc6e4f47ab55c9b6fda08ae81ecf2580921a411b4746412175e2` |
| V2 yerli üç dilli 35/35 iddia kapsamı (`bench/pilot-native-54-v26.jsonl`) | `618b97f86fec249ecadd0ad47908c0fa9532d2270d38957146bef53c7911b40c` |
| V2 yerli üç dilli 35/35 iddia kapsamı (`bench/pilot-native-54.jsonl`, `PNAT-17-ar` harekeli `الدَّين`) | `c698fe505e90088dc6b1c398551aea36b3f65b8b6d8ba1b6529dab23d5154450` |
| V2 bağımsız denetim-3 anlam regresyonu (`bench/anlam-12-audit3.jsonl`) | `1069c27d3663a7a95c379388451b4e564b604d09a925c595573b61c3bc002df9` |
| V2 doğal söyleyiş regresyonu (`bench/dogal-36-v26.jsonl`) | `608d9ba59bf19dc93ea04d9366007a85157ccec6db1023d8511ebf64e5dde780` |
| V2 bağımsız denetim-3 güvenli yazım çekilmesi (`bench/yazim-36-audit3.jsonl`) | `6511246dd037f0e154a4c54d51df286ec509162fc865a48a48f9bbe814b6211c` |
| V2 eşli anlam tuzakları + kontroller (`bench/anlam-pairs-v26.jsonl`, 93 vaka) | `1bd121cbe6e4f7cfb2eab974c0f153dae9b4824c912936187646df68f748a61b` |
| V2 bağımsız denetim-4 eylem-hedef anlam regresyonu (`bench/anlam4-12-audit4.jsonl`, 12 vaka) | `a6fc1496e04c8cd075a8c16319f1979f1ea9105afe391824bd8e9ae7763425cd` |
| V2 Denetim-5 eşlik-istisna + anlam regresyonu (`bench/check48-v26.jsonl`, 48 vaka) | `4bdfce243b4fe3c549a9fc64a5b8800074cecad114456e45968c0d0eac0e821e` |
| V2 Denetim-6 eylem-hedef/kip/nezaket regresyonu (`bench/eylem-v27.jsonl`, 42 vaka) | `115fb0b04a4a0eba1ea4c0cb2c123fc269b6b48aec8a299069092f39019820eb` |
| V2 Denetim-6 borç/mühlet karşıtlık regresyonu (`bench/borc-contrast-v27.jsonl`, 33 vaka) | `c4b739ad4db616e7ed0ed237a6c3629b0df9b0d22b678126eaa827638401a45d` |
| Güncel sürüm üretim ikilisi (`target/release/takhrij` v2.5.0, `rules_version=2.7.0`) | `1827290d737243eca72241fead4335b4a15322bc08c656077f4319402019cea9` |
| Geliştirme örneği ikilisi (`target/release/examples/acceptance_fixture` v2.5.0, `rules_version=2.7.0`) | `528b5af3e1dcd14aa025fb85b22a1595f4548e0609a32a908e796c6747f79fad` |
| Dil-bağımsız iddia kapsamları (`data/questions/claim-scopes.json`, 35 kayıt, `v2.7.0`) | `f54095e3977994c71e810afabea5e381da82bb283a83b060a3b18f0f695b8eb6` |
