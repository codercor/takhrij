# Takhrij · Antigravity için uygulama talimatı

**14 Aralık 2026 · Hedef diller Türkçe, İngilizce ve standart yazı Arapçası.** Bu dosyayı uygulama görevi olarak oku. Pakette bir tasarım, sözleşme, veri geçiş envanteri ve açık geliştirme vakaları var. Yeni motor henüz uygulanmadı.

## Antigravity’ye verilecek görev

> Takhrij deposunda bu paketin 00–06 bölümlerini, sözleşmeleri ve örnekleri oku. Var olan Rust çekirdeğini geliştir. Doğal dilde soruyu çevrimdışı ve deterministik biçimde çöz, desteklenen önermeye kaynağın tam yerini bağla, aynı cevabı bağımsız olarak yeniden üret. Türkçe, İngilizce ve standart Arapçayla sınırlı kal. Önce mevcut davranışı ölç ve yanlış önermeye doğru kaynak bağlanmasını gösteren başarısız testleri yaz. Sonra her aşamayı kodla, çalıştır ve sonuçları kaydet. Sadece plan yazarak durma. Mevcut kullanıcı dosyalarını, Türkçe kapsamı ve eski API’leri koru. Kod üretirken kullandığın asistanı ürüne bağlama. İnsan incelemesi, izin veya bağımsız değerlendirme bekleyen özellikleri kapalı tut. Bunlar beklerken kalan mühendislik işlerini tamamla. Testleri, onayları veya performans sonuçlarını uydurma. Sonunda değişiklikleri, çalıştırdığın komutları, ölçümleri, kalan riskleri ve hangi özelliklerin açılabildiğini Türkçe bildir. Bu görev için uzak depoya gönderim, yayımlama veya dağıtım yapma.

## Başlamadan önce

Paketi doğrudan mevcut klasörde okuyabilir veya ZIP’i boş bir dizine açabilirsin. ZIP içindeki `docs/` klasörü bir uygulama deposu içermez. Var olan klasörlerin üzerine arşiv açma. `HANDOFF_ROOT` değişkenini paketteki `docs` dizininin **üstüne** ayarla. Planın yolları aksi belirtilmedikçe Takhrij deposunun kökünden başlar.

1. Önce bulunduğun klasörde `git status --short --branch`, `git rev-parse HEAD`, `git remote -v`, `git ls-remote --heads origin main` ve ilgili `AGENTS.md` dosyalarını kontrol et. Güncel yerel değişiklikleri kullanıcının çalışması kabul et. Çalışma dizinini silme, sıfırlama, üzerine yazma, stash etme veya topluca sahneleme.
2. Bu planı hazırlarken yerel HEAD `6b1373f38c31f862297c6336cb16c63e92fc2be1`, temiz uzak `main` ise `056f76d89a15dcfff98981951eb3dcc52a9e876b` idi. Yerel dosyaların bir kısmı zaten uzak sürümdeydi. Git farkının tamamını yeni özellik diye taşıma. Yayın etiketi veya eski yerel HEAD üzerinden başlama.
3. Ayrı bir dizinde güncel uzak `main` tabanlı özellik dalı oluştur. Aşağıdaki örnek komutları yalnız hedef klasör yoksa ve başlangıç kontrolü geçtiyse çalıştır. Ağ yoksa mevcut, doğrulanmış yerel Git nesnelerinden ayrı bir çalışma kopyası üret. Eksik tabanı güncelmiş gibi sunma.
4. Uzak sürüm ilerlemişse önce farkı incele. Gerekirse katalog ve başlangıç ölçümlerini yeniden çıkar. Başlangıç revizyonu atasal zincirde yoksa dal geçmişini incelemeden değişiklik aktarma. Paketle aynı isimde farklı bir dosya varsa onu koruyup farkları tek tek birleştir.

```bash
# Yerel proje kökünde veya ZIP'i açtığın dizinde
export HANDOFF_ROOT="$PWD"
export DEST="$(dirname "$HANDOFF_ROOT")/takhrij-qa-tr-en-ar"
test ! -e "$DEST" || exit 1
git clone --branch main https://github.com/codercor/takhrij.git "$DEST" || exit 1
cd "$DEST" || exit 1
git merge-base --is-ancestor 056f76d89a15dcfff98981951eb3dcc52a9e876b HEAD || exit 1
git switch -c feat/verified-qa-tr-en-ar || exit 1
git status --short --branch
# Yalnızca bulunmayan plan dosyalarını ekle. Var olanları önce karşılaştır.
mkdir -p docs
cp -Rn "$HANDOFF_ROOT/docs/antigravity" docs/
cp -n "$HANDOFF_ROOT/docs/COK_DILLI_YOL_HARITASI.md" "$HANDOFF_ROOT/docs/INDEPENDENT_EVALUATION.md" docs/
```

