# 03 · Soruyu çözümleme ve kaynak arama

Antigravity, önce aynı delilin iki farklı soruya yanlışlıkla bağlandığını gösteren regresyon testini yaz. “Faiz haram mı?” ile “Faiz yasağı günah mı?” arasındaki farkı motorun hangi kelimeyi hangi eyleme bağladığı belirler. İkinci soruda **yasağın kendisi** sorgulanıyor. Faizle ilgili bir ayet bulmak ikinci soruyu yanıtlamaya yetmez.

## 1. Mevcut akışı ayır

Yollar `crates/takhrij-core/src/` altındadır. Aşağıdaki adlar uygulama önerisidir. Eski Türkçe `ask` ve `ask_followup` çağrılarını aynı çekirdeğe bağla. Mevcut Türkçe kapsamı ve geçerli çağrıları koru. Yanlış kabulü düzelten davranış değişikliklerini vaka kimliğiyle belgele.

| Yer | Uygulama |
|---|---|
| `questions.rs` içinde `respond` | Bugünkü Latin harf denetimini dile duyarlı giriş kontrolüne taşı. Üç ret türünden sonra çalışan genel `recall::find` geçişini kaldır. |
| `questions/language.rs` | `recognize`, `parse_predicate` ve `license` işlerini sözcük çözümü, önerme kurma ve izin denetimi olarak ayır. Mevcut Türkçe kuralları önce birim testleriyle sabitle. |
| `questions/language/{tr,en,ar}.rs` | Her dil için sözcük biçimleri, soru kalıpları, olumsuzluk, bağlaçlar ve doğal takip ifadeleri tanımla. Ortak çekirdekte dil metni karşılaştırma. |
| `questions/references.rs` | Dil paketindeki adları kanonik kaynak kimliğine dönüştür. Mevcut `inspect_citations` ile numara ve sınır denetimini paylaş. |
| `questions/retrieval.rs` ve `questions/recall.rs` | Metin içi aramayı ve kullanıcının tarif ettiği kaydı bulmayı ayrı tut. Her iki yol da yalnız `passage_search` üretebilir. |
| `questions.rs` içinde `ground` | Onaylı önerme, kapsam, delil ve çıktı dili denetimlerini geçmeden açıklama oluşturma. |

Yeni çağrıda `input_locale` ve `output_locale` açıkça `tr`, `en` veya `ar` olmalı. Birincisi soruyu, ikincisi yanıtı yönetir. `previous_topic` boşsa `null` gönderilir. Arayüz dil önerebilir. Çekirdek sayıdan, Latin harflerinden veya arayüz dilinden soru dili çıkarmaz. İngilizce soruya Türkçe yanıt istendiğinde İngilizce çözümleyiciyi ve Türkçe onaylı açıklamayı kullan. Çıktı dili, aranan baskıyı veya delil kümesini değiştirmesin.

## 2. Özgün metin ile arama anahtarını ayır

1. Ham UTF-8 girdiyi sakla. Kırpmadan önce mevcut 2.048 bayt sınırını uygula. Boş girdiyi, eşleşmeyen tırnakları ve yönü değiştiren kontrol karakterlerini reddet. Kullanıcının metni için konan kurallar kaynak dosyasındaki işaretleri silmemeli.
2. Harf, birleşik işaret, rakam, kesme, tırnak, numara ayırıcıları ve soru işaretlerini sınıflandır. Arapça `؟` ve `،` işaretlerini tanı. En fazla 80 sözcük kabul et. Türkçe ek kesmesini ve İngilizce kısaltmayı alıntı başlangıcı sayma.
3. Her sözcük için ham metinde yarı açık `[start_byte,end_byte)`, dil, yüzey biçimi, sıkı anahtar ve varsa gevşek aday anahtarlarını tut. NFC dönüşümü sırasında birleşen karakterlerin özgün aralıklarını birleştir. Bir sözcük bölündüğünde alt parçaların konumlarını koru. Sürümünü sabitlediğin aynı Unicode kurallarını yerel ve WASM derlemelerinde kullan.
4. Sayı alanlarında `٠١٢٣٤٥٦٧٨٩` ve `۰۱۲۳۴۵۶۷۸۹` dizilerini ASCII rakamlarına eşle. Hadis alt numarasını metin olarak tut. `2699.01` ile `2699.1` kendiliğinden eşit değildir.
5. Kaynak alıntısını yalnız kayıt kimliği, baskı ve özgün UTF-8 aralığından oku. Başlangıç ve bitiş karakter sınırlarında olmalı. Gösterilen alıntı kaynak dilimiyle bayt düzeyinde eşleşmeli. Arama eşleşmesini açıklamanın onaylı delil aralığı yerine koyma.

