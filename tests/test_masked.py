"""The masked WhatsApp Web path without a browser (issue #26): the payload contract of the core's `tab_round`, the
Markdown `wa_web.write_masked` writes from it (byte for byte what `import` writes for the same rows), `wa_web.tab_round`
against a scripted page object, and the proof that writing needs no masking engine (`wasmtime` blocked).
The browser side (collector mask mode, the core in the page, CSP) is tests/test_browser_masked.py. Invented data only."""
import base64
import contextlib
import datetime as dt
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, ROOT)
sys.path.insert(0, os.path.join(ROOT, "core", "tools"))
import wa2md  # noqa: E402
import wa_web  # noqa: E402
import web_rows  # noqa: E402  (the rows the collector gives for tests/fixtures/web/, a transcript)

try:
    import wasmtime
except ImportError:  # pragma: no cover
    wasmtime = None

RAW = ("Naime", "Deniz", "Mehmet", "rapor", "AC0000", "0532", "naime.test@example.org")


def page_core():
    """A fresh instance of the committed module, driven as the page drives it (C ABI, one request per call): the host's
    own instance (wa2md_core) and its pack state stay untouched. -> call(request dict) -> reply dict"""
    engine = wasmtime.Engine()
    store = wasmtime.Store(engine)
    ex = wasmtime.Instance(store, wasmtime.Module(engine, wa_web.read_core()), []).exports(store)

    def call(q):
        data = json.dumps(q, ensure_ascii=False).encode("utf-8")
        ptr = ex["wa2md_alloc"](store, len(data))
        ex["memory"].write(store, data, ptr)
        packed = ex["wa2md_call"](store, ptr, len(data))
        rptr, rlen = (packed >> 32) & 0xFFFFFFFF, packed & 0xFFFFFFFF
        return json.loads(bytes(ex["memory"].read(store, rptr, rptr + rlen)))
    return call


def fixture_rows():
    rows = [dict(r) for r in web_rows.fixture_chat()]
    rows[0]["text"] = "Merhaba, ben Naime. Numaram 0532 000 00 00, e-posta naime.test@example.org"
    return rows


def round_of(rows, lang, chat="Naime", **extra):
    q = {"op": "tab_round", "rows": rows, "chat": chat, "today": "2026-11-16", "lang": lang, "packs": None, "opts": {}}
    q.update(extra)
    p = page_core()(q)
    p["lang"], p["packs"] = lang, None
    return p


@contextlib.contextmanager
def lang_of(lang):
    wa2md.init_lang(["--lang", lang])
    try:
        yield
    finally:
        wa2md.reset_lang()


def import_md(rows, lang, tmp, chat="Naime", **kw):
    """What today's path writes: `import` (anonymized, --no-media) of a bundle with these rows. -> (md bytes, console)"""
    stage = os.path.join(tmp, "stage")
    os.makedirs(stage)
    part = {"format": "wa-web-bundle", "version": 2, "session": "s0", "part": 1, "total": 1, "final": True, "chat": chat,
            "today": "2026-11-16", "opts": {"noMedia": True}, "rows": rows}
    with open(os.path.join(stage, "wa-bundle-x-s0-001.json"), "w", encoding="utf-8") as f:
        json.dump(part, f, ensure_ascii=False)
    out = io.StringIO()
    with lang_of(lang), contextlib.redirect_stdout(out), contextlib.redirect_stderr(out):
        res = wa_web.import_bundles([stage], os.path.join(tmp, "old"), anonim=True, no_media=True,
                                    review_dir=os.path.join(tmp, "review"), **kw)
        code = wa2md.output_labels().chat.format(n=1)
    assert res == (1, 0), out.getvalue()
    with open(os.path.join(tmp, "old", code, code + ".md"), "rb") as f:
        return f.read(), out.getvalue()


