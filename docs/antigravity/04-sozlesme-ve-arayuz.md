# 04 · V2 sözleşmesi, yeniden doğrulama ve arayüz

## 1. İstek

[İstek şeması](contracts/request.schema.json) beş alan gerektirir. İlk turda `previous_topic` anahtarını açıkça `null` gönder. İlk örnek Türkçe soruya İngilizce yanıt ister.

```json
{
  "schema_version": 2,
  "question": "Gıybet haram mı?",
  "input_locale": "tr",
  "output_locale": "en",
  "previous_topic": null
}
```

`input_locale` çözümlemeyi, `output_locale` açıklama ve kullanıcıya görünen sabit metinleri seçer. Geçerli dil kodları tam olarak `tr`, `en` ve `ar`. Çekirdek otomatik dil tespiti yapmaz. Önceki konu dil bağımsızdır. Doluysa aktif paketteki tam üst konu veya tam alt kapsam kimliği olmalı. Geçersiz kimliği geçerli bir üst konuya daraltma. Konu tablosunda bulunmayan kimlik bir istek hatasıdır. Geçerli bir konu verilmeden “Peki hadisi?” diye sorulması ise `missing_context` sonucudur.

### Girdi sınırları

| Katman | Davranış |
|---|---|
| JSON taşıma | UTF-8, tek JSON değeri, beklenmeyen alan yok. İlk ayrıştırmada tüm seviyelerde yinelenen anahtarları reddet. Yalnızca temel JSON değerlerini kabul et. |
| Boyut | Önerilen v2 sınırları istek dosyası için 256 KiB, rapor için 8 MiB, ikisini taşıyan MCP satırı için 9 MiB. En fazla sınır + 1 bayt oku, aşımda işlemi durdur. Uzun satırın devamını yeni komut sayma. Mevcut v1 sınırlarını daraltma. |
| Soru | Şema en çok 65.536 Unicode kod noktası kabul eder. Taşıma sınırı içindeki boş veya yalnız boşluk içeren soru geçersizdir. Ham soru 2.048 UTF-8 baytını veya 80 sözcüğü aşıyorsa `too_long`. Soru metnini kırpıp karar verme. |
| Karakterler | NUL, eşleşmeyen UTF-16 vekil birimi, yönü gizlice değiştiren gömme ve yalıtma kontrolleri geçersiz. Arap harfleri, harekeler ve doğal sağdan sola metin geçerli. Eşleşmeyen alıntı işaretinde `unsupported`. |
| Diziler | 16 iddia, 10 kayıt, arama için 5 kayıt, en çok 3 öneri. Sınır için gerekli bir kaydı veya iddiayı silme. Daha dar bir istek için `ambiguous` döndür. 10 ayeti aşan numaralı aralık `invalid_reference`. |

Aynı kuralları Rust türlerinde, şemalarda ve dil bağlayıcılarında uygula. Taşıma sınırları ile anlamsal sınırlar farklıdır. `serde(deny_unknown_fields)` ile birlikte eksik nullable alanı da denetle. Rust `Option<T>` eksik alanı sessizce `None` yapabilir. Önce anahtar kümesini doğrula veya özel ayrıştırıcı kullan. JSON sayısı olarak dizin ve sürümde tam, negatif olmayan, sınırlar içindeki değerler geçerli. Dizeye çevrilmiş sayı, `NaN`, sonsuzluk ve kesirli değer geçersiz. Hadis numarası daima kaynak kimliğinin içinde **dize** olarak kalır.

## 2. Rapor

[Rapor şeması](contracts/report.schema.json) alanların tam listesini ve dört modun yapısını belirler. Karar vermeden önce motor paketini doğrula. Hasarlı paketle sonuç üretme. Geçerli ama henüz incelenmemiş bir kayıt, hasarlı paketten farklıdır.

| Mod | Durum | İddia, kayıt ve konu |
|---|---|---|
| `grounded_answer` | `answered` | En az bir iddia ve bir kaynak. Tek konuda tam `topic_id` ve yerelleştirilmiş `topic_label`. Onaylı ortak açıklamada iki konu varsa ikisi de `null`. |
| `reference` | `answered` | 1–10 tam kayıt, özgün sıra. İddia ve konu yok. Ayet aralığını eksiltme. |
| `passage_search` | `answered` | 1–5 bulunan metin, sabit sıra. İddia ve konu yok. Metin araması olarak etiketle. |
| `abstained` | `abstained` | İddia ve delil boş. Konu alanları `null`. `reason` zorunlu, kısa netleştirme veya sınırlı öneriler. |

