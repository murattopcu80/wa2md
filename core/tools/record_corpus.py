"""Parity recorder (issue #26): run the whole tests/ suite on the Python engine and record every Anonymizer
construction and call with its result, plus unit oracles of pure engine functions. The Rust core replays the record
and must be byte-identical (core/tests/parity.rs). Run from the repository root:

    python core/tools/record_corpus.py            # writes core/tests/data/corpus.jsonl.gz

All inputs are the repository's synthetic test data. One JSON object per line:
  {"t":"anon", "cfg":{...}, "chat":..., "msgs":[{"s":sender|null,"p":[[kind,val]..]|"l":[lines],"sys":bool}],
   "chat_no":..,"code":..,"extra":..,"group":..,
   "init":{"code","group","pack","dom","title_in_text","labels":{sender:label}} | "exc":name,
   "calls":[{"f":"text","s":..,"m":idx|{"s","p"|"l"}|null,"title":..,"cred":..,"count":..,"r":..}, {"f":"sender"..},
            {"f":"media_name"..}], "stats":{..}, "review":{key:[word,n,why,[examples]]}}
  {"t":"unit", "cfg":{...}, "f":name, "a":[args], "r":result}
cfg = the engine state before the call: lang, packs ("auto" or codes), pinned (set key 'tr+en@tr' or null),
missing (dictionary files not found), phonenumbers (optional package active: such records are not replayed).
"""
import gzip
import io
import json
import os
import sys
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
os.chdir(ROOT)
import wa2md  # noqa: E402
import packdata  # noqa: E402

OUT = os.path.join(ROOT, "core", "tests", "data", "corpus.jsonl.gz")
RECS, UNIT_SEEN, CUSTOM, UNIT_N = [], set(), {}, {}
UNIT_CAP = 6000
_SETS = {}


def set_key(pack):
    """Key of an exported pack set equal to this pack, or 'custom:<n>' (its JSON goes into a 'pack' record)."""
    if not _SETS:
        L = wa2md.wa2md_lang
        for key, js in packdata.all_packs(wa2md)["sets"].items():
            _SETS[json.dumps(js, sort_keys=True, ensure_ascii=False)] = key
    js = json.dumps(packdata.pack_json(wa2md, pack), sort_keys=True, ensure_ascii=False)
    if js in _SETS:
        return _SETS[js]
    if js not in CUSTOM:
        CUSTOM[js] = "custom:%d" % len(CUSTOM)
        RECS.append({"t": "pack", "key": CUSTOM[js], "pack": json.loads(js)})
    return CUSTOM[js]


def cfg():
    packs = wa2md.current_packs()
    return {"lang": wa2md.current_lang(), "packs": packs if packs == "auto" else list(packs),
            "pinned": set_key(wa2md._P) if wa2md._PINNED[0] else None,
            "missing": real_missing(), "phonenumbers": wa2md._phonenumbers is not None}


def real_missing():
    """Dictionary files the ENGINE did not find (its own state: tests replace wa2md.missing_name_lists to simulate a
    missing dictionary for the preflight message while the name lists stay loaded)."""
    wa2md.name_lists()
    return sorted(wa2md._LISTS["missing"])


def jmsg(m):
    d = {"s": m.get("sender")}
    if "parts" in m:
        d["p"] = [[k, v] for k, v in m["parts"]]
    elif "lines" in m:
        d["l"] = list(m["lines"])
    if m.get("system"):
        d["sys"] = True
    return d


_Orig = wa2md.Anonymizer


