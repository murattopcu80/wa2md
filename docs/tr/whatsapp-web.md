[README](../../README.tr.md) | [English](../whatsapp-web.md) | **Türkçe**

# 1. WhatsApp Web yolu (konsol yolu — bugün çalışan yol)

> **Önemli not (WhatsApp Web yolu):** Bu yol yalnız senin kendi sohbetlerini, kendi girişini yaptığın tarayıcı sekmesinde okur ve hiçbir yere veri göndermez. Yine de WhatsApp Web'den otomatik toplama WhatsApp'ın kullanım koşullarıyla çakışabilir. Önerilen yol WhatsApp'ın resmi "Sohbeti dışa aktar" yoludur ([telefondan dışa aktarma](phone-export.md)). Web yolunun kullanımı tamamen kendi sorumluluğundadır. Bu yola ait dosyalar: `wa_web.py`, `wa_collect.js`, `tests/test_wa_web.py`, `tests/test_browser_smoke.py` ve `tests/fixtures/web/`.

Toplama mantığı (sohbeti arama kutusundan bulma, eski mesajlara kaydırma, mesaj ayrıştırma, fotoğraf blob'ları) tek dosyada: `wa2md_assets/wa_collect.js`. Chrome'a dışarıdan bağlanmak gerekmez; kod senin açık WhatsApp Web sekmende çalışır.

## Kurulum (bir kez)

Python 3.9 veya üstü ve `wasmtime` paketi yeterli (depo klasöründe `pip install .` kurar; maskeleme motorunu çalıştırır; konsol yolu için başka bir şey gerekmez). Yalnız deneysel CDP yolu ve tarayıcı testleri için: `python -m venv .venv` ve `.venv\Scripts\pip install -r requirements.txt` (ya da `pip install ".[browser]"`).

## Adımlar

1. Hazır JS'yi üret (ayrıca panoya kopyalanır):

   ```
   python wa_web.py snippet --chats "Ali Veli,Örnek Grup"
   python wa_web.py snippet --chats "Ali Veli" --from 2026-01-01 --to 2026-11-14 --max-messages 500 --no-media
   ```

2. Chrome'da giriş yapılmış `web.whatsapp.com` sekmesinde **F12 → Console** (Konsol) sekmesini aç, kodu yapıştır, Enter. Chrome ilk seferde güvenlik için `allow pasting` yazmanı ister: yaz, Enter, sonra tekrar yapıştır.
3. Konsolda `[wa] ...` ilerleme satırlarını ve sayfanın sağ üstündeki yeşil kutudaki sayacı izle (bilgisayarı uyutma; insan hızında kaydırılır). Her 10 dakikada bir (`--checkpoint-minutes N`, `0` = kapalı) o ana kadar toplanan tüm mesajlarla bir ara kayıt parçası iner; sekme kapanır ya da çökerse toplananın tamamı kaybolmaz: `import` en yeni ara kaydı çevirir ve toplamanın eksik olduğunu söyler. Erken bitirmek için yeşil kutudaki **Durdur ve kaydet** düğmesine bas (ya da konsolda `__waCollect.stop()` çalıştır): kaydırma durur, son parça toplananla yazılır. **Paketler indirilmeden önce sekmede mühürlenir**: mesaj metni ve sohbet adı, `snippet`'in ürettiği ve kullanıcı durum klasöründe (inceleme dosyasıyla aynı klasör; İndirilenler'in ve çıktı klasörünün dışı) tuttuğu tek kullanımlık anahtarla şifrelenir; inen dosyalarda okunabilir sohbet metni ve sohbet adı yoktur (`wa-bundle-sealed-<oturum>-001.json`). Fotoğraflar eskisi gibi saklanır. Bitince paket(ler) otomatik inmeye çalışır: **İndirilenler** klasöründe `wa-bundle-sealed-<oturum>-001.json` görünür. Chrome sayfadan indirmeyi engelleyebilir (adres çubuğunda "birden çok dosya indirme" isteminde **İzin ver**'e bas) ya da dosya hiç inmeyebilir; sayfanın sağ üstünde çıkan **yeşil kutudaki bağlantıya** tıkla. O da inmezse aynı kutudaki **"Yeni sekmede indir (yedek)"** düğmesine bas: dosya rastgele bir adla (GUID, uzantısız) iner; `import` onu adına bakmadan, içindeki başlıktan tanır (dosyayı doğrudan yol olarak ver). Küçük sohbetler tek dosyadır; büyükler ~40 MB'lık numaralı parçalara bölünür (`-001`, `-002`, ...).
4. Paketleri Markdown'a çevir (klasör ya da dosyalar verilebilir; aynı sohbetin tüm parçaları birlikte okunur, eksik parça varsa söyler):

   ```
   python wa_web.py import C:\Users\kullanici\Downloads --out C:\Users\kullanici\wa-out
   python wa_web.py import wa-bundle-sealed-abc123-001.json wa-bundle-sealed-abc123-002.json --out C:\Users\kullanici\wa-out
   ```

   Her sohbet için özet satırı yazılır: `[Ad] N mesaj, M medya kopyalandı, K medya eksik -> yol`. `import` mühürlü paketleri kullanıcı durum klasöründeki anahtarla bellekte açar, telefon yoluyla aynı anonimleştiriciyle maskeler; toplaması bitmiş bir sohbetin başarılı dönüştürülmesinden sonra o sohbetin paket dosyalarını (ara kayıtlar dahil; `--keep-bundles` saklar) ve koşunun her sohbeti son parçasını içe aktardığında anahtarı siler (anahtar dosyası koşunun kaç sohbet istediğini tutar, bir sohbetin son parçası da koşunun gerçekte kaç sohbet başlattığını (doğrulanmış olarak) taşır; böylece durdurma ya da bulunamayan sohbet anahtarı sonsuza dek tutmaz; girdide o koşunun dönüştürülmemiş mühürlü paketi duruyorsa ve sohbetlerin yalnız bir kısmını içe aktarırsan da anahtar kalır, `import` hangisi olduğunu söyler; koşu iki sohbet arasında durdurulduysa ya da istenen son sohbet bulunamadıysa bunu hiçbir şey kaydetmez: o koşunun hiç paketi kalmadığında kullanıcı durum klasörünün `keys` klasöründeki dosyayı elle sil): yedekte ya da eşitlenen klasörde kalmış bir paket kopyası artık açılamaz. Bir `snippet` koşusunun tüm paketlerini birlikte (klasörü) ve `snippet`'i çalıştırdığın bilgisayarda ve kullanıcı hesabında içe aktar. Mühür dosyaları diskte korur; `import` çalışana kadar kullanıcı durum klasörünü okuyabilen biri anahtarı da okuyabilir. Hatalı sohbetin paketleri ve son parçası henüz olmayan toplamanın parçaları (klasöre yalnız bir ara kayıt ulaşmışsa) anahtarla birlikte yerinde kalır: son parça inince yeniden içe aktarın. `import` bir klasörü olduğu gibi tarar: eski paketler orada duruyorsa onları da çevirir.

Seçenekler: `--from` / `--to` tarih aralığı, `--max-messages N` en yeni N mesaj, `--no-media` medya indirme, `--checkpoint-minutes N` ara kayıt aralığı (varsayılan 10, `0` = kapalı), `--older-from-phone` sohbetin başında "Telefonunuzdaki eski mesajları almak için buraya tıklayın" düğmesine tıkla (varsayılan: tıklama; telefonun açık olması gerekir). `import` da `--from/--to/--max-messages` kabul eder; `import` ve `export` ayrıca `wa2md.py` ile aynı anonim seçeneklerini (`--ek-adlar`, `--inceleme-dizini`, `--sozluksuz`) aynı anlamla kabul eder.

## Deneysel: Chrome'a doğrudan bağlanma (`list` / `export`) — bağlantı doğrulanmadı

```
.venv\Scripts\python wa_web.py list
.venv\Scripts\python wa_web.py export --chats "Ali Veli" --out C:\Users\kullanici\wa-out
```

Aynı `wa_collect.js`'i Playwright ile çalışan Chrome'a bağlanarak çalıştırır. **Anonimleştirme açıkken (varsayılan) sohbet WhatsApp Web sekmesinin içinde maskelenir**: toplayıcı maskeleme motorunu (`wa2md_core.wasm`, Python aracının çalıştırdığı modülün aynısı) sayfaya yükler, toplanan satırları orada maskeler ve yalnız maskelenmiş metni, etiketleri ve sayıları verir. Ham mesaj metni, adlar, numaralar ve sohbet adı sekmeden çıkmaz; Python yalnız Markdown'ı biçimlendirir (aşağıda "Sekmede maskeleme"). `--no-anonymize` ile paketler eskisi gibi doğrudan `import` koduna gider. Toplama başarısız olursa ya da sekme kapanırsa o ana kadar toplananlar (en yeni ara kayıt; o da sekmede maskelenmiştir) yazılır; **Durdur ve kaydet** yalnız o sohbeti değil, tüm çalışmayı bitirir. Chrome'da `chrome://inspect/#remote-debugging` sayfasında "Bu tarayıcı örneği için uzaktan hata ayıklamaya izin ver" kutusu açık olmalı ve ilk bağlanışta çıkan izin penceresinde **İzin ver**'e tıklanmalı. **Gerçek Chrome'a bağlantı doğrulanmadı**: bakımcının test ortamında, Chrome 157'de, uç nokta WebSocket el sıkışmasını yanıtlamadı (üç deneme zaman aşımı). Betiğin kendi geçici Chrome'unla çalıştığı testlerle gösterilmiştir. Bağlanamazsa komut hata verir ve konsol yolunu önerir.

## Sekmede maskeleme (`export`, anonimleştirme açık)

Bu yolda sekmeden Python'a geçenler: nötr etiketleriyle (`Kişi N`, `[telefon]`, ...) maskelenmiş mesaj parçaları, her mesajın günü ve dakikası, yönü (kendi / karşı), medya türleri, maskelenenlerin sayıları, şüpheli sözcük sayısı ve son beş mesajın sınır özetleri (satır kimliği, dakika ve metnin SHA-256'sı ile yalnız satır kimliğinin kısa özeti; ikincisi beşin üstündeki en çok on mesaj için de verilir; artımlı okuyucular kullanır, metne geri çevrilemez). Fotoğraf ve diğer medya metin değildir ve hiçbir yolda maskelenmez: medya istenirse baytları sekmeden değişmeden, `media-<n>.<uzantı>` adlarıyla çıkar (kaydetme sırası; adda satır kimliği ya da özgün dosya adı yoktur). Medya, sohbetin maskelenmiş metni sekmenin kendi denetiminden geçene kadar sekmede tutulur: reddedilen (ham ad ya da numara hâlâ görünüyor, sayı uyuşmuyor) ya da yeni mesajı olmayan bir sohbet hiç medya göndermez; yalnız dönen mesajların medyası gönderilir. Sekme o ana kadar sohbetin medyasını bellekte tutar. Durum, konsol satırları ve parça adları yalnız sayı ve durum taşır.