Başarılı raporda `reason: null` ve `suggestions: []` zorunludur. Şema kontrolünden sonra aşağıdaki ilişkileri ayrıca doğrula.

1. `evidence` kayıtları `(source_id, edition_id)` üzerinden tekilleşsin. Aynı kayıt iki iddiada kullanılırsa bir kez göster. Kaynağın insan tarafından okunabilir etiketi `reference`, özgün Arapçası `arabic` alanındadır. `translation` varsa seçili baskının bütünü, dili ve baskı kimliğiyle taşınır. Arapça özgün metni çeviri alanına kopyalama.
2. `translation.locale` normal durumda çıktı diliyle aynı olmalı. Açıkça başka dilde bir meal istenirse yalnız o baskı ve okunabilir dil etiketiyle göster. Kullanıcı çeviri istememiş ve uygun çeviri paketlenmemişse `translation: null` kullan. Açıkça istenen çeviri yoksa `translation_unavailable`. Arama bir mealde eşleşmişse o metin görünür olmalı. Tek çeviri alanına birbiriyle çelişen iki zorunlu dil sığmıyorsa isteği netleştir.
3. `claim_id` benzersiz olmalı. `kind` ve `text` paket kaydıyla aynı olmalı. `claims[i].evidence_index` sıfır tabanlı ve dizinin içinde olmalı. Seçili delil iddiaya özel onaylı adres ve baskıya ait olmalı. `anchor.quote`, `arabic` alanının UTF-8 `[start_byte,end_byte)` dilimiyle birebir eşit olmalı. Başlangıç bitişten küçük olmalı. İki sınır da geçerli karakter sınırıdır. Açıklamada her verilen kaydın en az bir iddiaya bağlanmasını şart koş.
4. Bu sürümde tek iddia satırı tek delile bağlanır. Aynı sonucu destekleyen iki kayıt gerekiyorsa her biri ayrı dayanak taşıyan, beraber gözden geçirilmiş kayıtlar kullan. Delillerden birini sessizce düşürme. Bu biçimle ifade edilemeyen çok öncüllü hükmü reddet. Şema genişletmesi ayrı sürüm ister.
5. `answer` boş olmasın. Açıklamada onaylı metinleri sabit sırada, her metnin sonunda `[evidence_index + 1]` kullanarak birleştir. Yeni bir dinî önerme ekleyen ara cümle yazma. Kayıt ve aramada yalnız yerelleştirilmiş başlık, sayı ve kayıt etiketleri kullan. Çekilme metni gerekçe ve şablondan gelsin. Metin, iddialar ve sıra tekrar hesaplanabilir olmalı.
6. Tek konulu raporda konu ve etiket ikisi birlikte doludur. Ortak iddiada ilgili iki konuya ait üyeleri ve ilişkiyi ayrı doğrula. İstekle ilgisiz ek konu veya kaydı reddet. İddiaları grafiğin sabit sırası, eşitlikte kimlik, delilleri ilk kullanım sırasıyla yerleştir.

### Gerekçe sözlüğü

| `reason` | Kullanım |
|---|---|
| `unsupported` | Girdi dilinde tüm cümle çözülemedi. |
| `ambiguous` | Birden çok geçerli okuma, belirsiz alt numara veya çok geniş istek. |
| `personal` | Kullanıcı kendi özel koşulu için dinî karar istiyor. |
| `unclear_premise` | Soruda dayatılan varsayım veya iç içe hedef doğrulanamıyor. |
| `unsupported_relation` | Konu biliniyor fakat sorulan ilişki, koşul ya da hüküm kapsanmıyor. |
| `missing_context` | Devam sorusunun gerektirdiği konu veya önceki yüklem yok. |
| `invalid_reference` | Geçersiz adres, uyuşmayan sure adı veya geçersiz aralık. |
| `source_unavailable` | İstenen ayet, hadis ya da kaynak bileşimi bu kapsamda yok. |
| `translation_unavailable` | Açıkça istenen çeviri yok veya gösterilemiyor. |
| `no_passage` | Kullanıcının tarifine ya da tam alıntısına güvenilir metin eşleşmesi yok. |
| `unavailable` | Geçerli pakette gerekli özgün kaynak veya doğrulanabilir dayanak yok. |
| `review_pending` | Gereken dil veya kaynak incelemesi tamamlanmamış. |
| `conflict` | İddialar veya istisnalar arasındaki çelişki çözülemiyor. |
| `too_long` | Geçerli isteğin soru veya arama sınırı aşıldı. |

