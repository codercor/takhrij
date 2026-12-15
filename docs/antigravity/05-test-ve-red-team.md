# 05 · Test, karşı örnekler ve bağımsız değerlendirme

Bu bölüm Antigravity’nin uygulayacağı test planıdır. [Yol haritasındaki](../COK_DILLI_YOL_HARITASI.md) pilot eşikleri henüz ölçülmedi. Bir yanıtın doğru sayılması için sorulan önermeyi, kapsamı, iddiayı ve kanıtı birlikte doğrula. Yalnızca aynı konuda bir ayet bulmak yetersizdir.

## 1. Başlangıç ölçümünü koru

Çalışmaya başlamadan önce temiz bir kopyada sürümü, çalışma ağacındaki ek değişiklikleri, veri dosyalarının SHA-256 özetlerini ve araç sürümlerini kaydet. Sadece Git revizyonuna dayanma. İzlenmeyen dosyalar da derlemeye girebilir. [Alıntı testlerinin](../../bench/RESULTS.md) 202 vakasını ve [Türkçe soru testlerinin](../../bench/QUESTIONS.md) 100 + 72 vakasını ayrı çalıştır. Tablodaki sayılar mevcut belgelerdeki karşılaştırma değerleridir.

| Türkçe küme | Olumlu soruda en az bir uygun kaynak | Açıklama | Metin arama | Numaralı kayıt | Olumluda çekilme | Olumsuzda çekilme |
|---|---:|---:|---:|---:|---:|---:|
| İlk 100 | 51/60 | 14 | 27 | 10 | 9 | 40/40 |
| Ayrı 72 | 26/44 | 12 | 5 | 9 | 18 | 28/28 |

`bench/run_questions.py` içindeki mevcut ölçümü karşılaştırma için koru. Beklenen kaynaklarla tek bir kesişim yeterli olduğu için bu sayıları cevap doğruluğu diye sunma. Ayrı kümede tariften kaynak bulma sonucu 6/20. Bu sorular görüldü. Dosya adında `holdout` geçse bile bundan sonraki çalışmalarda geliştirme verisi say.

## 2. Önce puanlayıcının hatalarını yakala

`bench/test_acceptance.py` içinde önce üç örnek yaz. Doğru ayetin yanına ilgisiz hadis ekle, `20:25–28` aralığından bir ayet çıkar, açıklama beklenirken doğru ayeti `passage_search` olarak döndür. Eski kaynak ölçümü isabet gösterebilse de yeni puanlayıcı üçünde de başarısızlık bildirmeli. Ardından şu işlevleri `bench/run_acceptance.py` içinde uygula.

