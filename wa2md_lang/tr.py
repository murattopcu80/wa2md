"""Turkish language pack: the word lists, patterns and output labels of wa2md's Turkish behaviour.

Moved verbatim from wa2md.py / wa_web.py (issue #2): the lists keep the English words they already contained, so
the output under this pack is byte-identical to the engine before the move. Field meanings: wa2md_lang.LanguagePack.
"""
from wa2md_lang import NEVER, Labels, LanguagePack


def _national_phones(b):
    """Turkish national phone shapes (alternatives of the engine's phone pattern, in this order). b: building blocks
    of the engine (dl, DG, DG0, GS, GS0, GS_T, SEP, DATE_AHEAD, GLUED)."""
    _dl, _DG, _DG0, _GS, _GS0, _GS_T, _SEP = b.dl, b.DG, b.DG0, b.GS, b.GS0, b.GS_T, b.SEP
    _DATE_AHEAD, _GLUED = b.DATE_AHEAD, b.GLUED
    _TRUNK = rf"\(?(?:(?:(?:\+|{_dl(0)}{{2}}){_GS_T}?)?{_dl(9)}{_dl(0)}{_GS_T}?(?:{_dl(0)}{_GS_T}?)?|(?:{_dl(0)}{_GS_T}?){{1,2}})"
    # Telefon: (1) onekli (0/90/+90) TR numarasi, gruplama ve ayractan bagimsiz, BUTUN rakam dizisi: cep 9-10 ulusal hane
    # (4-2-4 gibi bir hanesi eksik yazim dahil), sabit hat 10; dizi orada biter (ardinda ayrac + rakam yok). (2) sabit
    # kaliplar (dizi bitmese de: '0500 000 00 00 2 araç'). (4) sozcuge yapisik oneksiz cep (yalniz iletisim sozcugunden
    # sonra), (5) parantezli alan kodu. The engine adds the universal '00 <country>' and '+<8-15 digits>' alternatives
    # and the common bounds; the first characters of those never overlap these, so the order between them is free.
    return [
        rf"(?=[(+]|{_dl(0, 5, 9)})(?<!\d[.,]){_DATE_AHEAD}(?:\(?{_dl(0)}?{_dl(5)}{_DG}{{2}}\)?{_GS})?{_TRUNK}\(?"
        rf"(?:{_dl(5)}(?:{_GS}?{_DG}){{8,9}}|{_dl(2, 3, 4, 8)}(?:{_GS}?{_DG}){{9}})(?!{_GS0}?{_DG0})",   # 8: 0850/0800
        rf"(?=[(+]|{_dl(0, 9)})(?<!\d[.,]){_TRUNK}\(?{_dl(2, 3, 4, 5, 8)}{_DG}{{2}}\)?{_SEP}?{_DG}{{3}}{_SEP}?{_DG}{{2}}{_SEP}?{_DG}{{2}}",
        rf"(?:(?<!\w){_GLUED})(?<!\d[.,\-]){_dl(5)}{_DG}{{2}}{_SEP}?{_DG}{{3}}{_SEP}?{_DG}{{2}}{_SEP}?{_DG}{{2}}",   # oneksiz TR cep
        rf"(?<!\w)(?<!\d[.,\-])\({_dl(2, 3, 4, 5)}{_DG}{{2}}\){_SEP}?{_DG}{{3}}{_SEP}?{_DG}{{2}}{_SEP}?{_DG}{{2}}",  # (322) 000 00 01
    ]


def _mobile_shape(b):
    """A Turkish mobile number with the trunk 0, never inside a word, a link or a decimal; no guard on what follows."""
    D, S = b.DG, b.SEP
    return (rf"(?<![\w/=&?#%@.\-$£€])(?<!\d[.,]){b.DATE_AHEAD}(?:\(0{b.dl(5)}{D}{{2}}\)|0{b.dl(5)}{D}{{2}})"
            rf"{S}?{D}{{3}}{S}?{D}{{2}}{S}?{D}{{2}}")


def _mobile_phones(b):
    """Turkish mobile numbers with the trunk 0 (0532 111 22 33, (0532) 111 22 33, 05321112233): the subset of
    _national_phones that every pack selection masks. Never followed by a further digit group (_mobile_rest reads those
    with a time or a count behind them)."""
    return [rf"{_mobile_shape(b)}(?!{b.SEP}?{b.DG0})"]


def _mobile_rest(b):
    """The same number where _mobile_phones refuses it (issue #59): with a time (15:00, 15.00) or a count of up to three
    digits and a word (5 kişi) behind it, or with digits behind it that another rule has masked by now. A `phone_rest`
    shape: read after every other rule. Both guards keep digits masked that are masked without this shape:
    * behind: any other digit group may be the end of a UK mobile, the other `phone_rest` shape, that starts inside this
      number ('0532 077 0090 0123');
    * in front: the leak check of the web round clears a whole run of digits, and a label in the middle would cut a
      short group off it ('123456 0532 111 22 33 15:00' would show 123456). No digits in front but a time and the
      number of a label (which is no digit of the chat). The line above counts as well (Anonymizer.set_beside)."""
    S, run = b.SEP, r"[\s().\-/]"          # run: what tab.rs (DIGIT_RUN) reads as one number with the digits around it
    own = [rf"(?<={w}{n})" for w in (r"Kişi[ \-]", r"Person[ \-]", "Sohbet-", "Chat-")
           for n in (r"\d ", r"\d\d ", r"\d\d\d ")]
    none = "".join(rf"(?<!\d{run * n})" for n in range(1, 6))
    head = rf"(?:{none}|(?<=[0-2]\d:[0-5]\d )|{'|'.join(own)})"
    time = rf"{S}[0-2]?\d(?::[0-5]\d(?!\d)|\.[0-5]\d(?!\d)(?!{run}*\d))"
    count = rf"{S}[1-9]\d{{0,2}}[ \u00a0][^\W\d_]+(?!\w|[ \u00a0]\d)"
    return [rf"{head}{_mobile_shape(b)}(?:(?!{S}?{b.DG0})|(?={time})|(?={count}))"]


LABELS = Labels(
    chat="Sohbet-{n}",
    chat_fallback="sohbet",
    person_word="Kişi",
    person_sep=" ",
    unknown_mark="?",
    masks={"phone": "[telefon]", "company": "[firma]", "path": "[yol]", "email": "[e-posta]", "user": "[kullanıcı]",
           "password": "[parola]", "code": "[kod]", "iban": "[iban]", "national_id": "[tckn]", "plate": "[plaka]",
           "location": "[konum]", "card": "[kart]"},
    cleared_name="[ad]", cleared_group="[başlık]", cleared_number="[no]", cleared_message="[gizlendi]",
    media="medya-{n}{ext}",
    participants="Katılımcılar",
    message_count="Mesaj sayısı",
    date_range="Tarih aralığı",
    media_omitted="_(medya dahil edilmemiş)_",
    file_missing="_(dosya eksik: {name})_",
    attachment_not_copied="_(ek kopyalanmadı: {name}, {kind})_",
    forwarded="Yönlendirilmiş mesaj",
    deleted="Bu mesaj silindi",
    download_failed="{kind} indirilemedi: {label}",
    own_name="Ben",
    web_kinds={"image": "fotoğraf", "gif": "gif", "video": "video", "audio": "ses", "document": "belge",
               "sticker": "çıkartma"},
    attachment="[{kind}: {ext}]",
    attachment_bare="[{kind}]",
    attachment_text="[{kind} metni]",
    kinds={"image": "görüntü", "video": "video", "audio": "ses", "contact": "kişi kartı", "pdf": "PDF",
           "office": "ofis belgesi", "archive": "arşiv", "other": "diğer"},
    manifest_file="ekler.md",
    manifest_head=("# Ekler", "",
                   "Her ekin durumu. **Kopyalanan her dosya elle kontrol edilmeli**: görüntü/video/ses içeriği (yüzler, "
                   "ekran görüntüleri, sesler, belgelerdeki adlar) anonimleştirilmez.", "",
                   "| Dosya | Tür | Durum |", "|---|---|---|"),
    status_copied="kopyalandı, elle kontrol gerekli",
    status_no_media="kopyalanmadı (--medya-yok)",
    status_missing="eksik (dışa aktarımda yok)",
    status_not_copied="kopyalanmadı (kişisel veri içerebilir; --belgeleri-kopyala)",
    review_suffix="-supheli-adlar.txt",
)


