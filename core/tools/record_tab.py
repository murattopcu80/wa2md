"""Parity recorder of the tab round (issue #26): runs the Python reference of the reader round (reader_ref.py, on
today's wa_web.py / wa2md.py; what of it is independent of the core is said there) over synthetic row sets and records
input and result. The Rust op `tab_round` replays
the record in the same order (the pack state of one round is the starting state of the next, in Python as in the
core) and must agree (core/tests/tab_parity.rs). Run from the repository root:

    python core/tools/record_tab.py               # writes core/tests/data/tab.jsonl.gz

One JSON object per line: {"t":"tab","name":..,"q":{the tab_round request},"raw":bool,"r":{expected reply fields},
"md": the Markdown today's path writes (absent without new messages), "meta": per new message {dt, own, s, mk}}.
"raw": the round ran with an anonymizer that leaves message text unmasked (the planted leak the check must catch).
`opts.md` in the recorded requests is an option the core no longer has (it returned its own Markdown); it is ignored.
Row sets: tools/web_rows.py (the web fixtures, invented chats of tests/fixtures/etkilesim_main.json, edge rows).
"""
import datetime as dt
import gzip
import json
import os
import shutil
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
os.chdir(ROOT)
for _k in ("WA2MD_LANG", "WA2MD_PACKS"):
    os.environ.pop(_k, None)
import wa2md  # noqa: E402
import wa_web  # noqa: E402
import reader_ref  # noqa: E402
import web_rows  # noqa: E402

OUT = os.path.join(ROOT, "core", "tests", "data", "tab.jsonl.gz")
RAW, LAST = [False], [None]
_Orig = wa2md.Anonymizer


class Capture(_Orig):
    """Keeps the last Anonymizer (its counts go into the record); with RAW set, message text stays unmasked: a text
    call from outside returns its input unchanged, and mask_chat (what render() calls) makes the sender and file name
    calls only, in the writer's order, as the core's test hook `round_unmasked_for_test` does."""

    def mask_chat(self, msgs, found=None, no_media=False):
        if not RAW[0]:
            return _Orig.mask_chat(self, msgs, found, no_media)
        people = []
        for m in msgs:
            if m["sender"] and m["sender"] not in people:
                people.append(m["sender"])
        people = [self.sender(p) for p in people]
        out = []
        for m in msgs:
            parts = [[k, v if k in ("text", "quote", "note") else None if k == "omitted"
                      else self.media_name(os.path.basename(v.replace("\\", "/")))] for k, v in wa2md.message_parts(m)]
            out.append({"s": None if m["sender"] is None else self.sender(m["sender"]), "parts": parts})
        return {"code": self.code, "people": people, "msgs": out}

    def __init__(self, *a, **kw):
        self.__dict__["_depth"] = 0
        _Orig.__init__(self, *a, **kw)
        LAST[0] = self

    def text(self, s, m=None, title=False, cred=True, count=False):
        if RAW[0] and not self.__dict__["_depth"]:
            return s
        self.__dict__["_depth"] += 1
        try:
            return _Orig.text(self, s, m, title, cred, count)
        finally:
            self.__dict__["_depth"] -= 1

    def media_name(self, real):
        self.__dict__["_depth"] += 1
        try:
            return _Orig.media_name(self, real)
        finally:
            self.__dict__["_depth"] -= 1


def hashes_of(rows, chat, today, lang):
    """[(iso, sha256)] of the real messages (to build boundaries); changes no pack state."""
    wa2md.init_lang(["--lang", lang])
    msgs = [m for m in wa_web.messages_from_rows(rows, chat, today, no_media=True) if m["sender"]]
    return [(m["dt"].strftime("%Y-%m-%dT%H:%M"), reader_ref.msg_hash(m)) for m in msgs]