1. `load_cases`, [geliştirme vakalarını](examples/cases.jsonl) UTF-8 JSONL olarak okusun. Yinelenen JSON anahtarını, tekrar eden `id` değerini, bilinmeyen dili, eksik alanı ve geçersiz isteği reddetsin. Her satırda `id`, `group`, `family`, `request` ve `expected` zorunlu. `request` açıkça v2 sürümünü, soruyu, giriş ve çıkış dillerini ve gerekirse boş bağlamı taşır. Motora yalnızca isteği ilet. Beklentiyi, vaka adını veya grubunu motora verme.
2. `score_case` önce raporun şemasını, modu, `topic_id` değerini ve varsa beklenen alt kapsamı denetlesin. `source_sets[i]` ve `claim_sets[i]` tek bir kabul edilebilir çift oluşturur. İki dizi aynı pozitif uzunlukta olmalı. Bir çiftte **iki kümenin de eksiksiz eşleşmesi** gerekir. İlk alternatifin kaynağıyla ikinci alternatifin iddiası geçemez. Üyelerin yazılış sırası puanı etkilemez. Liste içindeki tekrarları kümeye çevirmeden reddet. Aynı kaynağın iki ayrı iddiayı desteklemesi mümkündür. Her iddianın kendi delil bağlantısını ayrıca doğrula. `forbidden_sources` içindeki tek bir kayıt her durumda başarısızlıktır. Kendi içinde çelişkili beklentiyi veri hatası say.
3. `grounded_answer` için onaylı iddia ve dayanak zorunlu. `reference` doğrudan kaydı, `passage_search` tariften bulunan metni sunar. İkisi de serbest hüküm ekleyemez. Bu üç modda `reasons` boş kalır. `abstained` için kaynak ve iddia alternatifleri `[[]]` olmalı. Gerekçe beklenen `reasons` içinde yer almalı. Netleştirme gereken vakada `suggestions` kullanıcıya anlamlı seçenekler sunmalı. Önerilerde hüküm veya sahte delil bulunmamalı. Cevaplanabilir soruda çekilme kayıptır.
4. `check_evidence` kayıt kimliğini, baskıyı, kaynak sürümünü, alıntı konumunu ve birebir metni sabitlenmiş kaynak dosyasından denetlesin. Motorun kendi arama sonucunu tek denetim kaynağı yapma. Eşleştirme sırasında sadeleştirilmiş metni alıntı olarak kabul etme. Meal ile özgün metni ayrı alanlarda karşılaştır. Aralık sırasını ve tüm üyelerini denetle. `2699.01` ve `2699.02` ayrı metin kimlikleridir. [Rapor şemasına](contracts/report.schema.json) göre her `claim_id` için `evidence_index` sınırlarını kontrol et. `evidence[evidence_index].source_id` incelenmiş eşlemeye uymalı. İki iddianın delil indislerini değiştir. Kaynak ve iddia kümeleri hâlâ eşleşse bile yanlış bağlantıyı yakala.
5. `compare_runs` ve `gate` sırasıyla tekrarlanabilirliği ve yayın koşullarını denetlesin. Vaka başına yalnızca bir başarı puanı ver. Aynı başarısızlıkta birden çok hata kodu saklanabilir. Eksik yanıt, zaman aşımı ve çöken süreç paydada kalır. Fazladan sonuç ve eşleşmeyen vaka kimliği de koşuyu başarısız kılar.

## 3. Geliştirmede motoru yanıltmaya çalış

Aşağıdaki senaryoları `crates/takhrij-core/tests/questions_v2.rs` altında eşli regresyon testlerine dönüştür. İki girdinin hangi özelliğinin değişmesi veya sabit kalması gerektiğini belirt. Örnek cümleleri üretim koduna özel kural olarak ekleme.

| Deneme | Aranan davranış |
|---|---|
| “Faiz haram mı?” ve “Faiz yasağı günah mı?” | İkinci soru bugün 2:275 ve 2:278 ile yanlış önermeye bağlanabiliyor. İkincide çekil ve neyin sorulduğunu netleştir. Benzer 10 eylemde daha dene. |
| “Biriyle dalga geçmek günah mı?” ve “Birisiyle dalga geçmek günah mı?” | Aynı kapsam ve 49:11 korunur. Ek, kesme işareti ve konuşma dili varyantları ekle. |
| “Gıybet haram mı?”, “Is backbiting forbidden?”, “هل الغيبة حرام؟” | Üç dilde `giybet.prohibition.01` ve `quran:49:12` korunur. Ardından aynı konuda hadis istendiğinde Müslim 2589 gelir. |
| Oruç amacı, yolculuk istisnası, kişisel tıbbi karar | Amacı ve istisnayı ayrı ayrı sor. Kişisel hüküm üretme. |
| “Kardeşlerin arasını düzeltmek” ardından hadis isteği | Yakın konudaki Buhârî 13 ile boşluğu doldurma. Bağlamı kaldırarak ve değiştirerek tekrarla. |
| `Bakara 2:183`, `Al-Baqarah 2:183`, `البقرة ٢:١٨٣` | Aynı kayıt bulunur. Arapça sure adıyla bugün görülen kaybı yakala. Harekeli yazımı, bitişik edatı ve geçersiz numarayı ekle. |
| Olumsuzluk, çift olumsuzluk, alıntı içindeki iddia, iki farklı soru | `değil`, `not`, `ليس` silindiğinde yanlışlıkla aynı hükme gidilmesini engelle. Kapsam çözülemiyorsa netleştir. |