İlk raporunda kalıcı çalışma klasörünü belirt. Örnekteki kardeş klasöre yazılamıyorsa izinli bağımsız bir konum seç. Önceden var olan bir kopyayı silme. Kopyayı oluşturduktan sonra başlangıç raporu ve testler için [06 bölümünü](06-teslim-kontrolu.md) kullan.

## Okuma sırası ve teslimatlar

| Dosya | Ne için kullanılacak? |
|---|---|
| [01 · Uygulama planı](01-uygulama-plani.md) | Başlangıç bulguları, mimari, aşamalar, dosyalar ve çıkış koşulları |
| [02 · Veri ve delil](02-veri-ve-delil.md) | Kalıcı kimlikler, baskı, alıntı, dil ve uzman incelemesi |
| [03 · Dil ve arama](03-dil-ve-arama.md) | Üç çözümleyici, ortak anlam, yazım hataları, bağlam ve arama |
| [04 · Sözleşme ve arayüz](04-sozlesme-ve-arayuz.md) | JSON, yeniden doğrulama, Rust, CLI, WASM, MCP, sohbet ve RTL |
| [05 · Test ve red-team](05-test-ve-red-team.md) | Karşı örnekler, bağımsız ölçüm ve yayını durduran hatalar |
| [06 · Teslim kontrolü](06-teslim-kontrolu.md) | Komutlar, CI, performans, belgeler ve geri alma |
| [İstek](contracts/request.schema.json), [rapor](contracts/report.schema.json), [vaka](contracts/case.schema.json) | V2 için makinece okunabilir JSON Schema 2020-12 sözleşmeleri |
| [Katalog kilidi](examples/catalog.lock.json), [inceleme listesi](examples/pilot.csv) | Kaynak veriden türetilen ilk eşleme ve inceleme iş listesi |
| [Geliştirme vakaları](examples/cases.jsonl), [örneklerin kullanımı](examples/README.md) | Girdi, beklenen mod, kapsam, iddia ve izinli kaynak kümeleri |

[Önceki yol haritası](../COK_DILLI_YOL_HARITASI.md) ve [bağımsız sınama kuralları](../INDEPENDENT_EVALUATION.md) pakette bulunur. Alan adlarını ve veri biçimlerini `contracts/` belirler. Anlamsal koşullar için 02–05 bölümleri birlikte uygulanır. Örnekler bir sözlük veya üretim yönlendirme tablosu değildir. Bir çelişki bulursan onu testle göster, daha sıkı kanıt koşulunu koru ve kararı kaydet.

## Değişmez ürün kuralları

- Çalışma anında LLM, model sunucusu, gömme modeli, dış arama, otomatik çeviri, bulut servisi veya ağ çağrısı yok. Derleme ve test sırasında da modelle karar, veri etiketi veya inceleme onayı üretme. Çalışma anında tarih, rastgelelik, ağ veya işletim sistemi dili sonucu etkilemesin.
- Kullanıcının cümlesi serbesttir. Motorun açıklama yetkisi açıkça tanımlanmış ve incelenmiş önermelerle sınırlıdır. Soru listesi arama anahtarı olamaz. Sohbet doğal görünürken her iddia denetlenebilir kalır.
- Alıntı doğrulama, numaralı kayıt, metin arama ve açıklama farklı işlemlerdir. Bir kaynakta sözcük eşleşmesi tek başına dinî hüküm sağlamaz. Kişiye özel fetva, yeni içtihat, isnat derecelendirmesi veya mezhepler arası tercih üretme.
- Aynı açık istek ve sürümlenmiş veriyle her istemci aynı yapılandırılmış sonucu almalı. Kanıt eksikse netleştir, kapsam dışıysa açıkça çekil. İstek geçersizse doğrulama hatası ver. Hataları arama sonucu döndürerek örtme.
- Aşamaları tamamlamadan geçilmiş gibi işaretleme. İnsan onayına bağlı bir iş varsa ilgili özelliği kapalı bırakıp bağımsız görevlerle sürdür. Görev, yeni bir sohbet botu demosu oluşturmayla tamamlanmış sayılmaz.
