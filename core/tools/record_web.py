"""Parity recorder of the rows -> messages code (issue #26): every call the test suite and the row sets of
web_rows.py make to the pure functions of wa_web.py, with the result. The Rust core (core/src/web.rs) replays the
record and must be identical (core/tests/web_parity.rs). Run from the repository root:

    python core/tools/record_web.py               # writes core/tests/data/web.jsonl.gz

One JSON object per line: {"t":"web","pack":<set key of the active pack>,"f":name,"a":[args],"r":result} and, for
build_messages, "labels": the output label strings Python used; {"t":"pack",...} for a custom pack (as in the corpus).
Shapes: date "YYYY-MM-DD"; message {"dt":[y,m,d,H,M],"s":sender|null,"p":[[kind,val]],"id":id};
build_messages args = [rows, title, today, {media key: extension of an existing file}, no_media, own_name].
"""
import datetime as dt
import gzip
import inspect
import io
import json
import os
import sys
import tempfile
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
os.chdir(ROOT)
import web_rows  # noqa: E402
import wa2md  # noqa: E402
import wa2md_core  # noqa: E402
import wa_web  # noqa: E402

RECS, CUSTOM = [], {}


def set_key(pack):
    """Key of the shipped pack set equal to this pack, or 'custom:<n>' (its JSON goes into a 'pack' record), as in
    the frozen corpus of the masking engine (corpus.jsonl.gz)."""
    js = wa2md_core.pack_json(pack)
    key = wa2md._set_key(js)
    if key is None:
        text = json.dumps(js, sort_keys=True, ensure_ascii=False)
        if text not in CUSTOM:
            CUSTOM[text] = "custom:%d" % len(CUSTOM)
            RECS.append({"t": "pack", "key": CUSTOM[text], "pack": js})
        key = CUSTOM[text]
    return key

OUT = os.path.join(ROOT, "core", "tests", "data", "web.jsonl.gz")
SEEN, COUNT = set(), {}
LABELS = ("own_name", "deleted", "forwarded", "download_failed", "web_kinds")


def jdate(d):
    return None if d is None else "%04d-%02d-%02d" % (d.year, d.month, d.day)


def jmsg(m):
    d = m["dt"]
    return {"dt": [d.year, d.month, d.day, d.hour, d.minute], "s": m["sender"], "p": [[k, v] for k, v in m["parts"]], "id": m["id"]}


def jmsgs(ms):
    return [jmsg(m) for m in ms]


CONV = {
    "parse_pre_plain": (lambda a: [a["s"]], lambda r: None if r is None else [list(r[0]), r[1]]),
    "fold": (lambda a: [a["s"]], lambda r: r),
    "parse_divider": (lambda a: [a["text"], jdate(a["today"])],
                      lambda r: None if r is None else [r[0], list(r[1]) if r[0] == "raw" else jdate(r[1])]),
    "meta_time": (lambda a: [a["meta"]], lambda r: None if r is None else list(r)),
    "short_id": (lambda a: [a["msg_id"]], lambda r: r),
    "doc_name": (lambda a: [a["label"]], lambda r: r),
    "resolve_when": (lambda a: [a["rows"], jdate(a["today"])], lambda r: [[jdate(d), None if hm is None else list(hm)] for d, hm in r]),
    "build_messages": (lambda a: [a["rows"], a["title"], jdate(a["today"]),
                                  {k: v[1] for k, v in (a["media_files"] or {}).items() if os.path.isfile(v[0])},
                                  bool(a["no_media"]), a["own_name"]], jmsgs),
    "filter_messages": (lambda a: [jmsgs(a["msgs"]), jdate(a["date_from"]), jdate(a["date_to"]), a["max_messages"] or None], jmsgs),
}


def wrap(name):
    fn = getattr(wa_web, name)
    sig = inspect.signature(fn)
    conv_a, conv_r = CONV[name]

    def wrapper(*a, **kw):
        try:
            b = sig.bind(*a, **kw)
            b.apply_defaults()
            args = json.loads(json.dumps(conv_a(b.arguments), ensure_ascii=False))   # before the call: files are moved by it
            if any(x is None for x in args[:1]):
                args = None      # fold(None) / doc_name(None): Python-only call shapes
        except (TypeError, ValueError, KeyError, AttributeError):
            args = None
        r = fn(*a, **kw)
        if args is not None:
            rec = {"t": "web", "pack": set_key(wa2md._P), "f": name, "a": args, "r": conv_r(r)}
            if name == "build_messages":
                L = wa2md.output_labels()
                rec["labels"] = {k: (dict(getattr(L, k)) if k == "web_kinds" else getattr(L, k)) for k in LABELS}
            key = json.dumps(rec, ensure_ascii=False, sort_keys=True)
            if key not in SEEN:
                SEEN.add(key)
                COUNT[name] = COUNT.get(name, 0) + 1
                RECS.append(rec)
        return r
    setattr(wa_web, name, wrapper)