Bunun `import`'a göre sonuçları:

- Markdown, aynı mesajlar için `import --no-media` çıktısıyla bayt bayt aynıdır; medya istenince bir mesajın kaydedilen dosyaları o metindeki yer tutucunun yerine yazılır; kaydedilmeyen belge, video ya da ses öğesi "indirilemedi" satırı yerine `_(medya dahil edilmemiş)_` yer tutucusunu gösterir (dosya adı sekmede kalır).
- **İnceleme listesi (şüpheli sözcükler) yazılmaz**: maskelenmemiş sözcük içereceği için sekmede kalır; yalnız sayısı yazdırılır. `--review-dir` burada etkisizdir. Listeye ihtiyacın varsa konsol yolunu (`snippet` + `import`) kullan.
- Hiçbir şey verilmeden önce sekme, maskelenmiş metni ham satırlarla karşılaştırır (gönderen adları, sohbet adı, e-posta adresleri, kullanıcı adları, rakam dizileri). Hâlâ görünen önce maskelenir: bağlantı içinde de olsa uzun numara (`[no]`), bir katılımcının adını (`[ad]`) ya da sohbet adından bir sözcüğü (`[başlık]`) içeren sözcüğün tamamı; böyle temizlenemeyen mesaj `[gizlendi]` olarak çıkarılır, iki sayı da yazdırılır. Sonra denetim yeniden çalışır: yine bir şey kalırsa **o sohbet için hiçbir şey yazılmaz** ve sayı yazdırılır; konsol yolu böyle bir sohbeti ve inceleme listesini yazar.
- Sekmedeki motorun sözlükleri her zaman vardır (modüle gömülüdür); `--no-dictionary` bu yolda bir şey değiştirmez.
- Modül sayfaya DevTools bağlantısı üzerinden argüman olarak verilir (base64 olarak yaklaşık 2,5 MB); ağdan hiçbir şey çekilmez ve `eval` kullanılmaz: sayfanın betik politikasında yalnız `'wasm-unsafe-eval'` gerekir, WhatsApp Web bunu gönderir.