@unittest.skipUnless(wasmtime, "wasmtime is not installed")
class PayloadAndMarkdown(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="wa2md-masked-")
        self._state = os.environ.get("XDG_STATE_HOME")
        os.environ["XDG_STATE_HOME"] = os.path.join(self.tmp, "state")

    def tearDown(self):
        if self._state is None:
            os.environ.pop("XDG_STATE_HOME", None)
        else:
            os.environ["XDG_STATE_HOME"] = self._state
        shutil.rmtree(self.tmp, ignore_errors=True)

    def write(self, payload, sub="new"):
        out = io.StringIO()
        with lang_of(payload["lang"]), contextlib.redirect_stdout(out):
            path = wa_web.write_masked(payload, os.path.join(self.tmp, sub))
        with open(path, "rb") as f:
            return path, f.read(), out.getvalue()

    def test_markdown_is_byte_identical_to_import(self):
        cases = [("tr", {}, {}), ("en", {}, {}),
                 ("tr", {"from": "2026-11-15"}, {"date_from": dt.date(2026, 11, 15)}),
                 ("en", {"max": 5}, {"max_messages": 5}),
                 ("tr", {"from": "2026-11-14", "to": "2026-11-14", "max": 7},
                  {"date_from": dt.date(2026, 11, 14), "date_to": dt.date(2026, 11, 14), "max_messages": 7})]
        for n, (lang, select, kw) in enumerate(cases):
            with self.subTest(lang=lang, select=select):
                tmp = os.path.join(self.tmp, "c%d" % n)
                old, console_old = import_md(fixture_rows(), lang, tmp, **kw)
                p = round_of(fixture_rows(), lang, select=select)
                self.assertEqual(p["state"], "new", p)
                path, new, console_new = self.write(p, "c%d/new" % n)
                self.assertEqual(new, old)
                code = "Sohbet-1" if lang == "tr" else "Chat-1"
                self.assertEqual(os.path.relpath(path, os.path.join(self.tmp, "c%d" % n, "new")), os.path.join(code, code + ".md"))
                # the console: the same count line as today; the review list is replaced by its count
                word = "maskelenen:" if lang == "tr" else "masked:"
                line = lambda text: [l for l in text.splitlines() if word in l]
                self.assertEqual(line(console_new), line(console_old))
                self.assertTrue(line(console_new))
                self.assertFalse(os.path.exists(os.path.join(tmp, "new", "review")))

    def test_payload_contract_and_nothing_raw_in_it(self):
        p = round_of(fixture_rows(), "tr", select={}, opts={"media": True})
        self.assertLessEqual(set(p), {"state", "n_new", "boundary_kind", "collected", "last_iso", "first_iso", "last5", "n_real",
                                      "review_count", "stats", "pack", "leak", "chat", "lang", "packs"})
        self.assertEqual((p["state"], p["boundary_kind"], p["leak"]), ("new", "select", 0))
        self.assertEqual(p["n_new"], p["n_real"])
        self.assertIsInstance(p["review_count"], int)
        self.assertEqual(set(p["chat"]), {"code", "people", "msgs"})
        for i, m in enumerate(p["chat"]["msgs"], 1):
            self.assertEqual(set(m), {"dt", "s", "own", "mk", "mf", "k", "parts"})
            self.assertRegex(m["k"], r"^%d-\d{12}-(0|[a-z+]+)$" % i)
            self.assertEqual(len(m["mf"]), len(m["mk"]))
        self.assertTrue(all(len(x["sha256"]) == 64 for x in p["last5"]))
        text = json.dumps(p, ensure_ascii=False)
        for raw in RAW:
            self.assertNotIn(raw, text)
        self.assertIn("[telefon]", text)

    def test_boundary_round_then_nothing_new(self):
        first = round_of(fixture_rows(), "tr", boundary={"last5": [], "last_iso": "2026-11-14T14:20"})
        self.assertEqual((first["state"], first["boundary_kind"]), ("new", "time"))
        self.assertEqual(first["first_iso"], "2026-11-14T14:21")
        again = round_of(fixture_rows(), "tr", boundary={"last5": first["last5"], "last_iso": first["last_iso"]})
        self.assertEqual((again["state"], again["n_new"], again["boundary_kind"]), ("none", 0, "hash"))
        self.assertNotIn("chat", again)

    def test_a_leak_is_a_state_without_the_chat_and_cannot_be_written(self):
        # a word of the chat name inside a message is masked and the round goes through (issue #35) ...
        rows = fixture_rows()
        rows[1]["text"] = "bu zorblat işi ne oldu, https://www.example.com/urun-p-41234567"
        p = round_of(rows, "tr", chat="Zorblat Depo", select={})
        self.assertEqual((p["state"], p["leak"], p["cleared"], p["hidden"]), ("new", 0, 2, 0), {k: v for k, v in p.items() if k != "chat"})
        _, md, console = self.write(p, "cleared")
        self.assertIn("bu [başlık] işi ne oldu, https://www.example.com/urun-p-[no]", md.decode("utf-8"))
        self.assertIn("2", [l for l in console.splitlines() if "sızıntı denetimi" in l][0])
        # ... but a hit outside the messages (the title word is the label of every sender) refuses the chat
        p = round_of(fixture_rows(), "tr", chat="Kişi Depo", select={})
        self.assertEqual(p["state"], "leak", p)
        self.assertGreater(p["leak"], 0)
        self.assertNotIn("chat", p)
        with self.assertRaises(ValueError):
            wa_web.write_masked(p, os.path.join(self.tmp, "x"))
        self.assertFalse(os.path.exists(os.path.join(self.tmp, "x")))


