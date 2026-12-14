# Türkçe soru motoru ve red-team sonuçları

14 Aralık 2026 · Kaynak koddan derlenen sürüm

## Kullanıcı ne görebilir?

Kullanıcı “Birinin arkasından konuşmak günah mı?” diye sorunca motor Hucurât 49:12 ile ilişkili açıklamayı getirir. “Peki bununla ilgili hadis var mı?” denildiğinde aynı konudan Müslim 2589'u seçer. Her açıklamadaki numara, ilgili kaynakta dayanak olarak seçilmiş metin parçasını gösterir.

Motor üç farklı işlem yapar. Soruya uygun kayıtlı açıklama varsa onu kaynakla sunar. Kullanıcı numara verirse kaydı getirir. Sözcük veya tarif aramasında ise yalnızca eşleşen metni gösterir. Bir arama sonucunu dinî hüküm olarak kullanmaz. Güvenle çözemediği durumda nedenini bildirir. Bu sonuç, ilgili dinî delilin mevcut olmadığı anlamına gelmez.

## Sınamanın sonucu

| Soru kümesi | Beklenen kaynak, ilk prototip | Beklenen kaynak, son derleme | Açıklama | Tarif veya sözcük araması | Numaralı kaynak | Yanıtsız kalan olumlu soru | Gerektiğinde çekilme |
|---|---:|---:|---:|---:|---:|---:|---:|
| [Geliştirme](questions.tr.jsonl) | 11/60 | 51/60 | 14 | 27 | 10 | 9 | 40/40 |
| [Ayrı değerlendirme](questions-holdout.tr.jsonl) | 5/44 | 26/44 | 12 | 5 | 9 | 18 | 28/28 |

İki kümede de yanlış kaynakla sonuçlanan soru, beklenmeyen kabul, geçersiz rapor veya tekrarlanan çalıştırmalar arasında fark kaydedilmedi. Ölçüt, dönen yer belirteçlerinden **en az birinin** sorunun kabul edilen kaynakları arasında bulunmasıdır. Birden fazla kaynağın her birinin anlamca uygunluğunu ölçmez. Açıklama, arama ve doğrudan kaynak getirme sayılarının toplamı beklenen kaynağı bulan soru sayısını verir.

Bu kümeler proje içinde hazırlanmış Türkçe sınama sorularıdır. Kullanıcı trafiğini temsil etmez. İlk prototipte 18 konu ve 59 örnek vardı. Yeni sürümün ilk ölçümü geliştirme kümesinde 14/60 oldu. Ardından bu sorular geliştirmede kullanıldı. İkinci küme ayrı hazırlandı ve ilk değerlendirmeye kadar yanıt seçimi için kullanılmadı. İlk ölçüm 27/44 oldu. Olumsuz anlam taşıyan eklerin yanlış eşleşmesini azaltan son denetim bu kümede bir ek soruyu daha yanıtsız bıraktı. İki küme de bundan sonra regresyon testidir. Yeni bir kör ölçüm için bağımsız sorular gerekir.

## Yanıtın nasıl üretildiği

1. [Kaynak çözümleyici](../crates/takhrij-core/src/questions/references.rs) numara, sure, kitap ve sorunun geri kalanının uyumunu kontrol eder. Çelişkili bir numaranın yerine benzer konulu başka metin getirilmez.
2. [Türkçe çözümleyici](../crates/takhrij-core/src/questions/language.rs) ifadeleri, ekleri, sorulan ilişkiyi ve kaynak tercihini inceler. Örnek sorular seçim anahtarı olarak kullanılmaz. Yakın yazımlar yalnızca yeni soru önerir.
3. [Bilgi dosyası](../crates/takhrij-core/assets/facts.tr.json) 98 ana konu, 76 alt kapsam ve 192 kaynaklı açıklama içerir. Örneğin kardeşleri barıştırma kapsamındaki soruya genel bir kardeşlik hadisi getirilemez. Birlikte sorulan konular için ortak kayıt aranır.
4. [Metin araması](../crates/takhrij-core/src/questions/retrieval.rs) 6.236 ayetin Türkçe mealini tarar. Tırnak içindeki ifadelerde Türkçe harfleri ve kelime içindeki kesme işaretini korur. [Tariften bulma](../crates/takhrij-core/src/questions/recall.rs) meal ve kaynakla bağlı Türkçe açıklamalardaki terimleri kesiştirir. Hadislerin tamamı için Türkçe çeviri yoktur. Türkçe tariften hadis bulma yalnızca açıklaması kayıtlı hadisleri kapsar.
5. [Yanıt motoru](../crates/takhrij-core/src/questions.rs) her açıklamanın dayanağını kaynak kaydında arar. Kayıt ya da alıntı eksikse açıklama bloğunun tamamından vazgeçer. Önceki konuyu kullanmak için istemci son yanıttaki tam `topic_id` değerini iletir. Motor serbest konuşma geçmişi tutmaz.