Karar sırasını sabitle. Önce taşıma, paket bütünlüğü ve uzunluk, ardından isteğin tamamı ve kişisel hüküm sınırı, sonra açık adres veya arama, bağlam, önerme ve anlam çelişkileri, kaynak, dayanak ve dil incelemesi gelir. Birden fazla gerekçe eşitse bu sırada ilk başarısız aşamayı seç. Karar tablosunu birim testine çevir. Eksik veri veya onayı açıklamadan önce kişisel hüküm talebini engelle.

## 3. Tekrarlanabilir delil denetimi

**İstek özeti** için aşağıdaki bayt dizisini SHA-256 ile özetle. Çıktıyı küçük harfli 64 onaltılık karakter olarak yaz. JSON yazım farkları, anahtar sırası ve kaçış gösterimi etkisizdir. Soru içindeki boşluklar ve Unicode kod noktaları aynen korunur.

```python
from hashlib import sha256

def request_sha256(request):
    assert request["schema_version"] == 2
    payload = bytearray(b"takhrij/ask/v2\0")
    for key in ("question", "input_locale", "output_locale", "previous_topic"):
        field = (request[key] or "").encode("utf-8")
        payload.extend(len(field).to_bytes(4, "big"))
        payload.extend(field)
    return sha256(payload).hexdigest()
```

`previous_topic` boş dize olamaz. Bu nedenle sıfır uzunluk yalnızca `null` bağlamı temsil eder. [Özet örnekleri](examples/request-hashes.json) tüm geliştirme istekleri için beklenen değerleri verir. JSON anahtarları aynı kaldığında hangi sırayla iletilirse iletilsin aynı sonucu bekle.

**Paket özeti** için [02](02-veri-ve-delil.md) kurallarıyla tüm etkin paketlerin manifestlerini üret. Ortak grafiği, baskıları, etkin dil ve kural paketlerini ve inceleme durumlarını kapsayan tek bir kök `manifest.json` oluştur. Kök kayıtta bağımlılıklar göreli yolun UTF-8 bayt sırasına göre dizilir. Mutlak yollar ve oluşturma anı yoktur. Listeye kendisini katma. `bundle_sha256`, son LF dahil kök manifestin gerçek baytlarının özetidir. Aynı paket kümesini farklı sırada yüklemek bu değeri değiştiremez. `rules_version` karar davranışı değiştiğinde değişen, paket içinde sabit bir değerdir.

**Doğrulama işlemi** ayrı bir `VerifyResultV2` döndürsün. Biçimi `{"verified":true,"code":"ok"}` veya `{"verified":false,"code":"..."}` olsun. Şema ve taşıma hatası bu nesneye dönüştürülmeden giriş hatası olarak bildirilir.

1. İstek ve raporu katı biçimde ayrıştır. Şema dışı değerleri reddet. Tam isteği çağıran taraf sağlamalı. Rapordan dil veya bağlam türetme.
2. İsteğin özetini, iki dili, kuralların sürümünü ve paketin özetini karşılaştır. Uyuşmazlıklar sırasıyla `request_mismatch`, `rules_mismatch` ve `bundle_mismatch`. Eski paketi ağdan indirme veya en yakın sürümle başarılı sayma.
3. `abstained` için olumlu onay verme. Sonuç `not_answered` olsun. Aynı çekilmenin tekrarlanabilirliğini testlerde ayrıca ölç.
4. Yeni bir sorgu gibi tam yürüt. Tüm kayıtları bağımsız paket adreslerinden okuyup dilimleri ve ilişkileri kontrol et. Geçersiz dayanak `evidence_mismatch`. Kalan tüm alanları yapısal olarak karşılaştır. Sıra, açıklama, etiket veya tek karakter farkı `report_mismatch`.
5. Yalnız eksiksiz eşitlikte `ok`. Kayıt bulma ve aramada doğrulanan şey o metin sonucunun tekrar üretimidir. Arayüzde “Bu rapor aynı sürümde yeniden üretildi” de. “Dinî doğruluğu kanıtlandı” ibaresi kullanma.

