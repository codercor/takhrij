# 01 · Mühendislik planı ve iş sırası

## 1. Ürünün verdiği güvence

Kullanıcı serbestçe soru yazabilsin, önceki konuyu sürdürebilsin, delili açıp ilgili alıntıyı kontrol edebilsin. Motor sorduğu şeyi tam olarak çözebildiği ölçüde yanıt versin. Bir metnin kayıtla eşleşmesi, bir iddianın metinle ilişkisinin uzman incelemesinden geçmesi ve raporun yeniden üretilebilmesi ayrı ayrı gösterilsin.

Önerilen üç güvenceyi bağımsız sına.

| Soru | Denetleyen | Bu denetimin sınırı |
|---|---|---|
| Metin o kayıtta geçiyor mu? | Gömülü baskı, kayıt numarası, özgün metin ve bayt aralığı | İçeriğin tarihsel sıhhatini veya yorumun doğruluğunu tek başına belirlemez. |
| Delil tam bu önermeyi destekliyor mu? | Onaylı iddia, kapsam, ilişki ve istisna denetimi | Önceden incelenmemiş yeni hüküm çıkarılamaz. |
| Başka biri aynı raporu elde eder mi? | Sabitlenmiş istek, kural, veri sürümü ve tam rapor karşılaştırması | Kimlik doğrulama, dijital imza ve insan incelemesinin yerini tutmaz. |

Serbest anlatım, sınırlı ve denetlenebilir bir anlam alanına çözümlenir. **Yeni cümleleri anlayabilmek** kelime biçimleri, eş anlamlar, eylem ve nesne ilişkileri, olumsuzluk, koşul ve konuşma bağlamının birleşiminden gelir. “Her soruyu anlar” vaadi verme. Bilinmeyen bir ifadeyi yok sayarak cevaplama. Uygun durumda tek ve kısa bir netleştirme sorusu sor.

## 2. Başlangıç bulguları

14 Aralık 2026 tarihinde `056f76d89a15dcfff98981951eb3dcc52a9e876b` üzerinde ayrı ve temiz bir kopyada yapılan tekrar ölçümü aşağıdadır. Sürüm ilerlemişse bunları karşılaştırma noktası olarak kullan. Rust çalışma alanı bu tabanda `2.0.0`, edition `2024`, asgari Rust `1.85`. Yayın etiketi ile dalın kodu farklı olabilir.

| Denetim | Gözlenen |
|---|---|
| Çalışma alanı testleri | 69 geçti, 0 başarısız |
| Alıntı doğrulama | 150/150 ana ve 52/52 karşı örnek |
| Türkçe 100 soru | 51/60 olumlu isabet, 40/40 gerekli çekilme |
| Ayrı 72 soru | 26/44 olumlu isabet, 28/28 gerekli çekilme |
| Her iki soru kümesi | Beklenmeyen kaynak isabeti, yanlış kabul ve kararsız sonuç sayaçları sıfır. Bu metrikler tüm iddiaların doğruluğunu ölçmüyor. |

| Gerçek girdi | Gözlenen | Hedef |
|---|---|---|
| Faiz haram mı? | 2:275 ve 2:278 | Doğrudan soruyu koru. |
| Faiz yasağı günah mı? | Aynı iki ayetle açıklama | Yasağın kendisi soruluyor. Delilsiz çekil ve kastedileni sor. |
| Faizin haram olması haram mı? | Aynı iki ayetle açıklama | İç içe önermeyi tanı. Yanlış hedefe hüküm bağlama. |
| Biriyle dalga geçmek günah mı? | 49:11 | Aynı anlamdaki sözcük biçimlerini koru. |
| Birisiyle dalga geçmek günah mı? | `unsupported_relation` | Türkçe biçimbilgisi üzerinden aynı 49:11 sonucuna ulaş. |
| Is backbiting forbidden? / هل الغيبة حرام؟ | İkisi de `unsupported` | İncelemeden sonra aynı iddia ve 49:12. |
| ٢:١٨٣ / البقرة ٢:١٨٣ | İlki bulunuyor, ikincisi reddediliyor. | Sure adıyla numara uyuştuğunda ikisini de çöz. |
| Müslim 2699 | İki alt kayıt birlikte geliyor. | V1 davranışını koru. V2 tekil kayıt belirsizse iki tam adresi öner. |

