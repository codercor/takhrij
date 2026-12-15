# 02 · Verinin taşınması ve delil denetimi

Bu bölümdeki dosya adları ve JSON alanları önerilen **iç veri biçimini** tarif ediyor. Örnek iddia, kaynak ve alıntı mevcut depodan geliyor. Yeni kimlikler, inceleme kayıtları ve derleyici uygulama adımıdır. Örnekleri yayıma hazır içerik sayma.

## 1. Önce mevcut davranışı kaydet

`crates/takhrij-core/assets/facts.tr.json` ve `crates/takhrij-core/src/questions.rs` içindeki `topics()` işlevini birlikte oku. İşleme başlamadan dosyanın ham bayt özetini ve her üst konu için sıralı olgu listesini kaydet. Genişletilen alt kapsamları ayrıca çıkar. Başlangıçta şu sayılar sağlanmalı.

| Nesne | Beklenen | Sayma yöntemi |
|---|---:|---|
| Üst konu ve alt kapsam | 98 + 76 | Genişletmeden sonra 174 kimlik |
| Türkçe eş ad | 1.009 | Her iki düzeyde, tekrarları silmeden |
| İddia | 192 | Üst konularda 124 ayet, 68 hadis dayanağı |
| Farklı kaynak adresi | 152 | İddialar arasında ortak adresler bir kez |
| Üç dilli pilot | 12 konu, 35 iddia, 24 adres | 25 ayet ve 10 hadis dayanaklı iddia |

Önce 192 kaydın tamamını taşı. Başlangıç eşlemesini [katalog kilidi](examples/catalog.lock.json) ile karşılaştır. [Pilot iş listesi](examples/pilot.csv) hangi içeriklerin önce inceleneceğini belirler. Pilotun 35 iddiası için 105 ayrı dil kaydının varlığını ve onayını izle. Konu sayısından çeviri kapsamı türetme. Girdi değişmişse sayım farkını ve eklenen, çıkarılan, değişen kimlikleri raporla. Beklenen sayıları sessizce güncelleme.

## 2. Tek düzenleme kaynağı oluştur

`data/questions/` altında şu ayrımı uygula.

| Dosya | Sorumluluk |
|---|---|
| `legacy-map.json` | Eski üst konu, sıfır tabanlı sıra, özgün kayıt özeti, kalıcı iddia kimliği |
| `graph.json` | Konular, alt kapsamlar, iddialar, kaynak adresleri, ilişkiler ve sunum sırası |
| `editions.json` | Baskılar, kaynak dosyaları, numaralandırma, metin alanları ve dağıtım kayıtları |
| `evidence.json` | Belirli baskıda bir kaydı ve doğrulanmış bayt aralığını gösteren delil adayları |
| `locales/{tr,en,ar}.json` | Dil başına etiketler, eş adlar, örnekler, açıklamalar ve netleştirme metinleri |
| `reviews/` | İçerik özetine bağlı inceleme kararları ve değişiklik geçmişi |

Taşıyıcıyı `scripts/migrate_question_data.py` olarak bir kere çalıştır. Sonraki çalıştırmalarda varsayılan davranış salt karşılaştırma olsun. `scripts/build_question_data.py` bu kaynakları doğrulasın ve `crates/takhrij-core/assets/questions/` altına sürümlü paketler çıkarsın. Yeni JSON okuyucuları yinelenen anahtarı, bilinmeyen alanı, hatalı türü, boş zorunlu alanı ve desteklenmeyen dil kodunu reddetsin. Rust tarafında da aynı kuralları uygula.

### Kimlik atama

1. Üst konunun mevcut `id` değerini koru. Alt kapsamı `parent.id + "." + scope.id` ile üret. `kardeslik.baristirma` üç dilde de aynı kalır. Çevrilen etiket kimliği değiştirmez.
2. Her üst konuda özgün `facts` sırasını dolaş. Her `kind` için ayrı sayaç tut. Birden başlayarak `{topic_id}.{kind}.{iki_haneli_sıra}` ata. Örneğin `oruc.duty.01`, `oruc.purpose.01`, `oruc.duty.02`. Mevcut dokuz `Kind` değerini Rust serileştirmesiyle eşleştir.
3. Eşlemeyi kilitle. Sıralama değişince kimlikleri yeniden hesaplama. Silinen kimliği emekliye ayır. Anlam değiştiğinde yeni kimlik aç ve önceki kaydı belirt. Yazım düzeltmesinde kimliği koru, dil incelemesini yenile. Aynı kaynak adresindeki ayrı iddiaları birleştirme.

### Bir kaydın üç parçaya ayrılması

Aşağıdaki kesitte ilk nesne grafiğe, ikinci nesne Türkçe dil paketine, üçüncü nesne delil dosyasına aittir. `edition_id` yerel baskı kataloğunda tanımlanacak örnek anahtardır.