CANNED = {"state": "new", "n_new": 2, "n_real": 2, "review_count": 3, "stats": {"phone": 1, "sender": 2}, "pack": "tr@en",
          "lang": "en", "packs": None, "media_files": {"media-2": "media-2.png", "media-5": "media-5.mp4"},
          "chat": {"code": "Chat-1", "people": ["Person 1", "Person 2"], "msgs": [
              {"dt": "2026-11-14T14:05", "s": "Person 1", "own": False, "mk": [], "mf": [], "k": "1-202611141405-0",
               "parts": [["quote", "Person 2: hello"], ["text", "call me on [phone]"]]},
              {"dt": "2026-11-14T14:06", "s": None, "own": False, "mk": [], "mf": [], "k": "2-202611141406-0",
               "parts": [["text", "Person 2 joined"]]},
              {"dt": "2026-11-15T09:00", "s": "Person 2", "own": True, "mk": ["image", "image", "video", "document"],
               "mf": ["media-2", None, "media-5", None], "k": "3-202611150900-image+image+video+document",
               "parts": [["omitted", None], ["text", "photos"]]}]}}


def with_attachments():
    """CANNED as a round with all attachments gives it (issue #34): extensions, reasons, a sticker, a masked transcript."""
    p = json.loads(json.dumps(CANNED))
    p["media_files"] = {"media-2": "media-2.png", "media-5": "media-5.mp4", "media-6": "media-6.pdf"}
    m = p["chat"]["msgs"][2]
    m.update(mk=["image", "image", "video", "document", "audio", "sticker"], mf=["media-2", None, "media-5", "media-6", None, None],
             mx=["png", None, "mp4", "pdf", "ogg", None], mr=[None, "failed", None, None, "too_large", "off"],
             parts=[["omitted", None], ["text", "photos"], ["transcript", "offer of [company]\nsecond line", 3]])
    return p


