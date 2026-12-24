[README](../../README.tr.md) | [English](../options.md) | **Türkçe**

# Seçenek adları ve konsol dili

Her seçeneğin İngilizce birincil adı vardır. Eski Türkçe adlar **takma ad olarak** kabul edilir: aynı hedef, aynı varsayılan, aynı davranış (var olan komutlar çalışmaya devam eder). Bu README'de Türkçe adlar kullanılır; ikisi de geçerlidir.

| İngilizce (birincil) | Türkçe takma ad | Açıklama | Hangi komut |
|---|---|---|---|
| `--no-media` | `--medya-yok` | medyayı çıktıya koyma | `wa2md.py`; `wa_web.py snippet/import/export` |
| `--chat-file` | `--sohbet-dosyasi` | girdide birden çok `.txt` varsa okunacak sohbet dosyası, `Klasör/_chat.txt` biçiminde de olur ([yoksa hangisi okunur](phone-export.md)) | `wa2md.py` |
| `--copy-documents` | `--belgeleri-kopyala` | anonim modda görüntü/video/ses dışındaki ekleri de kopyala | `wa2md.py` |
| `--extra-names` | `--ek-adlar` | yedek ad listesi (`"Ad Soyad,Takma"` ya da `@dosya`); `company:AD` işletme ya da marka adı demektir ([aşağıda](#i̇şletme-ve-marka-adları)) | `wa2md.py`; `wa_web.py import/export` |
| `--review-dir` | `--inceleme-dizini` | şüpheli kalan sözcükler dosyasının klasörü | `wa2md.py`; `wa_web.py import/export` |
| `--no-dictionary` | `--sozluksuz` | ad sözlüğü/yer listesi eksikken de çalış | `wa2md.py`; `wa_web.py import/export` |
| `--anonymize` / `--no-anonymize` | `--anonim` / `--no-anonim` | anonimleştirme (varsayılan AÇIK) | `wa2md.py`; `wa_web.py import/export` |
| `--lang en\|tr` | (yeni) | yardım, konsol iletileri ve çıktı etiketlerinin dili | her ikisi (alt komutlardan sonra da verilebilir) |
| `--packs auto\|en\|tr\|en,tr` | (yeni) | sohbet metninde ad aramak için dil paketleri (varsayılan `auto`) | her ikisi |

Zaten İngilizce olanlar değişmedi: `--out`, `--only`, `--from`, `--to`, `--name`, `--chats`, `--max-messages`, `--older-from-phone`, `--user-data-dir`.

## İşletme ve marka adları

`--ek-adlar` girdisi `company:` imiyle başlamıyorsa bir kişi adıdır; im her dilde aynı sözcüktür: `--ek-adlar "company:Vexlund Lojistik,Ad Soyad"`. `@dosya` içinde im kendi satırında yazılır. Böyle bir ad kişi numarası yerine firma etiketini alır (`[firma]`, İngilizce `[company]`) ve kişiler arasında listelenmez.

- Adın tamamı büyük/küçük harf fark etmeden, ardındaki Türkçe eklerle ve bitişik yazılmış haliyle de (`VexlundLojistik`, `vexlund.lojistik`) maskelenir.
- Ad, kişi girdisinin kurallarıyla aranır: aynı girdi imsiz yazıldığında ne maskeleniyorsa imli yazıldığında da maskelenir (adın bir sözcüğü, `&` ya da `-` ile birleşmiş sözcükler, kişi kurallarının adla birlikte aldığı soyadı); yalnız etiket firma etiketidir. Ad, sözcüklerindeki işaretler olmadan da bulunur (`Vex-lund` için `Vexlund`).
- Tek istisna vardır: içinde yalnız aracın listelerindeki sektör, hukuki biçim ve gündelik sözcükler yazıldığı gibi bulunan, tek başına duran ve adın tamamı olmayan yer okunur kalır: `Lojistik`, `Ltd`, `Uluslararası Lojistik`, `A.Ş.` kalır, `Vexlund` kalmaz. Bu listelerin hiçbirinde olmayan genel bir sözcük de, içinde işaret olan bir sözcük de (`Vex-lund`, `V&X`) maskelenir. Noktalı baş harfler, harfleri hangi sözcüğü oluşturursa oluştursun addır (`D.R.`, `B.İ.Z.`); noktalı yazılışlardan yalnız hukuki biçim (`A.Ş.`) ve aralarında nokta olan listedeki sözcükler (`Ltd.Şti.`) böyle sözcük sayılır. "Tek başına" şu demektir: sözcüğü daha uzun bir şeye bağlayan işaret yoktur. Ardından ek gelebilir (`Lojistikten`, `Lojistik'ten`); ama bir bağlantının ana makinesinde (`company:Vexlund Kargo` için `www.kargo.com/x`) ya da `&`, `-`, `_`, `/` yanında sözcük kişi girdisindeki gibi maskelenir (`www.[firma].com/[yol]`).
- Bir gönderenin, bir sistem satırındaki kişinin ya da imsiz bir girdinin adı veya ad parçası o kişinin etiketiyle kalır. Aracın yalnız mesaj metninde bulduğu ve işletmeyle ayırt edici bir sözcüğü ortak olan kişi, o sözcükte firma etiketiyle görünür.
- Bilinmeyen bir im (`:` öncesindeki başka herhangi bir tek sözcük) ve adı olmayan im, çalışmayı argüman hatasıyla durdurur.

**Konsol dili:** yardım metni, konsol ve hata iletileri (ve inceleme dosyasının başlığı) varsayılan olarak İngilizcedir. Türkçe için `--lang tr` ya da ortam değişkeni `WA2MD_LANG=tr` (öncelik: `--lang`, sonra `WA2MD_LANG`, sonra İngilizce; bilinmeyen `WA2MD_LANG` değeri yok sayılır). Tarayıcı konsolundaki `[wa]` satırları ve yeşil kutu da aynı dili kullanır (dil `snippet` ile koda gömülür). Python'un kendi `argparse` metinleri (`usage:`, `error:`) çevrilmez. Aynı anahtar çıktıdaki etiketleri de seçer (bkz. [Dil desteği](language-support.md)). Aşağıdaki bölümlerde alıntılanan konsol çıktıları `--lang tr` ile görülen Türkçe iletilerdir.