## 4. İstemciler

| Yüzey | Eski davranış | Yeni görev |
|---|---|---|
| Rust | `TakhrijEngine::ask`, `ask_followup` ve `verify_answer` | `ask_v2(&AskRequestV2) -> Result<AnswerReportV2, AskError>` ve `verify_answer_v2(&AskRequestV2, &AnswerReportV2) -> Result<VerifyResultV2, AskError>` |
| CLI | `ask QUESTION --topic TOPIC --json` ve `verify-answer QUESTION --topic TOPIC --file REPORT`, konu seçeneği isteğe bağlı | `ask-v2 --request REQUEST.json` ve `verify-answer-v2 --request REQUEST.json --file REPORT.json` |
| MCP | Sekiz aracın adları ve şemaları korunur. | `takhrij_ask_v2` için `arguments` doğrudan istek. `takhrij_verify_answer_v2` için `arguments` tam olarak `{request,report}`. Toplam on araç. |
| WASM | `ask_question`, `ask_followup`, `list_questions`, `verify_answer`, `verify_text` | `ask_v2(request)` ve `verify_answer_v2(request, report)`. JSON uyumlu nesne alıp döndürür. |

`crates/takhrij-cli/src/main.rs` içinde CLI tarafında `-` ile tek standart girişe izin ver. İki dosya birden `-` olamaz. Başarılı çağrı tek JSON nesnesini standart çıktıya, teşhisleri standart hataya yazsın. `ask-v2` geçerli çekilmede de 0, doğrulama olumluysa 0, yeniden doğrulanamadıysa 1, biçim/okuma/kurulum hatasında 2 dönsün. `render.rs` v1 metin biçimini korusun.

`crates/takhrij-cli/src/mcp.rs` içinde araç listesini, doğrulama ve çağrı kollarını birlikte güncelle. `tools/list` içinde girdi şemasını dış dosya bağlantısı olmadan çözümle. Ayrıştırma hatası `-32700`, geçersiz zarf `-32600`, geçersiz parametre `-32602`. Uygulama hatası `isError: true` olarak bildirilsin. Geçerli çekilme ve doğrulama uyuşmazlığı geçerli araç sonucudur. Mevcut istemcilerle uyumlu JSON metin bloğu ver. Yapılandırılmış çıktı da sunuluyorsa ikisi birebir eşleşsin. Günlükler yalnız standart hataya gider. MCP taşıyıcısı model bağımlılığı getirmez.

`crates/takhrij-wasm/src/lib.rs` içinde `wire_value` kontrolünü koru. Mevcut derinlik sınırı 5. V2 için gereken derinliği testle belirle. Sınırsız özyineleme ekleme. Döngü, seyrek dizi, fazladan alan, işlev, sayısal olmayan değer, özel `toJSON` ve erişimci özelliği kabul etme. JS nesnesine dönüşmüş bir girdide yinelenen JSON anahtarı geri alınamaz. Dosya içe aktarmada ham JSON metnini **önce** katı Rust ayrıştırıcısına geçir. Gerekirse aynı çekirdeğe bağlı `verify_answer_v2_json(request_json, report_json)` ekle. `JSON.parse` sonrasına bırakma.

```bash
# Yalnız v2 uygulandıktan sonra, proje kökünde
BIN=./target/release/takhrij
REQ=docs/antigravity/examples/reference.request.json
"$BIN" ask-v2 --request "$REQ" > target/answer-v2.json
"$BIN" verify-answer-v2 --request "$REQ" --file target/answer-v2.json
```

## 5. Sohbet deneyimi

`web/ask.html`, `web/ask.js` ve `web/ask.css` için kullanıcı akışı aşağıdadır.