Konsol yolu (`snippet` + `import`) ve `export --no-anonymize` hâlâ [#21](../../issues/21)'deki mühürlü paketi kullanır: satırlar sekmeden şifreli çıkar, Python'da açılıp maskelenir.

Playwright sayfasını kendisi tutan çağıranlar için `wa_web.tab_round(page, chat, boundary=...)` tek bir maskeli tur çalıştırır (artımlı da: yalnız bir sınırdan sonraki mesajlar), `wa_web.write_masked(payload, out_dir)` yazar; `write_masked` ne `wasmtime` ne de motor ister.

### Bütün ekler (yalnız `tab_round`, varsayılan kapalı)

`wa_web.tab_round(page, chat, media_dir=..., attachments={"max_mb": 25, "kinds": ["document", "audio"], "wait_seconds": 60})` belgeleri, sesli mesajları, ses ve video dosyalarını ve çıkartmaları da okur (üç anahtar da isteğe bağlıdır; `{}` = her tür, dosya başına en çok 80 MB).

- Henüz yüklenmemiş ek, WhatsApp Web'in mesaj menüsündeki **İndir** ile alınır; henüz inmemiş videonun önce kendi indirme düğmesine basılır. Başka bir şeye tıklanmaz, hiçbir şey oynatılmaz ya da açılmaz. Tur boyunca ve süresinde gelmeyen bir dosyadan sonra 10 dakika daha sekme hiçbir dosyayı tarayıcıya indirmez, sizin istediğinizi de. Bu 10 dakikada yalnız fotoğraflar, zaten yüklenmiş ekler ve belgeler okunur, öbürleri `failed` olur.
- Dosya adı `media-<n>.<uzantı>` olur; uzantı bilinen uzantılar listesinden gelir. **Asıl dosya adı sekmeden çıkmaz.**
- Her mesajda `mx` (uzantı) ve `mr` (neden kaydedilmedi: `too_large`, `not_on_server`, `failed`, `off`) bulunur. `attachments` verilince `collect.failed`, `failed` olanları takıldıkları adıma göre sayar: `no_menu` (mesaj menüsü açılmadı), `never_came` (İndir'e ya da indirme düğmesine basıldı, dosya `wait_seconds` içinde gelmedi), `not_read`, `held_back` (gelmeyen bir indirmeden sonra), `given_up` (bu türden üçü gelmedi), `not_loaded` (kalan her şey). Gelmeyen üç dosyadan sonra tur o türden başka dosya denemez. `until_iso` verilince o dakikadan sonraki mesajlardan fotoğraf dışında ek alınmaz.
- **Dosyaların kendisi anonimleştirilmez.** Onlardan sonradan çıkarılan metin (sesin yazıya dökümü, PDF metni) aynı sınırla ikinci bir turda `transcripts={k: {"<0'dan başlayan ek sırası>": metin}}` ile geri verilir; mesajıyla birlikte maskelenir ve aynı sızıntı denetiminden geçer.

### Kareden çok fotoğrafı olan albümler

WhatsApp Web bir albümün en çok dört fotoğrafını çizer; dördüncü karede o zaman `+N` yazar (N o karenin kendi fotoğrafını da sayar: `+3` = 6 fotoğraf). Mesajlar toplandıktan sonra toplayıcı böyle bir albümü medya görüntüleyicide açar ve görüntüleyicinin kendi düğmeleriyle 1. fotoğraftan sonuncuya kadar gider, daha ileri gitmez. Bazı albümlerde 1. fotoğraftan 2.ye **Next** (sonraki), bazılarında **Previous** (önceki) götürür; öbür düğme albümden çıkar. Toplayıcı önce **Next** düğmesini dener, yanlışsa 1. fotoğrafa dönüp **Previous** ile gider. Kararı görüntüleyicinin sayacı (`2 of 6`) verir: fotoğraf yalnız sayaç onun yerini gösterirken kaydedilir; sayaç kaybolur, başka bir toplam gösterir ya da atlarsa durulur, çünkü görüntüleyici sonraki mesajın fotoğraflarına geçer.

- Böyle her mesajda `album` bulunur: `{"expected": 9, "fetched": 4, "sure": true}`. `expected` görüntüleyicinin sayacındaki sayıdır (`sure: true`), yoksa karenin söylediği sayıdır (`sure: false`), karede sayı yoksa `null` olur. Toplamlar `collect.albums` içindedir (`messages`, `expected`, `fetched`, `unsure`). `+N` karesi olmayan mesajda bu alan yoktur.
- Alınamayan fotoğraf dosyasız bir medya öğesi olarak kalır, `collect.missing` içinde sayılır ve `attachments` ile `mr` değeri `album_rest` olur (WhatsApp'ın görüntüleyicisi 1. resimden ilerlemediyse `viewer_stuck`). `export` ve `import` uyarı yazar. Sıra albümün sırasıdır; ilk dört fotoğrafın yeri ve adı değişmez.
- Herhangi bir albümün (iki-dört fotoğraflının da) karesi yüklenmemiş fotoğrafı aynı yolla alınır: toplayıcı `+N` karesine, o yoksa ilk kareye tıklar ve 1. fotoğraf açılır; sayaç yoksa o fotoğraf eksik kalır. 1. fotoğraftan sonrakiler yalnız onlardan en az birinin karesi yüklüyse ve görüntüleyici o yerde aynı fotoğrafı gösteriyorsa alınır, çünkü albümün yanındaki mesaj da aynı sayacı gösterebilir; iki fotoğraflı albümde karesi yüklenmemiş 2. fotoğraf bu yüzden eksik kalır. Albümün iki yerinde sekmedeki adres aynıysa ikisi birden kaydedilmez, ikincisi eksik sayılır.
- Öğe sayısı kareden gelir. Yalnız sayaç başka bir toplam gösterirse değişir; medya türlerini içeren `k` anahtarı o zaman medyasız turdakinden farklı olur.
- Yalnız turun döndürdüğü mesajların albümleri açılır; en yeniden başlanır, her biri en çok 90 saniye, onlara geri kaydırmak dahil hepsi en çok 10 dakika sürer. Kalanlar ve **Stop and save** ile yarıda kalanlar eksik sayılır.
- Eski bir albümü yeniden okumak için onun dakikaları istenir: `boundary={"last5": [], "last_iso": "<ondan bir dakika önce>", "until_iso": "<ondan bir dakika sonra>"}`.
- Sayfa sayacı resmin altyazı öğesine yazar; orada bir kişinin yazdığı metin de durabilir. Bu yüzden oradaki sayaç yalnız toplamı küçük resmin söylediği sayıyla aynıysa ve 1. resimle başlıyorsa sayılır, değilse kalanlar eksik sayılır. Yüklenmemiş tek bir resmin altyazısı `2 of 5` gibi bir metinse o resim eksik kalır.
- [V] İngilizce sayfada; Türkçe sayfanın düğme adları (`Önceki`, `İleri`, `Kapat`). [U]: albümdeki resmin kendi altyazısı varsa orada ne durduğu, Türkçe sayfanın sayacı, albümdeki video (alınmaz). Başka bir dilde hiçbir düğmeye basılmaz, kalanlar eksik sayılır.

### Kaydırma neden bitti, istenen başlangıca ulaşıldı mı

`collect.end` (konsol yolunun paketinde de var) tek bir sabit sözcüktür:

| `end` | Anlamı |
|---|---|
| `from` | okunan en üstteki mesajlar başlangıç gününden eski |
| `boundary` | turun sınırına zaten ulaşılmıştı, en üstte daha eskisi gelmedi |
| `max` | `max_messages` kadar mesaj okundu (`until_iso` ve sonrası sayılmaz) |
| `chat_start` | sohbet burada başlıyor: en üstte WhatsApp'ın kendi ilk satırı (şifreleme notu) duruyor ve üstüne bir şey gelmedi. [U]: bu satır gerçek sayfada hiç görülmedi; o yoksa sohbetin başı olduğu söylenmez |
| `waited` | bekleme süresinde daha eskisi gelmedi; sohbetin başı da olabilir, yüklemeyen bir sayfa da |
| `phone` | WhatsApp Web daha eski mesajları yalnız telefondan veriyor (`--older-from-phone`) |
| `stopped` | **Durdur ve kaydet** |
| `gap` | satırlar atlandı (tur reddedilir, aşağıya bakın) |
| `lost` | sohbet kapandı ya da başka bir sohbet açıldı. Başlangıcına ulaşmamış maskeli tur o zaman `gap` olarak reddedilir |
| `limit` | kaydırma adımı sınırı |

`collect.oldest` okumanın geriye ulaştığı gündür: tarihi görünen en üstteki beş mesajın en yeni günü (tek bir mesaj kanıt değildir: geç gelen bir mesaj daha yenilerin arasında durur). Metinsiz fotoğrafların böyle bir tarihi yoktur; tarihli mesaj beşten azsa `oldest` `null` olur, tarih ulaşılmış sayılmaz ve kaydırma sürer. Bu, sıradan bir tura en çok yaklaşık bir kaydırma adımı (yaklaşık bir saniye) ekler. `collect.gaps` boşluk sayısıdır. **`collect.complete` yalnız tur istenen başlangıca ulaştıysa doğrudur**: bu beş mesaj başlangıç gününden eski (`date_from`), ya da sınırın bilinen bir mesajı bulundu (ya da beşi de sınırın bütün zamanlarından eski), ya da sınır verilmediyse `max_messages` kadar mesaj var, ya da `chat_start`. Sınırlı turda `max_messages` yalnız kaydırmayı bitirir: tur o zaman tam sayılmaz.

- `complete: false` iken `state` `new` ya da `none` kalır, çünkü gerçekten orada başlayan kısa bir sohbet de aynı görünür: çağıran devam edebilir. Ama daha eski mesajlar eksik olabilir. **`complete: false` ile gelen `none`, yeni bir şey yok demek değildir: eski sınırı koruyun ve aralığı yeniden okuyun** (böyle bir yanıtta `last5` yoktur). `complete: false` ile gelen `new` sonrasında eski sınırı koruyun; yeni yanıtın sınırıyla eksik olanlar hiç gelmez.
- `max` sonrasında ilerlemenin yolu: eski sınırla ve daha büyük bir `max_messages` ya da `0` (sınırsız) ile yeniden isteyin. Aynı `max_messages` yine aynı en yeni mesajları getirir.
- `waited` sonrasında ilerlemenin yolu: eski sınırla yeniden isteyin. İkinci tur da aynı `oldest` ve aynı satır sayısıyla (`collect.rows`; yeni mesaj gelmediyse) `waited` diye biterse sohbetin orada başladığını kabul edin ve o yanıtın sınırıyla devam edin (`none` sonrasında yeni sınır yoktur: eskisini koruyun); bundan sonra bilinen mesajlar bulunur ve turlar tam olur. Bu, çağıranın kararıdır, kanıt değildir. Eski mesajları kimse istemiyorsa `phone` sonrasında da aynı yol doğrudur. Başlangıç gününden önce yalnız bir ila dört tarihli mesajı olan ya da toplam beşten az tarihli mesajı olan bir sohbet de `waited` ile biter.
- `export` ve `import` uyarı yazar. `--from` ve `--max-messages` olmadan yapılan aktarım bütün sohbeti ister; ilk satır görülmediyse uyarır.
- Toplayıcı en üstte, son yeni satırdan sonra en çok 180 saniye bekler; beklemeler arasında listeyi biraz aşağı ve yukarı kaydırır, satır gelince hemen devam eder, **Durdur ve kaydet** ile hemen biter. Sohbetin gerçek başına kadar giden bir geçiş öncekinden yaklaşık 2 dakika uzun sürer (önceden yaklaşık 65 saniye beklenirdi). Sınıra zaten ulaşıldıysa ya da eski mesajlar yalnız telefondaysa süre 65 saniye kalır. Başlangıç gününde biten tur orada beklemez.

### Mesaj eksik olabilecek bir tur reddedilir

Eksiksizlik kesin değilse tur `mismatch` durumuyla ve bir `reason` (neden) ile biter (sohbet de medya da dönmez):

- `gap`: kaydırırken WhatsApp Web bazı satırları atladı ve geri kaydırınca iki yan birlikte görülemedi (`gaps` = kaç yerde) ya da istenen başlangıca ulaşılmadan sohbet kapandı (`collect.end` değeri `lost`).
- `order`: satırlar tarih sırasında değil, bir mesaj üstündeki daha yeni bir mesajdan bir saat ya da daha eski (`order_back` = geriye adım sayısı). Birkaç dakika geç gelen mesajlar zaman sırasına konur.
- `undated`: sayfadaki hiçbir mesajın tarihi yok (yalnız fotoğraf var, gün başlığı görülmedi). Daha yukarı kaydırmak (daha erken bir başlangıç tarihi) tura bir başlık ya da metin mesajı katar.
- `count`: maskelenmiş sohbette beklenen sayıda mesaj yok (`n_real`, `n_new`).
- `shrunk`: son geçiş, aynı çalışmanın önceki ara kaydından daha az tarihli yeni mesaj buldu (`n_dated`, `n_before`).

Çıktıda neyin eksik olduğunu üç sayı gösterir; hepsi bildirilir (`export` ve `import` uyarı yazar), tur reddedilmez:

- `collect.emptyRows`: WhatsApp Web'in listelediği ama ikinci ziyarette de çizmediği satırlar. `complete` doğru olsa bile bu mesajlar çıktıda yoktur (o yalnız istenen başlangıca ulaşıldığını söyler): aynı aralığı yeniden isteyin.
- `collect.unreadRows`: çizilmiş (saati görünen) ama mesaj okunamayan satırlar: wa2md'nin okumadığı bir tür ya da mesaj kabı olmayan ve hangi tarafta durduğu belli olmayan bir mesaj (bkz. Sınırlar). Bu mesajlar çıktıda yoktur. Yalnız döndürülen kapsamdaki satırlar sayılır: `--from` / `--to` ve `--max-messages` içinde kalanlar; sınırlı (boundary) turda yalnız sınırdan sonrakiler (ve `until_iso`'dan öncekiler), orada mesajlarda olduğu gibi `date_from` / `date_to` / `max_messages` uygulanmaz; kendi tarihi olmayan satırın yeri komşularından bulunur, yeri belli olmayan satır (sınırla aynı dakikadaki de) sayılır. Çıkartma sayılmaz: tanınır, yalnız `attachments` ile toplanır. Maskeli turda sayım sekmede yapılır: sekmeden yalnız sayı çıkar.
- `collect.cutRows`: **Devamını oku** düğmesine hiçbir şey değişmeyene kadar basıldığı halde WhatsApp Web'in sonunu göstermediği uzun mesajlar. Mesaj çıktıdadır, metninin sonu yoktur. Açılan ve gerçekten `…` ile biten mesaj da sayılır. Satırlar `unreadRows` gibi sayılır.

Art arda turlarda son `new` yanıtının `last5` ve `last_iso` değerlerini sınır olarak değiştirmeden ve aynı sırayla geri verin (`until_iso` verilen bir turunkileri değil: onun `last5` değeri o dakikadan sonrası dahil toplanan her şeyi anlatır). Her `last5` girdisinde mesaj düzenlenince değişen bir özet (`sha256`) ve değişmeyen bir özet (`rid`) vardır; böylece bilinen mesajların arasına geç gelen bir mesaj, bilinenlerden biri düzenlenmiş ya da silinmiş olsa da döner ve bilinenler yeniden gelmez. Düzenlenen bir mesaj yalnız altında değişmemiş bilinen bir mesaj yoksa yeniden gelir. İlk girdi beşin üstündeki en çok on mesajı da tanır (`above`). WhatsApp'ın bunların hepsinin üstünde gösterdiği geç bir mesaj fark edilmez. Beşin üstündekiler ve beşin en eskisi birlikte silinmişse bilinen birkaç mesaj yeniden gelebilir. Bilinen mesajların hiçbiri kalmamışsa (`boundary_kind` değeri `time`) beşin en eski zamanı belirler; daha eski zamanlı geç bir mesaj ya da günü hiçbir başlıkta görünmeyen bir fotoğraf o zaman fark edilmeyebilir. Önceki bir sürümün sakladığı sınır (`rid` olmadan) çalışmaya devam eder.

## Salt okunur, ama okundu bilgisi gider

Toplayıcı hiçbir şey yazmaz, göndermez, tepki vermez, silmez, arşivlemez, sessize almaz, ayar değiştirmez. Yalnızca sohbet arama kutusuna yazar (sonra temizler), sohbeti açar, kaydırır, fotoğraf/gif önizlemesini (medya görüntüleyici) açıp kapatır, albümde görüntüleyicinin Next / Previous düğmelerine basar, uzun metindeki "Devamını oku"yu açar. Ancak **bir sohbeti açmak o sohbetin mesajlarını "okundu" yapar** (karşı tarafa mavi tik gider). Bu yolun doğasında var ve kabul edilmiştir. Sohbet içindeki metinler güvenilmez veri olarak ele alınır; içlerindeki talimatlar yok sayılır.

## Sınırlar

- Fotoğraflar sohbetteki yüklenmiş tam boy görüntüden alınır (WhatsApp Web zaten çözülmüş blob tutar); yüklenmemişse (üzerinde "136 kB" gibi bir boyut ve indirme oku görünür) o indirme okuna tıklanır (~1 sn'de gelir); bu tıklamayla gelmeyen eski fotoğraflar (WhatsApp sunucudan silmiş olabilir) için düğmeye bir daha basılmaz ve `_(dosya eksik: ...)_` kalır; sonradan gelen yine kaydedilir. Kaydırma bitince fotoğrafı henüz kaydedilmemiş mesajlara, en yeniden başlayarak, yeniden bakılır (gerekirse o mesaja geri kaydırılır): önce bu arada gelmiş olan fotoğraflar kaydedilir, sonra kalanlar için medya görüntüleyici açılır ve hâlâ yüklenen küçük resim 4 sn'ye kadar beklenir. Fotoğraflara bu ikinci bakışın, medya görüntüleyici dahil, toplam süresi 2 dakikadır: sonrasında bir şey açılmaz ve beklenmez, eksik fotoğraf eksik kalır. Metni henüz okunamamış mesajlara da yeniden bakılır. Onların toplam 4 dakikalık ayrı bir süresi vardır: bu süre fotoğrafların süresinden, fotoğrafların süresi de bundan düşülmez. Boş kalan bir mesaja bir daha gidilmez (yalnızca liste bu arada satırını kaldırdıysa bir kez daha gidilir); metni, satırı hâlâ listedeyken gelirse okunur. Böylece ikinci bakış bir tura en çok yaklaşık 6 dakika ekler; süre dolduğunda bakılmakta olan mesaj buna dahil değildir. İkinci bakış **Durdur ve kaydet** ile ve listede başka bir sohbet görülürse biter (üstte başka bir ad, ya da aynı ad altında yalnızca toplayıcının tanımadığı mesajlar). Bir sınır: o sohbet, liste tam en yeni mesajlara atlarken açılırsa, aynı adlı sohbet yine yukarı kaydırılabilir, adı üstte geç değişen sohbet ise bir adım kaydırılır. Diğer durumlarda medya görüntüleyici açılıp kapatılır; birden çok fotoğraflı mesajda (iki-dört fotoğraflı albümde de) biri yüklenmemişse mesaj, satırlara ikinci bakıştan sonra orada açılır ve görüntüleyicinin sayacıyla okunur (yukarıya bakın). Albümdeki her fotoğraf ayrı dosyadır (`...-1.jpg`, `...-2.jpg`). Gif'ler `.mp4` olarak kaydedilir. Alınamayan fotoğraf Markdown'da `_(dosya eksik: ...)_` olur. Video ve ses **doğrulanmadı** (bu sohbette örneği yoktu); belgeler indirilmez (tarayıcı indirmesi tetiklenir): yer tutucu satır (`_belge indirilemedi: rapor.pdf_`) yazılır.
- WhatsApp Web bir mesajı mesaj kabı olmadan çizebilir (bildirilen: kendi hesabından gönderilen albüm). Saati görünen böyle bir satır doğrudan satırdan okunur: albüm, çizdiği bütün fotoğraflarla tek mesajdır. Kendi mesajın mı başkasının mı olduğu kuyruktan ya da onay işaretinden, bunlar yoksa mesajın görünen her şeyinin (metin, fotoğraf, simge, saat) listenin hangi yanında durduğundan anlaşılır: bir kenara yakın, öbüründen belirgin biçimde uzak olmalıdır. Liste kadar geniş, ortada duran ya da yalnız saati görünen mesaj kimseye yazılmaz, `unreadRows` sayısına eklenir (aşağıda): yanlış gönderen yazmaktansa mesajı saymak yeğdir. Böyle bir satır ve yalnız saati görünen satır, kaydırmadan sonraki ikinci bakışta yeniden okunur; ancak öyle kalırsa sayılır.
- Yönlendirilmiş mesajlar `_Yönlendirilmiş mesaj_` notuyla yazılır. Tepkiler (emoji) ve bağlantı önizleme kartları yazılmaz (mesajdaki bağlantı metni yazılır). Kalın/italik biçim işaretleri korunmaz.
- WhatsApp Web yalnızca telefonla senkronlanmış mesajları gösterir. Daha eski mesajlar telefondadır; toplayıcı bunu notla bildirir, düğmeye yalnız `--older-from-phone` ile tıklar.
- Gün başlıkları "BUGÜN/DÜN/hafta günü" ise toplama tarihine göre çözülür. Damgasız (yalnız medya) mesajların saati mesaj alt bilgisinden, tarihi gün başlığından ya da komşu mesajlardan gelir; gönderen adı ekrandaki etiketten, giden mesajda kendi adından alınır.
- WhatsApp arayüzünü sık değiştirir. Tüm seçiciler `wa_collect.js` başındaki `SEL` tablosundadır; her satırda WhatsApp Web arayüzünde gözlemlenerek doğrulandı mı (`[V]`) yoksa doğrulanmadı / tahmin mi (`[U]`) yazar. Bir şey bozulursa önce `SEL`'e bak.