```json
{
  "claim": {
    "claim_id": "giybet.prohibition.01",
    "topic_id": "giybet",
    "kind": "prohibition",
    "order": 0
  },
  "localized_claim": {
    "locale": "tr",
    "claim_id": "giybet.prohibition.01",
    "text": "Hucurât suresinde insanların birbirini arkasından çekiştirmesi yasaklanır."
  },
  "evidence": {
    "evidence_id": "ev.giybet.prohibition.01.tr.01",
    "source_id": "quran:49:12",
    "edition_id": "quran.tr.yazir.1",
    "record_sha256": "63127168fc53513c4735f5a2bccebc29bb0c59587a9c0a6eaeda26821213079d",
    "start_byte": 132,
    "end_byte": 178,
    "anchor": "Biriniz diğerini arkasından çekiştirmesin."
  }
}
```

Örnek özet, yerel `quran.tsv.zlib` açıldığında 49 ve 12 numaralı satırın son alanındaki Yazır metnine aittir. UTF-8 olarak tam alanı, ayraç ve satır sonu olmadan özetle. Yarı açık `[132,178)` aralığı 46 bayt verir. Bu kontrolü bağımsız bir Rust testiyle tekrarla. İddianın açıklamasını tırnak içinde alıntı gibi sunma.

**V2 yayın koşulu** her iddia için Arapça özgün metinde ayrıca incelenmiş bir dayanak bulunmasıdır. Örnekteki Türkçe kayıt yalnız taşıma kontrolünü karşılar. Dil paketindeki metin ve özgün delili birleştirerek dış raporda `{claim_id, kind, text, evidence_index, anchor: {start_byte, end_byte, quote}}` üret. Her üç yanıt dilinde de `anchor.quote` dizinle seçilen Arapça metnin birebir dilimi olmalı. Türkçe ve mevcutsa İngilizce meal aralıklarını ayrı sakla. Arapça bağlantı eksikse iddiayı yayıma kapat.

## 3. Kaynak adresini baskıya bağla

`source_id` sorulan kaydı gösterir. `edition_id` hangi veri sürümünün hangi dildeki metninin okunduğunu gösterir. Bir `evidence_id` bu ikisini belirli bir metin aralığıyla bağlar. Aynı ayetin üç görünümünde adres ortaktır. Her görünüm kendi baskı kimliğini, metin özetini ve aralığını taşır.

| Kaynak adresi | Çözümleme |
|---|---|
| `quran:49:12` | Sure ve ayet numarasıyla tek kayıt |
| `hadith:muslim:arabic:2589` | Müslim, `arabicnumber` dizini |
| `hadith:bukhari:seq:13` | Buhârî, `hadithnumber` dizini |
| `hadith:nawawi40:seq:1` | Nevevî, `hadithnumber` dizini |

Eski varsayımları `src/corpus.rs` ile karşılaştır. Hadis numarasını paketli kayıttan dize olarak oku. `2699.01` ve `2699.02` gibi değerleri kayan nokta dönüşümüyle kısaltma. Ham veriden paket üretiminde `scripts/build_compact_data.py` içindeki sayı dönüşümünü de denetle. Bir numara birden çok kayda gidiyorsa ilkini seçme. Baskı kataloğunda ayrıca sıralı kayıt numarasını tut ve tekil eşleşmeyi doğrula. Çözülmeyen adaydan iddia yayımlama.

Baskı kataloğuna derleme adı, dil, özgün metin veya meal niteliği, sağlayıcı, sürüm, dosya adı, sütun, ham dosya ve paket özeti, lisans bildirimi, izin verilen dağıtım hedefleri girilsin. Tanzil Uthmani 1.1, Yazır ve Pickthall ayrı girdiler olsun. Üç hadis derlemesindeki 14.982 kayıt Arapçadır. Türkçe ve İngilizce açıklamalarda Arapça alıntıyı açıkça etiketle. Mevcut dokuz ek derlemenin numara bilgisi tek başına delil olamaz. `DATA_LICENSES.md` içindeki meal dağıtım uyarısını her hedef için incele. Belirsiz izinle yeni dağıtım üretme.

Eski `anchor` alanını ayetlerde Türkçe mealde, hadislerde Arapça kayıtta ara. Tam bir eşleşmede aralığı çıkar. Sıfır veya birden çok eşleşmeyi editör kuyruğuna gönder. Her aralıkta UTF-8 sınırlarını, pozitif uzunluğu, alan sınırını, tam kayıt özetini ve birebir bayt eşitliğini denetle. Hareke temizliği ve harf katlama yalnız arama dizininde kalsın. Bir dildeki konumu diğer metne kopyalama.

## 4. Kapsam ve ilişki kuralları

Her ilişkiyi `from`, `relation`, `to` ve sabit `order` ile sakla. Derleyici uç türlerini denetlesin. İzin verilen yönler aşağıdaki gibidir.

| İlişki | Yön | Çalışma kuralı |
|---|---|---|
| `parent` | Alt kapsam → üst konu | Tek ebeveyn, döngü yok |
| `allows` | Konu veya kapsam → iddia | Sadece listelenmiş iddialar seçilebilir |
| `supports` | Delil → iddia | Her bağ ayrı içerik incelemesi gerektirir |
| `requires` | İddia → zorunlu eşlik eden iddia | Bağımlılık döngüsünü reddet, eksikse yanıtı durdur |
| `exception_to` | İstisna → genel iddia | Koşulu koru, kişiye uygulama yapma |
| `conflicts_with` | İddia → iddia | Küçük kimlikten büyüğe bir kez yaz, iki yönde denetle |

