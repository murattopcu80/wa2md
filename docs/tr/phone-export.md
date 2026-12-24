[README](../../README.tr.md) | [English](../phone-export.md) | **Türkçe**

# 2. Telefondan dışa aktarma (alternatif)

1. WhatsApp'ta sohbeti aç.
2. Android: sağ üst **⋮** → **Diğer** → **Sohbeti dışa aktar**. iOS: üstteki kişi/grup adına dokun → **Sohbeti Dışa Aktar**.
3. **Medyayı dahil et** seçeneğini seç.
4. Çıkan zip dosyasını bilgisayara aktar (e-posta, Drive, kablo vb.).

Not: WhatsApp dışa aktarmayı sınırlar. Medyalı yaklaşık 10.000, medyasız yaklaşık 40.000 son mesaj aktarılır. Daha eski mesajlar dosyada olmaz.

```
python wa2md.py <girdi> [<girdi>...] --out <klasör> [--only "ad1,ad2"] [--sohbet-dosyasi DOSYA] [--from YYYY-MM-DD] [--to YYYY-MM-DD] [--name AD]
               [--medya-yok] [--belgeleri-kopyala] [--ek-adlar "Ad Soyad,Ad2" | --ek-adlar @adlar.txt]
               [--inceleme-dizini KLASÖR] [--sozluksuz] [--no-anonim] [--lang tr|en]
```

Girdi: zip dosyası, açılmış klasör, birden çok zip içeren klasör, WhatsApp Web'in kendi **Sohbeti dışa aktar** zip'i ya da WhatsApp-Chat-Exporter JSON'u (ikisi de aşağıda). Sadece Python 3 gerekir (ek paket yok).

```
python wa2md.py "C:\Users\kullanici\Downloads\WhatsApp Chat with Ali Veli.zip" --out C:\Users\kullanici\wa-out
python wa2md.py C:\Users\kullanici\exports --out C:\Users\kullanici\wa-out --only "ali,veli" --from 2026-01-01 --to 2026-11-14
```

Girdi dosyalarına dokunulmaz; tekrar çalıştırınca sadece kendi `.md` dosyası yazılır, aynı boyuttaki medya atlanır.

## Dışa aktarımdan ne okunur