class Recording(_Orig):
    def __init__(self, chat, msgs, chat_no=1, code=None, extra=None, group=None):
        msgs = list(msgs)
        rec = {"t": "anon", "cfg": cfg(), "chat": chat, "msgs": [jmsg(m) for m in msgs], "chat_no": chat_no,
               "code": code, "extra": list(extra) if extra else None, "group": group, "calls": []}
        self.__dict__["_rec"], self.__dict__["_ids"] = rec, {id(m): i for i, m in enumerate(msgs)}
        self.__dict__["_keep"] = msgs
        RECS.append(rec)
        try:
            _Orig.__init__(self, chat, msgs, chat_no, code, extra, group)
        except Exception as e:  # noqa: BLE001
            rec["exc"] = type(e).__name__
            raise
        rec["init"] = {"code": self.code, "group": self.group, "pack": set_key(wa2md._P), "dom": self._dom,
                       "title_in_text": self.title_in_text,
                       "labels": {str(s): self.labels.get(s) for s in dict.fromkeys(m.get("sender") for m in msgs) if s}}
        self._snap()

    def _snap(self):
        self._rec["stats"] = dict(self.stats)
        self._rec["review"] = {k: [v[0], v[1], v[2], list(v[3])] for k, v in self.review.items()}

    def text(self, s, m=None, title=False, cred=True, count=False):
        call = {"f": "text", "s": s, "m": None if m is None else self._ids.get(id(m), None), "title": title,
                "cred": cred, "count": count}
        if m is not None and call["m"] is None:
            self._ids[id(m)] = call["m"] = len(self._ids) + 100000
            self._keep.append(m)
            call["mx"] = jmsg(m)
        outer = not self.__dict__.get("_in")
        self.__dict__["_in"] = True
        try:
            r = _Orig.text(self, s, m, title, cred, count)
        finally:
            if outer:
                self.__dict__["_in"] = False
        if outer:
            call["r"] = r
            self._rec["calls"].append(call)
            self._snap()
        return r

    def sender(self, s):
        r = _Orig.sender(self, s)
        self._rec["calls"].append({"f": "sender", "s": s, "r": r})
        return r

    def media_name(self, real):
        self.__dict__["_in"] = True
        try:
            r = _Orig.media_name(self, real)
        finally:
            self.__dict__["_in"] = False
        self._rec["calls"].append({"f": "media_name", "s": real, "r": r})
        self._snap()
        return r


def unit(name, conv_a=lambda a: list(a), conv_r=lambda r: r):
    fn = getattr(wa2md, name)

    def wrapper(*a, **kw):
        r = fn(*a, **kw)
        if not kw and UNIT_N.get(name, 0) < UNIT_CAP:
            try:
                key = (name, wa2md._P.code, wa2md._L.person_word, json.dumps(conv_a(a), ensure_ascii=False, sort_keys=True))
            except (TypeError, ValueError):
                key = None
            if key is not None and key not in UNIT_SEEN:
                UNIT_SEEN.add(key)
                UNIT_N[name] = UNIT_N.get(name, 0) + 1
                RECS.append({"t": "unit", "pack": set_key(wa2md._P), "f": name, "a": conv_a(a), "r": conv_r(r)})
        return r
    for attr in ("cache_clear",):
        if hasattr(fn, attr):
            setattr(wrapper, attr, getattr(fn, attr))
    setattr(wa2md, name, wrapper)


def msgs_arg(a):
    return [[jmsg(m) for m in a[0]], *a[1:]]


def main():
    wa2md.Anonymizer = Recording
    unit("_key")
    unit("_name_regex")
    unit("_iban_valid")
    unit("_tokens", conv_r=lambda r: [list(x) for x in r])
    unit("_ordinary")
    unit("_is_sector")
    unit("_is_strong_sector")
    unit("_concat_forms")
    unit("_part_combos")
    unit("_cred_like")
    unit("_next_line_value", conv_r=bool)
    unit("system_people", conv_r=lambda r: [list(x) for x in r])
    unit("group_only_event")
    unit("title_event_line")
    unit("split_line", conv_r=lambda r: [list(x) for x in r])
    unit("is_group", conv_a=msgs_arg)
    unit("detect_packs", conv_a=msgs_arg, conv_r=list)
    unit("mark_system_lines", conv_a=lambda a: [a[0], [jmsg(m) for m in a[1]], *a[2:]],
         conv_r=lambda r: [m.get("sender") for m in r])
    suite = unittest.defaultTestLoader.discover("tests")
    res = unittest.TextTestRunner(stream=io.StringIO(), verbosity=0).run(suite)
    os.makedirs(os.path.dirname(OUT), exist_ok=True)
    n = {}
    with gzip.GzipFile(OUT, "wb", mtime=0) as gz:
        for r in RECS:
            n[r["t"]] = n.get(r["t"], 0) + 1
            gz.write((json.dumps(r, ensure_ascii=False, sort_keys=True) + "\n").encode("utf-8"))
    calls = sum(len(r["calls"]) for r in RECS if r["t"] == "anon")
    print("suite: ran=%d failures=%d errors=%d skipped=%d" % (res.testsRun, len(res.failures), len(res.errors), len(res.skipped)))
    print("corpus: %s anon=%d calls=%d unit=%d custom_packs=%d bytes=%d" % (
        os.path.relpath(OUT, ROOT), n.get("anon", 0), calls, n.get("unit", 0), n.get("pack", 0), os.path.getsize(OUT)))


if __name__ == "__main__":
    main()