class WriteWithoutEngine(unittest.TestCase):
    """write_masked formats a payload: it must work where no masking engine can be loaded (the live reader's Python
    has Playwright but no wasmtime)."""
    SCRIPT = r"""
import contextlib, io, json, os, sys
class Block:
    def find_spec(self, name, path=None, target=None):
        if name == "wasmtime" or name.startswith("wasmtime."):
            raise ImportError("wasmtime is blocked in this test")
sys.meta_path.insert(0, Block())
sys.path.insert(0, sys.argv[1])
import wa_web, wa2md_core
payload = json.load(open(sys.argv[2], encoding="utf-8"))
buf = io.StringIO()
with contextlib.redirect_stdout(buf):
    path = wa_web.write_masked(payload, sys.argv[3], sys.argv[4] if len(sys.argv) > 4 else None)
assert "wasmtime" not in sys.modules and not wa2md_core._CORE, "the engine was loaded"
print(json.dumps({"path": path, "console": buf.getvalue()}))
"""

    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="wa2md-masked-")

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def run_blocked(self, payload, media_dir=None):
        src = os.path.join(self.tmp, "payload.json")
        with open(src, "w", encoding="utf-8") as f:
            json.dump(payload, f)
        env = {k: v for k, v in os.environ.items() if k not in ("WA2MD_LANG", "WA2MD_PACKS")}
        env["PYTHONIOENCODING"] = "utf-8"
        r = subprocess.run([sys.executable, "-c", self.SCRIPT, ROOT, src, os.path.join(self.tmp, "out")] + ([media_dir] if media_dir else []),
                           capture_output=True, text=True, encoding="utf-8", env=env)
        self.assertEqual(r.returncode, 0, r.stderr[-800:])
        return json.loads(r.stdout.strip().splitlines()[-1])

    def test_markdown_from_a_payload_with_wasmtime_blocked(self):
        got = self.run_blocked(CANNED)
        with open(got["path"], encoding="utf-8", newline="") as f:
            md = f.read()
        self.assertEqual(md, "# Chat-1\n\n- Participants: Person 1, Person 2\n- Message count: 2\n"
                             "- Date range: 2026-11-14 – 2026-11-15\n\n## 2026-11-14\n\n**Person 1** 14:05\n"
                             "> Person 2: hello\n\ncall me on [phone]\n\n_14:06 – Person 2 joined_\n\n## 2026-11-15\n\n"
                             "**Person 2** 09:00\n_(media not included)_  \nphotos\n")
        self.assertIn("masked: sender 2, phone 1", got["console"])
        self.assertIn("suspect remaining: 3 words", got["console"])
        self.assertIn("Language packs (auto, from the chat text): tr", got["console"])
        self.assertEqual(sorted(os.listdir(os.path.dirname(got["path"]))), ["Chat-1.md"])   # no review file, no media folder

    def test_media_files_move_under_their_neutral_names(self):
        media = os.path.join(self.tmp, "media-in")
        os.makedirs(media)
        for name in ("media-2.png", "media-5.mp4"):
            with open(os.path.join(media, name), "wb") as f:
                f.write(b"x")
        got = self.run_blocked(CANNED, media)
        folder = os.path.dirname(got["path"])
        self.assertEqual(sorted(os.listdir(os.path.join(folder, "media"))), ["media-2.png", "media-5.mp4"])
        self.assertEqual(os.listdir(media), [])
        with open(got["path"], encoding="utf-8") as f:
            md = f.read()
        self.assertIn("**Person 2** 09:00\n![](media/media-2.png)  \n[media-5.mp4](media/media-5.mp4)  \nphotos\n", md)
        with open(os.path.join(folder, "attachments.md"), encoding="utf-8") as f:
            manifest = f.read()
        self.assertIn("| media-2.png | image | copied, check by hand |", manifest)
        self.assertIn("| media-5.mp4 | video | copied, check by hand |", manifest)
        self.assertIn("2 media copied, 1 media missing", got["console"])      # the second image; a document is never read

    def test_all_attachments_show_type_and_neutral_name_at_their_place(self):
        media = os.path.join(self.tmp, "media-in")
        os.makedirs(media)
        for name in with_attachments()["media_files"].values():
            with open(os.path.join(media, name), "wb") as f:
                f.write(b"x")
        got = self.run_blocked(with_attachments(), media)
        folder = os.path.dirname(got["path"])
        self.assertEqual(sorted(os.listdir(os.path.join(folder, "media"))), ["media-2.png", "media-5.mp4", "media-6.pdf"])
        with open(got["path"], encoding="utf-8") as f:
            md = f.read()
        self.assertTrue(md.endswith(
            "**Person 2** 09:00\n![](media/media-2.png)  \n[photo]  \n[video: mp4] [media-5.mp4](media/media-5.mp4)  \n"
            "[document: pdf] [media-6.pdf](media/media-6.pdf)  \n[audio: ogg]  \n[sticker]  \nphotos  \n"
            "[text of the document]\n\n> offer of [company]\n> second line\n"), md)
        with open(os.path.join(folder, "attachments.md"), encoding="utf-8") as f:
            self.assertIn("| media-6.pdf | PDF | copied, check by hand |", f.read())
        self.assertIn("3 media copied, 2 media missing", got["console"])      # the sticker was not asked for ("off")

    def test_a_payload_without_a_chat_is_refused(self):
        for state in ("none", "leak", "mismatch"):
            with self.assertRaises(ValueError):
                wa_web.write_masked({"state": state, "n_new": 0}, os.path.join(self.tmp, "no"))
        self.assertFalse(os.path.exists(os.path.join(self.tmp, "no")))