1. Başlangıçta arayüz ve soru dili görünür. Kullanıcı yanıt dilini ayrıca seçebilir. Dil tercihi serbest metinle karışmaz. Öneri sadece kullanıcıya gösterilir. Seçim değişmeden başka dile otomatik geçme. Tek sayı veya ortak kelimeyle dil tahmin etme.
2. Örnek sorular giriş alanını doldurur. Her soru aynı işlem yolundan geçer. Serbest giriş, klavye ile gönderim, satır sonu ve mobil kullanım desteklenir. Aynı turdaki çift tıklamayı engelle.
3. Kartta önce kısa yanıt veya netleştirme, sonra açık mod etiketi ve numaralı deliller gösterilir. Her `[n]` doğru kaynağı açar. Özgün metin, vurgulu alıntı, varsa meal, baskı ve tam kayıt numarası ayrı gösterilir. Arama sonucunda hüküm rozeti gösterme. Onaylı bir Türkçe açıklamayı hadis meali diye sunma.
4. Her tur için gönderilmiş isteğin ve raporun değişmez kopyasını sakla. Yeni dil seçimi önceki turu yeniden yazmasın. Yeni açık konu eski konuyu değiştirir. Yalnız başarılı, tek konulu açıklama bir sonraki turun `previous_topic` değerini oluşturur. Arama, çekilme, ortak konu veya hatadan sonra otomatik bağlamı temizle. Öneriye tıklama tam ve açık bir istek başlatsın.
5. Doğrula düğmesi o turdaki istek ve raporu kullanır. Rapor ve isteği kullanıcı eylemiyle ayrı JSON dosyaları olarak dışa aktarmayı destekle. Sorunun hassas bilgi içerebileceğini açıkça belirt. Yeni sohbet bellekteki turları ve bağlamı temizlesin. Varsayılan olarak kalıcı kayıt, analiz servisi veya URL içine soru yazma.
6. Arapçada `lang="ar" dir="rtl"` kullan. Kullanıcı metni `dir="auto"`, kaynak numaraları ve kimlikler `<bdi dir="ltr">` içinde olsun. CSS'te mantıksal yön özelliklerini kullan. Kayıt vurgusunda UTF-8 bayt indislerini doğrudan JS `slice` ile kullanma. `TextEncoder` ile böl, her parçayı katı `TextDecoder` ile ayrı çöz ve `textContent` ile yerleştir. Vurgu etiketleri kopyalanan metni değiştirmesin.
7. 320, 390, 768 ve 1440 pikselde, yüzde 200 yakınlaştırma, klavye odağı ve ekran okuyucu durum bildirimiyle dene. RTL paragraf içinde `2699.01` ve `20:25–28` görsel ve kopyalanan sırayı korusun. İçe aktarılan dosya ve kullanıcı girdisini HTML olarak çalıştırma.

## 6. Çevrimdışı dağıtım ve diğer yüzeyler

`scripts/build_offline_ask.py` bugün belirli HTML, CSS ve JS dizelerini bir kez değiştiriyor. `./pkg/takhrij_wasm.js`, `await init();`, Türkçe bağlantılar ve lisans şablonlarını değiştirdiğinde paketleyiciyi aynı değişiklikte güncelle. Yeni yerelleştirme dosyalarını, stilleri ve gerekli varlıkları HTML içine göm. `file://` açılışında komşu dosya, CDN, yazı tipi veya model isteği olmasın. Lisans bildirimlerini koru. Yerel dosya çevrimdışı açıldığında ağa çıkmadan her üç dilde arama ve rapor doğrulama testini yap.

`web/index.html` ve `web/app.js` içinde mevcut doğrulayıcıya geçişi, `web/llms.txt` örneklerini ve `extension/popup.html` ile `extension/popup.js` dil kapsamını denetle. Alıntı doğrulayıcısının mevcut tanı kodlarını değiştirmeden Arapça görünümü ayrı test et. Tarayıcı eklentisine yeni izin veya uzaktan hizmet ekleme. Soru ekranı ile alıntı doğrulama, CLI ve eklentinin dil kapsamını ayrı belgeleyerek yalnız uygulanan özelliği ilan et.