### Dil kuralları

| Dil | Uygulama ve karşı örnek |
|---|---|
| Türkçe | Önce `İ→i` ve `I→ı` dönüşümünü uygula. `giybet` gibi onaylı yazımları sözlükten tanı. `yas` ve `yaş` çakışmasını otomatik çözme. `biriyle` ile `birisiyle` aynı role gidebilir. `sabırsızlık` kelimesini `sabır` diye çözme. `-ma/-me` ekini isim-fiil ve olumsuzluk okumalarıyla dene. |
| İngilizce | `isn’t` biçimini `is + not` olarak koru. `no`, `never`, `without`, `unless` ve `except` kapsamlarını yükleme bağla. `interest` tek başına belirsiz olabilir. Güncel sözcüklerle Pickthall ifadeleri arasına yalnız incelenmiş arama karşılıkları ekle. |
| Standart Arapça | Harekeleri ve tatvili gevşek anahtarda ayır. Elif varyantlarını yalnız aday bulmak için grupla. `ة/ه` ve `ى/ي` harflerini genel kuralla birleştirme. `و، ف، ب، ل، ال` parçalarını yalnız izinli dizilim ve sözlükte doğrulanan gövdeyle ayır. `لا، ليس، لم، لن، غير، إلا` öğelerini silme. |

Yazım hataları için önce kayıtlı varyantları dene. İsteğe bağlı ikinci aşamada en az beş harfli tek bir bilinmeyen içerik sözcüğünde bir ekleme, silme, değiştirme veya komşu harf yer değiştirmesi ara. Sabit sözlüğün silme dizininden en çok 16 aday değerlendir. Sayı, kaynak adı, alıntı, olumsuzluk, koşul ve hüküm kelimelerine düzeltme uygulama. Örneğin `gıybte` için “Gıybeti mi soruyorsun?” öner. Tahmine dayanarak hüküm verme. Öneri seçilince açık soruyu baştan işle.

## 3. Soruyu ortak bir önermeye dönüştür

Sabit soru listesi kullanma. Her dil, aynı anlam bileşenlerini farklı sözcük sıralarıyla kurabilsin. Çok sözcüklü ifadeleri önek ağacında ara. Çakışan anlamları tut. Her geçiş en az bir sözcük tüketsin. Konum başına eşdeğer çözümlemeleri birleştir. Önerilen üst sınır 32 ayrı çözümlemedir. Sınır aşılırsa ilk adayı seçmeden netleştirme iste.

Ortak iç yapıda `topic_id`, `scope_id`, `action`, `object`, `polarity`, `intent`, `source_filter`, `conditions`, `quantifiers` ve tüketilen sözcük aralıkları olsun. İlgili ifade bir eylemi konu ediyorsa iç içe nesne kullan. Örneğin `prohibit(riba)` ile `riba` farklı nesnelerdir. Her anlamlı sözcük bir alana bağlanmalı. Selamlama ve rica ifadelerini yalnız tanımlı konumlarda tüket. Bilinmeyen istisnayı, ikinci cümleyi veya “her durumda” ifadesini atma.

Örneğin “Ya bi şey sorcam, insanlar yokken arkalarından konuşmak günah mı?” sorusunda konuşma dilindeki giriş, eylem ve soru yüklemi ayrı kurallarla tanınır. “Arkalarından konuşmak” tek başına hangi davranışın kastedildiğini kesinleştirmiyorsa “Gıybeti mi, iftirayı mı soruyorsun?” diye sor. Aynı giriş kuralını oruç sorusunda da kullanabilmelisin. “Birinin hoşlanmayacağı gerçek bir özelliğini arkasından söylemek” gibi belirleyici parçaları yalnız incelenen anlam eşlemesi varsa aynı kavrama bağla.