class ScriptedPage:
    """A page object for wa_web.tab_round: answers the three scripts it evaluates; records what it was given."""
    def __init__(self, parts, status, batches=None):
        self.parts = [json.dumps(p) for p in parts]
        self.status = status
        self.calls = []
        self.waited = 0

    def evaluate(self, js, arg=None):
        self.calls.append((js, arg))
        if js is wa_web._RUN_JS:
            return True
        if js is wa_web._POLL_JS:
            out, self.parts = self.parts[:2], self.parts[2:]
            return {"done": not self.parts, "parts": out}
        if js is wa_web._STATUS_JS:
            return self.status
        if js is wa_web._PIECE_JS and not arg["end"]:
            time.sleep(getattr(self, "piece_sleep", 0))
            return base64.b64encode(self.big[arg["from"]:arg["from"] + arg["bytes"]]).decode("ascii")
        return None

    def wait_for_timeout(self, ms):
        self.waited += ms


def part(no, **kw):
    return dict({"format": "wa-web-bundle", "version": 2, "session": "s1", "part": no, "final": False}, **kw)


DONE = {"state": "done", "error": None, "stopped": False,
        "results": [{"error": None, "rows": 3, "media": 2, "missing": 1, "emptyRows": 0, "round": "new"}]}
PNG = base64.b64encode(b"\x89PNG\r\n\x1a\n").decode()


