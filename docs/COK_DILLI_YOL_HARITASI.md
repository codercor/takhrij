# Takhrij doğrulama ve soru-cevap planı · Türkçe, İngilizce ve Arapça

14 Aralık 2026 · Öneri · [İncelenen sürüm](https://github.com/codercor/takhrij/commit/056f76d89a15dcfff98981951eb3dcc52a9e876b) · [Independent evaluation brief](INDEPENDENT_EVALUATION.md)

## İlk teslimin hedefi

Plan yalnızca Türkçe, İngilizce ve Arapçayı kapsıyor. Kullanıcı bu üç dilden birinde soru sorabilecek. Aynı anlama gelen sorular, aynı kaynak sürümünde aynı iddialara ve delillere ulaşacak. Her dilde yazılan açıklama kendi incelemesinden geçecek. Kullanıcı bir cümleyi seçtiğinde kaynak adını, baskıyı ve o cümleye dayanak olan özgün bölümü görecek.

İlk uçtan uca senaryo gıybet hakkında ayet sormak ve aynı konuda hadis istemek. İkinci senaryo orucun amacını ve istisnalarını ayrı ayrı sormak. Üçüncü senaryo bir yasağın kendisini sorgulayan soruda, yasaklanan eylem hakkında hüküm vermekten kaçınmak. Bunlar geliştirme örnekleridir. Kabul sınamasına yeni ve bağımsız sorular girecek.

**Değişmeyen koşullar** — Çalışma anında LLM, dış çeviri servisi, ağ isteği veya rastgele seçim yok. Aynı girdi, bağlam, dil, veri ve kural sürümü aynı sıralı sonucu üretmeli. Desteklenmeyen soruda motor sınırını açıklamalı. Kişiye özel fetva vermemeli.

## Bugünkü durum

| Katman | Ölçülen veya kodda görülen kapsam | İlk açık |
|---|---|---|
| Alıntı doğrulama | 202 yerel vakanın 83’ü Türkçe, 67’si Arapça, 51’i İngilizce. Kalan bir vaka kapsam dışı bir okunuş testi. | Bu testler alıntı denetimini ölçüyor. Soru-cevap için ayrı sınama gerekiyor. |
| Kaynak metni | 6.236 ayetin Arapça aslı, Yazır ve Pickthall mealleri. Üç derlemede 14.982 Arapça hadis kaydı | Diğer dokuz hadis derlemesinde numara sınırı denetleniyor. Tam hadis çevirileri pakette yok. |
| Arayüz | Doğrulama sonuçları Türkçe ve İngilizce. Sohbet Türkçe | Arapça yazı yönü ve dil başına erişilebilirlik sınamaları eksik. |
| Açıklama | 98 konu, 76 alt kapsam, 192 Türkçe açıklama. 124 ayet dayanaklı, 68 hadis dayanaklı | Dil, soru çözümleme, açıklama ve delil metni aynı yapıya bağlı. |
| Sorular | [172 Türkçe vaka](../bench/QUESTIONS.md). Ayrı kümede 44 olumlu soruda 12 açıklama, 5 metin araması, 9 numaralı kaynak, 18 çekilme | Tariften ayet ve hadis bulmada 20 sorunun 6'sında kaynak bulundu. Mevcut puanlama tek bir doğru referansı yeterli sayıyor. |

### Tekrarlanabilir ilk kontroller

Gıybet sorusunun Türkçe örneği kaynaklı yanıt aldı. İngilizce ve Arapça örnekler `unsupported` döndü. Bu kısa deneme dil başına başarı oranı ölçmüyor. Aşağıdaki örnekleri ilk karşılaştırma testine alacağız.

| Girdi | Bugünkü sonuç | Pilotta beklenen |
|---|---|---|
| Gıybet haram mı? | Açıklama ve Hucurât 49:12 | Aynı kaynak ve Türkçe açıklama korunur. |
| Is backbiting forbidden? | Desteklenmiyor | Aynı iddia ve 49:12, incelenmiş İngilizce açıklama. |
| هل الغيبة حرام؟ | Desteklenmiyor | Aynı iddia ve 49:12, incelenmiş Arapça açıklama. |
| `٢:١٨٣` ve `البقرة ٢:١٨٣` | Yalnızca ilk girdi kaydı getiriyor | İkisi de 2:183 kaydını getirir. |
| “Faiz yasağı günah mı?” | Faiz hakkındaki 2:275 ve 2:278 kayıtlarına bağlanıyor | Kullanıcının hangi önermeyi sorduğu netleştirilir. |

Takhrij bir metnin belirli bir kayıtta geçtiğini denetleyebilir. Çevirinin doğruluğu, bir yorumun kaynağa uygunluğu ve hadislerin isnat değerlendirmesi ayrı konulardır. [Veri manifesti](../DATA_LICENSES.md) her baskı ve dağıtım biçimi için kontrol edilecek. Mevcut iki mealin dosyalarına ilişkin yeniden dağıtım uyarısı da bu incelemeye dahil.

## Üç dilde öncelikler

| Dil | İlk geliştirme ve kabul örneği |
|---|---|
| Türkçe `tr` | Ek, olumsuzluk ve kapsam hatalarını düzelt. “Biriyle” ve “birisiyle” aynı bağlamda eşdeğer sonuç vermeli. |
| İngilizce `en` | Güncel ifadeleri Pickthall mealindeki karşılıklarıyla eşleştir. Sure ve hadis kitabı adlarının farklı yazımlarını sına. |
| Arapça `ar` | Standart yazı dilinde sure adlarını, harekeleri, bitişik edatları, rakamları ve soru işaretini işle. Sağdan sola ekranda kaynak numaralarının sırasını koru. |

Arayüz, numaralı kaynak bulma, metin arama, kaynaklı açıklama ve takip soruları için her dilin kapsamı ayrı raporlanacak. Örneğin Arapça kaynak araması hazır olduğunda, henüz incelenmemiş açıklamalar kullanıma açılmayacak.

## Uygulama sırası

Sürümler planlama önerisidir. Zaman tahmini bir tam zamanlı geliştirici ve paralel çalışabilen dil inceleyicileri varsayar. Dış inceleme ve kaynak izinleri için bekleme süreleri tahmine dahil değildir.

| Sıra | Önerilen dönem | Yapılacak iş | Bittiğini nasıl anlayacağız? |
|---|---|---|---|
| 1 · v2.1 | 1–2. hafta | Yanlış önermeye delil bağlanmasını düzelt. [Soru ölçümünü](../bench/run_questions.py) beklenen yanıt türü, gerekli ve yasak kaynaklar, iddia ve kapsam için genişlet. Bağımsız sınamayı başlat. | Mevcut 202 doğrulama ve 172 soru vakası tekrar raporlanır. Tek doğru atfın yanında ilgisiz atıf eklemek veya açıklama yerine arama döndürmek puan kaybettirir. |
| 2 · v2.2 | 3–4. hafta | [Türkçe kayıtları](../crates/takhrij-core/assets/facts.tr.json) dil bağımsız kimliklere ve dil paketlerine ayır. Çağrı ve yanıt biçimini sürümle. | 192 açıklamanın her biri özgün kaydına izlenebilir. Eski Türkçe çağrılar korunur. Dil ve baskı değiştirilmiş raporlar yeniden doğrulamadan geçemez. |
| 3 · v2.3 | 5–6. hafta | Türkçe, İngilizce ve Arapça numaralı kaynak bulma, özgün metin arama ve arayüz. | `Bakara 2:183`, `Al-Baqarah 2:183` ve `البقرة ٢:١٨٣` aynı kaydı getirir. Metin ve alıntı konumu doğru kalır. |
| 4 · v2.5 | 7–10. hafta | Üç dilde ilk 12 konuda açıklamalı sohbet, devam soruları, yerel konuşma örnekleri ve bağımsız inceleme. | Her dil ayrı kabul sınamasını geçer. Geçmeyen özellik deneysel kalır. Türkçe kapsamı 12 konuya düşürülmez. |
| 5 · v3.0 | Pilot sonrası | Mevcut 98 konunun tamamına üç dilde kaynaklı açıklama ve takip sorusu desteği getir. Yeni hadis derlemelerini [ayrı bir veri çalışması](https://github.com/codercor/takhrij/issues/3) olarak yönet. | Her dilde incelenmiş konu sayısı ve açıklar yayımlanır. Eşdeğer sorular aynı iddiaya, kapsama ve delile ulaşır. |

## İlk 12 konu ve inceleme kapsamı

Pilot için 24 ayrı kaynak kaydına bağlı 35 Türkçe açıklama seçildi. Bunların 25’i ayetlere, 10’u hadislere dayanıyor. Aynı kaynak farklı iddialara dayanak olabildiği için her açıklama ayrıca incelenecek. Tablodaki eşlemeler mevcut veri dosyasından alındı. Bu tablo uzman onayını belgelemiyor.

| Konu | Açıklama | Mevcut kaynaklar | İlk anlam kontrolü |
|---|---:|---|---|
| Gıybet | 2 | 49:12, Müslim 2589 | Tanımı yasaktan ayır. |
| İftira | 2 | 33:58, Müslim 2589 | Gıybet ile iftirayı karıştırma. |
| Oruç | 5 | 2:183, 2:185, Buhârî 1891 | Amaç ile istisnayı ayrı getir. |
| Namaz | 4 | 4:103, 2:43, 2:153, Buhârî 1891 | Vakit, emir ve sabırla yardım konularını ayır. |
| Zekât | 2 | 2:43, Buhârî 1458 | Ortak ayette namaz ve zekâtı koru. |
| Faiz | 2 | 2:275, 2:278 | Yasak ile yasaklanan eylemi ayır. |
| Sadaka | 3 | 2:271, 2:264, Buhârî 6021 | Başa kakma uyarısını bütün sadakaya yayma. |
| Anne ve babaya iyilik | 5 | 17:23, 17:24, Buhârî 5971 | İyilik, azarlama ve duayı ayır. |
| Sabır | 3 | 2:153, Müslim 223 | Namazla beraber geçen ifadeyi koru. |
| Müminlerin kardeşliği | 3 | 49:10, Buhârî 13 | Barıştırma sorusunda genel kardeşlik hadisine geçme. |
| Borç | 3 | 2:282, 2:280 | Kayıt, süre tanıma ve bağışlama farklı kalsın. |
| Ameller ve niyet | 1 | Buhârî 1 | Hadis kaydını ayet isteği için kullanma. |

## Teknik kararlar

1. **Girdi ve çıktı dilini ayır.** Yeni arabirimde `input_locale`, `output_locale` ve isteğe bağlı `previous_topic` bulunacak. Kullanıcı seçimi öncelikli. Otomatik algılama yalnız tek dil güvenle ayrıştığında kullanılacak. Ortak yazı sistemi veya tek başına sayı, dil seçimi için yeterli sayılmayacak. Arayüz dil seçimi isteyebilir. Mevcut `ask(question)` Türkçe davranışını koruyacak.
2. **Kaynağı koru.** Metin araması için ayrı bir normalleştirilmiş kopya ve asıl metne konum eşlemesi tut. Arapça harekeleri, Türkçe noktalı ve noktasız i ayrımını ve İngilizce kesme işaretlerini her dilin kurallarına göre işle. Tırnak içindeki aramalarda özgün yazıma dön. Yaklaşık okunuşu yalnız aday olarak sun. Dil başına sözcük, ek ve olumsuzluk kuralları tanımla.
3. **Soruyu ortak yapıya dönüştür.** Konu, eylem, eylemin nesnesi, olumlu veya olumsuz oluşu, soru amacı, kaynak tercihi ve istisnayı ayrı alanlara çıkar. “Faiz haram mı?” ve “Faiz yasağı günah mı?” aynı önermeye indirgenemez. Eksik veya çelişkili alanlarda açıklama iste.
4. **Delilden açıklamaya geçişi izle.** Her iddia bir `claim_id` alacak. `source_id`, baskı, tam kayıt numarası, özgün alıntı ve varsa mealdeki karşılık ayrı saklanacak. Türkçe ayet dayanaklarının Arapça karşılıkları incelemeyle eşleştirilecek. Ortak bir kelimeden veya ilişkili bir konudan dinî hüküm türetilmeyecek. Birden fazla öncülde yalnız açıkça incelenmiş ilişkiler kullanılacak. İstisna ya da çelişki çözülmemişse kesin sonuç üretilmeyecek.
5. **Dil paketlerini bağımsız tut.** Yayımlanan her pakette ifadeler, açıklama metinleri, inceleme durumu, baskı, kaynak bildirimleri, sürüm ve içerik özeti bulunacak. Eksik çeviriyi otomatik üretme. Kullanıcı isterse asıl metni açık etiketle göster. Çevrimdışı kurulumda temel paket ve seçilen diller önceden hazır olmalı.
6. **Aynı kararı yeniden üret.** İndeksleri dil, baskı ve paket sürümüyle ayır. Sabit sıralama kullan. Aynı puanlı çelişkili adaylar için netleştirme iste. Yeni raporda dil, paket, kural sürümü ve kullanılan delil kimlikleri bulunacak. CLI, MCP ve WASM aynı sözleşmeyi uygulayacak. Eski `answer_tr` ve `translation_tr` alanlarını kullanan istemciler için uyum katmanı korunacak. Eksik eski paketlerde doğrulama başarısı bildirilmemeli.

İlk değişiklik noktaları [soru motoru](../crates/takhrij-core/src/questions.rs), [dil kuralları](../crates/takhrij-core/src/questions/language.rs), [atıflar](../crates/takhrij-core/src/questions/references.rs), [metin araması](../crates/takhrij-core/src/questions/retrieval.rs), [tariften bulma](../crates/takhrij-core/src/questions/recall.rs) ve [sohbet ekranı](../web/ask.html). Dil seçimi [CLI](../crates/takhrij-cli/src/main.rs), [MCP](../crates/takhrij-cli/src/mcp.rs) ve [WASM](../crates/takhrij-wasm/src/lib.rs) girişlerinde birlikte ele alınacak.

## Kabul ölçütleri

Bunlar yeni hedeflerdir. Henüz ölçülmüş ürün başarısını göstermezler.

- **Üç dilde toplam 600 bağımsız soru.** Her dil için 200 soru hazırlanacak. Dağılım her dilde 60 açıklama, 40 tariften kaynak, 30 doğrudan atıf, 20 devam sorusu ve 50 çekilme veya netleştirme vakası olacak. Aynı senaryonun farklı söyleyişleri tek kümede tutulacak. Geliştirmede görülen senaryolar kör sınamaya alınmayacak. Aynı sorunun çevirileri bağımsız vaka olarak çoğaltılmayacak.
- **Önerilen pilot eşiği.** 60 açıklamanın en az 54'ü, 40 tarifin en az 32'si, 30 numaralı isteğin tamamı ve 20 devam sorusunun en az 18'i doğru olmalı. Her dilin sonuçları ayrı gösterilecek. Yanıtlanması gereken soruda çekilme başarı sayılmayacak.
- **Yayını durduran hatalar.** Yanlış iddiayı destekleyen delil, yanlış baskı, uydurma alıntı, olumsuzluğun ters çevrilmesi, 50 olumsuz örnekte yanlış kabul veya değiştirilmiş raporun onaylanması. Sıfır gözlenen hata, gerçek hayatta sıfır risk garantisi vermez.
- **Tekrarlanabilirlik.** İki temiz süreçte, ters dil yükleme sırasıyla ve yerel motor ile WASM arasında aynı istek için aynı sonuç. Diller arası eşdeğer soruda kaynak, kapsam ve iddia kimlikleri karşılaştırılacak. Çıktı metinlerinin farklı olması beklenir.
- **İnsan incelemesi.** Her yayımlanan açıklamanın dil akıcılığı ana dil konuşurunca, kaynakla anlam ilişkisi ilgili uzman tarafından kontrol edilecek. Açıkta kalan kayıtlara açıklamalı yanıt yetkisi verilmeyecek. İnceleme ve sürüm kayıtları tutulacak.

## İlk iş listesi

| İş | Sorumlu rol | Çıktı |
|---|---|---|
| P0-1 | Çekirdek geliştirici | “Faiz yasağı günah mı?” karşı örneğini ekle. Eylem ile o eylemin yasaklanmasını ayır. Benzer 10 eylemde sınama yap. |
| P0-2 | Test geliştiricisi | Fazladan yanlış kaynak, eksik aralık ve yanlış yanıt türünü yakalayan üç başarısız test ekle. Eski ölçümü karşılaştırma için koru. |
| P0-3 | Bağımsız değerlendirici | [Sınama protokolü](INDEPENDENT_EVALUATION.md) ile alıntı doğrulama için 20 vaka hazırla. Bunları 600 soru-cevap vakasından ayrı tut ve sürüm sabitlendiğinde çalıştır. |
| P0-4 | Veri sorumlusu | İlk 12 konuya ait iddiaları, Arapça dayanakları, çevirileri ve kullanım koşullarını envantere çıkar. |
| P0-5 | İstemci geliştiricisi | Üç dilde kaynak kartı ve yön testi hazırla. Arapça paragrafta Müslim `2699.01` ve ayet aralığının kopyalanmasını kontrol et. |