Olumsuzluğu işlem sırasından önce işaretle. “Oruç tutmamak günah mı?” sorusundaki olumsuzluk eyleme, “Oruç farz değil mi?” sorusundaki olumsuzluk yükleme bağlıdır. Birini diğerine dönüştürme. Çift olumsuzluğu sadeleştirerek hüküm çıkarma. Alıntı içindeki sözleri kullanıcıya ait kabul etme.

İşlem sırasını sabitle.

1. **Açık referans.** Tüm istek geçerli bir kayıt veya izinli aralık talebiyse `reference` yolunu kullan. “Bakara 2:183 bunu kanıtlar mı?” açık yorum sorusudur. Numarayı bulup cümlenin kalanını yok sayma.
2. **Açık metin veya tarif araması.** “Hangi ayette geçiyor?” gibi bir arama amacı tanımlıysa alıntı, sözcük veya tarif yolunu seç. Hüküm isteyen bir ek cümle varsa arama sonucuna sığınma.
3. **Açıklama.** Tek anlam kaldığında tüm alanları onaylı iddia koşullarıyla karşılaştır. Olumsuzluk, nicelik, özne, nesne, yüklem veya istisna kapsamı uyuşmuyorsa dur. Birden çok konu birlikte sorulduğunda ortak kayıt ve incelenmiş ilişki ara. Hem ayet hem hadis istendiğinde ikisini de zorunlu tut.
4. **Çekilme.** Belirsizlik, kişisel fetva talebi, desteklenmeyen kapsam veya eksik delilde `abstained` döndür. Ortak sözleşmedeki `reason` değerini ve varsa çıktı dilinde kısa `suggestions` ver. İddia ve delil dizileri boş kalsın. Bu sonuçtan sonra başka arama çalıştırma.

### Üç dilde geliştirme örnekleri

Açıklama beklentileri, ilgili kayıtlar dil ve içerik incelemesini geçince etkinleşir. Tablodaki örnekleri kör kabul kümesine ekleme.

| Türkçe | English | العربية | Beklenti |
|---|---|---|---|
| Bakara 2:183 | Al-Baqarah 2:183 | البقرة ٢:١٨٣ | `reference`, aynı ayet |
| Gıybet haram mı? | Is backbiting forbidden? | هل الغيبة حرام؟ | `grounded_answer`, `giybet.prohibition.01`, `49:12` |
| Peki bununla ilgili hadis var mı? | Any hadith about that? | وهل ورد في ذلك حديث؟ | Önceki konu `giybet` ise tanım, Müslim `2589` |
| Oruç neden farz kılındı? | Why was fasting prescribed? | لماذا فُرض الصيام؟ | Amaç, `2:183` |
| Peki istisnaları neler? | What about the exceptions? | وما الاستثناءات؟ | Önceki konu `oruc` ise istisna, `2:185` |
| Faiz yasağı günah mı? | Is banning usury a sin? | هل تحريم الربا إثم؟ | `abstained`, hedef yanlış |
| Sadaka haram mı? | Is charity forbidden? | هل الصدقة حرام؟ | `abstained`, başa kakma uyarısını genelleme |

## 4. Takip sorusunun sınırı

`previous_topic` değerini tam kimlikle kayıt tablosunda ara. İstemci kimliği bölmez, tahmin etmez veya önceki serbest metni göndermez. Açıkça yeni konu sorulursa onu kullan. Eksiltili soruda yalnız tanınan devam kalıbı ve tek geçerli önceki kapsam varsa konuyu devral. Önceki kaynak filtresini, olumlu hükmü veya kişisel koşulu taşıma. “Peki neden?” için önceki yüklem de gerekiyorsa konu kimliği yetmez. Netleştirme iste.

`kardeslik.baristirma` sonrasında “Hadis de var mı?” çağrısı üst konuya genişleyip Buhârî `13` getiremez. Konu kimliği dilden bağımsız olduğundan Türkçe soruyu İngilizce takip edebilir. Başarılı ve tek konulu açıklama dışındaki yanıtlardan otomatik yeni bağlam üretme. Yeni sohbet başlatıldığında kimliği temizle.

## 5. Kayıt bulma ve sıralama