- **Birden çok `.txt`:** sohbet, mesaj satırı en çok olan dosyadır (eşitse büyüğü). Sohbetin ek olarak gönderdiği `.txt` sohbet sayılmaz; her ek gibi işlenir. Konsol hangi dosyanın okunduğunu, hangilerinin atlandığını yazar (anonim modda yalnız satır sayısı ve boyut). `--sohbet-dosyasi AD` dosyayı elle seçer.
- **Tek zip ya da klasörün içinde, ayrı klasörlerde birden çok sohbet:** içinde sohbet dosyası olan her klasör kendi ekleriyle ayrı bir sohbet olarak dönüştürülür. `--sohbet-dosyasi "Klasör/_chat.txt"` yalnız birini okur. Aynı klasörde yan yana duran sohbet dosyaları ayrılmaz (eklerin hangisine ait olduğu bilinemez, biri gönderilmiş bir dosya olabilir): yukarıdaki kural geçerlidir. Girdideki ne okunan ne de ek olan bir `.txt` (örneğin tarih biçimi bilinmeyen) konsolda adıyla yazılır (anonim modda sayısı).
- **Aynı adlı iki sohbet** bir çalıştırmada iki klasöre yazılır: `Ad`, `Ad (2)`. Yeni bir çalıştırma yine aynı klasörlere yazar.
- **Dosya başına tek satır biçimi:** dışa aktarım bütün mesaj satırlarını aynı biçimde yazar; bu yüzden ilk mesaj satırı belirler: Android (`tarih, saat - `) ya da iOS (`[tarih, saat] `), ayırıcılar, yılın yeri ve basamak sayısı, saniye, ÖÖ/ÖS (AM/PM) ve virgül. Başka biçimdeki bir satır (örneğin başka sohbetten yapıştırılmış) içinde durduğu mesajın parçası kalır; içindeki maskeleme azalmaz. Konsol bu satırların sayısını yazar. Bu satırlar dosyanın biçimindeki satırlardan çoksa iki sayıyla birlikte **SOHBET DOĞRU OKUNMADI** yazar: o zaman ilk mesaj satırı büyük olasılıkla dışa aktarımın kendisine ait değil, not ya da yapıştırılmış bir satırdır (ya da dosyaya daha uzun ikinci bir dışa aktarım yapıştırılmıştır). Gönderenli hiç mesaj çıkmazsa bu bir hatadır: o sohbet için bir şey yazılmaz; çalıştırmada başka sohbet dönüştürülmediyse çıkış kodu 1 olur.
- **Saatten önce ÖÖ/ÖS:** `9:05 PM` de `ÖS 1:05` de okunur (ÖÖ 12:05 = 00:05, ÖS 1:05 = 13:05). İkincisi [CLDR](https://github.com/unicode-org/cldr-json/blob/7d2b9cb11cec08f4d333ad73209deb3df0711c3b/cldr-json/cldr-dates-full/main/tr/ca-gregorian.json#L378)'deki Türkçe 12 saatlik kalıptır (`"hm": "a h:mm"`). **Doğrulanmadı:** böyle yazılmış gerçek bir dışa aktarım görmedik. ÖÖ/ÖS'si başta olup dosyanın biçiminde olmayan yapıştırılmış bir satır düz metin kalır.
- **Gün ve ay:** 12'den büyük sayı yalnız gün olabilir. Bu tarihler iki yönde sayılır, çok olan kazanır (çelişki ve mesajların zaman sırasına ters düşen sonuç konsola yazılır). Eşitlikte ya da 12'den büyük sayı yokken mesajların zamanda ileri gittiği sıra alınır (bu da yazılır); o da bir şey söylemezse: saatten sonra ÖÖ/ÖS (AM/PM) varsa ay/gün, yoksa gün/ay. `.`, `/` ya da `-` ile ayrılmış ve yıl başta (yıl, ay, gün) tarihler okunur.
- **Aynı biçimde yapıştırılmış satırlar:** dosyanın kendi biçimiyle birebir aynı biçimde yapıştırılmış bir satır mesajdan ayırt edilemez, bu yüzden mesaj olarak okunur. Bir mesaj kendinden öncekinden 30 günden daha eskiyse konsol bunun kaç kez olduğunu ve ilk böyle tarihi yazar: sohbeti orada denetle. Daha küçük geri adımlar uyarı vermez: saat değişikliği zamanı saatler kadar kaydırır, WhatsApp da teslim edemediği mesajı [en çok 30 gün](https://www.whatsapp.com/legal/privacy-policy) saklar. Bu yüzden kendinden önceki mesajdan 30 günden az eski bir yapıştırılmış satır fark edilmez.
- **Geçersiz tarih atılmaz:** tarihi olmayan bir güne denk gelen kayıt ayrı mesaj sayılmaz; metni önceki mesajın içinde durur (yoksa en üstte). Konsol sayısını yazar. Bu bir uyarıdır, çıkış kodu 0 kalır; hiçbir kaydın tarihi geçerli değilse bir şey yazılmaz ve çıkış kodu 1 olur. İlk mesajdan önceki satırlar da aynı biçimde en üstte durur.
- **iOS grupları:** sistem satırlarında gönderen yerinde grup adı yazar. Dosya adı bu adı söylemiyorsa satırlardan bulunur; böylece bu satırlar yine sistem satırı olarak yazılır ve grup katılımcı sayılmaz.

**Sonda** her sohbet için bir özet satırı yazılır: mesaj sayısı (sistem satırları sayılmaz), yazılan ilk ve son tarih. Bunları telefondaki sohbetle karşılaştır.

## WhatsApp Web / Masaüstü zip'i ("Sohbeti dışa aktar")

[whatsapp-web.md](whatsapp-web.md) sayfasındaki toplayıcı değil, WhatsApp Web'in kendi dışa aktarması ([WhatsApp yardım](https://faq.whatsapp.com/1180414079177245/?cms_platform=web)): sohbetin adını taşıyan, içinde `chat.txt` ve `chat.md` olan medyasız bir zip. Telefon dışa aktarımı gibi `wa2md.py`'ye verilir; `chat.txt` okunur.

- Dosya adı sohbeti söylemediği için sohbet adı zip'ten (ya da klasörden) alınır.
- Gönderen yerinde `- ` olan satırlar sistem satırıdır. `You` dışa aktaran kişidir; anonim modda metinlerdeki "you" sözcüğü yerinde kalır. İki nokta içeren bir sistem satırında WhatsApp'ın kendi sözcükleri dışındaki her sözcük ad sayılır ve mesajlarda da maskelenir.
- Bu kurallar yalnız ilk mesaj satırı böyle bir sistem satırıysa ya da daha aşağıda bir tane varsa ve yön işareti taşımayan metnin yanında `chat.md` duruyorsa uygulanır. Yoksa dosya telefon dışa aktarımı gibi okunur; o yol daha çok maskeler.
- **Doğrulanmadı:** bu dışa aktarımın gerçek bir dosyasını görmedik. Biçim, gerçek dosya okuyan başkalarının anlattığından alındı ([kaynak](https://github.com/AxiomLC/relate-comms-graph/blob/80ac197f325827d66464a4a9dd6737ce66c54fce/relate_comms/adapters/whatsapp.py)). Türkçe (ya da başka dildeki) WhatsApp Web'in `You` ve öteki sabit sözcükler yerine ne yazdığı bilinmiyor; orada kendi adın herhangi bir ad gibi işlenir. Mesaj sayısını sohbetle karşılaştır.

## WhatsApp-Chat-Exporter JSON'u

[WhatsApp-Chat-Exporter](https://github.com/KnugiHK/WhatsApp-Chat-Exporter), telefonun ya da yedeğin WhatsApp veritabanını okuyan ayrı bir programdır. wa2md onun `--json` ile yazdığı dosyayı dönüştürür (tek dosya ya da sohbet başına bir dosya):

```
python wa2md.py result.json --out <klasör>
```

- Girdi: `.json` dosyası ya da onu içeren klasör veya zip. Klasörde ve zip'te içeriğinden tanınır; başka `.json` dosyaları orada yok sayılır. Yanında bir sohbet `.txt`'si varsa `.txt` okunur ve konsol bunu yazar. Daha alttaki sohbetler (başka bir JSON, bir klasördeki sohbet `.txt`'si) dönüştürülmez, ama konsol adlarını yazar (anonim modda sayısını). Medya, JSON'un yanında exporter'ın klasör düzeninde duruyorsa kopyalanır; o klasörün dışından hiçbir şey alınmaz.
- Mesajı olan her sohbet dönüştürülür; `--only` seçer. Mesajı olmayan sohbetler (adres defteri) atlanır ve sayılır; adları bir metinde geçerse `--ek-adlar` ile verilmiş gibi maskelenir: yalnız ilk ad da, her yazılışıyla. Bu yüzden aynı zamanda sözcük olan kısa bir kişi adı ("Al") o sözcüğü de maskeler.
- Bozuk alanlar ve mesajlar dışarıda bırakılır ve sayılır; gerisi dönüştürülür.
- Okunmayan türdeki mesajlar çıktıda "unsupported message" olarak durur; konsol sayısını yazar. `--telegram` biçimi okunmaz.
- Kendi mesajlarının göndereni `Me` olur. Saatler exporter'ın yazdığı saatlerdir. Anonim modda paylaşılan konumun koordinatları yazılmaz.
- **Doğrulanmadı:** exporter'ın kaynak koduna göre yazıldı ve uydurma JSON ile sınandı, gerçek bir telefonun dışa aktarımıyla değil.
