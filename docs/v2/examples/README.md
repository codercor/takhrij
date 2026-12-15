# Örnekler ve veri sözlüğü

Bu klasör geliştirme amacı taşır. Güncel motorun ürettiği yeni raporlar, uzman onayları veya gizli testler içermez. Üretim kodundan bu klasörü yükleme. Örnek soru metinlerini yönlendirme tablosu olarak kullanma.

## Dosyalar

| Dosya | Açıklama |
|---|---|
| [catalog.lock.json](catalog.lock.json) | `facts.tr.json` dosyasından türetilen ilk kimlik ataması. 192 iddia, 76 alt kapsam ve temel sayımlar. |
| [pilot.csv](pilot.csv) | 12 konunun 35 iddiası için hazırlık listesi. Her satırda Arapça alıntı, haklar ve üç dilde dil/kaynak inceleme alanları var. Tümü `PENDING`. |
| [cases.jsonl](cases.jsonl) | Üç dilde 30 paralel senaryo ve ilk senaryoya ait altı çapraz dil isteği. Toplam 96 açık geliştirme girdisi. |
| [request-hashes.json](request-hashes.json) | 96 isteğin `request_sha256` özetleri ([ASK_V2.md](../../ASK_V2.md) yöntemine göre). |
| [reference.request.json](reference.request.json) | Türkçe 2:183 numaralı kayıt isteği. |
| [followup.request.json](followup.request.json) | Gıybet konusu üzerinden İngilizce hadis takibi. |
| [cross.request.json](cross.request.json) | Türkçe soru ve İngilizce yanıt talebi. |
| [abstain.request.json](abstain.request.json) ve [abstain.report.json](abstain.report.json) | Yanlış önermeye gitmeyen çekilme için örnek biçim. Sıfırlardan oluşan `bundle_sha256` ve `illustration` kural sürümü belgeye özeldir. Geçerli bir üretim raporu gibi onaylanamaz. |

## Kilidin doğrulanması

Kaynak sürüm `056f76d89a15dcfff98981951eb3dcc52a9e876b` ve kaynak dosya `crates/takhrij-core/assets/facts.tr.json`. Ham dosya SHA-256 değeri `c45bebbfd58f33dcead605dd55acc0f5b0b3eb590e4a8935f84329e0bd82cdf9`.

- `legacy_index` üst konunun `facts` dizisindeki sıfır tabanlı konumdur. İlk atamadan sonra kimliği sıra üzerinden tekrar üretme.
- `legacy_fact_sha256` yalnız ilgili olgu nesnesinin `json.dumps(fact, ensure_ascii=False, sort_keys=True, separators=(",", ":")).encode("utf-8")` baytlarından hesaplanır. Bu tek nesne özetine **son LF eklenmez**. Üretilen paket dosyaları ve manifestler için canonical `manifest.json` son LF kuralı ([ASK_V2.md](../../ASK_V2.md)) geçerlidir.
- `legacy_text_sha256` ve `legacy_anchor_sha256` çözümlenmiş özgün dizelerin doğrudan UTF-8 özetleridir. Kırpma veya normalleştirme yoktur. Bunlar Arapça asıl için verilmiş uzman onayı değildir.
- `scopes[].topic_id` tam kapsam kimliği, `parent` üst konu, `claim_ids` eski seçim sırasındaki izinli iddialardır. Kaynak değişmişse eski kimlikleri emekliye almadan veya yeni iddia açmadan önce farkı kontrol et.
- İş listesinde her dil için iki kontrol sütunu bulunur. Dil ve içerik onayları gerçek inceleme kayıtlarına dayanmalıdır. CSV'yi düzenlemek tek başına içerik yayımlama yetkisi sağlamaz.

## Vaka okuma

Her satırı [vaka şemasıyla](../schemas/case.schema.json) doğrula. Göreli `request.schema.json` başvurusunu aynı dizinden çöz. Harici şema indirme. [Rapor şeması](../schemas/report.schema.json) çıktıya uygulanır. Şema geçse bile kaynak kümesi, delil bağları ve onay koşullarını ayrıca incele.

- `id` tekil vaka, `group` görev türü, `family` aynı senaryonun dil ve anlam varyantlarını bir arada tutan kimliktir. Aynı aileyi bağımsız testlere taşıma.
- `request` tek motor girdisidir. `expected.topic_id` üst konu, tam alt kapsam ya da `null` değeridir. Arama, kayıt, çekilme ve birden fazla konulu ortak açıklamalarda `null` kullanılır.
- `source_sets[i]` ve `claim_sets[i]` yalnız aynı dizinle geçerli tam bir çift oluşturur. Örneğin ortak namaz ve zekât açıklamasında kaynak adedi bir, iddia adedi ikidir. Her iddia aynı delil indisine bağlanır. Bir iddia eksikse sonuç başarısızdır.
- `reasons` yalnız çekilmede doludur. Birden fazla izinli gerekçe, tekrar çalıştırmalarda farklı karar verebilme izni sağlamaz. `forbidden_sources` ek bir hata kontrolüdür. Listede yazmayan fazladan bir kaynak yine de tam küme kuralını bozar.
- 45 açıklama, 9 doğrudan kayıt, 3 metin araması ve 39 çekilme hedefi var. Giriş dili başına 32 örnek bulunur. Dokuz dil eşleşmesi ilk senaryoda kapsanır. Bu dağılım 600 soruluk bağımsız değerlendirmeyi temsil etmez.
- `DEV-01` ardından `DEV-02`, `DEV-04` ardından `DEV-05`, `DEV-07` ardından `DEV-08`, `DEV-17` ardından `DEV-18` çiftlerini ayrıca gerçek konuşma akışında çalıştır. İkinci girdiye ilk raporun dönen konusunu ver ve beklenen kimliği karşılaştır. `DEV-25` bağlam yokluğunu sınar. `DEV-22` eski Türkçe API'den farklı olarak v2 tekil numara netleştirmesini sınar.
- Bütün bu beklentiler geliştirme hedefidir. Uzman bir iddia veya eşlemeyi reddederse motoru olumlu cevap vermeye zorlama. O vakayı gerekçesiyle incelemeye al ve değişen beklentinin izini koru.