## 3. Tek karar motoru

`crates/takhrij-core` kararların tek sahibi olsun. İstemciler doğrulanmış raporu taşır, biçimlendirir ve aynı çekirdekle yeniden denetler. İkinci bir JavaScript yorumlayıcısı yazma.

```mermaid
flowchart TD
  I["Açık istek ve bağlam"] --> P["Dile özgü çözümleme"]
  P --> D{"İstek türü"}
  D -->|"Kayıt"| R["Tam adres ve baskı"]
  D -->|"Metin"| S["Alıntı veya tarif araması"]
  D -->|"Açıklama"| F["Önerme ve kapsam"]
  D -->|"Belirsiz"| N["Netleştir veya çekil"]
  F --> G{"İddia ve delil onaylı mı?"}
  G -->|"Evet"| E["İddiaları kayda bağla"]
  G -->|"Hayır"| N
  E --> V["Raporu doğrula"]
  R --> V
  S --> V
  N --> V
```

Numara ve metin yolları başarısızsa kendi gerekçeleriyle çekilir. Kaynak metni aramak ve kullanıcı tarafından yazılmış bir alıntıyı doğrulamak farklı uçlardır. Bir kullanıcı “bu söz gerçekten bu ayette mi?” diye soruyorsa mevcut alıntı denetimini açıkça öner veya o araca yönlendir. Salt numarayı bularak onay verme.

### Önerilen Rust ayrımı

Yollar `crates/takhrij-core/src/` altındadır. Mevcut sınırları koru. Her yeni dosyayı sorumluluğu oluştuğu aşamada ekle.

| Modül | Girdi ve çıktı | Sınır |
|---|---|---|
| `questions.rs` ve `lib.rs` | Mevcut girişler, yeni `ask_v2` ve `verify_answer_v2` | Eski çağrıları açık Türkçe bağdaştırıcıyla koru. Hatalı v2 girdisini v1'e düşürme. |
| `questions/contract.rs` | `AskRequestV2`, `AnswerReportV2`, `AskError` ve biçim kontrolleri | Veri yüklenmeden yapılabilen kontroller ve katı serileştirme |
| `questions/language.rs` ve `questions/language/*.rs` | Ham soru → aday çözümlemeler | Konum, kapsam, yüklem, gerekli şartlar, tüketilmeyen sözcükler |
| `questions/semantics.rs` | Adaylar → tek `QueryPlan` veya gerekçeli ret | Konuşma bağlamı, anlam belirsizliği, hedef kontrolü ve kaynak filtresi |
| `questions/references.rs` | Açık istek → tam adres listesi | Sayı sistemi, aralık, sure ve derleme uyuşması |
| `questions/retrieval.rs` ve `recall.rs` | Metin veya tarif → sıralı kayıtlar | Yalnız arama için sıralama. Puanla hüküm üretme. |
| `questions/graph.rs` | Kimlikler ve koşullar → izinli iddialar | Bağımlılıklar, istisna, çelişki, gerekli tüm kaynaklar |
| `questions/evidence.rs` | Delil adayı → doğrulanmış özgün kayıt ve alıntı | Baskı, izin, metin, bayt aralığı, dil incelemesi |
| `questions/render.rs` | Sıralı iddialar ve kayıtlar → rapor | Yalnız onaylı metinler ve sınırlandırılmış şablonlar |
| `questions/replay.rs` | İstek ve rapor → doğrulama sonucu | Aynı sürümde baştan hesapla ve bütün alanları karşılaştır. |

Her aşamayı ayrı test edilebilir saf işlevlere ayır. Bir sorguda önce tek değişmez paket görünümü edin. Paket değişimi bir sorunun ortasında etkili olmasın. Seçim mantığında `HashMap` dolaşım sırasına, kayan nokta puanlarına veya sistem saatine dayanma. Hata ayıklamada hangi kuralın hangi konuma eşleştiğini, hangi adayın neden elendiğini test çıktısında göster. Kullanıcı sorusunu telemetriye veya kalıcı günlüğe yazma.

