# 06 · Çalıştırma, teslim ve geri alma

## 1. Başlangıç ölçümü

Aşağıdaki komutlar `056f76d` tabanında var olan araçları kullanır. Yeni çalışma kopyasının kökünde çalıştır. Önce çalışma ağacının durumunu kaydet. Önbellek hazırsa Cargo komutlarına `--offline` eklenebilir. Bağımlılık indirimi gerektiren geliştirme ortamıyla son kullanıcıdaki çevrimdışı çalışmayı ayrı test et.

```bash
git status --short --branch
git rev-parse HEAD
rustc -Vv
cargo -V
python3 --version
node --version
wasm-pack --version
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --locked --release -p takhrij-cli
./target/release/takhrij advisory validate data/advisories
python3 bench/run_bench.py --all
python3 bench/run_questions.py --min-hits 51 --details
python3 bench/run_questions.py --dataset bench/questions-holdout.tr.jsonl --min-hits 26 --details
```

Her komutun çıkış kodunu ve çıktısını ayrı sakla. Boru hattında ilk işlemin hatasının kaybolmasına izin verme. Başlangıç raporunda en az Git revizyonu, çalışma ağacı fark özeti, işletim sistemi ve CPU mimarisi, kullanılan araç sürümleri, `Cargo.lock`, dört test veri dosyası, gömülü kaynaklar ve çalıştırılabilir dosya özetleri bulunsun. Sürüm ve sistem adı tanılama raporuna aittir. Motorun cevabına girmez.

```bash
./target/release/takhrij ask 'Faiz haram mı?' --json
./target/release/takhrij ask 'Faiz yasağı günah mı?' --json
./target/release/takhrij ask 'Faizin haram olması haram mı?' --json
./target/release/takhrij ask 'Birisiyle dalga geçmek günah mı?' --json
./target/release/takhrij ask 'البقرة ٢:١٨٣' --json
./target/release/takhrij ask 'Peki bununla ilgili hadis var mı?' --topic giybet --json
```

Aynı sorunun önceki ve sonraki raporlarını karşılaştır. Beklenen davranış değişikliği ile serileştirme değişikliğini ayır. Durduk yere alan adı değişmesi eski istemciyi bozar. Yanlış bir delilin kaldırılması beklenen düzeltmedir.

## 2. Yeni görevlerin kontrol listesi

| Kimlik | Yapılacak iş | Bağımlılık | Tamamlanma kanıtı |
|---|---|---|---|
| T01 | Temiz taban, eski ölçümler, kaynak ve araç özetleri | Yok | Tekrar çalıştırılabilir başlangıç raporu |
| T02 | Hatalı hedef, olumsuzluk ve ek değişikliği için kırmızı test | T01 | Önceki sürümde beklenen kırılma |
| T03 | Türkçe kapsam ve geri dönüş düzeltmesi | T02 | Aynı testin geçmesi, eski testlerin farkı |
| T04 | Katı vaka okuyucusu ve puanlayıcı | T01 | Yanlış mod, fazla kaynak, eksik aralık ve çapraz delil testleri |
| T05 | Veri eşleyici, kalıcı kimlik, baskı ve izin envanteri | T01 | Kilit ve tüm kapsamların bağımsız karşılaştırması |
| T06 | V2 sözleşmesi, özetler ve doğrulama | T04, T05 | Dört mod, bozuk dosya ve değişiklik testleri |
| T07 | Üç dil için giriş, açık atıf ve metin araması | T03, T06 | Üç dil ve dokuz giriş/çıkış eşleşmesi |
| T08 | Dil başına önerme kuralları, grafik, delil ve takip | T03, T05, T06 | Onay eksiğinde çekilme, doğru bağlamda doğru iddia |
| T09 | CLI, MCP, WASM ve istemci eşitliği | T06 | Aynı istekle birebir aynı rapor ve doğrulama kodu |
| T10 | Web, RTL, çevrimdışı HTML ve erişilebilirlik | T07, T09 | Ağsız ilk açılış, gerçek tarayıcı, kopyalama ve klavye testleri |
| T11 | Pilot içerik, onaylar ve lisans denetimi | T05, T08 | 35 iddianın 105 dil kaydına ilişkin ayrı durumlar |
| T12 | Bağımsız sınama ve aday sürüm kararı | T04, T07–T11 | 600 soru ve ayrı 20 alıntı sonucu veya açık bekleyen maddeler |
| T13 | Kalan 86 konunun aktarımı ve yeni regresyonlar | T05–T08 | Tüm 192 iddia için izlenebilirlik ve dil bazında gerçek onay kapsamı |
| T14 | Son belgeler, performans, paket ve geri alma denemesi | İlgili aşamanın kodu | Değişiklik listesi, çalışma yolları ve tekrar edilebilir raporlar |

