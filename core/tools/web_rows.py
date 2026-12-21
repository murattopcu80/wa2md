"""Synthetic WhatsApp Web bundle rows for the parity recorders of the tab path (issue #26). Invented data only.

fixture_rows(): what wa_collect.js `parseRow` gives for each file under tests/fixtures/web/ (the values the
CollectorDom tests in tests/test_wa_web.py assert; the collector itself needs a Chrome, so this is a transcript).
chat_rows(): rows built from an invented chat of tests/fixtures/etkilesim_main.json. edge_rows(): hand-written rows
for the date / time / sender rules.
"""
import datetime as dt
import json
import os

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
IMG = {"kind": "image", "key": None, "mime": None, "label": ""}


def row(i, **kw):
    r = {"id": "AC%030d" % i, "system": None, "out": False, "stamp": None, "meta": None, "author": None, "text": "",
         "quote": None, "deleted": False, "forwarded": False, "media": [], "divider": None}
    r.update(kw)
    return r


def fixture_rows():
    """name -> row (fixtures without a stamp get the day divider the collector adds from the page)."""
    n, me, day = "[%s, 14.11.2026] Naime: ", "[%s, 14.11.2026] Deniz Test: ", "14.11.2026"
    return {
        "text_in": row(1, stamp=n % "14:05", meta="14:05", author="Naime", text="Merhaba, nasılsın?"),
        "text_out": row(2, stamp=me % "14:07", meta="14:07", out=True, text="İyiyim, sen?"),
        "text_out_no_tail": row(3, stamp=me % "14:08", meta="14:08", out=True, text="Tail yok ama tik var"),
        "text_in_no_tail": row(4, stamp=n % "14:09", meta="14:09", author="Naime", text="Ardışık gelen"),
        "text_next_day": row(5, stamp="[00:05, 15.11.2026] Naime: ", meta="00:05", author="Naime", text="Ertesi gün"),
        "text_us_format": row(6, stamp="[2:05 PM, 11/14/2026] Jane: ", meta="2:05 PM", author="Jane", text="US format"),
        "multiline": row(7, stamp=n % "14:11", meta="14:11", author="Naime", text="Selam\nikinci satır 😀\nüçüncü"),
        "emoji_img": row(8, stamp=n % "14:12", meta="14:12", author="Naime", text="Tamam 👍 oldu"),
        "list": row(9, stamp=n % "14:13", meta="14:13", author="Naime", text="Liste:\n1. Birinci\n2. İkinci"),
        "link": row(10, stamp=n % "14:14", meta="14:14", author="Naime", text="https://example.org/x"),
        "quote": row(11, stamp=me % "14:15", meta="14:15", out=True, text="Cevap geldi", quote="Naime: Merhaba, nasılsın?"),
        "quote_media": row(12, stamp=me % "14:16", meta="14:16", out=True, text="Bu fotoğrafa cevap", quote="Naime: Fotoğraf"),
        "forwarded": row(13, stamp=n % "14:17", meta="14:17", author="Naime", text="İletilen metin", forwarded=True),
        "image": row(14, meta="14:20", out=True, media=[dict(IMG)], divider=day),
        "image_in_no_stamp": row(15, meta="14:21", author="Naime", media=[dict(IMG)], divider=day),
        "image_caption": row(16, stamp=n % "14:22", meta="14:22", author="Naime", text="Bu bir açıklama", media=[dict(IMG)]),
        "album": row(17, meta="14:23", out=True, media=[dict(IMG), dict(IMG)], divider=day),
        "image_pending": row(18, meta="14:24", author="Naime", media=[dict(IMG)], divider=day),
        "document": row(19, meta="14:25", author="Naime", divider=day,
                        media=[{"kind": "document", "key": None, "mime": None, "label": '"rapor.pdf" dosyasını indir'}]),
        "reaction": row(20, meta="14:26", out=True, media=[dict(IMG)], divider=day),
        "deleted_unverified": row(22, meta="14:27", author="Naime", deleted=True, divider=day),
        "system_e2e_unverified": row(23, system="Bu sohbetteki mesajlar uçtan uca şifrelidir.", divider=day),
        "system_join_unverified": row(24, system="Mehmet gruba katıldı", divider=day),
    }


def fixture_chat():
    """The fixtures as one chat in id order (the US-format row is left out: one date order per chat)."""
    f = fixture_rows()
    rows = [f[k] for k in f if k not in ("text_us_format", "text_next_day")]
    return rows + [f["text_next_day"]]


def invented_chats():
    with open(os.path.join(ROOT, "tests", "fixtures", "etkilesim_main.json"), encoding="utf-8") as fh:
        return json.load(fh)["sohbetler"]