def _title_word_endings():
    """honorific_name_ending and honorific_name_verb of the pack: endings of a word as it is written, in lower case. Vowels and
    d/t follow the word as Turkish spells them (a word in -a, -ı takes a / ı, and so on), so 'maçı' has no form 'macide'."""
    V, C = "(?<=[aeıioöuü])", "(?<![aeıioöuü])"
    D = "(?:(?<=[fstkçşhp])t|(?<![fstkçşhp])d)"

    def rows(forms):
        out = []
        for before, A, I in (("aı", "a", "ı"), ("ou", "a", "u"), ("ei", "e", "i"), ("öü", "e", "ü")):
            # the last vowel before the ending, with up to two consonants after it; J: the vowel I after an A
            c = "[^aeıioöuü]"
            last = rf"(?:(?<=[{before}])|(?<=[{before}]{c})|(?<=[{before}]{c}{c}))"
            out.append(last + "(?:" + forms(A, I, "ı" if A == "a" else "i") + ")")
        return "|".join(out)

    def case(A, I):
        return rf"{I}n|{I}|{A}|l{A}|{D}{A}(?:n|k[iü])?"

    def noun(A, I, J):
        # Always: genitive, locative, ablative. The others look like the end of many names: only after four letters or more
        # and with the right buffer letter ('arabayı', 'yemeği').
        his = rf"n(?:{{0}}n|{{0}}|{A}|d{A}(?:n|k[iü])?)|yl{A}"
        return (rf"{C}{I}n|{V}n{I}n|{D}{A}(?:n|k[iü])?|(?<=.{{4}})(?:"
                rf"l{A}r(?:{J}(?:{his.format(J)})?|{J}[mn](?:{J}z)?(?:{case(A, J)})|{case(A, J)})?"        # 'çocukları', 'okullara'
                rf"|(?:{C}{I}|{V}s{I})(?:{his.format(I)})"                                 # his: 'kitabını', 'arabasına'
                rf"|(?:{C}{I}[mn]|(?:{C}{I}|{V})[mn]{I}z)(?:{case(A, I)})"                 # my, your: 'kitabımı', 'arabamızda'
                rf"|{V}[mn](?:l{A}|{D}{A}n?)"                                              # 'arabamla', 'kafanda'
                rf"|{V}s{I}|{C}(?:{case(A, I)})|{V}(?:n{I}n|y{I}|y{A}|yl{A}))"             # 'okula', 'anahtarla', 'kapıyı'
                rf"|(?<=.{{3}})(?:(?:{D}{I}|s{I}n|m{I}ş)(?:l{A}r)?|{D}{I}n|m{A}(?:d{J}n?|s{J}n|m{J}ş|d{J}l{A}r|l{J}))")  # 'aradı'

    def verb(A, I, J):
        return (rf"{D}{I}ğ{I}(?:m|n|m{I}z|n{I}z)?|{A}[ly]{J}m|{A}c{A}(?:k(?:s{J}n|l{A}r|t{J})?|ğ{J}[mz])"
                rf"|{A}bilir(?:i[mz]|sin|ler)?|(?<=.{{3}})(?:{D}{I}(?:[mk]|n{I}z)|m{A}(?:k|d{J}[mk]|d{J}n{J}z)"
                rf"|l{A}r(?:d{A}n?|{J}n|l{A}|{J}m{J}z)|{A}r{J}m|(?:{I}l|l{I}n|l{A}n)d[{I}{J}]|{I}n{I}z)|{I}r{I}[mz]|{A}r{J}z")

    return (rf"(?:{rows(noun)}|k[iü])$",
            rf"^(?!abd).{{2,}}(?:{rows(verb)}|[ıiuü]yor(?:um|sun|uz|lar|du[mk]?)?)$")


_TITLE_WORD_ENDINGS = _title_word_endings()