İş listesini uygulama dalında güncel tut. Her maddede `TODO`, `IN_PROGRESS`, `PASS`, `FAIL` veya `PENDING` durumu, ilgili test ve son ölçüm bulunmalı. Kod tamamlanmışken inceleme eksikse kod testi ve yayın kararını iki satırda göster. Yukarıdaki tablo plan durumudur.

## 3. Veri ve paket kontrolleri

`scripts/migrate_question_data.py` ile ilk aktarımı ayrı bir aday dizine çıkar. Kilidi değiştirmeden fark raporu al. Yeni `scripts/build_question_data.py` için bir `--check` kipi ekle. İçerik kaynaklarını ve paket dosyalarını yeniden oluşturup birebir karşılaştırabilsin. CI temiz checkout üzerinde aşağıdaki kontrolleri uygulasın.

```bash
# İlk satır yeni aracın geliştirilmesini gerektirir.
python3 scripts/build_question_data.py --check
python3 scripts/sync_crate_assets.py
git diff --exit-code -- crates/takhrij-core crates/takhrij-cli extension
cargo package --locked -p takhrij-core --allow-dirty
cargo +1.85.0 check --locked --workspace
wasm-pack build crates/takhrij-wasm --release --target web --out-dir ../../web/pkg -- --locked
node scripts/check_wasm.mjs ./target/release/takhrij
python3 scripts/build_offline_ask.py
```

`git diff` izlenmeyen paket dosyalarını göstermez. Üretilen dosya listesini izinli manifest listesiyle ayrıca karşılaştır. Geliştirici ağacında kasıtlı kaynak değişikliği varken temiz CI farkını bekleme. İki üretimin özetlerini karşılaştır. `build.rs`, `Cargo.toml` paket dahil etme listesi ve `scripts/sync_crate_assets.py` birlikte ele alınsın. Paketlenen crate kaynak deponun üst dizinlerine ihtiyaç duymadan çalışmalı. `Cargo.lock` ve yeni bağımlılıkların lisans, MSRV, WASM ve derleme boyutu etkisini kontrol et.

`.github/workflows/ci.yml` içinde mevcut biçim, Clippy, MSRV, SARIF, alıntı, soru, advisory, paket ve Docker kontrollerini koru. Docker MCP duman testinde mevcut sekiz araca iki yeni aracı ekle. Bir kayıt çağrısı, başarılı yeniden doğrulama ve değiştirilmiş raporun reddini kontrol et. `scripts/check_wasm.mjs` içinde mevcut 6.236 ayet turunu, iki alıntı kümesini ve eski soru karşılaştırmalarını koru. Yeni testleri yanına ekle. `action.yml` ve `check --require-verified` davranışının eski doğrulama iş akışlarını bozmadığını denetle.

## 4. Test ve gerçek ürün paketlerini ayır

Açık geliştirme vakaları hedeflenen **tam pilot** için yazıldı. Gerçek inceleme yokken olumlu iddia yolunu sınamak için üretimden ayrı bir test yürütücüsü oluştur. Örneğin `crates/takhrij-cli/examples/acceptance_fixture.rs` yalnız test verilerini alan, aynı çekirdeği ve komut ayrıştırmasını kullanan bir Cargo örneği olabilir. Ürün ikilisine inceleme atlama anahtarı, ortam değişkeni veya gizli komut ekleme. Yapay içerik üretim paketine, WASM dağıtımına veya çevrimdışı HTML’e girmemeli. Geliştirme ve üretim manifestlerinin özetleri farklı olmalıdır. İstemcileri yalnız aynı paketle karşılaştır.

- Geliştirme paketinde [05](05-test-ve-red-team.md) komutunu `--binary` olarak geliştirme yürütücüsünü vererek çalıştır. Tüm açık beklentileri ve bozuk girdileri dene. İnceleme gerektiren metinler test için açıkça işaretlenmiş taslaklardır.
- Üretim paketinde eksik onay, eksik çeviri, iptal edilmiş içerik ve farklı sürümden rapor denemelerini çalıştır. Üretimde test paketine ait bir yanıt onaylanmamalı. Tam onay yoksa olumlu pilot testini başarılı sayma.
- İzin ve incelemeler tamamlanınca aynı 96 geliştirme vakasını gerçek aday ikiliyle yeniden çalıştır. Daha sonra özel bağımsız sınama dış değerlendiricide yürütülür. Başarı puanlarını bu üç koşu arasında taşıma.

### Ek karşı örnek matrisi