def boundaries(h):
    """name -> (last5, last_iso): the boundary shapes of the reader for a chat with the message hashes `h`."""
    n = len(h)
    k = max(1, (n * 3) // 5)
    bogus = ["%064x" % i for i in range(5)]
    out = {"all-new": ([], "2000-01-01T00:00"),
           "none-time": (bogus, "2099-01-01T00:00"),
           "time": (bogus, h[k - 1][0]),
           "hash": ([x[1] for x in h[max(0, k - 5):k]], h[k - 1][0]),
           "hash-one": (bogus[:4] + [h[k - 1][1]], "2000-01-01T00:00"),
           "none-hash": ([x[1] for x in h[-5:]], h[-1][0])}
    if n >= 2:
        out["last-one"] = ([{"iso": x[0], "sha256": x[1]} for x in h[max(0, n - 6):n - 1]], h[n - 2][0])
    return out


def scenarios():
    T, chats = dt.date(2026, 12, 21), web_rows.invented_chats()
    out = []     # (name, lang, packs, chat, today, rows, kinds of boundary, raw)
    out.append(("fixtures", "tr", None, "Naime", dt.date(2026, 11, 16), web_rows.fixture_chat(), None, False))
    out.append(("fixtures-en", "en", None, "Naime", dt.date(2026, 11, 16), web_rows.fixture_chat(), ("all-new", "hash"), False))
    out.append(("fixtures-raw", "tr", None, "Naime", dt.date(2026, 11, 16), web_rows.fixture_chat(), ("all-new", "time"), True))
    for title, today, rows in web_rows.edge_rows():
        out.append(("edge-" + title, "tr", None, title, today, rows, ("all-new", "hash", "none-hash"), False))
    for j, i in enumerate((0, 3, 7, 19, 42, 61, 88, 133, 177, 205, 250, 311, 356, 399)):
        c = chats[i]
        group = j % 2 == 0
        title = "Zorblat Kervan %d" % i if group else c["k"][1]
        own = 0 if not group else i % len(c["k"])
        rows = web_rows.chat_rows(c, dt.datetime(2026, 12, 18, 21, 40), own=own, step=5 + i % 9, us=i == 61, extras=j % 3 != 1, seq=i)
        lang = "en" if j % 5 == 4 else "tr"
        packs = {6: "tr", 9: "en", 11: "tr,en"}.get(j)
        out.append(("chat-%d" % i, lang, packs, title, T, rows, None if j < 6 else ("hash", "time", "none-hash"), False))
        if j in (1, 2, 8):
            out.append(("chat-%d-raw" % i, lang, packs, title, T, rows, ("hash", "all-new"), True))
    # planted leaks that the real anonymizer leaves visible: the chat name used as a word in a message (the chat name
    # is masked only in the title and in system lines) and a long digit run that is not a phone number
    c = chats[5]
    rows = web_rows.chat_rows(c, dt.datetime(2026, 12, 20, 9, 0), extras=False, n=12, seq=5)
    rows.append(web_rows.row(5901, stamp="[11:58, 21.12.2026] %s: " % c["k"][1], author=c["k"][1], text="bu zorblat işi ne oldu"))
    out.append(("leak-title-word", "tr", None, "Zorblat Depo", T, rows, ("all-new", "hash"), False))
    rows = web_rows.chat_rows(c, dt.datetime(2026, 12, 20, 9, 0), extras=False, n=12, seq=6)
    rows.append(web_rows.row(6901, stamp="[11:58, 21.12.2026] %s: " % c["k"][1], author=c["k"][1], text="sipariş kodu 48151623 4211 oldu"))
    out.append(("leak-digits", "tr", None, "Vexlar Depo", T, rows, ("all-new", "time"), False))
    kinds = ("image", "video", "audio", "gif", "document")
    rows = [web_rows.row(7000 + i, stamp=None if i % 2 else "[10:%02d, 21.12.2026] %s: " % (i, c["k"][i % 2]), meta="10:%02d" % i,
                         divider="21.12.2026", out=i % 2 == 0, author=None if i % 2 == 0 else c["k"][1], text="" if i % 2 else "dosya %d" % i,
                         media=[{"kind": k, "key": None, "mime": None, "label": ""} for k in kinds[i % 5:i % 5 + 1 + i % 3]]) for i in range(10)]
    out.append(("media-kinds", "tr", None, "Vexlar Kayıt", T, rows, ("all-new", "hash", "time"), False))
    big = [m for i in (11, 12, 13, 14, 15, 16, 17, 18) for m in chats[i]["m"]][:200]
    rows = web_rows.chat_rows({"k": chats[11]["k"], "m": [[w % len(chats[11]["k"]), t] for w, t in big]}, dt.datetime(2026, 12, 1, 8, 0),
                              step=3, seq=900)
    out.append(("bench-200", "tr", None, "Vexlar Kervan", T, rows, ("all-new",), False))
    return out


def run(name, lang, packs, chat, today, rows, last5, last_iso, raw):
    tmp = tempfile.mkdtemp(prefix="wa2md-tab-")
    try:
        stage = os.path.join(tmp, "stage")
        os.makedirs(stage)
        part = {"format": "wa-web-bundle", "version": 2, "session": "s0", "part": 1, "total": 1, "final": True,
                "chat": chat, "today": today.isoformat(), "opts": {"noMedia": True}, "rows": rows}
        with open(os.path.join(stage, "wa-bundle-x-s0-001.json"), "w", encoding="utf-8") as f:
            json.dump(part, f, ensure_ascii=False)
        RAW[0], LAST[0] = raw, None
        try:
            old = {x["sha256"] if isinstance(x, dict) else x for x in last5}
            r = reader_ref.round_ref(stage, last_iso, old, os.path.join(tmp, "out"), lang, packs)
        finally:
            RAW[0] = False
        if r["state"] == "error":
            raise RuntimeError("%s: import failed" % name)
        rec = {"t": "tab", "name": name, "raw": raw,
               "q": {"op": "tab_round", "rows": rows, "chat": chat, "today": today.isoformat(), "lang": lang,
                     "packs": packs.split(",") if packs else None, "boundary": {"last5": last5, "last_iso": last_iso}, "opts": {"md": True}}}
        if r["state"] != "none":
            rec["md"], rec["meta"] = r.pop("md"), r.pop("meta", None)
            r["n_real"] = r.pop("headers")
            r["stats"] = dict(LAST[0].stats)
            r["review_count"] = len(LAST[0].review)
        rec["r"] = r
        return rec
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def main():
    os.environ["XDG_STATE_HOME"] = tempfile.mkdtemp(prefix="wa2md-state-")
    wa2md.Anonymizer = Capture
    recs, states = [], {}
    try:
        for name, lang, packs, chat, today, rows, kinds, raw in scenarios():
            h = hashes_of(rows, chat, today, lang)
            for kind, (last5, last_iso) in boundaries(h).items():
                if kinds is None or kind in kinds:
                    rec = run("%s/%s" % (name, kind), lang, packs, chat, today, rows, last5, last_iso, raw)
                    recs.append(rec)
                    key = rec["r"]["state"] + ("-raw" if raw else "") + (":" + rec["r"]["boundary_kind"])
                    states[key] = states.get(key, 0) + 1
    finally:
        shutil.rmtree(os.environ["XDG_STATE_HOME"], ignore_errors=True)
    with gzip.GzipFile(OUT, "wb", mtime=0) as gz:
        for r in recs:
            gz.write((json.dumps(r, ensure_ascii=False, sort_keys=True) + "\n").encode("utf-8"))
    print("tab corpus: %s records=%d (%s) bytes=%d" % (os.path.relpath(OUT, ROOT), len(recs),
                                                       ", ".join("%s=%d" % kv for kv in sorted(states.items())), os.path.getsize(OUT)))


if __name__ == "__main__":
    main()