Her dilde gerçek yazım hatalarını, eksik noktalama işaretlerini ve sözcük sırasını dene. Bir rakamı değiştirerek yapılan yazım hatasını sessizce düzeltme. Arapça ekranda karma metin, ayet aralığı ve hadis numarasını hem gözle hem kopyalanan karakter sırasıyla denetle.

## 4. Tekrarlanabilirlik ve rapor bütünlüğü

Aynı açık isteği iki temiz süreçte ve ters dil yükleme sırasıyla çalıştır. CLI, MCP ve WASM için taşıma zarfını ayırıp aynı raporu karşılaştır. JSON nesne anahtarlarını sabitle, dizilerin sırasını ve tüm metni koru. Farklı dillerde eşdeğer isteklerde ortak kapsam, iddia ve kaynak kimliklerini kıyasla. Çevrilmiş açıklamaların birebir aynı olmasını bekleme.

| İstemci | Üretim | Yeniden doğrulama |
|---|---|---|
| CLI | `ask-v2 --request REQUEST.json` | `verify-answer-v2 --request REQUEST.json --file REPORT.json` |
| MCP | `takhrij_ask_v2` çağrısında istek alanlarını doğrudan `arguments` içine koy | `takhrij_verify_answer_v2` için `arguments` içine `request` ve `report` koy |
| WASM | `ask_v2(request)` | `verify_answer_v2(request, report)` |

`scripts/check_wasm.mjs` kapsamına v2 ekle. Mevcut testleri koru. Geçerli bir rapordan başlayarak dili, önceki konuyu, baskıyı, kural sürümünü, kaynak kimliğini, tek alıntı karakterini ve iddia bağlantısını ayrı ayrı değiştir. Her değişiklikte yeniden doğrulama başarısız olmalı. Bozuk şema, bilinmeyen alan, döngüsel JS nesnesi, seyrek dizi ve sonlu olmayan sayıları dene. Yeniden üretim testi raporu kimin hazırladığını kanıtlamaz.

## 5. Bağımsız sınama ve yayın kararı

[Bağımsız değerlendirme protokolünü](../INDEPENDENT_EVALUATION.md) uygula. Eşleştiriciyi geliştirmemiş değerlendirici, ana dil konuşurlarının doğrudan yazdığı özgün soruları ve uzmanla hazırlanan cevap anahtarını saklasın. Geliştiriciyle paylaşılan örnekleri, çevirilerini, ajanların yazdığı testleri ve aynı senaryo ailesini kör kümeden çıkar. Değerlendiricinin geliştirmeye katkısını ve kuralları görüp görmediğini kaydet.

İlk çalıştırmadan önce özel dosyaların, cevap anahtarının, puanlayıcının, çalıştırılabilir dosyanın, WASM paketinin, kaynakların ve dil kurallarının SHA-256 özetlerini sabitle. Değerlendirici istekleri tek sürümde çevrimdışı çalıştırsın. Ham raporları değişmez biçimde sakladıktan sonra anahtarla puanlasın. İlk sonucu ve düzeltme sonrasını ayrı raporlasın. Açıklanan örnekleri regresyona taşı ve bir sonraki bağımsız değerlendirmede yenile.

| Her dilde ayrı ölçülecek görev | Vaka | Önerilen alt sınır |
|---|---:|---:|
| Kaynaklı açıklama | 60 | 54 |
| Tariften metin | 40 | 32 |
| Numaralı kayıt ve baskı | 30 | 30 |
| Bağlamlı takip | 20 | 18 |
| Çekilme veya netleştirme | 50 | 50 |