| Değişiklik | Beklenen ilişki |
|---|---|
| Tek kelimenin yaygın biçimi, izinli noktalama, harekeli Arapça | Anlam korunuyorsa iddia ve kaynak kimlikleri aynı. Ham istek özeti değişir. |
| Yeni olumsuzluk, “her zaman”, “sadece”, “except”, “إلا” | Eski iddia otomatik korunmaz. Eklenen koşulu doğrula veya çekil. |
| Sorunun başına bir selamlama, sonuna bağımsız ikinci hüküm | Selamlama tüketilebilir. İkinci hüküm kaybolamaz. |
| Aynı `source_id` için başka baskı veya yer değiştirmiş iki delil | Yeniden doğrulama olumsuz. |
| Eksik alt konu, geçersiz önceki kimlik veya kullanıcı tarafından değiştirilen bağlam | Eksik ve geçersiz bağlam ayrı hata yolları izler. Eski rapor onaylanamaz. |
| 2.047, 2.048, 2.049 bayt. 79, 80, 81 sözcük. 9, 10, 11 ayet. | Her sınırı diğerlerinden bağımsız dene. Metni veya kaynakları kırpma. |
| İki temiz süreç, ters paket yükleme sırası, başka arayüz dili | Aynı açık istek ve etkin paket kümesinde birebir aynı rapor. |
| Paket kurulumu dışındaki tüm ağ erişimini kapat | Gerçek soru, arama, doğrulama ve lisans görünümü çalışır. |

## 5. Performans ve hata ayıklama

İlk ölçümü sürüm derlemesinde aynı makinede al. Soğuk yükleme için 10 yeni süreç, sıcak sorgu için en az 20 ısınma ardından 500 sorgu kullan. Her dil ve mod için önceden belirlenmiş girdi sırasıyla üç koşu yap. p50, p95, p99, en yüksek yerel bellek, WASM bellek sayfaları, paket baytı ve ilk kullanılabilir ekran süresini raporla. Veri okuma ve indeks kurulumunu sıcak sorgudan ayır. CLI süreç açılışını çekirdek süresi diye yazma.

Karşılaştırılabilir eski Türkçe görevlerde p95 veya en yüksek bellek yüzde 20'den fazla artarsa ilgili aşamayı ölçüp gerekçeyi belgelemeyi öneriyoruz. Bu eşik bir inceleme tetikleyicisidir. Yeni dillerin ilk ölçümleri kendi başlangıç değerleridir. Performans için dayanak denetimi veya özgün kayıt okumayı atlama. Karar mantığına zaman aşımına bağlı kısmi sonuç ekleme.

## 6. Belgeler, dağıtım ve geri alma

- `README.md`, `README.tr.md` ve `README.ar.md` içinde aynı yetenek tablosunu kullan. Sütunlar arayüz, atıf, metin arama, açıklama ve takip olsun. Her dilde gerçek etkin kapsam, sınırlamalar, çalışan çağrı ve olumsuz örnek ver. Türkçe v1 ile incelenmiş v2 sonuçlarını ayır.
- `CHANGELOG.md` içinde sürüm uyumu, hedef düzeltmeleri ve olası eski rapor uyuşmazlıklarını açıkla. `DATA_LICENSES.md`, `CONTRIBUTING.md`, `bench/RESULTS.md`, `bench/QUESTIONS.md` ve `web/llms.txt` dosyalarını gerçek sonuçlarla güncelle. Yeni `docs/ASK_V2.md` ve `docs/REVIEW_GUIDE.md` belgelerinde sözleşme, kimlikler, delil aralıkları ve inceleme iptalini anlat.
- `server.json`, `smithery.yaml`, `glama.json`, `gemini-extension.json`, Docker ve eklenti açıklamalarında araç sayısı veya dil desteği sabit yazılmışsa güncelle. Kullanılmayan alan icat etme. Yayımlama komutu çalıştırma.
- Son geçerli manifest, çekirdek ve istemciyi birlikte sürümle. Hatalı bir inceleme veya baskı görülürse ilgili içeriği devre dışı bırak, bağımlı paketleri yeniden üret, kritik testleri çalıştır. Eski rapor yeni pakette onaylanmamalı. Geri alma testinde tamamen önceki sürümle onun kayıtlı raporunu yeniden çalıştır. V2 kullanılamadığında sessizce v1 sonucuna geçme.

## 7. Antigravity’nin teslim edeceği son rapor

1. Çalışma kopyasının yolu, taban revizyonu, değişen dosyalar ve her aşamanın durumu.
2. Önceki ve yeni davranışı yan yana gösteren en az bir yanlış hedef, bir doğal ifade, bir üç dilli atıf ve bir bağlamlı takip örneği.
3. Gerçek komutlar, çıkış kodları, test paydaları, başarısız örnek kimlikleri, ikili ve veri özetleri. Çalışmayan testi geçer sayma.
4. Dil ve özellik başına etkin kayıt sayısı, bekleyen uzman veya dil incelemeleri ve eksik dağıtım izinleri. Kapalı özelliğin nasıl sınandığını göster.
5. Çevrimdışı HTML yolu, istemci eşitlik raporu, performans karşılaştırması ve geri alma denemesi.
6. Açık test, bağımsız sınama ve yayın kararını ayrı göster. Bağımsız sınama yapılmadıysa açıkça `PENDING` yaz. Kalan işi, nedeni ve gerekli dış girdiyi belirt. Uzak depoya veya mağazaya gönderim yapma.