def chat_rows(chat, start, own=0, step=7, us=False, extras=True, n=None, seq=0):
    """Rows of one invented chat {'k': [people], 'm': [[person index, text]]}: person `own` is the account owner
    (out=True), minutes advance by a varying step (days roll over), and when `extras`: some rows are media-only (no
    stamp: day divider + footer time), quoted, forwarded, deleted, or system rows."""
    people, rows, t = chat["k"], [], start
    for i, (who, text) in enumerate(chat["m"][:n]):
        t += dt.timedelta(minutes=1 + (i * step) % 37 + (600 if i % 23 == 22 else 0))
        hm = t.strftime("%I:%M %p").lstrip("0") if us else t.strftime("%H:%M")
        day = t.strftime("%m/%d/%Y") if us else t.strftime("%d.%m.%Y")
        out = who == own
        r = row(seq * 1000 + i, id="%s_0000000000@c.us_3EB0%016X" % ("true" if out else "false", seq * 100000 + i),
                stamp="[%s, %s] %s: " % (hm, day, people[who]), meta=hm, out=out, author=None if out else people[who], text=text)
        if extras:
            if i % 11 == 5:       # media-only row: no stamp, the date comes from the divider, the time from the footer
                r.update(stamp=None, text="", media=[dict(IMG)], divider=day)
            elif i % 11 == 7:
                r.update(quote="%s: %s" % (people[chat["m"][i - 1][0]], chat["m"][i - 1][1]))
            elif i % 13 == 9:
                r.update(forwarded=True)
            elif i % 29 == 17:
                r.update(deleted=True, text="")
            elif i % 17 == 12:
                r["media"] = [{"kind": "document", "key": None, "mime": None, "label": '"liste-%d.pdf" dosyasını indir' % i}]
            if i % 19 == 3:
                rows.append(row(seq * 1000 + 500 + i, system="%s gruba katıldı" % people[(who + 1) % len(people)], divider=day))
        rows.append(r)
    return rows


def edge_rows():
    """[(title, today, rows)]: date order, AM/PM, relative dividers, invalid stamps, rows without a date."""
    T = dt.date(2026, 11, 16)
    s = row
    return [
        ("Grup", T, [s(1, meta="14:20wds-ic-read", out=True, divider="13.11.2026", media=[dict(IMG)])]),
        ("G", T, [s(1, meta="09:05", divider="Dün", text="x"), s(2, meta="09:06", divider="BUGÜN", text="y"),
                  s(3, meta="09:07", divider="Perşembe", text="z"), s(4, meta="09:08", divider="yesterday", text="w"),
                  s(5, meta="09:09", divider="Monday", text="v"), s(6, meta="9:10 pm", divider="TODAY", text="u"),
                  s(7, meta="09:11", divider="Okunmamış", text="t"), s(8, meta="", divider="SALI", text="q")]),
        ("G", T, [s(1, stamp="[23:50, 14.11.2026] Naime: ", text="a"), s(2, meta="00:10", text="b"),
                  s(3, stamp="[00:30, 15.11.2026] Naime: ", text="c"), s(4, text="d"), s(5, meta="x", text="e")]),
        ("J", T, [s(1, stamp="[2:05 PM, 11/14/2026] Jane: ", text="x"), s(2, stamp="[12:01 AM, 11/15/2026] Jane: ", text="y"),
                  s(3, stamp="[12:30 p.m., 11/15/26] Me Self: ", text="z", out=True), s(4, meta="1:15 PM", out=True, text="w")]),
        ("J", T, [s(1, stamp="[3/4/2026, 2:05:09 PM] Jane: ", text="date first"), s(2, stamp="[04.03.26 14.06] Ada: ", text="dots")]),
        ("Tarih", T, [s(1, stamp="[25:99, 14.11.2026] Bozuk: ", text="bad time"), s(2, stamp="[14:05, 31.02.2026] Bozuk: ", text="bad day"),
                      s(3, stamp="[14:05, 14.11.2026] : ", text="no name", author="Yazar Ad"), s(4, stamp="[14:06, 14.11.2026] : ", text="mine", out=True),
                      s(5, stamp="not a stamp", text="free", meta="14:07"), s(6, stamp="[14:08, 14.11.2026] \u200eAli Veli\u200f: ", text="\u200e gizli \ufeff"),
                      s(7, stamp="[٠٩:١٥, ١٥.١١.٢٠٢٦] Rakam: ", text="digits"), s(8, stamp="[14:09, 1.1.0] Sıfır: ", text="year 0")]),
        ("Baş", T, [s(1, text="no date at all", meta="10:00"), s(2, system="Mesajlar uçtan uca şifrelidir", divider="14.11.2026"),
                    s(3, system="", divider="14.11.2026"), s(4, system="Ada End-To-End Encrypted dedi", divider="14.11.2026"),
                    s(5, system="Naime grubu oluşturdu", divider="14.11.2026", meta="08:00"), s(6, text="sonra", divider="14.11.2026")]),
        ("Medya", T, [s(1, stamp="[14:05, 14.11.2026] A: ", media=[dict(IMG), dict(IMG)]),
                      s(2, stamp="[14:06, 14.11.2026] A: ", media=[{"kind": "video", "key": None, "label": ""}, {"kind": "audio", "label": None},
                                                               {"kind": "sticker", "key": "", "label": "“çıkartma.webp” indir"},
                                                               {"kind": "gif", "label": '"a b.mp4"'}, {"kind": "document", "label": "düz ad.pdf"}]),
                      s(3, id="false_0000000000@c.us_ab-12", stamp="[14:07, 14.11.2026] A: ", media=[dict(IMG)]),
                      s(4, id="çok_kısa", stamp="[14:08, 14.11.2026] A: ", media=[dict(IMG)], text=" alt yazı \n\n  ikinci  ")]),
    ]