Alt kapsamın ilk `allows` listesini ebeveynin sıralı iddialarından çıkar. Kaynak `scope.sources` içinde bulunmalı ve `scope.kinds` doluysa tür de bu listede olmalı. Boş sonuç, yabancı kaynak veya üst küme dışındaki iddia derlemeyi durdursun. Yeni ebeveyn iddialarını alt kapsama kendiliğinden ekleme. `kardeslik.baristirma` yalnız 49:10 görev kaydını, `oruc.kaza-orucu` yalnız 2:185 istisna kaydını almalı.

Yeni anlamsal ilişkileri ortak adres veya sözcükten türetme. Soru kapsamı, istenen tür ve kaynak süzgeçlerini birlikte uygula. Zorunlu bağ kapsamı aşıyorsa, istisnanın koşulu belirsizse veya çelişen adaylar kalıyorsa netleştirme iste. Kaynak türlerinin ikisi de istenmişse her ikisinin de uygun delili bulunmalı. Dayanakları başka iddialara geçişli olarak aktarma. Eşdeğer sonuçları açık sıra ardından kimlikle sırala. Çelişkiyi sıralamayla çözme.

## 5. İnceleme ve yayın

- Taşınan her kaydı `draft` ile başlat. Otomatik eşleşme yalnız teknik bütünlüğü kanıtlar.
- İçerik inceleyicisi özgün metin, bağlam, şartlar, istisnalar ve iddia ilişkisini değerlendirsin. Dil inceleyicisi her açıklamanın anlamını, olumsuzluğunu, kapsamını ve alıntı sınırını ayrı kontrol etsin. Yazar kendi kaydını tek başına yayımlayamasın.
- Her karar için nesne kimliğini, rolü, inceleyiciyi, içerik özetini, tarihi, sonucu ve gerekçeyi sakla. `approved`, `rejected` ve `revoked` kararlarını geçmişi silmeden kaydet. Yazılım inceleyici veya onay uydurmasın. İnsan onayı bulunana kadar geliştirme testlerinde açıkça işaretlenmiş yapay kayıt kullan.
- Baskı veya kaynak metni değişirse bağımlı delil bağlarını, iddia veya koşul değişirse bağlı dil kararlarını geçersiz kıl. Tek dilde metin değişikliği o dilin kararını düşürsün. Yalnız güncel onayları bulunan içerik yayımlansın. Eksik dil için otomatik çeviri, başka dilden sessiz yanıt veya onaysız eski metne dönüş yapma.

## 6. Paket ve geçiş sınamaları

Her paket için `manifest.json` üret. Şema sürümü, paket sürümü, kural sürümü, dil, bağımlı paket özetleri ve göreli dosya yolu, bayt uzunluğu, SHA-256 içeren sıralı liste bulunsun. JSON için UTF-8, sıralı nesne anahtarları, boşluksuz yazım, tam sayılar ve tek son LF kullan. Dosya özetlerini gerçek baytlardan hesapla. Manifest kendisini listelemesin. Manifest özetini bağımsız, sürüm kontrolündeki kilit kaydına bağla. Çalıştırma zamanı, mutlak yol ve makine adı ekleme. Aynı girdiden iki temiz derleme aynı baytları üretmeli.

`scripts/sync_crate_assets.py` içine üretimi ekle. `build.rs` paketlenmiş crate içinde kaynak depo veya Python gerektirmeden gömülü dosyaları doğrulasın. Eski `facts.tr.json` biçimini koru. Taşıma tamamlandığında bu dosyayı uyum çıktısı olarak üret. `answer_tr`, `translation_tr` ve sıfır tabanlı `evidence_index` ilişkilerini sınamaya al. Eski rapora yeni inceleme statüsü verme.

Teslim sırasında şu kontrolleri CI içinde zorunlu kıl.

1. 192 eski kayıt bire bir eşlensin. 76 kapsamın iddia sırası ve Türkçe örnekleri korunsun. Kasıtlı düzeltmeleri ayrı fark raporunda göster.
2. Başka baskı, aynı uzunlukta değiştirilmiş alıntı, yarım UTF-8 karakteri, değiştirilmiş ilişki, eski onay, sahte manifest ve eksik dil ayrı ayrı denensin. Hiçbiri doğrulanmış açıklama üretmesin.
3. Üç dilde eşdeğer pilot soruları aynı `claim_id` ve `source_id` listesine ulaşsın. Her seçili baskının alıntısı kendi alanından yeniden çıkarılabilsin. Pilotta eksik incelemeleri açık sayılarla raporla.
4. `python3 scripts/sync_crate_assets.py` iki kez çalıştırılsın. İkinci üretimde fark kalmasın. `cargo test --workspace --locked` ve `cargo package --offline -p takhrij-core --allow-dirty --locked` geçsin. CLI, MCP ve WASM aynı paket özetleriyle aynı sıralı kararı versin.