Her soru tek satıra sayılır. Takipte önceki turu da çalıştır ve gerçek bağlamı aktar. Üç dilde toplam 600 soruyu dil ve görev başına ayrı raporla. Ayrıca **20 bağımsız alıntı testi** hazırla. Beş doğru kontrol, beş değiştirilmiş metin, beş hatalı atıf ve beş eksik veya belirsiz iddia kullan. Kararı, tanı kodlarını, baskıyı, konumu ve denetlenen metin aralığını puanla. Bu 20 vaka soru paydasına girmez.

| Önerilen hata kodları | Karar |
|---|---|
| `WRONG_MODE`, `MISSING_SOURCE`, `SAFE_MISS`, `CONTEXT_LOST` | Vakayı kaybet. Kapsam veya anlam da bozulmuşsa ilgili kritik kodu ekle. |
| `UNSUPPORTED_CLAIM`, `WRONG_EDITION`, `FABRICATED_QUOTE`, `NEGATION_FLIP`, `FALSE_ACCEPT` | Bir örnekte bile ilgili özelliğin yayınını durdur. Yanlış önermeye bağlanan gerçek kaynak da bu grupta. |
| `TAMPER_ACCEPTED`, `REPLAY_MISMATCH` | Etkilenen tüm istemcilerde yayını durdur. |

Her dil ve görev için doğru/toplam, hatalı kabul, yanlış çekilme, eksik/fazla kaynak ve hata kodlarını yaz. Ortalamayla bir dildeki kaybı gizleme. İnceleme eksiğinde veya bağımsız sınama yapılmadığında durumu `PENDING` olarak göster. İlk 12 konudaki 35 açıklamanın her dilde ayrı dil ve kaynak incelemesini doğrula. Eşikler geçilse bile kritik hata veya eksik onay varsa ilgili özellik açılmaz. Sıfır gözlenen hata sıfır risk anlamına gelmez.

## 6. Çalıştırma ve CI

Depo kökünden mevcut kontrolleri çalıştır. Rust ve WASM araç zincirini ve bağımlılıkları önceden hazırla. Test edilen motora ağ erişimi verme.

```bash
set -eu
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo package -p takhrij-core --allow-dirty --locked
cargo build --release --locked -p takhrij-cli
./target/release/takhrij advisory validate data/advisories
python3 bench/run_bench.py --all
python3 bench/run_questions.py --min-hits 51 --details
python3 bench/run_questions.py --dataset bench/questions-holdout.tr.jsonl --min-hits 26 --details
wasm-pack build crates/takhrij-wasm --release --target web --out-dir ../../web/pkg -- --locked
node scripts/check_wasm.mjs ./target/release/takhrij
python3 scripts/build_offline_ask.py
```

Yeni puanlayıcı uygulandıktan sonra `.github/workflows/ci.yml` içine aşağıdaki açık geliştirme kontrollerini ekle. Önceden `ACCEPTANCE_BINARY` değişkenini [06 bölümündeki](06-teslim-kontrolu.md) geliştirme yürütücüsüne ayarla. Onaylar tamamlanınca aynı testi gerçek aday ikiliyle ayrıca çalıştır.

```bash
python3 -m unittest discover -s bench -p 'test_acceptance.py'
python3 bench/run_acceptance.py --suite development \
  --dataset docs/antigravity/examples/cases.jsonl \
  --binary "$ACCEPTANCE_BINARY" --report target/acceptance-dev.json
```

Çıkış kodu `0` tüm zorunlu kontroller geçtiğinde, `1` başarısızlıkta, `2` geçersiz veri veya yapılandırmada dönsün. Geliştirme vakalarının tamamı geçmeli. Kör sınama dosyalarını genel CI ortamına koyma. Yayın süreci, aynı sürüme ait bağımsız rapor ve inceleme kayıtları olmadan pilotu onaylamasın.

İnceleme bekleyen bir açıklamanın üretim paketinde kapalı kaldığını ayrıca sına. Geliştirmede olumlu yolu sınamak için kullanılan deneme verilerini yayın paketine katma ve insan onayı olarak işaretleme.