def drive():
    """The row sets of web_rows.py under every shipped pack state (default, each pack, each pack set and label set)."""
    L = wa2md.wa2md_lang
    states = [None] + [L.merge(c, labels=lang) for c in (("tr",), ("en",), ("tr", "en")) for lang in L.PACKS]
    chats = web_rows.invented_chats()
    sets = list(web_rows.edge_rows())
    sets.append(("Naime", dt.date(2026, 11, 16), web_rows.fixture_chat()))
    sets += [(n, dt.date(2026, 11, 16), [r]) for n, r in web_rows.fixture_rows().items()]
    for i in (0, 7, 61, 133, 250, 399):
        c = chats[i]
        sets.append((c["k"][-1] if i % 2 else "Grup %d" % i, dt.date(2026, 12, 21),
                     web_rows.chat_rows(c, dt.datetime(2026, 12, 18, 21, 40), own=i % len(c["k"]), step=5 + i % 9, us=i == 61, seq=i)))
    for st in states:
        wa2md.use_pack(st)
        for title, today, rows in sets:
            for no_media in (True, False):
                msgs = wa_web.build_messages(rows, title, today, no_media=no_media)
                if msgs:
                    last = msgs[-1]["dt"].date()
                    wa_web.filter_messages(msgs, last, None, 3)
                    wa_web.filter_messages(msgs, None, msgs[0]["dt"].date(), None)
                    wa_web.filter_messages(msgs, msgs[0]["dt"].date(), last, 1000)
        media_rows(dt.date(2026, 11, 16))
        for text in ("07.11.2026", "7/11/26", "BUGÜN", "Dün", "Perşembe", "SALI", "Salı", "Yesterday", "sunday", "Çarşamba",
                     "ÇARŞAMBA", "Okunmamış", "", "  cuma  ", "CUMARTESİ", "Pazartesi", "1.2.3", "01.02.20261"):
            for today in (dt.date(2026, 11, 16), dt.date(2024, 3, 1), dt.date(2025, 1, 2)):
                wa_web.parse_divider(text, today)
        for sid in ("true_0000000000@c.us_3EB0AB12CD34", "AC0001", "a_b", "___", "çğü_şöıİ12", "x" * 40, "false_g@g.us_ABCDEF_p@c.us"):
            wa_web.short_id(sid)
    wa2md.use_pack(None)


def media_rows(today):
    """Media with bundle keys: a file at hand (moved into the staging folder under its new name), a key without a
    file, one key used twice (the second use finds the file gone), an explicit own name."""
    img = lambda key: dict(web_rows.IMG, key=key)   # noqa: E731
    rows = [web_rows.row(1, stamp="[14:05, 14.11.2026] A: ", media=[img("K0"), img("K1"), img("K0")], text="üç görsel"),
            web_rows.row(2, meta="14:06", out=True, divider="14.11.2026", media=[{"kind": "document", "key": "K2", "label": '"x.pdf"'}]),
            web_rows.row(3, meta="14:07", divider="14.11.2026", media=[{"kind": "video", "key": "K9", "label": ""}])]
    with tempfile.TemporaryDirectory() as tmp:
        files = {}
        for key, ext in (("K0", ".jpg"), ("K2", ".pdf")):
            path = os.path.join(tmp, key + ".tmp")
            with open(path, "wb") as f:
                f.write(b"x")
            files[key] = (path, ext)
        files["K1"] = (os.path.join(tmp, "K1.tmp"), ".png")
        wa_web.build_messages(rows, "Medya", today, files, tmp, False, "Kendi Adım")


def main():
    for k in ("WA2MD_LANG", "WA2MD_PACKS"):
        os.environ.pop(k, None)
    for name in CONV:
        wrap(name)
    suite = unittest.defaultTestLoader.discover("tests")
    res = unittest.TextTestRunner(stream=io.StringIO(), verbosity=0).run(suite)
    drive()
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    with gzip.GzipFile(OUT, "wb", mtime=0) as gz:
        for r in RECS:
            gz.write((json.dumps(r, ensure_ascii=False, sort_keys=True) + "\n").encode("utf-8"))
    print("suite: ran=%d failures=%d errors=%d skipped=%d" % (res.testsRun, len(res.failures), len(res.errors), len(res.skipped)))
    print("web corpus: %s records=%d (%s) custom_packs=%d bytes=%d" % (
        os.path.relpath(OUT, ROOT), sum(COUNT.values()), ", ".join("%s=%d" % kv for kv in sorted(COUNT.items())),
        sum(1 for r in RECS if r["t"] == "pack"), os.path.getsize(OUT)))


if __name__ == "__main__":
    main()