## 4. Uygulama sırası

Süreler tek tam zamanlı geliştirici ve paralel çalışan dil inceleyicileri için kaba planlama aralığıdır. İzin ve insan incelemesi için bekleme süresi bu aralığa dahil değildir. `v2.1–v3.0` iş paketlerinin adlarıdır. Sözleşmenin `schema_version: 2` değeri ayrı yönetilir. Yayın etiketi oluşturma.

### M0 · Ön ölçüm ve hata tekrarı

- Önce [06](06-teslim-kontrolu.md) adımlarını uygula. `bench/run_questions.py` içindeki eski ölçütü sabitle. İlk doğrulama için `bench/QUESTIONS.md` ve `bench/RESULTS.md` ile sonuçları karşılaştır.
- `crates/takhrij-core/tests/questions_scope.rs` içinde üç faiz girdisini, iki alay girdisini ve en az on başka eylemde hedef değişimini test et. Testin önceki sürümde hangi yanlış iddiayı döndürdüğünü kaydet. On davranış için örnek konular gıybet, iftira, alay, oruç, namaz, zekât, sadaka, borç, anne babaya davranış ve kardeşlik.
- İlk bağımsız vaka hazırlığını ayrı değerlendiriciye bırak. Geliştiricinin yazdığı hiçbir örnek bağımsız kabul sayılmasın. Kaynak izin envanterini aynı anda başlat.

**Çıkış** · Tek komutla tekrarlanan başlangıç ölçümü ve yanlış kabulü gerçekten yakalayan kırmızı test. Sonraki düzeltmeyle aynı dalda yeşile dönmeli.

### M1 · Önerme güvenliği ve değerlendirici · v2.1 · hafta 1–2

- Önce `respond` içindeki geniş geri dönüşleri incele. Üst önerme, ikinci yüklem, koşul, olumsuzluk veya kişisel karar tespit edildiğinde arama yoluna kendiliğinden geçişi kes. `license` içinde eylem ve hedefi ayrı zorunlu eşleşmeler yap. Bir cümleyi özel durum olarak yasaklama.
- Mevcut doğal tarif sorularını açık arama niyetine dönüştür. Sadece “nerede geçiyor” dizisini arayan kural yazma. Kabul kaybı olan mevcut vakaları gruplandır ve yeniden çözümle. Yanlış kabulü geri getirerek oranı düzeltme.
- `bench/test_acceptance.py` ile fazla kaynak, eksik aralık, yanlış mod, değişen kapsam ve hatalı delil bağlarını yakala. Henüz motor hazır değilken puanlayıcıyı yapay raporlarla bağımsız test et.

**Çıkış** · M0 regresyonları yeşil, eski alıntı testleri 202/202, soru karşılaştırmaları en az 51 ve 26 isabet. İki olumsuz kümede hatalı kabul sıfır. Bilinçli düzeltme nedeniyle eski beklentiyle çatışma varsa farkı vaka bazında bildir ve incelemeye al. Eşiği düşürme.

### M2 · Veri geçişi ve v2 sözleşmesi · v2.2 · hafta 3–4

- [02](02-veri-ve-delil.md) gereğince 192 açıklamayı kayıpsız envantere al. Kapsam ve kaynak bağlantılarını bağımsız hesapla. Üretim paketiyle test paketini ayır. Eski Türkçe motorun veri kaynağını geçiş kontrolleri geçene kadar koru.
- [04](04-sozlesme-ve-arayuz.md) sözleşmesini önce Rust testleriyle, sonra CLI, MCP ve WASM ile uygula. Dört modun pozitif ve bozuk örneklerini çalıştır. Yanıt metni ile iddiaların uyuşmasını doğrula.
- Test sürümünde çevrimdışı yeniden doğrulamayı her istemcide tamamla. İncelemesi olmayan paketin çekildiğini üretim derlemesinde de sına.

**Çıkış** · 98 üst konu, 76 alt kapsam, 192 iddia ve 152 adres izlenebilir. V1 biçimleri korundu. İki temiz paket derlemesi aynı özeti veriyor. Değiştirilmiş rapor kabul edilmiyor.