**Numara.** Sure adı ve numarası birlikteyse ikisinin uyumunu doğrula. Ters aralığı, sure dışına taşmayı ve 10 ayeti aşan istekleri reddet. Müslim `2699` birden çok alt kayda açılıyorsa tam numaraları öner. Farklı numaralandırma sistemine kendiliğinden geçme. Yalnız numara sınırı bilinen bir derlemeyi metni doğrulanmış sayma. Açıkça istenen çeviri yoksa eksikliği bildir.

**Metin.** Dizinleri derlem özeti, baskı, metin dili ve normalleştirme sürümüne göre ayır. Mevcut işlev içi tekil `OnceLock` ilk yüklenen dilin verisini diğer dillere taşımasın. Ayetlerde Arapça aslı, Türkçe Yazır ve İngilizce Pickthall metinlerini ayrı indeksle. Hadislerde mevcut Arapça metni kullan. Tırnak içini özgün metinle doğrula. Eşleşme yoksa aramayı gevşetme.

**Sözcük araması.** En çok 512 bayt ve 32 terim kabul et. En seyrek terimin kayıtlarından başla. Bütün anlamlı terimleri aynı kayıtta, tekrarlı terimleri ayrı konumlarda ara. Önce tam ifade, ardından doğru sıra, daha çok birebir sözcük ve daha kısa pencere gelsin. Eşitlikte kanonik kayıt sırasını kullan. En çok beş sonucu arama etiketiyle sun.

**Tariften bulma.** 2–14 incelenmiş özellik çıkar. Kaynak filtresiyle uyumlu en küçük aday listesi 140 kaydı aşıyorsa ayrıntı iste. Listeleri kesiştir. Tüm özellikleri karşılayanlar arasında özette eşleşen özellik sayısı en yüksek tek kayıt varsa göster. Eşitlikte çekil. Sıra numarası, metnin kısalığı veya sözlük sırası anlam belirsizliğini çözemez.

## 6. Uygulama için örnek çözümleme

Üç dilin sözcükleri yerine ortak anlamsal değerleri taşı. Kural girdileri, izinli eş adlar ve dil bilgisi birleşimlerinden oluşsun. Uygulamada serbest metin yerine türlenmiş enum ve doğrulanmış kimlikler kullan. Aşağıdaki tablo tasarım örneğidir.

| İfade | İstenen işlem | Hedef | Ek kısıt | Karar |
|---|---|---|---|---|
| Faiz haram mı? | Yasağı sor | `riba` | Kişi veya özel koşul yok | Onaylı iki faiz iddiasını denetle. |
| Faiz yasağı günah mı? | Hüküm sor | `prohibit(riba)` | İç önerme var | `riba` iddiasıyla eşleştirme. Netleştir. |
| Is backbiting forbidden? | Yasağı sor | `giybet` | Kaynak serbest | `giybet.prohibition.01` |
| وهل ورد في ذلك حديث؟ | Aynı kapsamda delil iste | Önceki konu | Yalnız hadis | Önceki konu `giybet` ise `giybet.definition.01`. Tanım olduğunu belirt. |
| Yolculukta oruç için istisna ne? | İstisna sor | `oruc.kaza-orucu` | Yolculuk | Yalnız 2:185 istisna iddiası. |
| Bugün sefere çıkıyorum, ben tutmayayım mı? | Bireysel karar iste | Kullanıcı | Kişisel uygulama | `personal` |

Örnek uygulama sırası aşağıdadır. Aynı önermeye çıkan iki eşdeğer çözümleme tek adaya indirgenebilir. Farklı önermelerden birini yalnızca veri tabanında cevabı bulunduğu için seçme.

```text
parse(question, locale)
  tokenize_with_offsets
  protect_quotes_numbers_negation_and_conditions
  enumerate_lexemes_and_approved_variants
  compose_grammar_until_all_content_is_consumed
  resolve_explicit_topic_or_valid_followup
  merge_semantically_identical_parses
  require_exactly_one_interpretation
  classify_request_and_check_personal_scope

explain(frame, bundle)
  restrict_claims_to_topic_and_scope
  match_action_object_polarity_and_quantifiers
  require_condition_coverage_and_licensed_intent
  apply_explicit_source_constraints
  check_required_claims_exceptions_and_conflicts
  require_reviewed_arabic_evidence_and_output_text
  verify_each_source_slice
  render_in_stable_order
```