PACK = LanguagePack(
    code="tr",
    name="Türkçe",
    labels=LABELS,
    stopwords=frozenset((
        "ve bir bu için icin ben sen mı mu mü var yok çok cok ama gibi şu evet tamam nasıl nasil "
        "daha değil degil olur şey hayır neden niye kadar sonra şimdi burada yani artık hep hiç biz siz onlar bana "
        "sana beni seni bunu onu iyi merhaba selam teşekkürler sağol lütfen abi abla hocam kardeşim geldi gel "
        "naber slm tmm yarın yarin bugün bugun akşam aksam saat gelir gelsin geliyorum misin musun nerde nerede ile "
        "simdi hadi aradı aradi hanım hanim bey olsun oldu tabi tabii sagol tşk tsk").split()),
    # selection evidence only: no short word other languages share (de da ne mi su ki her: Spanish, French, Dutch,
    # Portuguese, German, English) and only the letters no other bundled or neighbouring Latin-script language uses
    detect_chars="ğışĞİŞ",
    fold_i="iIıİ",
    fold_pairs={"c": "çÇ", "g": "ğĞ", "o": "öÖ", "s": "şŞ", "u": "üÜ"},
    ampm=r"[AaPp]\.?\s?[Mm]\.?|ÖÖ|ÖS|öö|ös",
    pm=r"p|ös$",
    attach_android=r"dosya ekli|file attached",
    attach_ios=r"ek|attached",
    omitted=r"dahil edilmedi|omitted",
    strip_name=[r"^WhatsApp Chat with\s+", r"\s+ile WhatsApp Sohbeti$", r"^WhatsApp Chat\s*-\s*",
                  r"^WhatsApp Sohbeti\s*-\s*"],
    # ---- sistem satirlarindaki kisiler (eklendi/katildi/ayrildi/...): Ingilizce ve Turkce yerel
    system_patterns=(
        r"^your security code with (?P<s>.+?) changed\b",
        r"^(?P<s>.+?) changed to (?P<same>\+?\d[\d ()\-]{6,}\d)\b",
        r"^(?P<s>.+?) made (?P<o>.+?) an? admin\b",
        r"^(?P<s>.+?) (?:added|removed) (?P<o>.+?)\.?$",
        r"^(?P<s>.+?) (?:created group|created this group|changed the subject|changed the group|changed this group|"
        r"deleted this group|reset this group|joined using|joined from|joined via|left\b|was added|was removed|"
        r"is now an admin|requested to join|changed their phone number|changed the settings|pinned a message|"
        r"started a (?:video |voice )?call|turned (?:on|off))",
        r"^(?P<s>.+?) ile güvenlik kodunuz değişti",
        r"^(?P<s>.+?),? (?P<same>\+?\d[\d ()\-]{6,}\d) numaras[ıi]na geçti",
        r"^(?P<s>[^,]+?), (?P<o>.+?)(?: adlı kişiyi| adlı kişileri| kişisini| kişilerini)? (?:ekledi|çıkardı|yönetici yaptı)\.?$",
        r"^(?P<s>.+?) (?:sizi|seni) (?:ekledi|çıkardı)",
        r"^(?P<s>.+?),? (?:[\"“].*[\"”] )?(?:grubunu|grubu) oluşturdu",
        r"^(?P<s>.+?) (?:bu grubun|grubun|grup |konuyu|telefon numarasını|numarasını|davet bağlantısı|bu grubu|topluluktan|"
        r"gruptan|bir mesajı sabitledi|aramayı başlattı|artık yönetici)",
        r"^(?P<s>.+?) (?:katıldı|ayrıldı|eklendi|çıkarıldı)\.?$",
    ),
    subject_change=r"created group|changed the subject|changed the group name|changed this group's name|"
                          r"grubunu oluşturdu|konuyu|grup adını|grubun adını|olarak değiştirdi",
    system_split=r",\s*and\s+|,\s*ve\s+|,\s*|\s+and\s+|\s+ve\s+",
    system_not_person=frozenset({"you", "your", "siz", "sizi", "seni", "sen", "ben", "beni", "biz"}),
    system_bad=r"[\"“”:/@]|https?|\b(?:messages?|group|this)\b|\b(?:mesaj\w*|grub?\w*|bu)\b",
    # iOS sistem satirlari gonderen yerinde grup adiyla gelir ('[..] Grup: Ali added Veli'); kisisiz bildirimler de oyle
    system_notice=r"end-to-end encrypted|uçtan uca şifreli|disappearing messages|süreli mesaj|security code|"
                             r"güvenlik kod|group description|grup açıklama|admin approval|only admins|yalnızca yönetici|"
                             r"changed (?:the|this) group|group icon|grup simgesi|grup resmi",
    group_event=r"\b(?:added|removed|joined|left|created (?:this )?group|changed the subject|changed (?:the|this) "
                            r"group|is now an admin|made .+ admin)\b|\b(?:ekledi|çıkardı|katıldı|ayrıldı|oluşturdu|gruptan|"
                            r"grubun|bu grubu|konuyu|yönetici)",
    # Yalniz grupta olan olaylar (tam satir): sohbetin grup oldugunu ve iOS'ta grup adiyla gelen satirin sistem satiri
    # oldugunu yalniz bunlar soyler. Siradan mesajda da gecen sozcukler ('Kardeşim de katıldı.', 'Ali ayrıldı') sayilmaz.
    group_only_patterns=(
        r'^(?P<s>.+?) created (?:group [\"“].*[\"”]|this group)\.?$',
        r"^(?P<s>.+?) (?:added|removed) (?P<o>.+?)\.?$",
        r"^(?P<s>.+?) joined (?:using this group's invite link|using an invite link|from the community|via invite link)",
        r"^(?P<s>.+?) changed (?:the subject|this group's icon|the group description|this group's settings|the group name|"
        r"this group's name|the group icon)\b",
        r"^(?P<s>.+?) (?:is now an admin|made .+ an? admin)\b",
        r"^you(?:'re| are) now an admin\b|^you were added\b",
        r'^(?P<s>.+?),? (?:[\"“].*[\"”] )?(?:grubunu|grubu) oluşturdu\.?$',
        r"^(?P<s>[^,]+?), (?P<o>.+?)(?: adlı kişiyi| adlı kişileri| kişisini| kişilerini)? (?:ekledi|çıkardı)\.?$",
        r"^(?P<s>.+?) (?:sizi|seni) (?:ekledi|çıkardı)\b",
        r"^(?P<s>.+?),? (?:bu grubun |grubun )?davet bağlantısı(?:yla| ile|nı kullanarak) katıldı",
        r"^(?P<s>.+?) (?:konuyu|grup adını|grubun adını|grup simgesini|grubun simgesini|bu grubun simgesini|grup açıklamasını|"
        r"grubun açıklamasını|grubun ayarlarını|bu grubun ayarlarını) ",
        r"^(?P<s>.+?),? gruptan ayrıldı\.?$",
        r"^(?P<s>.+?),? (?:artık yönetici|(?P<o>.+?) adlı kişiyi yönetici yaptı)",
    ),
    # grupta, grup adiyla gelen ad bicimli olay satiri ('Jorvik Plimm left', '+90 500 ... katıldı'): yalniz donusturmede
    group_weak=r"left|joined|was added|was removed|ayrıldı|katıldı|eklendi|çıkarıldı",
    # on eleme: olay, sistem satiri ve bildirim desenlerinin (_GRP_ONLY, _GRP_WEAK, _SYS_PATTERNS, _SYS_NOTICE) anahtar
    # sozcuklerinden biri yoksa satir olay/bildirim degildir (duz alt dize aramasi: buyuk mesaj akisinda hizli)
    event_words=(
        "added", "removed", "changed", "made", "created", "deleted", "reset", "joined", "left", "was ", "is now", "now an",
        "requested", "pinned", "started", "turned", "security", "you were", "encrypted", "disappearing", "description",
        "admin", "icon", "ekledi", "çıkardı", "çıkarıldı", "eklendi", "katıldı", "ayrıldı", "oluşturdu", "yönetici", "grubun",
        "grup ", "grubu", "gruptan", "konuyu", "numaras", "güvenlik", "davet", "topluluktan", "sabitledi", "aramayı",
        "şifreli", "süreli", "açıklama", "simgesi", "resmi"),
    self_refs=frozenset({"you", "sizi", "seni", "siz"}),
    name_suffix_strip=r"['’][a-zçğıöşü]+$",
    web_system_skip=r"uçtan uca şifrel|end-to-end encrypt|Bu sohbetteki mesajlar",
    web_weekdays=["pazartesi", "sali", "carsamba", "persembe", "cuma", "cumartesi", "pazar",
                 "monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"],
    web_today=frozenset({"bugun", "today"}),
    web_yesterday=frozenset({"dun", "yesterday"}),
    # Kapali ek listesi (tek parca adlara apostrofsuz eklenebilen): kucultme/sevgi + cogul + iyelik + hal ekleri.
    name_suffixes=(
        [c + v + g + w + m for c in "cç" for v in "ıiuü" for g in ("ğ",) for w in "ıiuü" for m in ("m",)]
        + [c + v + k for c in "cç" for v in "ıiuü" for k in "mk"],                                       # kucultme/sevgi
        ["lar", "ler"],                                                                                  # cogul
        ["ım", "im", "um", "üm", "ın", "in", "un", "ün"],                                                # iyelik
        ["a", "e", "ya", "ye", "ı", "i", "u", "ü", "yı", "yi", "yu", "yü", "da", "de", "ta", "te", "dan", "den",
         "tan", "ten", "la", "le", "yla", "yle", "nın", "nin", "nun", "nün", "ca", "ce", "çe", "ça"],     # hal
    ),
    # Nakliye sektor sozcukleri: TEK liste. Ticari adda (_FIRM_TAIL, Anonymizer._special) ve ciplak alan adinda
    # (Anonymizer._web) ayni sozcukler; _SECTOR_GENERIC'tekiler genel ya da kisa oldugu icin alan adinda aranmaz (buyuk kargo
    # firmalari, 'translate', 'nakit'). Ekli bicimler (Nakliyattan, Nakliyatın, Lojistiği) _SECTOR_SFX ile.
    sector_words=("nakliyat nakliye nakliyeci nakliyecilik lojistik taşımacılık taşıma transport trans kargo logistics logistic "
                 "nak nakl nakliyatı nakliyesi lojistiği taşımacılığı").split(),
    sector_generic=frozenset("taşıma trans kargo nak nakl".split()),
    # ilke 4: GUCLU sektor sozcugu (ticari ad ilan imi olmadan da maskelenir): nakliyat, nakliye, nakliyeci(lik), lojistik,
    # taşımacılık, logistic(s) ve ekli bicimleri. Zayif tetikleyiciler (taşıma, trans, transport, kargo, Nak., şirketi,
    # firması) ilan imi ister ('HTTP Transport ayarı', 'Annem Kargo'dan aldı', 'Elektrik Şirketi aradı').
    sector_weak_extra=frozenset({"transport"}),
    sector_suffixes=("ı i sı si ın in nın nin a e ya ye da de ta te dan den tan ten la le yla yle lar ler ları leri cı ci "
                     "cılar ciler cılık cilik ımız imiz").split(),
    # F: ciplak isletme alan adi ('www.ornekfirmaNakliyat.com.tr', 'nakliyat.ornekfirma.com.tr', 'www.ornekfirma.nakliyat.com'). Dar kural:
    # yalniz ticari uzantilar (.com/.net/.biz/.info/.tr, .com.tr...; .org/.gov/.edu degil); yalniz kayitli ad ve hemen ustundeki
    # alt alan (www/m on ekleri sayilmaz) bakilir; bunlardan birinde genel olmayan sektor sozcugu varsa, bu iki etiketten AYIRT
    # EDICI olan(lar) [firma] olur. Sektor sozcugunu cikarinca yalniz ek kalan etiket ('nakliyat', 'transportation') genel
    # sozcuktur, firma degildir. Yazilim sohbetindeki baglantilar (github.com, belgeler, urunun kendi alan adlari) bu sozcukleri
    # icermez, okunur kalir. Ana makine dogrusal eslesir ([\w-]+ etiketleri); sektor sozcugu _web()'de aranir (eski kalip
    # '[\w-]*(sozcuk)[\w-]*' uzun sozcukte karesel taraniyordu). Buyuk/kucuk harf duyarsiz (KAPLONAKLİYAT.COM).
    web_affixes=frozenset(set("ation ations s er ers ci cilik i si in tr turk online net web app api mail portal panel blog shop "
                     "store admin destek".split()) | {""}),
    web_prefixes=frozenset({"www", "m", "mobile", "tr", "en", "web"}),
    web_noncommercial=frozenset({"org", "gov", "edu", "k12", "bel", "pol", "tsk", "av", "dr", "name", "tv", "bbs", "tel", "mil"}),
    web_tld=r"\.(?:com|net|biz|info)(?:\.tr)?|\.(?:web|gen|biz)\.tr|\.tr",
    web_tld_quick=r"\.(?:com|net|biz|info|tr)",
    # sektor sozcugu ve hukuki bicim: onlerindeki buyuk harfli sozcukler firma adinin ayirt edici kismidir -> [firma].
    # Hizmet sozcukleri zincirin parcasidir ('Kaplo Lojistik Hizmetleri Ltd. Şti.': tek maske).
    legal_words=("ltd limited şti şirketi firması san sanayi tic ticaret inş inşaat paz pazarlama ith ihr ithalat ihracat ve "
                "hizmetleri hizmet hizmetler").split(),
    legal_strong="ltd limited şti şirketi firması".split(),
    # hukuki bicim (ikinci ilan imi gerekmez): Ltd, Şti, A.Ş., San.+Tic., Limited+Şirketi. Tek 'Şirketi' siradan sozcuktur
    # ('Elektrik Şirketi aradı').
    legal_form="ltd şti".split(),
    legal_san="san sanayi".split(),
    legal_tic="tic ticaret".split(),
    legal_pair=("limited", "şirketi"),
    legal_glued=r"(?i:ltd\.|\.[şs]t[iİıI])",
    legal_special=r"[Aa]\.?[ ]?[Şş]",
    legal_special_chars="Şş",
    kin="kardeşler kardeşleri oğulları oğlu ve &".split(),
    kin_join=("ve", "&"),
    # ilke 4a: ticari ad kuralinin durdurma listesi: nakliye ilanlarinda ve gunluk konusmada sik genel nitelemeler (bunlar
    # ayirt edici sozcuk degildir: 'Şehirler Arası Nakliyat', 'Uygun Fiyatlı Taşımacılık', 'Güvenilir Nakliye Hizmeti',
    # 'Proje Lojistiği'). Il, ilan, hitap ve dolgu sozlukleri ayrica dislanir. Ad kurallari (main) bunlara yine uygulanir.
    # S4: dilbilgisi sozcukleri (belirtec, sayi, baglac, zamir, iyelikli akrabalik) hukuki bicimli zincirde de ad degildir;
    # listenin geri kalani (nitelemeler) ve yer adlari hukuki bicim varken ayirt edici sozcuktur ('Ekspres Lojistik A.Ş.')
    firm_func=(
        "her türlü bütün tüm bir iki üç dört beş altı yedi sekiz dokuz on yüz bin hangi bazı birçok başka aynı kendi dün "
        "sonra önce ama fakat ancak çünkü yani belki sanırım galiba ayrıca hatta zaten yine gene hep artık henüz biraz çok az "
        "en daha benim senin onun bizim sizin onların annem babam eşim oğlum kızım ailem").split(),
    firm_stop=(
        "şehirler arası şehir içi ulusal yerel bölgesel global kaliteli güvenilir profesyonel ekonomik fiyatlı garantili "
        "asansörlü ambalajlı paketli ekspres express özel kurumsal bireysel ticari ağır hafif proje soğuk zincir kombine "
        "karayolu denizyolu havayolu demiryolu büro piyano oto otomobil makine hayvan canlı kötü büyük küçük ürün tedarik "
        "zinciri satın alma tersine iç dış askeri sağlık dijital entegre festival kermes mahalle").split(),
    # #27: 'YÜK ŞAHIS NAKLİYECİ': ilanda yuk sahibinin turu; zincirde baska ayirt edici sozcuk yoksa ticari ad degildir
    firm_category=("şahıs",),
    # ilke 4c: yalin hitap firma adi olabilir ('ABLA NAKLİYAT'); cogul/iyelik/hal ekli hitap hitap obegidir ('Değerli Abilerim
    # Nakliye', 'Hocam Nakliyat'), firma adi degil
    hon_base="bey beyefendi hanım hanımefendi abi abla hoca başkan kardeş amca teyze usta ağabey abey reis "
                 "dayı".split(),
    # S5: tekil iyelik ekli hitap ('DAYIM NAKLİYAT', 'Ustam Nakliyat') firma adi olabilir; hitap sifatindan sonra ('Değerli Dayım
    # Nakliye') ya da cogul bicimde ('Abilerim') hitap obegidir. Anahtar bicimi.
    hon_singular=r"(?:bey|beyefendi|hanim|hanimefendi|abi|abla|hoca|baskan|kardes|amca|teyze|usta|agabey|abey|reis"
                         r"|dayi)(?:im|um|m)",
    address_adjectives="sayın sn değerli kıymetli sevgili muhterem saygıdeğer aziz canım".split(),
    calendar_words=("ocak şubat mart nisan mayıs haziran temmuz ağustos eylül ekim kasım aralık pazartesi salı "
                                 "çarşamba perşembe cuma cumartesi pazar").split(),
    calendar_names=(),
    capitalized_words="türk ege asya medine islam kuzey güney doğu akdeniz karadeniz".split(),
    closing_phrases=NEVER,
    honorific_after=r"(?:bey|beyefendi|hanim|hanimefendi|abi|abla|hoca|baskan|kardes|amca|teyze|usta|agabey|abey|reis|dayi)"
                      r"(?:ler|lar)?(?:imiz|umuz|miz|muz|im|um|m)?(?:cigim|cugum|cim|cum)?"
                      r"(?:['\u2019]?(?:yle|yla|nin|nun|den|dan|ye|ya|yi|yu|in|un|de|da|le|la|si|e|a|i|u))?",
    honorific_org=r"baskani(?!m)[a-z]*|baskanlig[a-z]*",
    honorific_stop=(
        "tamam selam merhaba merhabalar günaydın iyi evet hayır sağol sağolun teşekkürler teşekkür aynen peki tabi tabii olur "
        "hadi haydi hayırlı kolay rica estağfurullah eyvallah valla vallahi allah sayın değerli kıymetli sevgili muhterem "
        "saygıdeğer canım ben sen siz biz onlar bu şu o ve ile ya yok var ne nasıl kusura geçmiş hoş hoşgeldin hoşgeldiniz "
        "lütfen bence genel yönetim kurulu kurul bölge şube il ilçe dernek derneği grup grubu ekip ekibi takım merkez müdür "
        "müdürlük daire belediye belediyesi oda odası vakıf vakfı federasyon kulüp kulübü birlik birliği komisyon meclis "
        "onursal eski yeni sağ baş başkan abi abla hocam hoca usta amca teyze kardeş bey hanım reis dayı ağabey "
        "selamlar selamün aleyküm aleykümselam teşekkürlerim kardeşim abim başkanım hocamız ustam hayırdır günler geceler "
        "akşamlar iyiyim tebrikler tebrik bravo süper harika güzel aferin maşallah inşallah amin hakkınızda hakkın "
        "doktor dr av müh öğretmen kaptan komutan şef ekibimiz arkadaşlar arkadaşım dostum kanka reisim").split(),
    # issue #40: 'hava hanım', 'zelvo bey': the word directly before these titles is a name, whatever the lists say (singular;
    # 'iyi günler hanımlar' and 'beyefendi' are greetings as often as not). Kept readable: the ordinary words, the list below
    # (closed; a word that is also a used given name or surname stays off it, but for titles, jobs, kinship and a few fixed
    # phrases such as 'küçük hanım'), a word of the list with an ending
    # (honorific_name_ending) and verb forms (honorific_name_verb).
    honorific_name=r"(?!beynin$)(?:bey|hanim)(?:imiz|miz|im|m)?(?:cigim|cim)?"
                   r"(?:['\u2019]?(?:yle|yla|nin|den|dan|ye|ya|yi|in|de|da|le|la|si|e|a|i))?",
    honorific_name_stop=(
        "bir bu şu her hangi kaç hiç tüm bütün bazı başka diğer öteki beriki aynı kendi biri birisi kim kimin hani "
        "hangisi böyle şöyle öyle şimdiki bizim benim senin onun sizin onların bizde sizde bana sana ona bize size "
        "onlara beni seni onu bizi sizi onları bende sende onda benden senden ondan bunlar şunlar bunu şunu buna "
        "şuna bunun şunun burda burada şurda orda orada nerde nerede hepsi herkes kimse birkaç birçok çoğu iki üç "
        "dört beş altı yedi sekiz dokuz ilk son ikinci üçüncü için gibi göre kadar daha çok biraz artık hala henüz "
        "sonra önce şimdi demin hemen birazdan galiba sanki herhalde belki acaba meğer yine gene yeniden tekrar "
        "sadece yalnız bile falan filan diye değil yani ayrıca hem ama fakat ancak çünkü eğer zaten hatta mutlaka "
        "kesin aslında maalesef hep asla tam pek epey gayet oldukça iyice bayağı buradan ordan oradan şuradan dışarı "
        "içeri yukarı aşağı geri ileri beraber birlikte karşı yan üst alt ön arka yanında dün bugün yarın akşam "
        "sabah öğlen gece gündüz haftaya seneye geçen gelecek genç yaşlı küçük büyük güzel sarışın "
        "zayıf yaşlıca kötü hasta ufak minik tek üvey evli bekar dul hamile "
        "yabancı şehirli fakir yakışıklı terbiyeli tanıdık siyah "
        "gözlüklü başörtülü ufacık yardımcı sorumlu yetkili görevli nöbetçi "
        "ilgili gelen giden arayan bekleyen oturan satan veren yazan bakan çalışan yapan olan kalan "
        "isteyen getiren götüren konuşan ödeyen süren taşıyan gelince gelip gidip bakıp derken gelirken giderken "
        "anne annem annen baba babam baban abim ablam eşim eşin oğlum oğlan kız kızım kızın kardeşim dedem nenem "
        "ninem teyzem halam yengem yenge eniştem enişte gelin damat dünür görümce elti baldız bacanak torun yeğen "
        "kuzen bebek çocuk kadın adam insan misafir konuk komşu komşum arkadaşı sahibi sahip patron kiracı kapıcı "
        "şoför yazar hemşire ebe esnaf bakkal manav kasap fırıncı berber kuaför terzi amir memur işçi "
        "sekreter avukat mühendis mimar muhasebeci satıcı alıcı müşteri öğrenci stajyer eczacı dişçi veteriner polis "
        "jandarma asker bekçi güvenlik garson aşçı temizlikçi bahçıvan çoban çiftçi pilot hostes rehber kurye "
        "tamirci boyacı marangoz elektrikçi tesisatçı nakliyeci emlakçı galerici vekil muhtar vali kaymakam imam "
        "savcı hakim noter milletvekili danışman uzman teknisyen operatör sürücü yolcu üye yönetici koordinatör "
        "temsilci başhekim hekim psikolog diyetisyen antrenör alo hoşçakal görüşürüz buyur buyurun efendim aman "
        "yahu vay hey haydi bre ulan pardon affedersiniz özür sağolasın bayramınız cumanız gel git "
        "bekle söyle yaz ara sor ver gir çık otur kalk geç aç kapat bakın durun olmaz gelir gelmez "
        "bilmez bakmaz aramaz istemez sorar yapmaz bekler verir vermez olsa der "
        "bakalım bakayım gelelim gidelim soralım sorayım arayalım arayayım yapalım olalım alalım görelim edelim "
        "diyelim yazalım verelim lazım gerek mümkün hazır müsait meşgul burdayım tamamdır musun misin mıydı değilmi "
        "sipariş teslim kapı yol hastane okul market dükkan ofis toplantı sınıf mahalle apartman site para borç "
        "ücret fiyat evrak dosya rapor liste kayıt randevu resepsiyon muhasebe depo kargo paket fatura "
        "telefon banka fabrika şantiye atölye mağaza lokanta otel eczane yer taraf ev evim iş işim yemek içerde "
        "dışarda ilerde yukarda aşağıda yanım adamcağız birader kuzum canısı tatlım aşkım hayatım güzelim "
        "şekerim efendi yavrum evladım yeğenim kayınvalidem kayınpederim eşi karısı kocası dostlar millet gençler "
        "çocuklar herkese kimseye beyim etme gitme üzülme yapma deme sorma bakma gelme olma verme unutma "
        "bekleme korkma kızma boşver neyse koy olmuş haklısınız harbi bilmiyorum "
        "müsaadenizle söndür uğra soğuk sıcak yanlış elbette kesinlikle üzere rahmetli merhum merhume "
        "kat konum fotoğraf resim video link şifre kampanya indirim numara adres mesaj grup durum konu "
        "soru cevap haber imza kimlik anahtar araba ekmek süt kahve getir götür gönder bırak yap "
        "oku sil kur bul dön bin yürü koş "
        "niye neden niçin nereden nereye nasıl kaçta keşke madem hele neyin kimden kime demle sula ölçtür ölç iç ye "
        "pişir yıka süpür topla kaldır indir kapa yak sat öde iste anlat dinle seç sakla taşı temizle hazırla bitir "
        "başla uyu uyan dinlen acele kullan dene düşün anla bil göster ilet yolla getirt yaptır baktır "
        "yazdır aldır ayarla kontrol mutfak balkon salon banyo bahçe perde çorba elektrik kira ütü kumanda gözlük "
        "ilaç tansiyon maç pazar sigara sofra sene yıl hafta gün saat dakika kesik bitti bitmiş geldi gitti "
        "hallettim "
        # adverbs of time
        "mesela bazen genelde nadiren devamlı daima arada ansızın birdenbire nihayet sonunda evvela evvel evvelsi "
        "önceden sonradan sonraki önceki eskiden yakında yakınlarda geçende geçenlerde erkenden geceleyin sabahleyin "
        "akşamleyin öğleyin öğle ikindi gündüzleri sabahları akşamları bugünkü yarınki dünkü akşamki sabahki şimdilik "
        "demincek hâlâ halen hâlen hemencecik anında derhal bilahare müteakiben ebediyen vakit kış sonbahar "
        "tatil haftasonu hergün hepten "
        # adverbs of manner and degree
        "gerçekten sahiden cidden resmen açıkça gizlice yavaşça hızlı hızlıca çabucak aceleyle dikkatlice sessizce "
        "usulca aniden özellikle bilhassa genellikle çoğunlukla neredeyse tamamen büsbütün iyiden fazla fazlaca "
        "azıcık birazcık böylece böylelikle şöylece nasılsa öylece rahatça kolayca güzelce boşuna boş bedava "
        "beraberce esasen esas doğrusu açıkçası kısacası sanırım muhtemelen kuşkusuz şüphesiz muhakkak illa ille "
        "yalnızca keza aksine tersine "
        # conjunctions and particles
        "halbuki oysa oysaki üstelik lakin veya yahut veyahut yoksa zira dolayısıyla nitekim ise iken dahi rağmen "
        "karşın dair itibaren beri dolayı ötürü hariç dahil sayesinde yüzünden hakkında tarafından adına yerine "
        # question words, determiners, pronouns
        "hangileri nerdeki neredeki nereli neye neyi kimi kimler kaçıncı kaçı neler birkaçı bazısı bazıları kimisi "
        "hiçbiri hiçbir öbür öbürü onlar kendisi kendim kendimiz kendiniz kendileri böylesi öylesi bunca onca bizler "
        "sizler benimki seninki onunki bizimki sizinki onlarınki "
        # kinship and household
        "kayınvalide kayınpeder kaynana kaynata kayınbirader kayınço babaanne anneanne nine büyükanne büyükbaba "
        "amcaoğlu teyzekızı halakızı nişanlı sözlü ağabeyi ablası annesi babası kızı oğlu dedesi ninesi "
        "kardeşi amcası dayısı teyzesi halası bacı bacım kocam ailem aile akraba hısım evlat hizmetçi bakıcı dadı "
        # jobs and titles
        "müfettiş komiser asistan müşavir profesör doçent rektör dekan akademisyen araştırmacı bilim eğitmen eğitimci "
        "öğretim müdire müdürü müdiresi yardımcısı başkanı sekreteri şefi amiri başhemşire hastabakıcı laborant "
        "radyolog kardiyolog nörolog psikiyatrist fizyoterapist pratisyen doktoru hekimi hemşiresi avukatı hukukçu "
        "yargıç arabulucu bilirkişi icracı başsavcı katip zabıta itfaiyeci başkomiser emniyet binbaşı teğmen üsteğmen "
        "general subay astsubay büyükelçi konsolos müsteşar belediyeci memuru müteahhit taşeron kalfa usta ustabaşı "
        "sıvacı kaportacı lastikçi oto perdeci mobilyacı döşemeci nalbur hırdavatçı tuhafiyeci kırtasiyeci kitapçı "
        "gazeteci muhabir spiker sunucu yönetmen oyuncu şarkıcı müzisyen ressam grafiker tasarımcı fotoğrafçı "
        "kameraman editör çevirmen tercüman yazılımcı programcı bilgisayarcı telefoncu bankacı sigortacı borsacı "
        "ekonomist müşaviri denetçi kasiyer tezgahtar pazarlamacı satışçı toptancı perakendeci çiçekçi pastacı "
        "tatlıcı lokantacı kebapçı pideci köfteci çaycı komi barmen resepsiyonist görevlisi temizlik aşçıbaşı "
        "gündelikçi postacı dağıtıcı kargocu kuryeci taksici minibüsçü otobüsçü kamyoncu dolmuşçu makinist kondüktör "
        "muavin kabin tayfa depocu forklift ambarcı ziraatçi veterineri hayvancı besici muhasebecisi stajyeri "
        "müşterisi tekniker elektronikçi asansörcü kaloriferci kalıpçı inşaatçı peyzaj haritacı kontrolör ustası "
        "müezzin hoca vaiz müftü yatırımcı girişimci işveren işletmeci ortağı hissedar tüccar esnafı komisyoncu "
        "danışmanı eğitmeni koçu antrenörü hakemi hakem futbolcu sporcu "
        # descriptions of people
        "hoş kızgın sinirli sessiz konuşkan tembel cimri boylu sağlıklı "
        "hastalıklı şapkalı takım elbiseli kravatlı şık bakımlı işsiz malum söz konusu bahsi bahsettiğim "
        "dediğin bildiğin tanıdığım "
        # greetings and interjections
        "hoşbulduk hoşçakalın görüşmek merhabalar selamlar eyvah tüh hıhı oldu peki okey üzgünüm afedersiniz "
        "affedersin kusura buyrun rica ederim başüstüne emredersiniz iyi geceler nazikçe inşaallah elhamdülillah "
        "bismillah geçmiş olsun başsağlığı "
        # places of daily life
        "daire oda bina avlu bodrum çatı merdiven asansör koridor sokak cadde kasaba şehir ilçe çarşı park "
        "plaj otobüs metro tramvay tren istasyon gar havalimanı havaalanı iskele liman otogar otopark garaj kreş "
        "anaokulu ilkokul ortaokul lise üniversite fakülte kütüphane kurs dershane klinik poliklinik laboratuvar acil "
        "ameliyathane sağlıkocağı muayenehane adliye mahkeme karakol cezaevi nüfus tapu vergi postane kaymakamlık "
        "valilik belediye muhtarlık fırın pastane kafe kahvehane restoran düğün salonu sinema tiyatro müze stadyum "
        "spor hamam camii mezarlık kilise yazlık villa işyeri tarla çiftlik ahır kümes yolculuk memleket "
        "yurtdışı "
        # household things
        "pencere duvar tavan zemin halı kilim koltuk kanepe sandalye masa sehpa dolap çekmece yatak yastık yorgan "
        "çarşaf battaniye havlu lamba ampul priz musluk lavabo tuvalet duş küvet tarak fırça sabun şampuan deterjan "
        "bulaşık çamaşır süpürge kova bez çöp poşet torba çanta bavul valiz cüzdan şemsiye saksı ağaç vazo tablo "
        "takvim televizyon radyo buzdolabı mikrodalga tencere tava bardak fincan kaşık bıçak tepsi çaydanlık demlik "
        "sürahi şişe kutu koli kilit zil soba kombi klima kalorifer bilgisayar tablet laptop ekran klavye fare "
        "kablo şarj pil kalem kağıt defter kitap gazete dergi mektup zarf pul tornavida çivi matkap iğne iplik düğme "
        "makas "
        # clothes and body
        "elbise gömlek pantolon ceket mont kaban hırka etek bluz çorap ayakkabı terlik bot çizme şapka atkı eldiven "
        "kravat pijama yüzük kolye küpe bilezik baş saç yüz göz burun ağız diş dil boyun omuz sırt bel kalp mide "
        "bacak diz ayak kemik kafa beyin ruh "
        # food
        "kahvaltı pilav makarna tavuk köfte börek çörek poğaça simit pide lahmacun kebap salata turşu peynir yoğurt "
        "ayran yumurta tereyağı tuz pirinç bulgur mercimek fasulye nohut patates soğan sarımsak domates patlıcan "
        "salatalık havuç ıspanak marul portakal mandalina karpuz kavun kayısı şeftali fıstık "
        "reçel pasta kek kurabiye baklava dondurma çikolata meyve sebze mama "
        # vehicles, papers, money, work, abstract
        "otomobil kamyon kamyonet minibüs motosiklet motor bisiklet uçak gemi vapur tekne lastik direksiyon fren "
        "benzin mazot bozukluk banknot kredi maaş avans aidat harç ceza makbuz senet fiş dekont sözleşme anlaşma "
        "dilekçe başvuru form ehliyet pasaport diploma karne sınav ödev ders reçete tahlil ameliyat muayene "
        "aşı serum tedavi hastalık grip nezle ağrı sigorta poliçe görev proje plan program mülakat izin nöbet vardiya "
        "mesai mal eşya davetiye davet nikah cenaze doğum gezi uçuş bilet hesap alacak faiz satış alış "
        "ihale teklif sorun problem mesele olay kaza kavga şikayet dert fikir karar öneri tavsiye cümle "
        "soyad yazı film dizi müzik şarkı oyun internet sayfa kedi köpek inek keçi hayvan oyuncak "
        "öğretmen doktor arkadaş kardeş abla abi amca dayı teyze "
        # short nouns, inflected (a stem of two or three letters is not enough before these endings)
        "evi eve evle evini evine işi işle işini işine suyu suya suyla suyunu odayı odaya odayla odası odasını yolu "
        "yolunu yoluna çayı çaya çayla çayını çayına sütü süte sütle sütünü sütüne kıza kızla kızını kızına gözü "
        "göze gözle gözünü gözüne başı başa başını başına yüzü yüze yüzle yüzünü yüzüne saçı saça saçla saçını saçına "
        "dişi dişe dişle dişini dişine kolu kolla kolunu koluna dize dizle dizini dizine sesi sese sesle sesini "
        "sesine balla balını balına tuzu tuza tuzla tuzunu tuzuna yağı yağa yağla yağını yağına eti etle etini etine "
        "yılı yıla yılla yılını yılına günü güne günle gününü gününe sözü söze sözle sözünü sözüne keki keke kekle "
        "kekini kekine muzu muza muzla muzunu muzuna çöpü çöpe çöple çöpünü çöpüne bezi beze bezle bezini bezine zili "
        "zile zille zilini ziline pili pile pille pilini piline fişi fişe fişle fişini fişine çeki çeke çekle çekini "
        "çekine kuşu kuşa kuşla kuşunu kuşuna karını topu topa topunu topuna maçı maça maçla maçını maçına köyü köye "
        "köyle köyünü köyüne dersi derse dersle dersini dersine bağı bağa bağla bağını bağına cama camla camını "
        "camına cepi cepe ceple cepini cepine montu monta montla montunu montuna çatıyı çatıya çatıyla çatısı "
        "çatısını duşu duşa duşla duşunu duşuna ütüyü ütüye ütüyle ütüsü ütüsünü yemeğe "
        # honorifics and offices: readable alone already (honorific_stop), here as stems ('hocanın hanımı')
        "müdür müdürlük şube merkez bölge ekip dernek vakıf kulüp meclis kurul federasyon komisyon komutan şef kaptan "
        "başkan reis "
        # verb stems (imperatives), here for their past tense and the like; short forms
        "saati saate saatte kontrolü kontrole dikkati dikkate dedim yedim kaldı etti ettim ettik oldum olduk oldular sağolsun haklısın acıktı acıktım bulunsun "
        "ayır ayrıl bat bayıl beğen bit böl bozul buluş büyü çağır çıkar çiz çöz dağıt değiş değiştir dik dol dolaş "
        "doldur dök duy düzelt ekle evlen geçir gez giy görüş hallet hatırla hazırlan hisset ısıt ilerle imzala "
        "iyileş izle kapan karış kaybet kaybol kaydet kes kırıl kon konuş kurtul mahvet okut onayla onaylan ödet "
        "öğren ört özle paylaş planla reddet sağla sev sun susa tamamla tamamlan tanı taşın tart tat toplan "
        "unut uzat üşü üzül var vur yakala yapış yat yatır yenile yor yorul yükle zorla ").split(),
    # Names that no list of adlar/ has and that look like a word of the list, mostly with an ending ('sakin' + 'e'): decided
    # before the list and its endings. A false mask is the smaller damage, so a doubtful form belongs here.
    honorific_name_lookalike=(
        "abide adina ahsene akdeniz alana amana amanda amire aslıhanı ayniye bahsiye ballada belde belden belgide "
        "belkiye bende beride berime berinde berine beritan beriye bernde beyda bilene binde cimriye dahile dahiye "
        "daire dairine dalya demirde demiriz derine dide dilda dildar dilde dilene dilinde dolun dolunda döndü "
        "dürdane ebedi elana elene elide enginiz evdin evride evriye faize faziye ferde gelinay gide gülende gülene "
        "günden hacıye hakime halene haliye hanide haniye hayali hediye hekime helende helene imame imamı kadire "
        "kadiriye kalende karadeniz karine katibe kimine kimiye kurde kızında lamiye lisende macide mahire malume "
        "memure merhume mevlide mevlite mübarize müdire müftiye mükrime müride müslime nafiye nariye nerde nezire "
        "nisane olaya reise reside resime sacide sahibe sahide sakine sakıne salime satiye sebile selide selime "
        "semine senede senide seniye serine sevde sevdi seydi seyide siteye sittik sonda tahire talibe taliye tanla "
        "teslime türkiye uğurlu vaide vaize vakide valide varun vasfiye vekile veliye verde verdi verene vezire "
        "yamana yana yanide yedide yolanda yolande yunda yıldı zamire zatiye zeminde zemine zilan zilde zilena ziliye "
        "çağıla çimene şadiye şahide şan şefide şefike şefiye "
        # districts that are given names too
        "almus arife arifiye arsin burhaniye canik derik didim emet erzin felahiye gediz göksun gülnar haliliye hani "
        "hazro ihsaniye islahiye kemaliye mahmudiye meram mesudiye muradiye nazımiye nurhak refahiye reşadiye serik "
        "silvan şile şiran şirvan tillo tonya zara ").split(),
    # What may follow a word of the list, and verb forms that need no list: _title_word_endings.
    honorific_name_ending=_TITLE_WORD_ENDINGS[0],
    honorific_name_soft=("ğk", "bp", "dt", "cç"),
    honorific_name_verb=_TITLE_WORD_ENDINGS[1],
    # 'beyin' is 'of the gentleman' and 'brain': with one of these words after it only a name that is known otherwise counts
    honorific_name_unsure=r"beyin (?:yok|bedava|(?:kana|ameliyat|tumor|kanser|cerrah|goc|firtina|olum|sarsinti|damar|hucre"
                          r"|jimnasti|emar|iltihab|odem|hasar)[a-z]*)",
    title_before=frozenset({"sayin", "sn"}),
    title_not_name_suffix=r"(?:imiz|umuz|miz|muz|lar|ler|larimiz|lerimiz)$",
    title_stop=(
        "yetkili ilgili müşteri katılımcı arkadaş meslektaş hocam başkanım müdürüm bakanım valim vekilim kaymakamım dekanım "
        "rektörüm hakim savcı avukat doktor dr av müh prof doç yrd öğretmen veli üye vatandaş okuyucu yolcu "
        "komutanım amirim kurul heyet").split(),
    chat_title_stop="bizim benim sizin onların büyük küçük geniş mutlu canım güzel tatlı yeni eski".split(),
    family_words="aile ailesi ailemiz family kuzenler akrabalar sülale sülalesi".split(),
    surname_suffix=r"..(?:oglu|ogullari|gil|soy|turk|demir|kaya|tas|yildiz|aslan|arslan|dogan)$",
    # issue #58: surnames as they are typed in a chat ('ayşe zorvanoğlu', 'zorvanoğullarından biri'). Kinship compounds
    # ('kardeşoğlu') are no surnames unless the list has them ('Dayıoğlu'); 'oğlu' and 'oğulları' alone are words.
    surname_typed=r"(?!(?:kardes|amca|teyze|hala|yenge|torun|kuzen|insan|elin|komsu)og).{2,}oglu",
    surname_family=r"(?!(?:kardes|amca|teyze|hala|yenge|torun|kuzen|insan|elin|komsu)og).{4,}ogullari",
    # surnames of the list that are everyday words and can stand after a name in a sentence ('Ayşe verdi', 'Ayşe yakın
    # oturuyor'); common surnames that are nouns too (Yılmaz, Demir, Çelik, Şahin) are left off: when in doubt mask
    surname_everyday=(
        "açar açıkgöz ada adak aday adil afacan akar akıcı akıl akıllı akış aksak aktar aktı alaca alan albay aldırmaz "
        "alışık almaz anar anlar anlaş arabacı arar arayıcı arı arık armağan asar asil asma atak ataklı atar ateş ateşli "
        "atıcı atılgan atlı ayar ayık ayna aynacı ayrık azak azap aziz azman babacan babalık badem bademci bağ bağcı "
        "bağdat bağış bağlı bahar bahçeci bahçeli bak bakar baki bakır bakırcı baksak bal balcı balık balıkçı balkan "
        "ballı balta balyemez barış barut başak başar başara başarır başkent baskın baştan batır batmaz bayat bayır "
        "bayrak bayram becerikli bedel beler belge belli bender benek benli bereket beşer besler beyan beyaz bezgin "
        "biber bıçakçı biçer bildik bildirici bilek bilen bilge bilgiç bilgili bilici bilir biner binici birden biricik "
        "bıyık bıyıklı böcek bodur bölük boncuk börekçi boşnak bostan boya boyar boz bozkır bucak budak bükülmez bulak "
        "bülbül buldu bulduk buldum buldun bursa buz çabuk çağ çağıran çağrı çakan çakar çakı çakıcı çakmak çalık çalış "
        "çalışkan çalışlar çam can çanak canlı çapa çapar çatak çatal çavuş çay çayır çayırlı caymaz çek çeken çekiç "
        "çekirge çekmez çene çengel cerrah cesur çete cevher çevik ceviz cevizci çiçek çiçekli çığ ciğerci çilingir "
        "çiller çimen çıplak çırak çirkin civelek çoklar çolak cömert çömez çorbacı çorbalı çörekçi coşar çubuk çubukçu "
        "cümbüş dağ dağlı dal dalgıç dalyan damar danışmaz darılmaz dayan dede defterli değer değirmenci deli demirci "
        "demirli deniz denizci dere derin derman derviş deveci devlet devrim dibek diken diker dikici dilek diler dilik "
        "dinç dindar dinler dinleten direk diren dirlik doğa doğar doğru doğulu dökel dökmeci dokumacı donat döner "
        "dönmez doruk dost duman dumanlı dur durak durdu durgun durmaz durmuş duru dürüst duyan duyar duygu duygulu "
        "duymaz düz düzen düzey düzgün eğilmez eke eken eker ekici ekin ekler ekmekçi ekşi elçi elma elmacı elmalı emek "
        "emekli emeksiz emin erdemli erik eriş erişmiş erkek erken ermiş esen eser eskici esmer etyemez evin evliya ezer "
        "ezgi fidan fındık fındıklı fırtına fişek gazoz geçer geçim gedik gemici gen geniş gerçeker geyik gezen gezer "
        "gezgin gezginci gezici gezmiş gider girgin girişken göçer göçmen gök gökçe gölge gönen gönlüm gönül gördüm "
        "görek gören görgü görgülü görgün görkem görmez görür gözcü gözen gözüaçık güç güçlü güder gül güldür güldüren "
        "gülen gülmez gülüm gümrükçü gümüş güveli güven güvenilir güvenir güzeller hakkı halat halıcı hamamcı hamurcu "
        "han hançer hancı harman harmancı has hasırcı helvacı hız hoşgör hurmacı hürriyet içen içli ilgin ılıcak ılıcalı "
        "ılıman inal inan inanç inanır ince inci incirli inler ipek iplikçi ırmak ışık ışıklar işlek işler işleyen ister "
        "kaba kabaca kabak kabakçı kabaklı kaçan kaçar kaçmaz kahveci kahya kal kalay kalaycı kaldırım kale kaleci "
        "kalemli kalender kalın kalkan kan kanat kanatlı kanca kanlı kanmaz kansız kantar kar karaca karanfil karcı "
        "kardeşler karışlı karlı karpuzcu kart kartal kaşıkçı kavak kavaklı kavruk kavuk kavuncu kayalar kayalı kayan "
        "kayar kaygısız kaygusuz kayıkçı kaymak kaymakçı kaymaz kaynak kaynakçı kayserili kazak kazan kazancı kelebek "
        "kelepir keleş kelleci kemer kent kepenek kesen keser kesici kesim keskin kesti ketenci kibar kılınç kır kıran "
        "kiraz kirazcı kirazlı kırca kırcı kiremitçi kırgız kırlangıç kırmızı kısa kısacık kışlalı kıvanç kıvılcım "
        "kıvrak kıyak kıyıcı kızıl kızılay kızılca kızılcık kızmaz koca kocaman köken köklü koku kol kola kolaylı kolcu "
        "kömürcü konak konar konca köprülü kor kör korkusuz koru korucu koruyan koşar koşut köylü koyun koyuncu kozak "
        "kul kula külahçı kulak kulaksız kumral kural kuran kurban kürkçü kurnaz kurşun kurtulan kurtulmuş kurtuluş kuru "
        "kurucu kuş kuşçu kut kutlar kutlu kutucu kütük kuyucu kuyumcu kuzgun kuzu kuzucu lale leblebici maden madenci "
        "makar mala mavi melek menekşe mercan mermer mevsim milli mızrak mor moral müjde müjdeci mutlu muz nalbant namlı "
        "narin naz nazlı nazlıca nur ocaklı odabaşı öder ödül oduncu öğretir oğul öğüt öksüz okumuş okur okutan okuyan "
        "ölçek ölçer olgun ölmez onan onaran onay onbaşı öncel öncü onur orak oral oran ordu örer örgü orman örnek ortaç "
        "örter oruç örücü otağ ovalı oya oyan oymak oynar özel özen özenç özge özgün özgür özlem özler pak palabıyık "
        "pamuk pamukçu papağan parlak parlar parmak parmaksız paşalı paydaş pehlivan pekmezci pilavcı pınar pir pirinççi "
        "pişkin pişmiş poyraz pusat saatçi sabuncu şafak safi sağdıç sağduyu sağır sağlam sağlar sağlık saka sakal "
        "sakallı sakalsız sakar şakar sakınmaz sakız saklar şakrak salık salkım salt saltık samancı samanlı sancak "
        "sandal sandalcı sandıkçı sanır saran sarban sargın sarı şaşmaz satır savaş savaşçı savaşır say sayan sayar "
        "saydam saygı saygılı saygın sefil şehitler şeker şekerci selvi semerci semiz şenlendirici serbest serim serin "
        "sert ses sesler seven sever sevgi sevilgen sevim sevimli sevinç sevindik seyrek sezer sığırcı şimşir şirin "
        "şişman şişmanlar sivri sobacı sofu söğüt solak solmaz somuncu sonuç sormaz söylemez söyler sözen sultan sunar "
        "sür sürekli sürer sürmeli sürür susam süslü susuz sütçü süvari süzer tabak tabanca tan tanık tanış tank tara "
        "tarakçı tarım tasar taşçı taşkın taşlı tatar tatlı teke telli temel temelli temiz temizer tepe terim tetik tez "
        "tilki tiryaki tok tokat tokmak tombul top topaç topal toparlak topçu toptan topuz torlak toy tozlu tufan "
        "tüfekçi tuğ tulum tunç tur türkmen turp tut tutak tutar tutumlu tütüncü tüysüz tuzcu uçan uçar üçer uçuk ulaş "
        "ulu ulus ulusal umar umut ünlü ürkmez ürün uşak usar üşenmez uslu üstün üşük üşümez utangaç uyanık uyar uygur "
        "uzan üzüm üzümcü uzun uzunlar vargı varınca varlı varlık vatan verdi yağ yağcı yağız yağmur yakan yakar yakıcı "
        "yakın yakış yakıt yalın yamaç yamak yaman yanar yandaş yanık yanılmaz yankı yapar yapıcı yaprak yaralı yarar "
        "yardım yardımlı yarıcı yasa yaşar yavaş yayla yaylacı yazıcı yel yelken yelkenci yen yener yenice yenilmez "
        "yerli yeşil yeten yeter yetim yetiş yetişkin yetkin yıkılmaz yılancı yoğurtçu yokuşlu yoldaş yollu yorgancı "
        "yorulmaz yüce yücelen yüksek yükselen yükselir yumlu yumuşak yürekli yurt yürür yüzbaşı yüzer zaman zararsız "
        "zengin zeytin zor zorba zorlu "
        # an everyday word with an ending that is also a surname, or a surname with an ending ('Aras' + 'ında')
        "yola suda adın adını adında adından adının ateşin barışta altın altına altında altından arasına arasında arasından "
        "süreli duran eden çalışır işiten ").split(),
    landmark_before=r"(?:^|[^\w])(?:[Hh][Zz]|Hazreti|Hazret|HAZRETİ)\.?[ \t]*$",
    # yer/kurum adi: ad + bu sozcuk (ya da araya buyuk harfli sozcukler) -> dokunulmaz (Mimar Sinan Üniversitesi, Hz. Muhammed)
    institution_any=("üniversitesi lisesi hastanesi köprüsü caddesi bulvarı mahallesi camii stadı stadyumu ilkokulu ortaokulu "
                   "havalimanı havaalanı fakültesi enstitüsü müzesi kütüphanesi istasyonu otogarı kampüsü").split(),
    institution_cap=("sokağı sokak cad sok mah cami parkı meydanı okulu koleji barajı vakfı kışlası tüneli kulesi çarşısı pazarı "
                   "köyü ilçesi apartmanı sitesi hanı oteli limanı yolu terminali yurdu salonu merkezi gölü dağı çayı ırmağı "
                   "nehri tepesi kalesi türbesi").split(),
    # ---- nakliye ilanlari: iletisim baglami, ticari ad, ilan sozlugu (anahtar bicimi; tek kod yolu: Anonymizer._scan)
    # iletisim sozcugu: ardindaki (ayrac ya da satirda telefon varsa), onundeki ya da maskelenen telefonun yanindaki buyuk
    # harfli 1-3 sozcuk kisi adidir
    # S6: iletisim kanali sozcukleri ve sik yanlis yazimlari da (alan etiketidir, ad olarak ogrenilmez)
    contact_words=("irtibat irt iletişim ilt tel tlf telefon gsm cep yetkili sorumlu whatsapp wp whatsap watsap watsapp vatsap "
                  "vatsapp wtsp wsp telegram").split(),
    # S3c: birim adi ('Muhasebe Birimi', 'Satış Departmanı', 'Gündüz Ekibi') kisi degildir: iletisim adi olarak alinmaz. Anahtar
    # bicimi; iyelik eki sart, hal eki olabilir ('Biriminden'). Ticari ad kuralinda dislama yalniz durdurma listesidir (5. tur).
    org_unit=r"(?:birim|departman|ekib|bolum|mudurlug|sube|ofis|servis|depo|merkez|grub|takim|kalem|sekreterlig)"
                           r"(?:i|u|si|su)(?:n|ne|na|nde|nda|nden|ndan|nin|nun|yle|yla)?",
    # dolgu ve alan etiketi sozcukleri: iletisim baglaminda hicbir zaman ad degildir ('İRTİBAT İÇİN:', 'Tel No:',
    # 'Hafta İçi Arayınız', '[telefon] Sadece WhatsApp', 'Yetkili Servis'); numara*/telefon*/iletişim*/irtibat* ekli bicimleri de
    filler_words=("no nu nr numara için icin sadece yalnız yalnızca lütfen arayınız arayın ara arama arayabilirsiniz ulaşın "
                 "ulaşınız ulaşabilirsiniz bilgi bilgileri bilgisi bilgilendirme kişi kişisi hat hattı hattımız hafta içi sonu "
                 "mesai saat saatleri saatlerinde servis servisi destek müşteri hizmet hizmeti hizmetleri fatura faturası web "
                 "mesaj mesajı sms adres adresi mail eposta email faks fax sabit mobil ev iş işyeri satış muhasebe operasyon "
                 "randevu rezervasyon business api phone contact call mobile number info only büro "
                 "ad adı soyad soyadı isim ismi unvan unvanı ünvan ünvanı diğer ikinci birinci alternatif yedek santral "
                 "dahili ofis").split(),
    filler_prefixes="numara telefon iletişim irtibat whatsapp".split(),
    ordinary_words=(
        "ola olsun olur gele kolaylıklar bereketli uğurlu geçmiş sevgiler saygılar selamlar teşekkürler rica ederim "
        "bilginize bilgilerinize duyurulur önemle aşağıda yukarıda burada orada şurada içeride dışarıda dostlar cepten "
        "cebimden numaradan").split(),
    # ilke 3: siradan sozcuk testi (zayif kanit yalniz bundan gecerse maskelenir; guclu bulgu gecmezse yalniz o yerde kalir).
    # Anahtar bicimi (_key: ı->i, ü->u, ş->s, ç->c, ğ->g, ö->o). Cekim ekleri: simdiki/gecmis/gelecek zaman, emir, gereklilik,
    # mastar, yeterlilik, -ArIm/-ArIz, cogul (+iyelik, hal), iyelik, -deki, ulac. Soyadlarinda sik olan '-an/-en' (Doğan,
    # Gülen), '-ar/-er' (Uçar), '-maz' (Yılmaz), '-li' (Erdemli) bilerek YOK; listedeki ad/soyad hic sayilmaz.
    ordinary_suffix=r"(?:[iu]?yor(?:um|sun|uz|sunuz|lar|ler|du|dum|duk|dunuz|mus|sa)?|s[iu]n(?:lar|ler)?"
        r"|[dt][iu](?:m|n|k|niz|nuz|lar|ler)?|m[iu]s(?:im|sin|iz|siniz|lar|ler|tir)?"
        r"|[ae]c[ae]k(?:sin|im|iz|siniz|lar|ler|tir)?|[ae]c[ae]g[iu][mz]|m[ae]l[iu](?:yim|sin|yiz|siniz|lar|ler|dir|ydi)?"
        r"|m[ae]k|[ae]bil[iu]r(?:im|sin|iz|siniz|ler|lar)?|[aeiu]r[iu][mz]"
        r"|l[ae]r[iu]?(?:m|n|miz|niz|n[iu]n)?(?:l[ae]|[ae]|d[ae]|d[ae]n)?|[iu]ml[ae]|[iu]n[iu]z(?:l[ae])?|[iu]m[iu]z"
        r"|[aeiou]s[iu]|[dt][ae]ki|[iu]nc[ae]|[ae]r[ae]k)$",
    lower_case_context=True,
    # #27: 'Saniye' hem ad hem sure birimi. Okunur kalmasi icin once suresi olan bir sey (izin listesi: logo, video...), sayi ve
    # saniye, ardindan sure sozcugu gerekir. Baska her sozcukten sonra ('34 ABC 123 Saniye sürecek', 'Toplantı odası 2 Saniye
    # içinde') ve satir basindaki sayida (numarali ad listesi) ad sayilir, maskelenir.
    unit_names=("saniye",),
    unit_subjects="logo video reklam animasyon jenerik fragman klip intro outro".split(),
    unit_after=("ekranda ekranlarda içinde boyunca sürer sürüyor sürsün sürecek sürdü sürmeli aralıkla aralıklarla arayla "
                "gecikme gecikmeli gecikmeyle").split(),
    unit_before="dakika dk".split(),
    contraction_suffixes=frozenset(),
    # ilan sozlugu: il adlarinin gayriresmi bicimleri, yuk merkezi semtleri, ulke/bolge, arac/dorse, birim, sik ilan sozcukleri.
    # Bunlar kisi ya da firma adi sayilmaz. Il ve ilce adlarinin TEK kaynagi yer listesidir (adlar/tr-yerler.txt, places());
    # il adlari yuklenince bu sozluge katilir (_LISTS['ilan']).
    listing_places=("afyon antep maraş urfa içel hadımköy ambarlı "
                     "türkiye irak iran suriye gürcistan azerbaycan nahçıvan bulgaristan yunanistan romanya rusya ukrayna "
                     "almanya avrupa asya trakya anadolu marmara doğu batı orta").split(),
    listing_words=(
        "tır tir kamyon kamyonet kırkayak onteker teker lowbed lowbet tenteli tente damper frigo frigorifik dorse çekici "
        "panelvan pikap kasa açık kapalı sal sallı platform konteyner tanker silobas flatbed mega jumbo minivan vinç "
        "ton kg kilo palet paletli metre km tl lira euro dolar adet desi "
        "acil yük yükü yükler araç aracı araçlar aranıyor aranır lazım gerekli var yok boş dolu müsait fiyat fiyatı ücret "
        "navlun peşin nakit havale komisyon yükleme boşaltma indirme teslim teslimat çıkış çıkışlı varış dönüş gidiş "
        "parsiyel komple günlük haftalık aylık sefer sevkiyat ilan bilgi detay detaylı not uygun ucuz hızlı güvenli "
        "sigortalı sahibinden firma firması şirket merkez şube depo antrepo liman gümrük fabrika ofis sabah akşam gece "
        "bugün yarın hemen şimdi evden eve şehirlerarası şehiriçi uluslararası yurtiçi yurtdışı ithalat ihracat parça eşya "
        "mobilya hurda malzeme gıda çimento kum tuğla kereste hububat buğday arpa mısır saman meyve sebze mimar mühendis "
        "şoför sürücü dikkat duyuru önemli").split(),
    place_region_kind="il",
    # S8: yalniz kisinin ozne olamayacagi bicimler ('X yüklemeli', 'X çıkışlı'); 'X indirme/yükleme yaptı' kisi olabilir
    route_load="yüklemeli yüklemesi yüklenecek çıkışlı boşaltmalı indirmeli varışlı".split(),
    route_from=r"dan|den|tan|ten|DAN|DEN|TAN|TEN",
    route_to=r"y?[aeAE]|Y[AE]",
    route_from_keys=("dan", "den", "tan", "ten"),
    route_to_keys=("a", "e", "ya", "ye"),
    secret_keywords=["şifre", "parola", "token", "login", "anahtar", "api key", "apikey", "api-key", "api_key", "giriş bilgi"],
    secret_keywords_exact=["passwd", "password", "pass", "pwd", "pw", "pin"],
    otp_words=("kod", "doğrulama", "onay"),
    otp_extra=r"[Oo][Tt][Pp]",
    otp_short=r"pin|kod|otp|do[gğ]rulama",
    pin_word="pin",
    otp_units=r"TL|₺|TRY|KG|TON|ADET|KDV|USD|EUR",
    units=r"TL|TRY|KDV|KG|TON|ADET|LT|GR|CM|MM|USD|EUR|M2|M3|KM|SA|DK|SN|MT|GUN|GÜN|SAAT",
    secret_stop=("yok", "var", "ne", "neydi", "nedir", "bu", "şu", "su", "aynı", "değişti", "degisti", "unuttum",
                              "bilmiyorum", "gönderdim", "yeni", "eski", "tamam", "evet", "hayır", "hayir", "ve", "ile"),
    secret_link=NEVER,
    code_context=r"whatsapp|(?<!\w)web(?!\w)|bagla|esle|qr",
    # sozcuge yapisik oneksiz cep numarasi yalniz iletisim sozcugunden sonra ('TEL500 000 00 00', 'GSM5000000000')
    phone_glued_words="tel tlf gsm cep telefon whatsapp wp".split(),
    phone_national=_national_phones,
    phone_mobile=_mobile_phones,
    phone_rest=_mobile_rest,
    phone_extension=NEVER,
    iban=r"(?<![\w])[Tt][Rr]\d{2}(?: ?\d){22}(?!\d)",
    national_id=r"(?<![\w.,+\-])[1-9]\d{10}(?!\d)(?![.,]\d)",
    # plaka: main'deki kalip; yalniz 0 ile baslayan rakam obegi (plakada olmaz, telefon basidir: '08:30 TEL 0500 000 00 00')
    # bir rakam dizisinin ortasinda bitmez (telefonun basini yutup kuyrugunu acikta birakiyordu)
    plate=r"(?<!\w)(?:0[1-9]|[1-7]\d|8[01]) ?(?!(?:TL|TRY|KG|TON|KDV|ADET|LT|GR|CM|MM|USD|EUR)\b)[A-Z]{1,3} ?"
              r"(?:[1-9]\d{1,3}(?!\w)|0\d{1,3}(?!\w)(?![ \-.]\d))",
    dictionary_dir="adlar",
    dictionary_files={"given": "tr-adlar.txt", "surname": "tr-soyadlar.txt", "ambiguous": "sozcuk-adlar.txt", "places": "tr-yerler.txt",
                      "common": "tr-common.txt"},
)