### M3 · Üç dilde arama ve kullanıcı yüzeyleri · v2.3 · hafta 5–6

- [03](03-dil-ve-arama.md) doğrultusunda önce numaraları, sonra tırnak içi aramayı, sonra sözcükleri, en son tarifleri ekle. Kural dilini ve kaynak metni dilini ayrı izle.
- Üç dilde arayüz, hata metinleri, yön, erişilebilirlik, bağımsız HTML ve dokuz giriş/çıkış birleşimini tamamla. Eski alıntı denetimindeki tanı kodlarını koruyarak Arapça gösterim kapsamını ayrıca raporla.
- Kullanıcıya etkin yetenekleri doğru göster. Örneğin Arapça kayıt bulma kullanılabilirken Arapça açıklama inceleme bekliyor olabilir.

**Çıkış** · Üç adlandırma aynı 2:183 kaydına ulaşır. Aralıklar eksiksizdir. Özgün metin korunur. Çevrimdışı HTML sıfır ağ isteğiyle açılır. Desteklenmeyen dil veya baskı sessizce değiştirilmez.

### M4 · Üç dilde açıklamalı pilot · v2.5 · hafta 7–10

- Önce **gıybet ve iftira** ile uçtan uca dikey bir kesit çıkar. Aynı hadisin iki farklı iddiayı ilgilendirebildiğini, 49:12 ile 33:58'in karıştırılmadığını, kaynak filtresini ve dil değiştirerek takip sorusunu test et.
- Ardından **oruç, namaz, zekât, sabır** grubunda amaç, istisna ve ortak ayeti ayır. **Faiz, borç, sadaka** grubunda yanlış hedef, şart ve genellemeyi denetle. **Anne baba, kardeşlik, niyet** grubunda alt kapsamı, duayı ve yalnız hadis bulunan durumu sına.
- [İş listesindeki](examples/pilot.csv) 35 açıklamanın 105 dil kaydını gerçek inceleme sürecine sok. Doğal konuşma örneklerini her dilde bağımsız yaz. Yerelleştirilmiş açıklamayı birebir alıntı gibi gösterme.
- [05](05-test-ve-red-team.md) uyarınca geliştirme testlerini tamamla. Pilot yetkisini ancak bağımsız sonuç ve inceleme mevcutsa açılabilir olarak raporla.

**Çıkış** · Her dil ayrı ayrı eşiği geçti veya hangi koşulun beklediği açıkça yazıldı. Bekleyen dilde açıklama kapalıdır. V1 üzerinden mevcut Türkçe kapsam korunur. V2 eski metni onaylı diye göstermez.

### M5 · Kapsam genişletme · v3.0 · pilot sonrası

Tüm 98 konu için aynı süreçleri uygula. Kalan 86 konuda 157 mevcut iddia var. Bağımlı ve istisnalı konuları aynı grupta taşı. Her grupta kapsam ve yakın kavramların karışma testlerini tekrar çalıştır. Tüm iddialar korunursa toplam 576 dil kaydı izlenecek. Ek hadis derlemeleri için kaynak izni, baskı, numaralandırma ve metin testleri ayrı iş paketidir. Sadece numarası bilinen derlemeyi desteklenen metin kapsamına katma.

**Çıkış** · Her dil için açıklama, takip, metin araması, numaralı kayıt ve arayüz kapsamı ayrı yayıma hazır ölçümlere sahip. Yeni içerik için yeni bağımsız vaka gerekir. Pilot sonuçlarını genişletilmiş katalog başarısı diye kullanma.

## 5. Paralel çalışma sınırları

Ön ölçümden sonra değerlendirme, veri envanteri ve Türkçe kapsam düzeltmesi ayrı yürüyebilir. Sözleşme sabitlendiğinde istemcileri test verileriyle başlat. Veri grafiği hazır olmadan gerçek iddia yayınlama. Dil uzmanı ve kaynak inceleyicisi koddan bağımsız karar versin. Her aşamada küçük ve geri alınabilir değişiklik grupları hazırla. İlk kırmızı testten bütün istemcilerde çalışan örneğe kadar ilerle. Yalnız dış onay bekleyen maddeler için `PENDING` kullan.