class TabRoundWithScriptedPage(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="wa2md-masked-")

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def reply(self):
        return {k: v for k, v in CANNED.items() if k not in ("lang", "packs", "media_files")}

    def test_reply_media_and_the_core_as_an_argument(self):
        media = os.path.join(self.tmp, "m")
        # the page sends the masked reply first and media only after it (and only for a `new` reply)
        page = ScriptedPage([part(1, final=True, masked=True, rowCount=3, emptyRows=0, round=self.reply(), end="from", gaps=0,
                                  oldest="2026-11-13", startReached=True),
                             part(2, media=[{"key": "media-1", "mime": "image/png", "b64": PNG},
                                            {"key": "media-2", "mime": "image/png", "b64": PNG},
                                            {"key": "../evil", "mime": "image/png", "b64": PNG}]),
                             part(3, media=[{"key": "media-5", "mime": "video/mp4", "b64": PNG}])], DONE)
        p = wa_web.tab_round(page, "Some Chat", boundary={"last5": [], "last_iso": "2026-11-14T00:00"}, lang="en",
                             media_dir=media, date_from=dt.date(2026, 11, 14), poll_ms=1, core=b"\0asm-test")
        self.assertEqual(p["state"], "new")
        self.assertEqual(p["media_files"], {"media-2": "media-2.png", "media-5": "media-5.mp4"})
        self.assertEqual(sorted(os.listdir(media)), ["media-2.png", "media-5.mp4"])     # media-1: no message refers to it
        self.assertEqual(os.stat(os.path.join(media, "media-2.png")).st_mode & 0o077, 0 if os.name != "nt" else os.stat(os.path.join(media, "media-2.png")).st_mode & 0o077)
        self.assertEqual(p["collect"], {"rows": 3, "emptyRows": 0, "unreadRows": 0, "cutRows": 0, "unsureDays": 0, "part": 1, "olderOnPhone": False,
                                        "stopped": False, "complete": True, "end": "from", "oldest": "2026-11-13",
                                        "gaps": 0, "media": 2, "missing": 1, "run_stopped": False})
        (js, opts), = [c for c in page.calls if c[0] is wa_web._RUN_JS]
        self.assertEqual(base64.b64decode(opts["mask"]["core"]), b"\0asm-test")           # bytes travel as an argument
        self.assertEqual(opts["chats"], ["Some Chat"])
        self.assertEqual((opts["from"], opts["noMedia"], opts["mask"]["boundary"]["last_iso"]), ("2026-11-14", False, "2026-11-14T00:00"))
        self.assertNotIn("seal", opts)
        source = page.calls[0][0]                                                        # the injected collector source
        self.assertIn("__waCollect", source)
        self.assertNotIn(opts["mask"]["core"], source)

    def test_a_round_whose_start_is_not_shown_is_not_complete(self):
        """Issue #46: the state stays (the caller can go on), `complete` says it."""
        for reached in ({"startReached": False}, {}):
            page = ScriptedPage([part(1, final=True, masked=True, rowCount=3, round=self.reply(), end="waited", oldest="2026-11-14", **reached)], DONE)
            p = wa_web.tab_round(page, "Some Chat", lang="en", poll_ms=1, core=b"x")
            c = p["collect"]
            self.assertEqual((p["state"], c["complete"], c.get("end"), c.get("oldest"), c.get("gaps")), ("new", False, "waited", "2026-11-14", 0))

    def export(self, lang="en", state="new", **collect):
        reply = self.reply() if state == "new" else {"state": "none", "n_new": 0}
        payload = dict(reply, lang=lang, packs=None, media_files={}, collect=dict({"complete": False, "end": "waited", "oldest": "2026-11-14"}, **collect))
        args = mock.Mock(no_media=True, out=self.tmp, date_from=None, date_to=None, max_messages=0, extra_names=None)
        with mock.patch.object(wa_web, "tab_round", return_value=payload), mock.patch.object(wa2md, "current_lang", return_value=lang), \
                contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()) as e:
            wa_web._export_masked(None, "Some Chat", args, 1, 1)
        return e.getvalue()

    def test_export_warns_when_the_start_is_not_shown(self):
        self.assertIn("not certain that the chat was read back to the asked start (waited; read back to: 2026-11-14)", self.export())
        self.assertIn("not certain that the chat was read back", self.export(state="none", end="phone"))
        self.assertIn("istenen başlangıca kadar okunduğu kesin değil (waited; geriye doğru okunan gün: 2026-11-14)", self.export("tr"))
        self.assertNotIn("not certain that", self.export(complete=True, end="from"))
        self.assertNotIn("not certain that", self.export(end=None))      # a checkpoint: said by its own note

    def test_the_count_of_unread_rows_is_the_one_the_page_made(self):
        page = ScriptedPage([part(1, final=True, masked=True, rowCount=3, round=self.reply(), unreadRows=4, cutRows=2)], DONE)
        p = wa_web.tab_round(page, "Some Chat", lang="en", poll_ms=1, core=b"x")
        self.assertEqual((p["collect"]["unreadRows"], p["collect"]["cutRows"]), (4, 2))

    def test_the_kinds_of_unread_rows_pass_only_as_names_and_numbers(self):
        """Issue #50: collect.unreadKinds is {signature: rows}; what is not a plain signature or a positive whole number is dropped."""
        good = {"msg-container,msg-meta,tail-in": 35, "ptt_audio_body,ptt-message-waveform": 2, "-": 1, "+": 3}
        bad = {"Gizli anket": 1, "a@b.example": 2, "x" * 400: 1, "msg-meta": "3", "poll-bubble": -1, "tail-in": 0, "tail-out": True, "": 4}
        for sent, want in ((dict(good, **bad), good), ({}, None), (None, None), ("msg-meta", None), ([["msg-meta", 1]], None),
                            ({"k-%s" % chr(97 + i): i + 1 for i in range(13)}, {"k-%s" % chr(97 + i): i + 1 for i in range(2, 13)})):
            page = ScriptedPage([part(1, final=True, masked=True, rowCount=3, round=self.reply(), unreadRows=37, unreadKinds=sent)], DONE)
            c = wa_web.tab_round(page, "Some Chat", lang="en", poll_ms=1, core=b"x")["collect"]
            self.assertEqual(c.get("unreadKinds"), want, sent)

    def test_all_attachments_are_asked_for_and_stored_under_neutral_names(self):
        media = os.path.join(self.tmp, "m")
        reply = {k: v for k, v in with_attachments().items() if k not in ("lang", "packs", "media_files")}
        reply["chat"]["msgs"][2]["mx"][0] = "../x"          # not an extension: the media type decides
        item = lambda key, mime: {"key": key, "mime": mime, "b64": PNG}
        page = ScriptedPage([part(1, final=True, masked=True, rowCount=3, round=reply),
                             part(2, media=[item("media-2", "image/png"), item("media-5", "video/mp4"),
                                            item("media-6", "application/octet-stream")])], DONE)
        p = wa_web.tab_round(page, "Some Chat", lang="en", media_dir=media, poll_ms=1, core=b"x",
                             attachments={"max_mb": 25, "kinds": ["document", "audio", "video", "image"], "wait_seconds": 90},
                             transcripts={"3-202611150900-document": {"0": "text"}})
        self.assertEqual(p["media_files"], {"media-2": "media-2.png", "media-5": "media-5.mp4", "media-6": "media-6.pdf"})
        self.assertEqual(sorted(os.listdir(media)), ["media-2.png", "media-5.mp4", "media-6.pdf"])
        (_, opts), = [c for c in page.calls if c[0] is wa_web._RUN_JS]
        self.assertEqual(opts["attachments"], {"maxMb": 25, "kinds": ["document", "audio", "video", "image"], "waitSec": 90})
        self.assertEqual(opts["mask"]["transcripts"], {"3-202611150900-document": {"0": "text"}})
        with self.assertRaises(ValueError):
            wa_web.tab_round(ScriptedPage([], DONE), "Some Chat", core=b"x", transcripts={"1-202611150900-document": {"0": "text"}})
        # a big file is announced with its size and read in pieces; one that is cut off is not kept
        for have, files in ((7, {"media-5": "media-5.mp4"}), (6, {})):
            page = ScriptedPage([part(1, final=True, masked=True, rowCount=3, round=reply),
                                 part(2, media=[{"key": "media-5", "mime": "video/mp4", "size": 7}])], DONE)
            page.big = b"1234567"[:have]
            big = os.path.join(self.tmp, "big-%d" % have)
            with mock.patch.object(wa_web, "_PIECE", 3):
                p = wa_web.tab_round(page, "Some Chat", lang="en", media_dir=big, poll_ms=1, core=b"x", attachments={"max_mb": 400, "total_mb": 900})
            self.assertEqual((p["media_files"], os.listdir(big)), (files, list(files.values())))
            self.assertEqual([c[1]["end"] for c in page.calls if c[0] is wa_web._PIECE_JS][-1], True)        # the page lets it go
            (_, opts), = [c for c in page.calls if c[0] is wa_web._RUN_JS]
            self.assertEqual(opts["attachments"], {"maxMb": 400, "totalMb": 900, "pieces": True, "kinds": None, "waitSec": None})
        # a read that raises leaves no part of the file and still lets the page's copy go
        page = ScriptedPage([part(1, final=True, masked=True, rowCount=3, round=reply),
                             part(2, media=[{"key": "media-5", "mime": "video/mp4", "size": 7}])], DONE)
        page.big = None
        big = os.path.join(self.tmp, "big-gone")
        with self.assertRaises(TypeError):
            wa_web.tab_round(page, "Some Chat", lang="en", media_dir=big, poll_ms=1, core=b"x", attachments={"max_mb": 400})
        self.assertEqual((os.listdir(big), page.calls[-1][0] is wa_web._PIECE_JS and page.calls[-1][1]["end"]), ([], True))
        # the time a big file takes is not the time of the round
        page = ScriptedPage([part(1, final=True, masked=True, rowCount=3, round=reply), part(2), part(3, media=[{"key": "media-5", "mime": "video/mp4", "size": 7}]), part(4)], DONE)
        page.big, page.piece_sleep = b"1234567", 0.3
        with mock.patch.object(wa_web, "_PIECE", 3):
            p = wa_web.tab_round(page, "Some Chat", lang="en", media_dir=os.path.join(self.tmp, "big-slow"), poll_ms=1, core=b"x", timeout=0.5, attachments={"max_mb": 400})
        self.assertEqual(p["media_files"], {"media-5": "media-5.mp4"})
        for kinds in ([], "audio", ["documents"]):
            with self.assertRaises(ValueError):
                wa_web.tab_round(ScriptedPage([], DONE), "Some Chat", core=b"x", attachments={"kinds": kinds})
        # off by default: the page gets no such option
        page = ScriptedPage([part(1, final=True, masked=True, rowCount=3, round=self.reply())], DONE)
        wa_web.tab_round(page, "Some Chat", lang="en", poll_ms=1, core=b"x")
        (_, opts), = [c for c in page.calls if c[0] is wa_web._RUN_JS]
        self.assertIsNone(opts["attachments"])
        with self.assertRaises(ValueError):
            wa_web.tab_round(page, "Some Chat", poll_ms=1, core=b"x", attachments={"max": 3})      # a typing error is not silent

    def test_no_media_file_is_stored_without_a_new_final_reply(self):
        media = os.path.join(self.tmp, "m")
        item = {"key": "media-2", "mime": "image/png", "b64": PNG}
        refused = {k: v for k, v in self.reply().items() if k != "chat"}
        refused["state"] = "leak"
        run = lambda parts, status=DONE: wa_web.tab_round(ScriptedPage(parts, status), "Some Chat", lang="en", media_dir=media,
                                                          poll_ms=1, core=b"x")
        # a refused chat: media around its reply is dropped (the collector sends none)
        p = run([part(1, media=[item]), part(2, final=True, masked=True, rowCount=3, round=refused), part(3, media=[item])])
        self.assertEqual((p["state"], p["media_files"], os.listdir(media)), ("leak", {}, []))
        # a collection that ends without a final reply: the checkpoint is salvaged without media
        with self.assertRaises(wa_web.TabRoundError) as c:
            run([part(1, snapshot=True, masked=True, rowCount=2, round=self.reply()), part(2, media=[item])],
                {"state": "error", "error": "TypeError", "stopped": False, "results": []})
        self.assertEqual((c.exception.partial["state"], c.exception.partial["media_files"], os.listdir(media)), ("new", {}, []))
        # media that arrived before a `new` final reply is stored once that reply is here
        p = run([part(1, media=[item]), part(2, final=True, masked=True, rowCount=3, round=self.reply())])
        self.assertEqual((p["state"], p["media_files"], os.listdir(media)), ("new", {"media-2": "media-2.png"}, ["media-2.png"]))

    def test_a_part_with_rows_a_seal_or_a_chat_name_is_refused(self):
        for bad in ({"rows": []}, {"sealed": {}}, {"chat": "Some Chat"}):
            page = ScriptedPage([part(1, final=True, **bad)], DONE)
            with self.assertRaises(wa_web.TabRoundError) as c:
                wa_web.tab_round(page, "Some Chat", lang="en", poll_ms=1, core=b"x")
            self.assertEqual(c.exception.kind, "protocol")

    def test_a_failed_collection_raises_with_the_newest_masked_checkpoint(self):
        status = {"state": "done", "error": None, "stopped": False, "results": [{"error": "No chat with this name was found."}]}
        with self.assertRaises(wa_web.TabRoundError) as c:
            wa_web.tab_round(ScriptedPage([], status), "Some Chat", lang="en", poll_ms=1, core=b"x")
        self.assertEqual((c.exception.kind, c.exception.detail, c.exception.partial), ("collect", "No chat with this name was found.", None))
        page = ScriptedPage([part(1, snapshot=True, masked=True, rowCount=2, round=self.reply())],
                            {"state": "error", "error": "TypeError", "stopped": False, "results": []})
        with self.assertRaises(wa_web.TabRoundError) as c:
            wa_web.tab_round(page, "Some Chat", lang="en", poll_ms=1, core=b"x")
        self.assertEqual(c.exception.partial["state"], "new")
        self.assertFalse(c.exception.partial["collect"]["complete"])

    def test_timeout(self):
        page = ScriptedPage([part(1, media=[])] * 400, DONE)
        with self.assertRaises(wa_web.TabRoundError) as c:
            wa_web.tab_round(page, "Some Chat", lang="en", poll_ms=1, core=b"x", timeout=-1)
        self.assertEqual(c.exception.kind, "timeout")


if __name__ == "__main__":
    unittest.main(verbosity=2)
