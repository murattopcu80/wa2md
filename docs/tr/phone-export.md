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

Girdi: zip dosyası, açılmış klasör veya birden çok zip içeren klasör. Sadece Python 3 gerekir (ek paket yok).

```
python wa2md.py "C:\Users\kullanici\Downloads\WhatsApp Chat with Ali Veli.zip" --out C:\Users\kullanici\wa-out
python wa2md.py C:\Users\kullanici\exports --out C:\Users\kullanici\wa-out --only "ali,veli" --from 2026-01-01 --to 2026-11-14
```

Girdi dosyalarına dokunulmaz; tekrar çalıştırınca sadece kendi `.md` dosyası yazılır, aynı boyuttaki medya atlanır.

## Dışa aktarımdan ne okunur

- **Birden çok `.txt`:** sohbet, mesaj satırı en çok olan dosyadır (eşitse büyüğü). Sohbetin ek olarak gönderdiği `.txt` sohbet sayılmaz; her ek gibi işlenir. Konsol hangi dosyanın okunduğunu, hangilerinin atlandığını yazar (anonim modda yalnız satır sayısı ve boyut). `--sohbet-dosyasi AD` dosyayı elle seçer.
- **Dosya başına tek satır biçimi:** dışa aktarım bütün mesaj satırlarını aynı biçimde yazar; bu yüzden ilk mesaj satırı belirler: Android (`tarih, saat - `) ya da iOS (`[tarih, saat] `), ayırıcılar, yılın yeri ve basamak sayısı, saniye, ÖÖ/ÖS (AM/PM) ve virgül. Başka biçimdeki bir satır (örneğin başka sohbetten yapıştırılmış) içinde durduğu mesajın parçası kalır; içindeki maskeleme azalmaz. Konsol bu satırların sayısını yazar. Tek dosyaya yapıştırılmış iki dışa aktarım bu yüzden iki sohbet sayılmaz: sayı yüksekse ikincisi mesaj olarak okunmamıştır; onu ayrı dönüştür.
- **Gün ve ay:** 12'den büyük sayı yalnız gün olabilir. Bu tarihler iki yönde sayılır, çok olan kazanır (çelişki ve mesajların zaman sırasına ters düşen sonuç konsola yazılır). Eşitlikte ya da 12'den büyük sayı yokken mesajların zamanda ileri gittiği sıra alınır (bu da yazılır); o da bir şey söylemezse: ÖÖ/ÖS (AM/PM) varsa ay/gün, yoksa gün/ay. `.`, `/` ya da `-` ile ayrılmış ve yıl başta (yıl, ay, gün) tarihler okunur.
- **Geçersiz tarih atılmaz:** tarihi olmayan bir güne denk gelen kayıt ayrı mesaj sayılmaz; metni önceki mesajın içinde durur (yoksa en üstte). Konsol sayısını yazar. Bu bir uyarıdır, çıkış kodu 0 kalır; hiçbir kaydın tarihi geçerli değilse bir şey yazılmaz ve çıkış kodu 1 olur. İlk mesajdan önceki satırlar da aynı biçimde en üstte durur.
- **iOS grupları:** sistem satırlarında gönderen yerinde grup adı yazar. Dosya adı bu adı söylemiyorsa satırlardan bulunur; böylece bu satırlar yine sistem satırı olarak yazılır ve grup katılımcı sayılmaz.