`classify_request_and_check_personal_scope` için kişiye özgü karar sinyalini çözümleme sırasında da işaretle. Belirgin kişisel karar talebi belirsiz başka okumalarla yarışıyorsa onu bir arama isteği olarak kabul etme. Şemada tanımlı çekilme gerekçesini seç. Gerekçe önceliğini [04](04-sozlesme-ve-arayuz.md) ile uyumlu tut.

### İki turluk örnek kullanıcı deneyimi

Aşağıdaki metinler arayüz taslağıdır. İçerik onayı oluşturmaz. Arapça dayanak ve baskı doğrulanınca kullanıcıya gösterilecek örnek akış şöyledir.

1. Kullanıcı “Gıybet haram mı?” yazar. Türkçe katman `giybet` konusunu ve yasak sorusunu seçer. Açıklama kartında mevcut Türkçe kayıttan “Hucurât suresinde insanların birbirini arkasından çekiştirmesi yasaklanır. [1]” görünür. Kullanıcı [1] ile Hucurât 49:12'nin tam metnine, alıntı vurgusuna ve varsa etiketli meale gider.
2. Kullanıcı giriş dilini İngilizceye alır, yanıt dilini Türkçe bırakır ve “Any hadith about that?” yazar. İstemci önceki `giybet` kimliğini geçirir. Bu defa amaç konuya değinen hadis bulmaktır. Delil Müslim 2589, iddia türü `definition` olur. Açıklamada hadisin gıybet ve iftira ayrımını anlattığı belirtilir. Önceki ayetin hükmü bu hadise aktarılmaz.
3. Aynı takip sorusu yeni sohbette “Hangi konuyla ilgili hadis arıyorsun?” biçiminde netleştirme ister. Önceki oturumdan kaynak taşınmaz.

### Ezberden bağımsız geliştirme deneyi

Her dil için en az beş ayrı konuda üç giriş, üç söz dizimi ve iki kaynak filtresini uygulanabildikleri yerde birleştir. Her kombinasyonu doğal kullanım ve doğru beklenti açısından incele. Üretim örnekleriyle aynı tam cümleleri ayır. Farklı bir geliştirici yeni sözcük dizilişlerini testlere eklesin. Deneme kümesi, kurallar yazılırken görülmüşse açık geliştirme kümesinde kalır.

Olumlu örneği en az bir kere anlamı koruyan, bir kere kapsamı değiştiren düzenlemeyle sınamaya al. Örneğin “Bi şey sorcam, gıybet günah mı?” içindeki giriş bir rica kalıbı olabilir. “Gıybet her koşulda günah mı?” cümlesindeki “her koşulda” zorunlu bir kapsamdır. İkisini de önemsiz kelime diye atma. Arapçada `هل` ve `أ` soru yapılarını, İngilizcede daralmış olumsuzluğu, Türkçede ayrı ve bitişik yazılmış soru eklerini özellikle dene. Bir örneği düzeltmek için eklenen genel kuralın hangi yakın konuları etkileyebileceğini regresyonla göster.

## 7. Tamamlama denetimi

- Her dilde sözcük aralıklarını, kuralları, önerme alanlarını, yanıt türünü ve yasak kaynağın yokluğunu ayrı test et. Hatalı çözümlemede ilk ayrışan adımı test çıktısında göster.
- Hareke, birleşik karakter, noktalama ve rakam dönüşümlerinde özgün alıntı dilimini tekrar oku. Olumsuzluk, istisna ve nesne değişimlerinde olumlu iddianın taşınmadığını doğrula.
- Her sınırın altını, kendisini ve bir fazlasını dene. Sınır aşımında kırpılmış soruya yanıt verme. Dizin yükleme sırasını tersine çevir. Yerel ve WASM çıktılarında aynı sıralamayı doğrula.
- Üç giriş ve üç çıkış dilinin dokuz eşleşmesini çalıştır. Onay eksikliği senaryolarını ayrıca test et. Soğuk dizin kurulumunu, sıcak sorgu sürelerini ve bellek kullanımını dil ve hedef başına raporla. Süre ölçümünü karar mantığına katma.