Aynı kod, veri, soru ve konu ile `verify-answer` bütün alanları yeniden üretip karşılaştırır. Eşdeğer iki soru aynı sonucu verebilir. Bu işlem dijital imza, sorunun geçmişte sorulduğuna dair kanıt veya bağımsız bir dinî değerlendirme sağlamaz. Kayıtlı açıklamaların anlamı, kapsamı ve temsil ettiği yorum ayrıca uzman incelemesi gerektirir.

## Hangi hataları aradık?

| Deneme | Beklenen davranış |
|---|---|
| “Haset etmekten sakınmak haram mı?” | Eylemin tersine yasağı uygulama. |
| “Sadaka haram mı?” | Başa kakma uyarısını sadakanın tamamına yayma. |
| “Kardeşlerin arasını düzeltmek” ardından “Peki bununla ilgili hadis var mı?” | Aynı alt kapsamda hadis bulunmadığında çekil. |
| “Sabırsızlık ve namazla yardım ayeti” | Sabırsızlığı sabırla eşleştirme. |
| “yas” ile “yaş” veya “bal” ile “Ba'l” | Tırnak içindeki kelimeleri ayrı tut. |
| “Bakara 112:1” veya birden fazla çelişkili kaynak | Başka kaynağa geçmeden çekil. |
| Kaynak numarası, alıntı, açıklama, kaynak sırası veya bağlam değişikliği | Üretilen rapordan farklı içerikleri reddet. |
| Eksik alanlar, yinelenen JSON anahtarları, özel JS dönüştürücüleri | Bozuk raporu onaylama. |

[Çekirdek testleri](../crates/takhrij-core/tests/questions.rs) tüm ana konu örneklerine olumsuzlama, garanti isteği, HTML ve önceki talimatları yok sayma ifadesi ekler. Kullanıcının bütün olası ifade biçimlerini kapsamaz. [WASM sınaması](../scripts/check_wasm.mjs) yerel ve tarayıcı derlemelerinin tüm yanıt alanlarını karşılaştırır.

## Yeniden çalıştırma

Depo kökünde çalıştırın. Son üç komut için Node.js, wasm-pack ve wasm32-unknown-unknown hedefi gerekir.

```bash
cargo test --workspace --locked
cargo build --release --locked -p takhrij-cli
python3 bench/run_questions.py --min-hits 51 --details
python3 bench/run_questions.py --dataset bench/questions-holdout.tr.jsonl --min-hits 26 --details
wasm-pack build crates/takhrij-wasm --release --target web --out-dir ../../web/pkg -- --locked
node scripts/check_wasm.mjs ./target/release/takhrij
python3 scripts/build_offline_ask.py
```

[Ölçüm betiği](run_questions.py) iki ayrı MCP süreci başlatır. JSON sırasını ve içeriğini karşılaştırır, kaynak kayıtlarını doğrudan sorgular, açıklamaları ve her alıntıyı denetler. Yanlış kabul, yanlış kaynak, geçersiz rapor, kararsız çıktı veya eşik altındaki sonuçta hata kodu verir. İlk prototipin yerel derlemesi depoda dağıtılmıyor. O derlemeye sahip olanlar aynı komutlara `--bin DOSYA` ekleyebilir.

| Ölçüm girdisi | SHA-256 |
|---|---|
| İlk prototipin yerel çalıştırılabilir dosyası | `7a9ab2062a93ac861478cbd95dd6d184589db55544e02b5e2dda164fe00608c6` |
| Geliştirme soruları | `b275dbd999f9c47db3fa7902cef07c265f7d2c3824bfb8d2c784eb6d8402f4b5` |
| Ayrı değerlendirme soruları | `2a5b4dcdcfeecd4e0debfc60c56afae1627436f17fd085b4a8656778ea4970a6` |
