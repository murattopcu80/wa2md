"""The masked round in a real headless Chrome (issue #26): collector mask mode + the masking core instantiated IN THE
PAGE + wa_web.tab_round / write_masked, on the fake WhatsApp Web page of tests/fixtures/web/fake_wa.html.

The page is served with the script policy WhatsApp Web sends, `script-src 'self' blob: 'wasm-unsafe-eval'` (no
'unsafe-eval', no 'unsafe-inline'). The fixture's own script is therefore served as a same-origin file ('self'). The
collector and the core are NOT part of the page: wa_web injects them with page.evaluate, which is the DevTools
protocol's Runtime.evaluate. That is exactly how the CDP path and the live reader inject them into the real page, and
a script-src policy does not apply to it (it applies to what the page's own scripts load or eval): the first test
shows that eval() and an inline script are refused in this page while the injected collector runs and the module
instantiates.

Runs only where Playwright and a Chrome are present (CI: ubuntu, WA2MD_TEST_CHROME); skipped elsewhere."""
import contextlib
import io
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
sys.path.insert(0, HERE)
import wa2md  # noqa: E402
import wa_web  # noqa: E402
from test_browser_smoke import CHROME, FAKE, Args, png_size, sync_playwright  # noqa: E402

CSP = "script-src 'self' blob: 'wasm-unsafe-eval'"
_SCRIPT = re.compile(r"<script>(.*)</script>", re.S)
FAKE_JS = _SCRIPT.search(FAKE).group(1)
FAKE_HTML = _SCRIPT.sub('<script src="/fake_wa.js"></script>', FAKE)

CHAT = "ILIK Liman Grubu"
# Raw content of the fixture chat that must never cross the page boundary: sender names, the chat name, row ids, and
# the name / number / e-mail planted into three messages below.
TEXTS = {0: "Ben Naime, numaram 0532 000 00 00", 2: "E-posta: naime.test@example.org", 4: "Deniz Test yarin arayacak"}
RAW = ("Naime", "Deniz", "ILIK", "Liman", "Grubu", "0532 000 00 00", "05320000000", "naime.test", "example.org", "AC0000")
_B64 = re.compile(r'(b64\\*":\s*\\*")[A-Za-z0-9+/=]+')      # media bytes (unchanged by design) are not text: left out of the scan
ALL_NEW = {"last5": [], "last_iso": "2000-01-01T00:00"}


def fulfill(route, policy=CSP):
    """Route handler body. Register it as `lambda r: fulfill(r)`: Playwright passes (route, request) to a handler that
    accepts two arguments, and the request would land in `policy`."""
    if route.request.url.endswith("/fake_wa.js"):
        route.fulfill(status=200, content_type="application/javascript", body=FAKE_JS)
    else:
        route.fulfill(status=200, content_type="text/html", body=FAKE_HTML, headers={"Content-Security-Policy": policy})


@unittest.skipUnless(sync_playwright and os.path.isfile(CHROME), "Chrome veya playwright yok")
class MaskedRound(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        os.environ["WA_PACE"] = "0.02"
        cls.udd = tempfile.mkdtemp(prefix="wa_masked_")
        cls.proc = subprocess.Popen(
            [CHROME, "--headless=new", f"--user-data-dir={cls.udd}", "--remote-debugging-port=0",
             "--no-first-run", "--no-default-browser-check", "about:blank"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        deadline = time.time() + 30
        while not os.path.isfile(os.path.join(cls.udd, "DevToolsActivePort")) and time.time() < deadline:
            time.sleep(0.2)
        pw = sync_playwright().start()
        browser = pw.chromium.connect_over_cdp(wa_web.read_ws_endpoint(cls.udd))
        page = browser.contexts[0].new_page()
        page.route("https://web.whatsapp.com/**", lambda r: fulfill(r))
        page.goto("https://web.whatsapp.com/")
        pw.stop()       # the page stays in Chrome; every test attaches to it again, as wa_web does

    @classmethod
    def tearDownClass(cls):
        if os.name == "nt":
            subprocess.run(["taskkill", "/PID", str(cls.proc.pid), "/T", "/F"], capture_output=True)
        else:
            cls.proc.kill()
            cls.proc.wait(timeout=30)
        shutil.rmtree(cls.udd, ignore_errors=True)

    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="wa_masked_out_")
        self.crossed = []       # every value that came back from the page, as JSON text, and every console line

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def flow(self, fn, texts=None, burst=None, rows=None):
        """Attach as wa_web does, set the fixture's texts, burst and differently drawn rows, record everything that crosses
        from the page, run fn(page)."""
        with sync_playwright() as pw:
            browser, page, ours = wa_web.attach(pw, self.udd, timeout_ms=30000)
            self.assertFalse(ours)
            real = page.evaluate

            def recording(expression, arg=None):
                value = real(expression, arg)
                self.crossed.append(json.dumps(value, ensure_ascii=False))
                return value

            page.evaluate = recording
            page.on("console", lambda m: self.crossed.append(m.text))
            # close the open chat of the fixture too: the collector opens it again and the page renders the new texts
            real("""([t, b, r]) => { window.fakeTexts = t; window.fakeBurst = b; window.fakeRows = r;
                document.querySelector('[data-testid=conversation-info-header-chat-title]').textContent = '';
                msgsEl.innerHTML = ''; }""", [texts, burst, rows])
            try:
                return fn(page)
            finally:
                real("""() => { window.fakeTexts = window.fakeBurst = window.fakeRows = window.fakeOnThumb = window.fakeOnLook = null;
                    window.fakeOnVisit = window.fakeIdPrefix = window.fakeSwitched = window.fakeTop = window.fakeNoMenu = window.fakeCloseMs = null;
                    window.fakeWhen = window.fakeMenuMs = window.fakeLateDay = window.fakeStray = window.fakeNameless = window.fakeHead = null; }""")

    def round(self, page, **kw):
        kw.setdefault("lang", "en")
        kw.setdefault("max_messages", 40)       # the whole fixture chat; stops the scrolling without the wait at the top of a chat
        # topSec: the wait at the top of a chat, 180 s unless a test sets it (issue #46)
        run_js = wa_web._RUN_JS.replace("o.emit =", "o.topSec = %d; o.albumSec = %d; o.emit =" % (kw.pop("top_sec", 20), kw.pop("album_sec", 90)))
        with mock.patch.object(wa_web, "_RUN_JS", run_js):
            return wa_web.tab_round(page, kw.pop("chat", CHAT), poll_ms=200, timeout=300, **kw)

    def assert_nothing_raw_crossed(self):
        self.assertTrue(self.crossed)
        text = _B64.sub(r"\1", "\n".join(self.crossed))
        for raw in RAW:
            self.assertNotIn(raw, text, "raw content crossed the page boundary")
            self.assertNotIn(raw.lower(), text.lower())

    def parts(self):
        """The parts the page handed over (the poll replies of wa_web.tab_round), parsed."""
        out = []
        for c in self.crossed:
            try:
                v = json.loads(c)
            except ValueError:
                continue                # a console line
            if isinstance(v, dict) and "done" in v:
                out += [json.loads(t) for t in v.get("parts") or []]
        return out

    def write(self, payload, sub="new", media_dir=None):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            path = wa_web.write_masked(payload, os.path.join(self.tmp, sub), media_dir)
        with open(path, "rb") as f:
            return path, f.read(), out.getvalue()

    # ---- the page policy
    def test_core_instantiates_under_the_whatsapp_script_policy(self):
        def go(page):
            blocked = page.evaluate("""async () => {
                await new Promise((r) => setTimeout(r, 0));     // page code, outside the DevTools evaluation itself
                let ev; try { ev = String((0, eval)("1 + 1")); } catch (e) { ev = e.name; }
                const s = document.createElement("script"); s.textContent = "window.__inlineRan = true;";
                document.head.appendChild(s);
                let fn; try { fn = String(new Function("return 2")()); } catch (e) { fn = e.name; }
                return {eval: ev, fn, inline: !!window.__inlineRan}; }""")
            self.assertEqual(blocked, {"eval": "EvalError", "fn": "EvalError", "inline": False})
            return self.round(page, boundary=ALL_NEW)
        p = self.flow(go, TEXTS)
        self.assertEqual((p["state"], p["n_new"], p["boundary_kind"], p["leak"]), ("new", 40, "time", 0))
        self.assertEqual(p["collect"]["rows"], 40)
        # max_messages ended the scrolling before the boundary (the year 2000): not complete (issue #46)
        self.assertEqual((p["collect"]["end"], p["collect"]["oldest"], p["collect"]["complete"]), ("max", "2026-11-13", False))

    def test_without_wasm_unsafe_eval_the_round_fails_before_collecting(self):
        """Control of the test above: the policy really governs the module. The same page served WITHOUT
        'wasm-unsafe-eval' refuses it, and the round ends with a fixed error text before a chat is opened."""
        def go(page):
            page.route("https://web.whatsapp.com/**", lambda r: fulfill(r, "script-src 'self' blob:"))
            page.reload()
            try:
                with self.assertRaises(wa_web.TabRoundError) as c:
                    self.round(page, boundary=ALL_NEW)
                return c.exception, page.evaluate("() => document.querySelector('[data-testid=conversation-info-header-chat-title]').textContent")
            finally:
                page.unroute("https://web.whatsapp.com/**")
                page.route("https://web.whatsapp.com/**", lambda r: fulfill(r))
                page.reload()       # back to the policy of the other tests
        err, header = self.flow(go)
        self.assertEqual(err.kind, "collect")
        self.assertRegex(err.detail, r"^wa2md core: cannot load \(\w+\)$")
        self.assertEqual(header, "")            # no chat was opened
        self.assertIsNone(err.partial)

    # ---- what crosses, and what is written
    def test_only_masked_text_crosses_and_the_markdown_equals_the_old_path(self):
        def go(page):
            masked = self.round(page)                       # no boundary: the selection of `import` (an export)
            seen = list(self.crossed)
            # the old path on the same page and rows: sealed-less CDP bundle -> import (anonymized, --no-media)
            staging = os.path.join(self.tmp, "staging")
            wa_web.export_chat_cdp(page, CHAT, Args(no_media=True, max_messages=40), staging)
            with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
                res = wa_web.import_bundles([staging], os.path.join(self.tmp, "old"), anonim=True, no_media=True,
                                            review_dir=os.path.join(self.tmp, "review"))
            self.assertEqual(res, (1, 0))
            return masked, seen
        masked, seen = self.flow(go, TEXTS)
        self.crossed = seen                                 # (the old path's own evaluate values are not under test)
        self.assert_nothing_raw_crossed()
        self.assertEqual((masked["state"], masked["n_new"], masked["boundary_kind"]), ("new", 40, "select"))
        self.assertEqual(masked["stats"].get("phone"), 1)
        self.assertEqual(masked["stats"].get("email"), 1)
        path, new, console = self.write(masked)
        with open(os.path.join(self.tmp, "old", "Chat-1", "Chat-1.md"), "rb") as f:
            old = f.read()
        self.assertEqual(new, old)
        self.assertIn(b"[phone]", new)
        self.assertIn(b"[email]", new)
        self.assertIn("masked:", console)
        self.assertEqual(os.listdir(os.path.dirname(path)), ["Chat-1.md"])

    def test_boundary_round_new_then_none(self):
        def go(page):
            first = self.round(page, boundary={"last5": [], "last_iso": "2026-11-14T15:00"}, date_from="2026-11-14")
            again = self.round(page, boundary={"last5": first["last5"], "last_iso": first["last_iso"]}, date_from="2026-11-14")
            return first, again
        first, again = self.flow(go)
        self.assertEqual((first["state"], first["n_new"], first["boundary_kind"], first["first_iso"]),
                         ("new", 11, "time", "2026-11-14T15:10"))
        self.assertEqual(len(first["chat"]["msgs"]), 11)
        self.assertEqual((again["state"], again["n_new"], again["boundary_kind"]), ("none", 0, "hash"))
        self.assertNotIn("chat", again)
        self.assert_nothing_raw_crossed()

    def test_a_planted_leak_returns_the_state_leak_and_no_chat(self):
        # a chat whose name is a word of every sender label ("Person 1"): it cannot be masked away, the check in the page
        # must refuse the chat
        p = self.flow(lambda page: self.round(page, chat="Person Liman", boundary=ALL_NEW))
        self.assertEqual(p["state"], "leak")
        self.assertGreaterEqual(p["leak"], 1)
        self.assertNotIn("chat", p)
        self.assertEqual(p["media_files"], {})
        self.assert_nothing_raw_crossed()
        with self.assertRaises(ValueError):
            wa_web.write_masked(p, os.path.join(self.tmp, "leak"))

    def test_a_word_of_the_chat_name_and_a_long_number_in_a_link_are_masked(self):
        p = self.flow(lambda page: self.round(page, boundary=ALL_NEW), {8: "bugun liman kapali https://www.example.com/p-41234567"})
        self.assertEqual((p["state"], p["leak"], p["cleared"], p["hidden"]), ("new", 0, 2, 0))
        self.assertEqual(p["chat"]["msgs"][8]["parts"], [["text", "bugun [title] kapali https://www.example.com/p-[number]"]])
        self.assert_nothing_raw_crossed()

    def test_a_refused_chat_sends_no_media(self):
        # the same planted leak with media asked for: the 16 pictures are read in the page, the final reply is `leak`,
        # and not one media part (no picture byte) crosses to Python
        media = os.path.join(self.tmp, "media-leak")
        p = self.flow(lambda page: self.round(page, chat="Person Liman", boundary=ALL_NEW, media_dir=media))
        self.assertEqual(p["state"], "leak")
        self.assertNotIn("chat", p)
        self.assertEqual(p["collect"]["media"], 16)         # the collector did save them (page memory)
        parts = self.parts()
        self.assertEqual([bool(x.get("final")) for x in parts], [True])
        self.assertEqual(sum(len(x.get("media") or []) for x in parts), 0, "media of a refused chat crossed")
        self.assertNotIn("b64", "\n".join(self.crossed))
        self.assertEqual(os.listdir(media), [])
        self.assertEqual(p["media_files"], {})
        self.assert_nothing_raw_crossed()

    def test_media_follows_the_final_reply(self):
        media = os.path.join(self.tmp, "media-order")
        p = self.flow(lambda page: self.round(page, boundary=ALL_NEW, media_dir=media, checkpoint_minutes=0.0001), TEXTS)
        self.assertEqual((p["state"], len(p["media_files"])), ("new", 16))
        parts = self.parts()
        first_media = min(i for i, x in enumerate(parts) if x.get("media"))
        final = [i for i, x in enumerate(parts) if x.get("final")]
        self.assertEqual(len(final), 1)
        self.assertLess(final[0], first_media, "a media part crossed before the final reply")
        self.assertTrue(all(not x.get("media") for x in parts if x.get("masked")))       # checkpoints and the reply carry none
        self.assertEqual(parts[final[0]]["round"]["state"], "new")

    def test_media_leaves_under_neutral_names_and_join_keys_are_stable(self):
        media = os.path.join(self.tmp, "media-in")

        def go(page):
            plain = self.round(page, boundary=ALL_NEW)
            return plain, self.round(page, boundary=ALL_NEW, media_dir=media)
        plain, with_media = self.flow(go, TEXTS)
        self.assert_nothing_raw_crossed()
        keys = [m["k"] for m in with_media["chat"]["msgs"]]
        self.assertEqual([m["k"] for m in plain["chat"]["msgs"]], keys)          # the join of the two passes
        self.assertRegex(keys[3], r"^4-202611130830-image$")
        self.assertEqual(with_media["collect"]["media"], 16)
        names = sorted(os.listdir(media))
        self.assertEqual(len(names), 16)
        self.assertTrue(all(re.fullmatch(r"media-\d+\.png", n) for n in names), names)
        self.assertEqual(sorted(with_media["media_files"].values()), names)
        path, md, console = self.write(with_media, "m", media)
        folder = os.path.dirname(path)
        self.assertEqual(sorted(os.listdir(os.path.join(folder, "media"))), names)
        self.assertEqual(md.count(b"![](media/media-"), 16)
        self.assertNotIn(b"_(media not included)_", md)
        self.assertTrue(os.path.isfile(os.path.join(folder, "attachments.md")))
        _, md_plain, _ = self.write(plain, "p")
        self.assertEqual(md_plain.count(b"_(media not included)_"), 16)

    # ---- albums with more pictures than tiles (issue #44)
    # a viewer that somebody left open, on a picture of its own
    OPEN_BEFORE = """async () => { const v = document.createElement('div'); v.setAttribute('data-testid', 'media-viewer-modal'); v.id = 'before';
        v.innerHTML = '<div data-testid="media-image"><img src="' + await png(250) + '"></div>'; document.body.appendChild(v); }"""

    def album_rounds(self, *rounds, burst=None):
        """One masked round per (fakeAlbum spec, keywords of tab_round). -> [(payload, {message: (album field, numbers of the
        saved pictures)}, state of the page)]: the size of a picture tells its number in the chat."""
        def go(page):
            out = []
            for n, (spec, kw) in enumerate(rounds):
                page.evaluate("""(a) => { window.fakeAlbum = a; window.shown = []; window.viewerOpens = window.badPress = window.loud = window.ranges = 0; window.topAtOpen = undefined;
                    document.querySelector('[data-testid=conversation-info-header-chat-title]').textContent = ''; }""", spec)
                media = os.path.join(self.tmp, "album-%d" % n)
                if spec.get("before"):
                    page.evaluate(self.OPEN_BEFORE)
                try:
                    p = self.round(page, **dict({"boundary": ALL_NEW, "media_dir": media, "max_messages": len(spec["msgs"])}, **kw))
                    page.wait_for_timeout(spec.get("openMs", 0))
                    end = page.evaluate("""() => ({viewers: document.querySelectorAll('[data-testid=media-viewer-modal]').length,
                        opens: window.viewerOpens, bad: window.badPress, shown: window.shown, back: window.topAtOpen === undefined ||
                        Math.abs(document.getElementById('msgs').scrollTop - window.topAtOpen) < 2, chat: !!document.getElementById('msgs'), loud: window.loud || 0, ranges: window.ranges || 0})""")
                finally:
                    page.evaluate("() => { window.fakeAlbum = null; document.querySelectorAll('#before').forEach(n => n.remove()); }")
                got = {}
                for i, m in enumerate((p.get("chat") or {}).get("msgs", [])):
                    files = [p["media_files"].get(k) for k in m.get("mf") or [] if k]
                    if m["mk"]:
                        got[i] = (m.get("album"), [self.number_of(os.path.join(media, f)) for f in files])
                print("album round", spec, {i: "%d/%s" % (len(v[1]), (v[0] or {}).get("expected", len(v[1]))) for i, v in got.items()}, end)
                self.assertEqual((end["viewers"], end["bad"], end["back"], end["chat"]), (int(bool(spec.get("stuck"))), 0, True, True),
                                 "viewer closed, nothing else pressed, list in place, chat open")
                self.assertEqual(end["loud"], 0, "no video of the viewer was heard")
                out.append((p, got, end))
            return out
        out = self.flow(go, burst=burst)
        self.assert_nothing_raw_crossed()
        return out

    @staticmethod
    def number_of(path):
        """The number of a saved picture (by its size) or video (an .mp4 of the made-up page, by its length)."""
        return os.path.getsize(path) - 500 if path.endswith(".mp4") else png_size(path) - 210

    @staticmethod
    def full(first, n):
        return {"expected": n, "fetched": n, "sure": True}, list(range(first, first + n))

    def test_albums_of_5_7_and_16_pictures_are_complete(self):
        (p, got, end), = self.album_rounds(({"msgs": ["Merhaba", 5, 7, "ara", 16, "son"]}, {}))
        self.assertEqual(got, {1: self.full(0, 5), 2: self.full(5, 7), 4: self.full(12, 16)})
        self.assertEqual((p["collect"]["media"], p["collect"]["missing"]), (28, 0))
        self.assertEqual(p["collect"]["albums"], {"messages": 3, "expected": 28, "fetched": 28, "unsure": 0})
        self.assertNotIn(" of ", _B64.sub(r"\1", "\n".join(json.dumps(x) for x in self.parts())))

    def test_tiles_that_are_not_loaded_get_their_own_picture(self):
        # the viewer opens at picture 1 whatever tile is clicked; 6 is the '+3' tile, 9 a single picture
        blank, no_count = self.album_rounds(({"msgs": [3, 6, 1, 4], "blank": [0, 2, 4, 6, 9, 11]}, {}),
                                            ({"msgs": [3, "a", 1], "blank": [0, 2, 3], "noCount": 1}, {}))
        self.assertEqual(blank[1], {0: (None, [0, 1, 2]), 1: self.full(3, 6), 2: (None, [9]), 3: (None, [10, 11, 12, 13])})
        self.assertEqual(blank[0]["collect"]["missing"], 0)
        self.assertEqual(no_count[1], {0: (None, [1]), 2: (None, [3])})         # no counter, no evidence: missing
        self.assertEqual(no_count[0]["collect"]["missing"], 2)

    def test_an_album_with_a_gif_keeps_every_picture_in_its_place(self):
        # a gif stands after the pictures of the tiles in the message's items (names of saved files hang on that), the viewer
        # counts in the order of the page: gif 1 is second there and fourth here
        spec = {"msgs": ["a", 6, 3], "gif": [1, 6], "other": {"1": 1, "6": 1}, "blank": [2, 8]}
        (p, got, _), = self.album_rounds((spec, {}))
        self.assertEqual(got, {1: ({"expected": 6, "fetched": 5, "sure": True}, [0, 2, 3, 4, 5]), 2: (None, [7, 8])})
        six, three = p["chat"]["msgs"][1:]
        self.assertEqual(six["mk"], ["image"] * 3 + ["gif"] + ["image"] * 2)
        self.assertEqual([k is None for k in six["mf"]], [False] * 3 + [True] + [False] * 2)
        self.assertEqual((three["mk"], [k is None for k in three["mf"]]), (["image", "image", "gif"], [False, False, True]))
        self.assertEqual(p["collect"]["missing"], 2)

    def test_tiles_drawn_anew_while_the_viewer_opens_keep_their_places(self):
        # the page replaces a tile when its picture loads; several albums, as the order of removed elements is arbitrary
        # (tile 2 stays: without a loaded tile after the first nothing proves the way)
        blank = [n for first in range(0, 20, 4) for n in (first, first + 2, first + 3)] + [21, 22]
        (p, got, _), = self.album_rounds(({"msgs": [4] * 5 + [6], "blank": blank, "redraw": 1}, {}))
        want = {i: (None, list(range(4 * i, 4 * i + 4))) for i in range(5)}
        self.assertEqual(got, {**want, 5: self.full(20, 6)})
        self.assertEqual(p["collect"]["missing"], 0)

    def test_nothing_is_taken_from_a_viewer_that_was_open_before(self):
        spec = {"msgs": ["a", 3, 1], "blank": [0, 3], "before": 1}
        closes, stuck = self.album_rounds((spec, {}), (dict(spec, stuck=1), {}))
        self.assertEqual(closes[1], {1: (None, [0, 1, 2]), 2: (None, [3])})
        self.assertEqual(stuck[1], {1: (None, [1, 2]), 2: (None, [])})
        self.assertEqual(stuck[0]["collect"]["missing"], 2)

    def test_two_places_with_the_same_address_are_not_both_saved(self):
        (p, got, _), = self.album_rounds(({"msgs": ["a", 8], "same": {"5": 4, "7": 1}}, {}))
        self.assertEqual(got, {1: ({"expected": 8, "fetched": 6, "sure": True}, [0, 1, 2, 3, 4, 6])})
        self.assertEqual(p["collect"]["missing"], 2)

    def test_stop_right_after_the_click_leaves_no_viewer_open(self):
        (p, got, end), = self.album_rounds(({"msgs": ["a", 7], "openMs": 700, "stopOnClick": 1}, {}))
        self.assertEqual(got, {1: ({"expected": 7, "fetched": 4, "sure": False}, [0, 1, 2, 3])})
        self.assertEqual(end["opens"], 1)

    def test_an_album_without_msg_container_is_walked_like_the_others(self):
        # issue #41 meets #44: own albums drawn without msg-container, one with a tile that is not loaded
        (p, got, _), = self.album_rounds(({"msgs": ["a", 7, 5, 3, "b"], "bare": [1, 3], "blank": [3, 12]}, {}))
        self.assertEqual(got, {1: self.full(0, 7), 2: self.full(7, 5), 3: (None, [12, 13, 14])})
        self.assertEqual([m["own"] for m in p["chat"]["msgs"]], [False, True, False, True, False])
        self.assertEqual([p["collect"][k] for k in ("missing", "emptyRows", "unreadRows")], [0, 0, 0])

    def test_albums_whose_rows_the_list_has_dropped_are_fetched(self):
        # 45 messages, three albums far apart; rows out of view leave the list, so the end of the scrolling shows only the oldest
        text = lambda n: ["satir"] * n
        msgs = text(3) + [6] + text(18) + [7] + text(16) + [5] + text(5)
        for windowed in (True, "both"):
            (p, got, end), = self.album_rounds(({"msgs": msgs}, {}), burst={"from": 999, "windowed": windowed})
            self.assertEqual(got, {3: self.full(0, 6), 22: self.full(6, 7), 39: self.full(13, 5)})
            self.assertEqual((p["n_new"], p["collect"]["missing"], end["opens"]), (45, 0, 3))
            shutil.rmtree(os.path.join(self.tmp, "album-0"))

    def test_the_viewer_never_leaves_the_album(self):
        (_, got, end), (_, other, end2) = self.album_rounds(({"msgs": [1, 7, 6, 1], "opensAt": 4, "countOut": 1}, {}), ({"msgs": [2, 6, 1, "a"]}, {}))
        # a viewer that does not open at picture 1 is left at once
        tiles = lambda first, n: ({"expected": n, "fetched": 4, "sure": False}, list(range(first, first + 4)))
        self.assertEqual(got, {0: (None, [0]), 1: tiles(1, 7), 2: tiles(8, 6), 3: (None, [14])})
        self.assertEqual(end["shown"], [11, 4])
        self.assertEqual(other, {0: (None, [0, 1]), 1: self.full(2, 6), 2: (None, [8])})
        self.assertEqual(end2["shown"], [2, 3, 4, 5, 6, 7])

    def test_the_viewer_waits_for_the_picture_behind_the_preview(self):
        (_, got, _), = self.album_rounds(({"msgs": ["a", 6, "b"], "rough": {"4": 1500}}, {}))
        self.assertEqual(got, {1: self.full(0, 6)})

    def test_an_album_whose_viewer_does_not_move_has_a_reason_of_its_own(self):
        only = {"attachments": {"kinds": ["image"]}}
        (p, got, _), (q, _, _) = self.album_rounds(({"msgs": ["a", 6, "b"], "frozen": 1}, only), ({"msgs": ["a", 6, "b"], "labels": "xx"}, only))
        self.assertEqual(got, {1: ({"expected": 6, "fetched": 4, "sure": True}, [0, 1, 2, 3])})
        self.assertEqual((p["chat"]["msgs"][1]["mr"], p["collect"]["missing"]), ([None] * 4 + ["viewer_stuck"] * 2, 2))
        # buttons in a language the collector does not know: none was pressed, so this is not a stuck viewer
        self.assertEqual(q["chat"]["msgs"][1]["mr"], [None] * 4 + ["album_rest"] * 2)

    def test_a_slow_picture_is_waited_for_and_one_that_never_comes_is_missing(self):
        (p, got, _), = self.album_rounds(({"msgs": ["a", 8, "b"], "slow": {"4": 2500, "5": 0}, "other": {"6": 1}},
                                          {"attachments": {"kinds": ["image"]}}))
        self.assertEqual(got, {1: ({"expected": 8, "fetched": 6, "sure": True}, [0, 1, 2, 3, 4, 7])})
        m = p["chat"]["msgs"][1]
        # place 7 is a video ('other') that was not asked for: 'off', not a missing picture
        self.assertEqual((m["mr"], m["mk"][6]), ([None] * 5 + ["album_rest", "off", None], "video"))
        self.assertEqual([k is None for k in m["mf"]], [False] * 5 + [True] * 2 + [False])
        self.assertEqual(p["collect"]["missing"], 1)

    def test_an_album_whose_counter_runs_the_other_way_is_complete(self):
        # seen on the real page: in some albums "Previous" leads from 1 to 2, and "Next" at picture 1 leaves the album
        mixed, same, last = self.album_rounds(({"msgs": [1, 9, 6, 7, 1], "rev": [1, 3]}, {}), ({"msgs": [6, 6, 6], "rev": [0, 1]}, {}),
                                              ({"msgs": ["a", 6, 3], "rev": [1, 2], "blank": [0, 1, 3, 7]}, {}))
        self.assertEqual(mixed[1], {0: (None, [0]), 1: self.full(1, 9), 2: self.full(10, 6), 3: self.full(16, 7), 4: (None, [23])})
        self.assertEqual(mixed[2]["shown"][:9], [16, 23, 16, 17, 18, 19, 20, 21, 22])
        self.assertEqual(same[1], {i: self.full(6 * i, 6) for i in range(3)})     # the neighbour shows '1 of 6' or '6 of 6'
        self.assertEqual(last[1], {1: self.full(0, 6), 2: (None, [6, 7, 8])})      # no message after it: Next does nothing
        self.assertEqual([r[0]["collect"]["missing"] for r in (mixed, same, last)], [0, 0, 0])

    def test_picture_2_is_taken_only_when_the_walk_is_proven(self):
        # with a tile 2 that is not loaded: the neighbour's caption says '2 of 9'; in albums of two the neighbour's counter says '2 of 2'
        typed, two = self.album_rounds(({"msgs": [9, 1], "rev": [0], "blank": [1], "typed": {"9": "2 of 9"}}, {}),
                                       ({"msgs": [2, 2, "a", 2], "rev": [0, 1], "blank": [1, 4]}, {}))
        self.assertEqual(typed[1], {0: ({"expected": 9, "fetched": 3, "sure": True}, [0, 2, 3]), 1: (None, [9])})
        self.assertEqual(two[1], {0: (None, [0]), 1: (None, [2, 3]), 3: (None, [4, 5])})
        self.assertEqual(two[0]["collect"]["missing"], 1)
        # the single picture after the album says '2 of 3', the album behind it shows '3 of 3'
        for blank, left in (([1, 2], [0]), ([2], [0, 1])):
            (p, got, _), = self.album_rounds(({"msgs": [3, 1, 3], "rev": [0, 2], "blank": blank, "typed": {"3": "2 of 3"}}, {}))
            self.assertEqual(got, {0: (None, left), 1: (None, [3]), 2: (None, [4, 5, 6])})
            shutil.rmtree(os.path.join(self.tmp, "album-0"))

    def test_nothing_is_pressed_after_stop_while_a_picture_is_read(self):
        (p, got, end), = self.album_rounds(({"msgs": ["a", 9, "b"], "stopOnFetch": 4}, {}))
        self.assertEqual((end["shown"], got[1][1][:4]), ([0, 1, 2, 3, 4], [0, 1, 2, 3]))
        self.assertTrue(p["collect"]["run_stopped"])

    def test_a_viewer_that_ends_early_or_moves_wrongly_leaves_the_rest_missing(self):
        ends, jump, xx = self.album_rounds(({"msgs": ["a", 9, 2], "ends": 6}, {}), ({"msgs": ["a", 9, 2], "jump": {"5": 1}}, {}), ({"msgs": ["a", 9, 2], "labels": "xx"}, {}))
        rest = lambda got, first: ({"expected": 9, "fetched": got, "sure": True}, list(range(first, first + got)))
        self.assertEqual(ends[1][1], rest(6, 0))
        self.assertEqual((len(ends[0]["chat"]["msgs"][1]["mk"]), ends[0]["collect"]["missing"]), (9, 3))
        self.assertEqual(jump[1][1], rest(5, 0))
        self.assertEqual((xx[1][1], xx[2]["shown"]), (rest(4, 0), [0]))      # an unknown language: nothing is pressed

    def test_the_number_comes_from_the_tile_and_the_counter_has_the_last_word(self):
        tr, no_number, other, slash = self.album_rounds(({"msgs": ["a", 7], "labels": "tr"}, {}), ({"msgs": ["a", 7], "more": "", "countOut": 1}, {}),
                                                        ({"msgs": ["a", 7, 1], "more": 6, "countOut": 1}, {}), ({"msgs": ["a", 7, 1], "more": 6, "labels": "tr", "countOut": 1}, {}))
        for r in (tr, no_number, other):
            self.assertEqual(r[1][1], self.full(0, 7))
            self.assertEqual((len(r[0]["chat"]["msgs"][1]["mk"]), r[0]["collect"]["missing"]), (7, 0))
        # '1 / 7' could be a date: with another number on the tile it is not taken
        self.assertEqual(slash[1][1], ({"expected": 9, "fetched": 4, "sure": False}, [0, 1, 2, 3]))

    def test_a_counter_in_the_caption_counts_only_with_the_number_of_the_tile(self):
        # the real page writes the counter into media-caption, where a text of a person can stand as well
        other, typed, single = self.album_rounds(({"msgs": ["a", 7, 1], "more": 6}, {}),
                                                 ({"msgs": ["a", 6, 7, 6], "typed": {"4": "2 of 6", "6": "5 of 6", "13": "3 of 6"}}, {}),
                                                 ({"msgs": ["a", 1, 1], "blank": [0, 1], "typed": {"0": "2 of 5", "1": "Merhaba"}}, {}))
        self.assertEqual(other[1][1], ({"expected": 9, "fetched": 4, "sure": False}, [0, 1, 2, 3]))
        self.assertEqual(typed[1], {1: ({"expected": 6, "fetched": 4, "sure": True}, [0, 1, 2, 3]),      # picture 5 says '2 of 6'
                                    2: ({"expected": 7, "fetched": 4, "sure": False}, [6, 7, 8, 9]),
                                    3: ({"expected": 6, "fetched": 4, "sure": False}, [13, 14, 15, 16])})
        self.assertEqual(single[1], {1: (None, []), 2: (None, [1])})      # it could be another message's album: missing

    def test_captions_that_read_like_a_counter_do_not_lead_into_the_message_before(self):
        # the first tile is not loaded, its caption says '2 of 2' and that of the single picture before it '1 of 2'
        for a, b in (("1 of 2", "2 of 2"), ("1/2", "2/2")):
            (p, got, end), = self.album_rounds(({"msgs": ["a", 1, 2], "blank": [1], "typed": {"0": a, "1": b}}, {}))
            self.assertEqual((got, end["shown"], p["collect"]["missing"]), ({1: (None, [0]), 2: (None, [2])}, [1], 1))
            shutil.rmtree(os.path.join(self.tmp, "album-0"))

    def test_a_counter_with_an_element_of_its_own_comes_before_the_caption(self):
        (p, got, _), = self.album_rounds(({"msgs": ["a", 5, 6], "blank": [2], "countOut": 1}, {}))
        self.assertEqual(got, {1: self.full(0, 5), 2: self.full(5, 6)})

    def test_albums_without_more_pictures_than_tiles_stay_as_they_were(self):
        (p, got, end), = self.album_rounds(({"msgs": [4, 2, "a", 1, 3]}, {}))
        self.assertEqual(got, {0: (None, [0, 1, 2, 3]), 1: (None, [4, 5]), 3: (None, [6]), 4: (None, [7, 8, 9])})
        self.assertEqual((end["opens"], p["collect"]["missing"]), (0, 0))
        self.assertFalse(any("album" in m for m in p["chat"]["msgs"]) or "albums" in p["collect"])

    def test_stop_in_the_middle_of_an_album_keeps_what_was_fetched(self):
        (p, got, end), = self.album_rounds(({"msgs": [6, 16, "b"], "stop": 12}, {}))
        self.assertEqual(got[1], ({"expected": 16, "fetched": 6, "sure": True}, [6, 7, 8, 9, 10, 11]))
        self.assertEqual(got[0], ({"expected": 6, "fetched": 4, "sure": False}, [0, 1, 2, 3]))      # newest first
        self.assertTrue(p["collect"]["run_stopped"])

    # ---- videos in an album (issue #44): their tile holds no picture element and the message menu offers "Download all" only
    ASKED = {"attachments": {"wait_seconds": 2}}
    VIDEOS = {"0": 12, "1": 7, "2": 65}

    def test_an_album_of_videos_only_is_saved(self):
        # the video plays from an https address; a blob address is there when the viewer comes back to it
        (p, got, _), = self.album_rounds(({"msgs": ["a", 3, "b"], "vid": self.VIDEOS}, self.ASKED))
        m = p["chat"]["msgs"][1]
        self.assertEqual((m["mk"], m["mr"], m["mx"]), (["video"] * 3, [None] * 3, ["mp4"] * 3))
        self.assertEqual(got, {1: (None, [0, 1, 2])})
        self.assertEqual((p["collect"]["media"], p["collect"]["missing"], p["collect"]["failed"]), (3, 0, {}))

    def test_an_album_of_videos_that_counts_the_other_way_is_saved(self):
        (p, got, _), = self.album_rounds(({"msgs": [3, 1], "vid": self.VIDEOS, "rev": [0]}, self.ASKED))
        self.assertEqual(got, {0: (None, [0, 1, 2]), 1: (None, [3])})

    def test_pictures_and_videos_of_one_album_are_saved(self):
        # the videos stand after the pictures in the message's items, whose names stay; also a video that is a blob without
        # coming back, and a round without `attachments`
        for n, (spec, kw) in enumerate((({"msgs": ["a", 3], "vid": {"1": 9}}, self.ASKED), ({"msgs": ["a", 3], "vid": {"1": 9}, "vnow": 1}, {}),
                                        ({"msgs": ["a", 3], "vid": {"2": 9}}, self.ASKED))):
            (p, got, _), = self.album_rounds((spec, kw))
            self.assertEqual(got[1][1], [0, 2, 1] if "1" in spec["vid"] else [0, 1, 2], spec)
            self.assertEqual((p["chat"]["msgs"][1]["mk"], p["collect"]["missing"]), (["image", "image", "video"], 0), spec)
            shutil.rmtree(os.path.join(self.tmp, "album-0"))

    def test_videos_on_the_plus_tile_and_behind_it_are_saved(self):
        # 3 is the '+3' tile, 4 has no tile at all
        (p, got, _), = self.album_rounds(({"msgs": ["a", 6, "b"], "vid": {"1": 4, "3": 8, "4": 30}}, self.ASKED))
        self.assertEqual(got, {1: ({"expected": 6, "fetched": 6, "sure": True}, [0, 2, 1, 3, 4, 5])})
        self.assertEqual(p["chat"]["msgs"][1]["mk"], ["image", "image", "video", "video", "video", "image"])
        self.assertEqual((p["collect"]["missing"], p["collect"]["failed"]), (0, {}))

    def test_a_video_is_muted_only_while_the_viewer_is_the_collectors(self):
        # the viewer plays a video by itself, with sound; album_rounds counts what could be heard. Afterwards the page is as before
        after = """async () => { const v = document.createElement('video'); document.body.appendChild(v); await new Promise(r => setTimeout(r, 50));
            v.dispatchEvent(new Event('play')); const muted = v.muted; v.remove(); return muted; }"""
        def go(page):
            page.evaluate("a => { window.fakeAlbum = a; window.loud = 0; }", {"msgs": [2], "vid": {"0": 5, "1": 6}})
            page.evaluate("() => { document.querySelector('[data-testid=conversation-info-header-chat-title]').textContent = ''; }")
            self.round(page, boundary=ALL_NEW, media_dir=os.path.join(self.tmp, "m-mute"), max_messages=1, **self.ASKED)
            out = page.evaluate("() => window.loud"), page.evaluate(after)
            page.evaluate("() => { window.fakeAlbum = null; }")
            return out
        self.assertEqual(self.flow(go), (0, False))

    def test_the_join_key_is_the_same_before_and_after_the_viewer(self):
        # a video behind the tiles is known only from the viewer; `k` must not change with that, or a transcript cannot come back
        spec = {"msgs": ["a", 6], "vid": {"4": 30}}
        (first, _, _), (seen, _, _) = self.album_rounds((spec, {"media_dir": None, "attachments": {}}), (spec, self.ASKED))
        a, b = first["chat"]["msgs"][1], seen["chat"]["msgs"][1]
        self.assertEqual((a["k"], a["mk"][4], b["mk"][4], b["mx"][4]), (b["k"], "image", "video", "mp4"))

    def test_videos_that_never_get_a_blob_address_are_read_from_the_one_they_play(self):
        # as on the real page: the first video is a blob when the viewer comes back, the others stay on their https address
        (p, got, _), = self.album_rounds(({"msgs": ["a", 3], "vid": self.VIDEOS, "never": {"1": 1, "2": 1}}, self.ASKED))
        m = p["chat"]["msgs"][1]
        self.assertEqual((m["mr"], p["collect"]["missing"], p["collect"]["failed"]), ([None] * 3, 0, {}))
        self.assertEqual(got, {1: (None, [0, 1, 2])})

    def test_a_video_is_read_range_by_range(self):
        (p, got, _), = self.album_rounds(({"msgs": [2], "vid": {"0": 5, "1": 6}, "never": {"0": 1, "1": 1}, "chunk": 120}, self.ASKED))
        self.assertEqual((got[0][1], p["collect"]["missing"]), ([0, 1], 0))

    def test_no_part_of_a_video_is_saved_as_the_video(self):
        for how in ("whole", "range"):
            (p, got, _), = self.album_rounds(({"msgs": [2], "vid": {"0": 5, "1": 6}, "never": {"0": 1, "1": 1}, "cut": {"1": how}}, self.ASKED))
            self.assertEqual((got[0][1], p["collect"]["missing"]), ([0], 1), how)
            self.assertEqual(p["collect"]["failed"], {"wrong_kind" if how == "whole" else "not_read": 1}, how)
            shutil.rmtree(os.path.join(self.tmp, "album-0"))

    TWO = {"msgs": [2], "vid": {"0": 5, "1": 6}, "never": {"0": 1, "1": 1}}

    def test_a_video_whose_address_changes_while_it_is_read_is_not_saved(self):
        (p, got, _), = self.album_rounds((dict(self.TWO, swap={"1": 1}), self.ASKED))
        self.assertEqual((got[0][1], p["collect"]["missing"]), ([0], 1))

    def test_a_video_that_does_not_answer_is_given_up_after_the_wait(self):
        (p, got, _), = self.album_rounds((dict(self.TWO, stall={"1": 1}), self.ASKED))
        self.assertEqual((got[0][1], p["collect"]["failed"]), ([0], {"not_read": 1}))

    def test_a_video_over_the_limit_is_not_read(self):
        (p, got, end), = self.album_rounds((dict(self.TWO, big={"0": 3000000, "1": 3000000}), {"attachments": {"max_mb": 1}}))
        self.assertEqual((got[0][1], p["chat"]["msgs"][0]["mr"], end["ranges"]), ([], ["too_large"] * 2, 2))

    def test_a_video_whose_size_changes_is_not_saved(self):
        (p, got, _), = self.album_rounds((dict(self.TWO, grow={"1": 1}), self.ASKED))
        self.assertEqual((got[0][1], p["collect"]["failed"]), ([0], {"not_read": 1}))

    def test_stop_while_a_video_is_read_asks_for_no_further_piece(self):
        (p, got, end), = self.album_rounds((dict(self.TWO, stopOnRange=0), self.ASKED))
        self.assertEqual((got[0][1], end["ranges"], p["collect"]["failed"]), ([], 1, {"not_loaded": 2}))

    def test_a_video_whose_address_is_refused_is_read_when_it_is_a_blob(self):
        (p, got, _), = self.album_rounds(({"msgs": [3], "vid": self.VIDEOS, "nostream": {"0": 1, "1": 1, "2": 1}}, self.ASKED))
        self.assertEqual((got[0][1], p["collect"]["missing"]), ([0, 1, 2], 0))

    def test_a_video_that_does_not_come_is_named_as_such(self):
        (p, got, _), = self.album_rounds(({"msgs": ["a", 3], "vid": self.VIDEOS, "never": {"1": 1}, "nostream": {"1": 1}}, self.ASKED))
        self.assertEqual(got, {1: (None, [0, 2])})
        self.assertEqual((p["chat"]["msgs"][1]["mr"], p["collect"]["missing"], p["collect"]["failed"]),
                         ([None, "failed", None], 1, {"not_read": 1}))

    def test_a_video_of_another_length_is_not_taken(self):
        # the viewer's video at place 2 does not have the length of its tile: not this album or not its order
        (p, got, _), = self.album_rounds(({"msgs": ["a", 3], "vid": self.VIDEOS, "vlen": {"1": 99}}, self.ASKED))
        self.assertEqual((got[1][1], p["collect"]["missing"]), ([0], 2))      # video 1, where the viewer opened, is its own

    def test_videos_behind_the_tiles_bring_their_own_time(self):
        # 4 pictures and 5 videos behind them, an album time of 6 s: every video adds its own
        vid = {str(n): 10 + n for n in range(4, 9)}
        (p, got, _), = self.album_rounds(({"msgs": [9], "vid": vid}, dict(self.ASKED, album_sec=6)))
        self.assertEqual((got[0][1], p["collect"]["missing"], p["collect"]["failed"]), (list(range(9)), 0, {}))

    def test_a_video_that_is_not_asked_for_is_not_waited_for(self):
        # five videos that never come, then a picture: with the time of the album it is reached only when none of them is waited for
        vid = {str(n): 10 + n for n in range(4, 9)}
        (p, got, _), = self.album_rounds(({"msgs": [10], "vid": vid, "never": {str(n): 1 for n in vid}},
                                          {"attachments": {"kinds": ["image"]}, "album_sec": 8}))
        self.assertEqual((got[0][1], p["collect"]["missing"]), ([0, 1, 2, 3, 9], 0))

    def test_videos_of_an_album_that_are_not_asked_for_stay_away(self):
        (p, got, end), = self.album_rounds(({"msgs": ["a", 6], "vid": {"1": 4, "4": 30}}, {"attachments": {"kinds": ["image"]}}))
        self.assertEqual(got[1][1], [0, 2, 3, 5])
        self.assertEqual((p["chat"]["msgs"][1]["mr"], p["collect"]["missing"]), ([None, None, None, "off", "off", None], 0))

    def test_an_album_is_opened_only_when_it_is_asked_for_and_can_be_read_again(self):
        spec = {"msgs": ["a", 7, "b"]}
        first, no_media, kinds = self.album_rounds((spec, {}), (spec, {"media_dir": None}), (spec, {"attachments": {"kinds": ["document"]}}))
        bound = {"last5": first[0]["last5"], "last_iso": first[0]["last_iso"]}
        known, again = self.album_rounds((spec, {"boundary": bound}), (spec, {"boundary": {"last5": [], "last_iso": "2026-11-14T10:00",
                                                                                           "until_iso": "2026-11-14T10:02"}}))
        self.assertEqual([r[2]["opens"] for r in (no_media, kinds, known)], [0, 0, 0])
        self.assertEqual((known[0]["state"], known[0]["collect"]["missing"], first[1][1]), ("none", 0, self.full(0, 7)))
        k = lambda r, i: r[0]["chat"]["msgs"][i]["k"].split("-", 1)[1]
        self.assertEqual(k(no_media, 1), k(first, 1))                       # the text pass and the media pass join
        self.assertEqual(no_media[0]["chat"]["msgs"][1]["album"], {"expected": 7, "fetched": 0, "sure": False})
        self.assertNotIn("mf", no_media[0]["chat"]["msgs"][1])
        self.assertEqual((len(again[0]["chat"]["msgs"]), again[1][0]), (1, self.full(0, 7)))

    def test_export_warns_about_pictures_behind_the_last_tile(self):
        def set_album(spec):
            with sync_playwright() as pw:
                wa_web.attach(pw, self.udd, timeout_ms=30000)[1].evaluate("""(a) => { window.fakeAlbum = a;
                    document.querySelector('[data-testid=conversation-info-header-chat-title]').textContent = ''; }""", spec)
        set_album({"msgs": ["a", 9, "b"], "ends": 6})
        try:
            with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()) as e:
                rc = wa_web.cmd_export(Args(out=os.path.join(self.tmp, "out"), user_data_dir=self.udd, chats=CHAT, anonim=True,
                                            no_media=False, max_messages=3))
        finally:
            set_album(None)
        self.assertEqual(rc, 0, e.getvalue())
        self.assertIn("6 of 9 pictures were saved", e.getvalue())

    # ---- rows drawn without msg-container (issue #41)
    OWN_ALBUM = {"kind": "album", "bare": True}

    def test_both_album_forms_are_one_message_each_with_all_pictures(self):
        rows = {30: {"kind": "album"},                                   # the known form: msg-container > media-album, incoming
                31: self.OWN_ALBUM,                                      # as in the issue: own, role=group, no msg-container
                32: {"kind": "audio", "bare": True},
                33: dict(self.OWN_ALBUM, load="button", more=3),        # pictures not loaded yet, '+3' on the fourth cell
                34: {"kind": "album", "more": 3},
                35: dict(self.OWN_ALBUM, caption="Ben Naime, numaram 0532 000 00 00", forwarded=True, edited=True),
                36: {"kind": "photo", "bare": True}}                     # incoming: told by the side it stands on
        media = os.path.join(self.tmp, "media-albums")
        p = self.flow(lambda page: self.round(page, boundary=ALL_NEW, media_dir=media), rows=rows)
        self.assert_nothing_raw_crossed()
        self.assertNotIn("Teklif", _B64.sub(r"\1", "\n".join(self.crossed)), "a label of a picture crossed the page boundary")
        self.assertEqual((p["state"], p["n_new"]), ("new", 40))
        msgs = p["chat"]["msgs"]
        got = [(msgs[i]["mk"], msgs[i]["own"], msgs[i]["dt"], sum(k in p["media_files"] for k in msgs[i]["mf"]))
               for i in sorted(rows)]
        four = ["image"] * 4
        six = ["image"] * 6         # '+3' (issue #44); this viewer has no counter, so the two without a tile stay missing
        self.assertEqual(got, [(four, False, "2026-11-14T15:20", 4), (four, True, "2026-11-14T15:30", 4),
                               (["audio"], False, "2026-11-14T16:00", 0), (six, True, "2026-11-14T16:10", 4),
                               (six, False, "2026-11-14T16:20", 4), (four, True, "2026-11-14T16:30", 4),
                               (["image"], False, "2026-11-14T17:00", 1)])
        self.assertEqual([msgs[i].get("album") for i in (31, 33, 34, 35)],
                         [None] + [{"expected": 6, "fetched": 4, "sure": False}] * 2 + [None])
        self.assertEqual(p["collect"]["albums"], {"messages": 2, "expected": 12, "fetched": 8, "unsure": 2})
        self.assertEqual(p["collect"]["missing"], 5)        # 2 + 2 pictures and the voice message, each once
        notes = [[k for k, _ in msgs[i]["parts"]].count("note") for i in (31, 35)]
        self.assertEqual(notes, [0, 1], "forwarded is read as on other rows")
        self.assertTrue(any(k == "text" and v.endswith("numaram [phone]") for k, v in msgs[35]["parts"]), msgs[35]["parts"])
        self.assertEqual((p["collect"]["emptyRows"], p["collect"]["unreadRows"]), (0, 0))

    def test_a_day_heading_drawn_late_replaces_the_one_further_above(self):
        """Issue #55: 20 and 21 are pictures without a stamp, the first messages of 14.11. The text of their heading comes
        after rows of 13.11 with theirs were seen above them."""
        def go(page):
            page.evaluate("() => { window.fakeLateDay = {at: 20, until: 40}; }")
            return self.round(page, boundary=ALL_NEW)
        p = self.flow(go, rows={20: {"kind": "photo"}, 21: {"kind": "photo"}})
        self.assertEqual((p["state"], p["n_new"]), ("new", 40))
        self.assertEqual([m["dt"][:10] for m in p["chat"]["msgs"][18:23]], ["2026-11-13"] * 2 + ["2026-11-14"] * 3)
        self.assertEqual(p["collect"]["unsureDays"], 0)

    def test_a_new_day_whose_heading_never_shows_does_not_take_the_day_before(self):
        """Issue #55: 20 is the first message of 14.11. and the text of its heading never comes, so the heading of 13.11.
        stands over it and the rows below. 24 and 25 are pictures without a stamp; texts with one stand above them.
        19 and 20 have no stamp either and no text of 14.11. above them: their day is not known and they are counted."""
        def go(page):
            page.evaluate("() => { window.fakeLateDay = {at: 20, until: 99}; }")
            return self.round(page, boundary=ALL_NEW)
        p = self.flow(go, rows={24: {"kind": "photo"}, 25: {"kind": "photo"}})
        self.assertEqual((p["state"], p["n_new"]), ("new", 40))
        self.assertEqual([m["dt"][:10] for m in p["chat"]["msgs"][18:28]], ["2026-11-13"] * 3 + ["2026-11-14"] * 7)
        self.assertEqual(p["collect"]["unsureDays"], 2)

    def test_messages_without_stamp_and_heading_at_the_end_are_counted(self):
        """Issue #55: 38 and 39 (14.11., the newest) have no stamp and the heading of their day never shows its text."""
        def go(page):
            page.evaluate("() => { window.fakeLateDay = {at: 30, until: 99}; }")
            return self.round(page, boundary={"last5": [], "last_iso": "2026-11-14T16:00"}, max_messages=5)
        p = self.flow(go, rows={38: {"kind": "photo"}, 39: {"kind": "photo"}})
        self.assertEqual((p["state"], p["collect"]["unsureDays"]), ("new", 2))

    def test_an_uncertain_day_is_counted_by_the_oldest_day_it_can_be(self):
        """38 and 39 as above, but the clock went back: dated today, they leave a round that ends the day after 14.11. and are counted."""
        def go(page):
            page.evaluate("() => { window.fakeLateDay = {at: 30, until: 99}; window.fakeWhen = {37: ['14.11.2026', '23:50']}; }")
            return self.round(page, boundary={"last5": [], "last_iso": "2026-11-14T12:00", "until_iso": "2026-11-15T00:00"}, max_messages=5)
        p = self.flow(go, rows={38: {"kind": "photo"}, 39: {"kind": "photo"}})
        self.assertEqual({m["dt"][:10] for m in p["chat"]["msgs"]}, {"2026-11-14"})
        self.assertEqual((p["chat"]["msgs"][-1]["dt"], p["collect"]["unsureDays"]), ("2026-11-14T23:50", 2))

    # 36, 37: a kind the collector does not read, without and with msg-container; 39: a picture whose side does not show
    UNREAD = {36: {"kind": "poll", "bare": True, "separator": True}, 37: {"kind": "poll"},
              39: {"kind": "photo", "bare": True, "noside": True}}

    def test_a_row_that_is_drawn_but_not_read_is_counted_apart(self):
        p = self.flow(lambda page: self.round(page, boundary=ALL_NEW, max_messages=35), rows=self.UNREAD)
        self.assert_nothing_raw_crossed()
        self.assertNotIn("Gizli", "\n".join(self.crossed))
        self.assertEqual(p["state"], "new")
        minutes = [m["dt"][11:] for m in p["chat"]["msgs"]]
        self.assertEqual((len(minutes), minutes[-2:]), (37, ["16:30", "17:20"]),
                         "no message for the poll rows, the line or the picture of no side")
        self.assertEqual((p["collect"]["emptyRows"], p["collect"]["unreadRows"]), (0, 3))

    def test_a_voice_message_of_the_real_page_is_read_as_audio_and_not_counted_unread(self):
        # issue #50: ptt_audio_body, ptt-message-waveform and ptt-playback-speed-btn, no audio element and no audio-play icon
        p = self.flow(lambda page: self.round(page, boundary=ALL_NEW), rows={32: {"kind": "audio", "bare": True}, 37: {"kind": "ptt"}})
        self.assert_nothing_raw_crossed()
        msgs = p["chat"]["msgs"]
        self.assertEqual((p["state"], p["n_new"]), ("new", 40))
        self.assertEqual((msgs[37]["mk"], msgs[37]["mk"] == msgs[32]["mk"]), (["audio"], True), "as the other voice messages")
        self.assertEqual(p["collect"]["unreadRows"], 0)

    def test_the_kinds_of_unread_rows_leave_the_page_as_names_and_numbers_only(self):
        # issue #50: collect.unreadKinds = {signature: rows}; a signature is the sorted data-testid / data-icon names of the row
        rows = {**self.UNREAD, 34: {"kind": "time"}, 35: {"kind": "time"}}       # 34: tail-in, 35: tail-out
        p = self.flow(lambda page: self.round(page, boundary=ALL_NEW, max_messages=35), rows=rows)
        self.assert_nothing_raw_crossed()
        self.assertNotIn("Gizli", "\n".join(self.crossed))
        self.assertEqual(p["collect"]["unreadRows"], 5)
        self.assertEqual(p["collect"]["unreadKinds"], {
            "msg-container,msg-meta,tail-in": 1, "msg-container,msg-meta,tail-out": 1,
            "addon-bubble-container,msg-meta,poll-bubble": 1,                       # 36, without a message container
            "msg-container,msg-meta,poll-bubble,tail-out": 1,                       # 37
            "addon-bubble-container,image-thumb,media-album-grid-cell,media-url-provider,msg-meta": 1})   # 39: a picture whose side does not show
        sent = [x for x in self.parts() if x.get("masked") and x.get("final")]
        self.assertEqual(sum(sent[-1]["unreadKinds"].values()), sent[-1]["unreadRows"])

    def test_a_round_without_unread_rows_has_no_kinds(self):
        p = self.flow(lambda page: self.round(page, boundary=ALL_NEW))
        self.assertEqual((p["collect"]["unreadRows"], "unreadKinds" in p["collect"]), (0, False))

    def test_a_side_once_seen_is_kept_and_a_row_unclear_at_first_is_read_later(self):
        album = self.OWN_ALBUM
        rows = {31: {"kind": "loading", "bare": True, "notick": True,     # own by the side its placeholder stands on
                     "then": dict(album, noside=True)},                   # later the pictures, as wide as the list
                33: {"kind": "time", "bare": True, "noside": True,        # unclear at first
                     "then": album},                                      # later the side shows
                35: {"kind": "time", "bare": True, "notick": True,        # only the time: not a side
                     "then": dict(album, noside=True)}}
        media = os.path.join(self.tmp, "media-later")
        p = self.flow(lambda page: self.round(page, boundary=ALL_NEW, media_dir=media, max_messages=35), rows=rows)
        msgs = {m["dt"][11:]: m for m in p["chat"]["msgs"][-10:]}
        got = [(t, msgs[t]["mk"], msgs[t]["own"], sum(k in p["media_files"] for k in msgs[t]["mf"])) for t in ("15:30", "16:10")]
        self.assertEqual(got, [("15:30", ["image"] * 4, True, 4), ("16:10", ["image"] * 4, True, 4)])
        self.assertNotIn("16:30", msgs, "a picture row of no side is given to nobody")
        self.assertEqual((p["collect"]["emptyRows"], p["collect"]["unreadRows"]), (0, 1))

    def test_only_unread_rows_of_the_asked_range_count_and_a_sticker_is_none(self):
        poll, sticker = {"kind": "poll"}, {"kind": "sticker"}
        rows = {18: poll,                        # 13.11: before `from` and before the boundary
                26: poll,                        # 14.11 14:20: before the boundary
                27: sticker, 36: {"kind": "poll", "bare": True}, 37: dict(sticker, bare=True), 38: sticker}

        def go(page):
            counts = []
            for kw in ({"boundary": {"last5": [], "last_iso": "2026-11-14T15:00"}, "max_messages": 30},
                       {"date_from": "2026-11-14", "max_messages": 30}, {"max_messages": 5},
                       # as for the messages, date_from does not apply after a boundary
                       {"boundary": {"last5": [], "last_iso": "2026-11-14T15:00"}, "date_from": "2026-11-15", "max_messages": 30}):
                page.evaluate("""() => { document.querySelector('[data-testid=conversation-info-header-chat-title]').textContent = '';
                    msgsEl.innerHTML = ''; }""")
                p = self.round(page, **kw)
                counts.append((p["state"], p["collect"]["unreadRows"]))
            return counts
        self.assertEqual(self.flow(go, rows=rows), [("new", 1), ("new", 2), ("new", 1), ("new", 1)])
        sent = [x for x in self.parts() if x.get("masked")]
        self.assertEqual([x["unreadRows"] for x in sent if x.get("final")], [1, 2, 1, 1])
        self.assertFalse([x for x in sent if "unreadAt" in x], "the places of single rows left the page")

    def test_a_bare_row_that_fills_late_is_read_and_each_lost_row_is_counted_once(self):
        # with the second look (issue #28): 9 is never drawn; 33 (own) shows its time only and gets its pictures 2 s after its
        # visit; 35 shows its time only for good
        time_only = {"kind": "time", "bare": True}
        p, visits = self.visits({"from": 40, "empty": [9]}, """window.fakeOnVisit = (i, row) => {
            if (i !== 33 || window.fakeSwitched) return;
            window.fakeSwitched = true;
            setTimeout(() => { const el = row.querySelector('[data-late]');
                el.innerHTML = decodeURIComponent(el.dataset.late); el.removeAttribute('data-late'); }, 2000); };""",
            unread_seconds=20, max_messages=37,
            rows={33: dict(time_only, late=self.OWN_ALBUM), 35: dict(time_only, notick=True)})
        msgs = {m["dt"][11:]: m for m in p["chat"]["msgs"][-10:]}
        self.assertEqual((msgs["16:10"]["mk"], msgs["16:10"]["own"], sum(k in p["media_files"] for k in msgs["16:10"]["mf"])),
                         (["image"] * 4, True, 4))
        self.assertNotIn("16:30", msgs)
        self.assertEqual((p["state"], p["collect"]["emptyRows"], p["collect"]["unreadRows"]), ("new", 1, 1))
        self.assertGreaterEqual(visits.get(35, 0), 1, "a row with its time only is visited again")

    def test_export_warns_about_rows_drawn_but_not_read(self):
        def set_rows(rows):
            with sync_playwright() as pw:
                page = wa_web.attach(pw, self.udd, timeout_ms=30000)[1]
                page.evaluate("""(r) => { window.fakeRows = r;
                    document.querySelector('[data-testid=conversation-info-header-chat-title]').textContent = '';
                    msgsEl.innerHTML = ''; }""", rows)
        args = Args(out=os.path.join(self.tmp, "out"), user_data_dir=self.udd, chats=CHAT, anonim=True, no_media=True,
                    max_messages=35)
        set_rows(self.UNREAD)
        try:
            with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()) as e:
                rc = wa_web.cmd_export(args)
        finally:
            set_rows(None)
        self.assertEqual(rc, 0, e.getvalue())
        self.assertIn("3 messages were drawn by WhatsApp Web but could not be read", e.getvalue())

    # ---- long messages (issue #53)
    LONG = " ".join(["kelime"] * 1300) + " SON"         # 9103 characters

    def long_round(self, long, **kw):
        def go(page):
            page.evaluate("(l) => { window.fakeLong = l; }", {str(i): v for i, v in long.items()})
            try:
                return self.round(page, **dict({"boundary": ALL_NEW}, **kw))
            finally:
                page.evaluate("() => { window.fakeLong = null; }")
        p = self.flow(go, texts={i: self.LONG for i in long})
        self.assertEqual((p["state"], len(p["chat"]["msgs"])), ("new", 40))
        return p, {i: "".join(v for k, v in p["chat"]["msgs"][i]["parts"] if k == "text") for i in long}

    def test_a_long_message_is_opened_to_its_end(self):
        # the page opens it in steps, the button is there again after each; one step comes late
        p, got = self.long_round({39: {"cuts": [700, 4000, 7300], "ms": 100}, 36: {"cuts": [700], "ms": 1200}})
        self.assertEqual({i: (len(t), t[-3:]) for i, t in got.items()}, {i: (len(self.LONG), "SON") for i in got})
        self.assertEqual(p["collect"]["cutRows"], 0)

    def test_a_message_that_stays_cut_is_counted(self):
        p, got = self.long_round({39: {"cuts": [700, 4000], "ms": 50, "stuck": 1}, 36: {"cuts": [700, 4000], "ms": 50, "bare": 1}})
        self.assertEqual({i: (len(t) > 3900, t[-1:]) for i, t in got.items()}, {39: (True, "…"), 36: (True, "…")})
        self.assertEqual(p["collect"]["cutRows"], 2)

    # ---- all attachments (issue #34)
    COUNTERS = "() => [window.downloads, window.menuDeletes, window.mediaTouches, window.viewerOpens, window.browserDownloads]"
    ZERO = "() => { window.downloads = window.menuDeletes = window.mediaTouches = window.viewerOpens = window.browserDownloads = 0; }"

    def test_all_attachments_come_through_the_download_item(self):
        media = os.path.join(self.tmp, "media-in")

        def go(page):
            page.evaluate(self.ZERO)
            page.evaluate("() => { window.click0 = HTMLAnchorElement.prototype.click; }")
            p = self.round(page, chat="Ekler Grubu", boundary=ALL_NEW, media_dir=media, attachments={"max_mb": 1, "wait_seconds": 10})
            return p, page.evaluate(self.COUNTERS), page.evaluate("() => HTMLAnchorElement.prototype.click === window.click0")
        p, counters, own_click = self.flow(go)
        self.assert_nothing_raw_crossed()
        text = _B64.sub(r"\1", "\n".join(self.crossed))
        for raw in ("Teklif", "teklif", "Liste", "Buyuk", "PTT-0001", "Klip"):
            self.assertNotIn(raw, text, "a file name crossed the page boundary")
        msgs = p["chat"]["msgs"]
        self.assertEqual([m["mk"] for m in msgs], [[], ["document"], ["audio"], ["video"], ["document"], ["document"], ["sticker"], ["document"], ["video"]])
        self.assertEqual([m["mx"] for m in msgs], [[], ["pdf"], ["ogg"], ["mp4"], ["xlsx"], ["zip"], ["png"], ["bin"], ["mp4"]])
        self.assertEqual([m["mr"] for m in msgs], [[], [None], [None], [None], ["not_on_server"], ["too_large"], [None], [None], [None]])
        self.assertEqual(sorted(os.path.splitext(n)[1] for n in os.listdir(media)), [".bin", ".mp4", ".mp4", ".ogg", ".pdf", ".png"])
        with open(os.path.join(media, p["media_files"][msgs[1]["mf"][0]]), "rb") as f:
            self.assertEqual(f.read(), b"uydurma-1")        # the bytes of this message, not of its neighbour
        with open(os.path.join(media, p["media_files"][msgs[8]["mf"][0]]), "rb") as f:
            self.assertEqual(f.read(), b"\0\0\0\x18ftypisomuydurma-8")        # a video that needed its download button first
        # six downloads offered, none by the browser itself; nothing deleted, played or opened
        self.assertEqual(counters, [6, 0, 0, 0, 0])
        self.assertTrue(own_click)                          # the page's own click is back in place
        path, md, _ = self.write(p, "att", media)
        self.assertIn("[document: pdf] [%s]" % p["media_files"][msgs[1]["mf"][0]], md.decode("utf-8"))

    BIG = """(mb) => { const one = new Blob([new Uint8Array(1024 * 1024 - 8)]);
        window.fakeParts = (m) => !m.size ? null : Array.from({length: mb}, (_, i) => [String(i).padStart(8, "0"), one]).flat(); }"""

    def big_round(self, mb, **att):
        media = os.path.join(self.tmp, "media-big-%d-%d" % (mb, len(att)))

        def go(page):
            page.evaluate(self.BIG, mb)
            try:
                return self.round(page, chat="Ekler Grubu", boundary=ALL_NEW, media_dir=media, attachments=dict({"kinds": ["document"], "wait_seconds": 20}, **att))
            finally:
                page.evaluate("() => { window.fakeParts = null; }")
        p = self.flow(go)
        m = p["chat"]["msgs"][5]
        return p, m, os.path.join(media, p["media_files"].get((m["mf"] or [None])[0]) or "none")

    def test_a_big_file_comes_in_pieces(self):
        p, m, path = self.big_round(95, max_mb=120)
        self.assertEqual((m["mr"], os.path.getsize(path)), ([None], 95 * 1024 * 1024))
        with open(path, "rb") as f:
            marks = []
            for i in range(95):
                f.seek(i * 1024 * 1024)
                marks.append(f.read(8))
        self.assertEqual(marks, [b"%08d" % i for i in range(95)])            # every piece, in its place
        self.assertLess(max(map(len, self.crossed)), 9 * 1024 * 1024)        # never the whole file at once
        self.assert_nothing_raw_crossed()

    def test_big_files_need_a_caller_that_reads_pieces_and_go_with_the_next_round(self):
        # an older wa_web.py does not send `pieces`: nothing may come without its bytes
        old = wa_web._RUN_JS.replace("o.emit =", "o.attachments && delete o.attachments.pieces; o.emit =")
        self.assertNotEqual(old, wa_web._RUN_JS)
        with mock.patch.object(wa_web, "_RUN_JS", old):
            _, m, path = self.big_round(95, max_mb=120)
        self.assertEqual((m["mr"], os.path.exists(path)), (["too_large"], False))

        def go(page):       # what a round that was cut off left behind
            page.evaluate("() => { (window.__waBigFiles || (window.__waBigFiles = new Map())).set('media-1', new Blob(['x'])); }")
            self.round(page, chat="Ekler Grubu", boundary=ALL_NEW, media_dir=os.path.join(self.tmp, "next"), attachments={"kinds": ["document"], "wait_seconds": 20})
            return page.evaluate("() => window.__waBigFiles.size")
        self.assertEqual(self.flow(go), 0)

    def test_a_big_file_needs_a_limit_over_80_mb_and_keeps_to_the_total(self):
        for att in ({}, {"max_mb": 90}, {"max_mb": 120, "total_mb": 90}):
            _, m, path = self.big_round(95, **att)
            self.assertEqual((m["mr"], os.path.exists(path)), (["too_large"], False), att)

    def test_a_file_that_comes_too_late_is_neither_saved_nor_downloaded(self):
        media = os.path.join(self.tmp, "media-in")

        def go(page):
            page.evaluate(self.ZERO)
            # the menu of message 4 does not open; the page closes the chat on an Escape with nothing open (issue #46)
            page.evaluate("() => { window.click0 = HTMLAnchorElement.prototype.click; window.fakeLate = {1: 15000}; window.fakeNoMenu = [4]; window.chatClosed = 0; }")
            p = self.round(page, chat="Ekler Grubu", boundary=ALL_NEW, media_dir=media, attachments={"kinds": ["document"], "wait_seconds": 2})
            self.assertEqual(page.evaluate("() => window.chatClosed"), 0, "the collector closed the chat")
            page.wait_for_function("() => window.downloads === 3", timeout=30000)
            counters = page.evaluate(self.COUNTERS)
            page.evaluate("() => { window.__waHeldFiles.owed = []; }")     # else the page keeps holding files back for 10 minutes
            page.wait_for_function("() => HTMLAnchorElement.prototype.click === window.click0", timeout=15000)
            page.evaluate("() => { window.fakeLate = null; }")
            return p, counters
        p, counters = self.flow(go)
        msgs = p["chat"]["msgs"]
        self.assertEqual([m["mr"] for m in msgs], [[], ["failed"], ["off"], ["off"], ["failed"], [None], ["off"], [None], ["off"]])
        self.assertEqual(p["collect"]["failed"], {"no_menu": 1, "never_came": 1})
        for i in (5, 7):
            with open(os.path.join(media, p["media_files"][msgs[i]["mf"][0]]), "rb") as f:
                self.assertTrue(f.read().startswith(b"uydurma-%d" % i))
        self.assertEqual(counters, [3, 0, 0, 0, 0])
        self.assert_nothing_raw_crossed()

    def stray(self, how, wait):
        """A round for the voice message (message 2) while a PDF is downloaded by hand -> (payload, the saved files)"""
        media = os.path.join(self.tmp, "media-in")

        def go(page):
            page.evaluate(self.ZERO)
            page.evaluate("(how) => { window.click0 = HTMLAnchorElement.prototype.click; window.fakeStray = {2: how}; window.fakeLate = {2: 1500}; }", how)
            try:
                p = self.round(page, chat="Ekler Grubu", boundary=ALL_NEW, media_dir=media,
                               attachments={"kinds": ["audio"], "wait_seconds": wait})
                return p, page.evaluate(self.COUNTERS)
            finally:       # else the page keeps holding files back for 10 minutes; the next test needs the page's own click
                page.evaluate("() => { window.fakeLate = null; if (window.__waHeldFiles) window.__waHeldFiles.owed = []; }")
                page.wait_for_function("() => HTMLAnchorElement.prototype.click === window.click0", timeout=15000)
        p, counters = self.flow(go)
        self.assertEqual(counters, [1, 0, 0, 0, 0])     # neither file reached the disk by the browser
        self.assert_nothing_raw_crossed()
        saved = []
        for name in sorted(os.listdir(media) if os.path.isdir(media) else []):
            with open(os.path.join(media, name), "rb") as f:
                saved.append((os.path.splitext(name)[1], f.read()))
        return p, saved

    def test_a_pdf_that_arrives_while_a_voice_message_is_waited_for_is_not_taken(self):
        p, saved = self.stray("only", 3)
        self.assertEqual(saved, [])
        self.assertEqual((p["chat"]["msgs"][2]["mr"], p["collect"]["failed"]), (["failed"], {"wrong_kind": 1}))

    def test_the_voice_message_that_arrives_after_a_pdf_is_still_taken(self):
        p, saved = self.stray("first", 10)
        self.assertEqual(saved, [(".ogg", b"OggSuydurma-2")])
        self.assertEqual(p["chat"]["msgs"][2]["mr"], [None])

    def test_a_document_that_came_under_its_own_name_is_kept_whatever_it_holds(self):
        """Files with the wrong extension are common (here a zip named .pdf); the name already says that it is the awaited one."""
        media = os.path.join(self.tmp, "media-in")

        def go(page):
            page.evaluate("() => { window.fakeHead = {1: 'PK\\x03\\x04 '}; }")
            return self.round(page, chat="Ekler Grubu", boundary={"last5": [], "last_iso": "2026-11-14T10:59", "until_iso": "2026-11-14T11:10"},
                              media_dir=media, attachments={"kinds": ["document"], "wait_seconds": 5})
        p = self.flow(go)
        self.assertEqual([m["mr"] for m in p["chat"]["msgs"]], [[], [None]])
        name, = os.listdir(media)
        with open(os.path.join(media, name), "rb") as f:
            self.assertEqual(f.read(), b"PK\x03\x04 uydurma-1")

    def test_a_document_without_a_name_is_told_by_the_type_the_page_shows(self):
        media = os.path.join(self.tmp, "media-in")

        def go(page):
            page.evaluate("""() => { window.fakeNameless = {1: 'XLS'}; window.fakeStray = {1: 'first'}; window.fakeLate = {1: 1500};
                document.querySelector('[data-testid=conversation-info-header-chat-title]').textContent = ''; }""")
            try:
                return self.round(page, chat="Ekler Grubu", boundary={"last5": [], "last_iso": "2026-11-14T10:59", "until_iso": "2026-11-14T11:10"},
                                  media_dir=media, attachments={"kinds": ["document"], "wait_seconds": 10})
            finally:
                page.evaluate("() => { window.fakeLate = null; if (window.__waHeldFiles) window.__waHeldFiles.owed = []; }")
        p = self.flow(go)
        self.assertEqual([m["mr"] for m in p["chat"]["msgs"]], [[], [None]])
        name, = os.listdir(media)
        with open(os.path.join(media, name), "rb") as f:
            self.assertEqual(f.read(), b"uydurma-1")

    def test_the_second_look_saves_pictures_and_reads_each_attachment_once(self):
        # message 0 is a picture that arrives after the first look's wait; document 7 has no content until the second look
        media = os.path.join(self.tmp, "media-in")

        def go(page):
            page.evaluate(self.ZERO)
            page.evaluate("""() => { const timer = setInterval(() => {
                const el = msgsEl.querySelector('[data-late]');
                if ((window.__waStatus || {}).phase !== 'revisit' || !el) return;
                clearInterval(timer); el.innerHTML = decodeURIComponent(el.dataset.late); el.removeAttribute('data-late'); }, 20); }""")
            p = self.round(page, chat="Ekler Grubu", boundary=ALL_NEW, media_dir=media,
                           attachments={"kinds": ["image", "document"], "wait_seconds": 10})
            return p, page.evaluate(self.COUNTERS)
        p, counters = self.flow(go, burst={"at": [0], "slowDl": 5000, "empty": [7]})
        msgs = p["chat"]["msgs"]
        self.assertEqual((msgs[0]["mk"], msgs[7]["mk"]), (["image"], ["document"]))
        self.assertEqual([msgs[i]["mf"][0] in p["media_files"] for i in (0, 1, 7)], [True, True, True])
        self.assertEqual(counters, [3, 0, 0, 0, 0])       # documents 1, 5 and 7, each once
        self.assert_nothing_raw_crossed()

    def test_only_the_kinds_asked_for_are_read_and_a_transcript_comes_back_masked(self):
        media = os.path.join(self.tmp, "media-in")

        def go(page):
            page.evaluate(self.ZERO)
            boundary = dict(ALL_NEW, until_iso="2026-11-14T11:30")
            first = self.round(page, chat="Ekler Grubu", boundary=boundary, media_dir=media, attachments={"kinds": ["audio"], "wait_seconds": 10})
            counters = page.evaluate(self.COUNTERS)
            key = first["chat"]["msgs"][2]["k"]
            second = self.round(page, chat="Ekler Grubu", boundary=boundary, attachments={}, transcripts={key: {"0": "Deniz Test 0532 000 00 00"}})
            return first, counters, second
        first, counters, second = self.flow(go)
        self.assertEqual(counters, [1, 0, 0, 0, 0])
        self.assertEqual([m["mr"] for m in first["chat"]["msgs"]], [[], ["off"], [None], ["off"], ["off"], ["off"]])
        self.assertEqual([m["k"] for m in second["chat"]["msgs"]], [m["k"] for m in first["chat"]["msgs"]])
        part = second["chat"]["msgs"][2]["parts"][-1]
        self.assertEqual((part[0], part[2]), ("transcript", 0))
        self.assertIn("[phone]", part[1])
        self.assert_nothing_raw_crossed()

    def test_without_the_option_no_attachment_menu_is_opened(self):
        def go(page):
            page.evaluate(self.ZERO)
            p = self.round(page, chat="Ekler Grubu", boundary=ALL_NEW, media_dir=os.path.join(self.tmp, "m0"))
            return p, page.evaluate(self.COUNTERS)
        p, counters = self.flow(go)
        self.assertEqual((counters[0], counters[1]), (0, 0))
        self.assertFalse(any("mx" in m or "mr" in m for m in p["chat"]["msgs"]))

    def test_checkpoints_are_masked_snapshots(self):
        p = self.flow(lambda page: self.round(page, boundary=ALL_NEW, checkpoint_minutes=0.0001), TEXTS)
        self.assertEqual((p["state"], p["n_new"]), ("new", 40))
        parts = self.parts()
        snaps = [x for x in parts if x.get("snapshot")]
        self.assertGreaterEqual(len(snaps), 2, [sorted(x) for x in parts])
        for x in parts:
            self.assertTrue(x.get("masked"))
            self.assertNotIn("rows", x)
            self.assertNotIn("chat", x)
            self.assertNotIn("sealed", x)
        self.assertTrue(all(x["round"]["state"] == "new" for x in snaps))
        self.assert_nothing_raw_crossed()

    def test_rows_jumped_over_are_fetched_or_the_round_is_refused(self):
        """Issue #36: the page jumps from messages 30-39 to 10-19 while the collector scrolls up."""
        def go(page):
            out = [self.round(page, boundary=ALL_NEW)]
            page.evaluate("() => { window.jumps = 0; }")
            for jump in ("back", "stuck"):
                page.evaluate("""(j) => { window.fakeJump = j;
                    document.querySelector('[data-testid=conversation-info-header-chat-title]').textContent = ''; }""", jump)
                out.append(self.round(page, boundary=ALL_NEW))
                self.assertEqual(page.evaluate("() => window.jumps"), len(out) - 1, "the page did not jump")
            page.evaluate("() => { window.fakeJump = null; }")
            return out
        plain, back, stuck = self.flow(go, TEXTS)
        self.assertEqual((back["state"], back["n_new"]), ("new", 40), {k: v for k, v in back.items() if k != "chat"})
        self.assertEqual([m["k"] for m in back["chat"]["msgs"]], [m["k"] for m in plain["chat"]["msgs"]])
        self.assertEqual((stuck["state"], stuck.get("reason"), stuck.get("gaps")), ("mismatch", "gap", 1), stuck["n_new"])
        self.assertNotIn("chat", stuck)
        self.assert_nothing_raw_crossed()

    def test_the_way_back_over_a_jump_waits_for_a_page_that_loads_slowly(self):
        """Issue #43: the way back was 40 steps, however fast they are; the page needs its time to load the rows in between."""
        def go(page):
            page.evaluate("() => { window.jumps = 0; window.fakeBackMs = 4000; window.fakeJump = 'back'; }")
            r = self.round(page, boundary=ALL_NEW)
            self.assertEqual(page.evaluate("() => window.jumps"), 1, "the page did not jump")
            return r
        r = self.flow(go, TEXTS)
        self.assertEqual((r["state"], r["n_new"]), ("new", 40), {k: v for k, v in r.items() if k != "chat"})

    # ---- why the scrolling ended, and whether the asked start was reached (issue #46)
    # The page's clock runs five times as fast, so the waits keep their real length on it.
    FAST = """() => { const now = window.realNow = window.realNow || Date.now, later = window.realLater = window.realLater || window.setTimeout, t0 = now();
        Date.now = () => t0 + (now() - t0) * 5;
        window.setTimeout = (f, ms, ...a) => later(f, (ms || 0) / 5, ...a); }"""

    def at_top(self, top, top_sec=70, action=None, before=None, **kw):
        """A round over a page that does `top` (window.fakeTop) at the top -> (payload, the seconds it took on the page)"""
        def go(page):
            first = before(page) if before else {}
            page.evaluate("(t) => { window.fakeTop = t; document.querySelector('[data-testid=conversation-info-header-chat-title]').textContent = ''; }", top)
            page.evaluate(self.FAST)
            try:
                if action:
                    page.evaluate(action)
                p = self.round(page, max_messages=0, top_sec=top_sec, **dict(kw, **first))
                s = page.evaluate("() => window.__waStatus.heartbeat - (window.fakeFrom || window.__waStatus.startedAt)")
            finally:
                page.evaluate("() => { Date.now = window.realNow; window.setTimeout = window.realLater; window.fakeFrom = null; }")
            return p, s / 1000
        p, seconds = self.flow(go, TEXTS)
        self.assert_nothing_raw_crossed()
        return p, seconds

    def assert_end(self, p, state, n_new, end, oldest, complete):
        c = p["collect"]
        self.assertEqual((p["state"], p["n_new"], c.get("end"), c.get("oldest"), c.get("gaps"), c["complete"]),
                         (state, n_new, end, oldest, 0, complete))

    def test_a_message_that_came_late_does_not_look_like_the_start_day(self):
        # 14 November begins at message 20; message 30, among those of 00:18 and 00:22, was sent the day before at 23:50
        def before(page):
            page.evaluate("""() => { window.fakeWhen = {30: ['13.11.2026', '23:50']};
                for (let i = 20; i < 40; i++) window.fakeWhen[i] = window.fakeWhen[i] || ['14.11.2026', '00:' + String((i - 20) * 2).padStart(2, '0')]; }""")
            return {}
        p, _ = self.at_top({"at": 10}, before=before, date_from="2026-11-14")
        self.assert_end(p, "new", 19, "from", "2026-11-13", True)

    def test_a_late_message_above_a_burst_of_pictures_does_not_look_like_the_start_day(self):
        # as above, but 31 to 39 are pictures without text: message 30 is the only one with a stamp in the first rows
        def before(page):
            page.evaluate("""() => { window.fakeBurst = {from: 31}; window.fakeWhen = {30: ['13.11.2026', '23:50']};
                for (let i = 20; i < 40; i++) window.fakeWhen[i] = window.fakeWhen[i] || ['14.11.2026', '00:' + String((i - 20) * 2).padStart(2, '0')]; }""")
            return {}
        p, _ = self.at_top({"at": 10}, before=before, date_from="2026-11-14")
        self.assert_end(p, "new", 19, "from", "2026-11-13", True)

    def test_messages_after_the_end_of_a_window_do_not_count_for_the_maximum(self):
        # 20 messages stand after until_iso; the window itself has 11
        p = self.flow(lambda page: self.round(page, boundary=dict(ALL_NEW, last_iso="2026-11-13T10:00", until_iso="2026-11-14T13:00"),
                                              max_messages=15), TEXTS)
        self.assert_end(p, "new", 11, "max", "2026-11-13", True)

    def test_attachments_after_the_end_of_a_window_are_not_fetched(self):
        def go(page):
            page.evaluate(self.ZERO)
            p = self.round(page, chat="Ekler Grubu", boundary={"last5": [], "last_iso": "2026-11-14T10:59", "until_iso": "2026-11-14T11:20"},
                           media_dir=os.path.join(self.tmp, "m-until"), attachments={"kinds": ["document"], "wait_seconds": 10})
            return p, page.evaluate(self.COUNTERS)
        p, counters = self.flow(go)
        self.assertEqual([m["mr"] for m in p["chat"]["msgs"]], [[], [None], ["off"], ["off"]])
        self.assertEqual((counters, p["collect"]["missing"], p["collect"]["failed"]), ([1, 0, 0, 0, 0], 0, {}))

    def test_vain_waits_count_for_their_own_kind(self):
        # three videos whose download button leads to nothing, then the fourth is left alone; the documents still come
        def go(page):
            page.evaluate(self.ZERO)
            page.evaluate("""() => { window.kept = attach.slice();
                for (const i of [2, 3, 4]) attach[i] = Object.assign({}, attach[i], {kind: 'vthumb', load: 1, stuck: 1, gone: 0});
                attach[8] = Object.assign({}, attach[8], {loaded: 0}); }""")
            try:
                return self.round(page, chat="Ekler Grubu", boundary=ALL_NEW, media_dir=os.path.join(self.tmp, "m-kind"),
                                  attachments={"kinds": ["document", "video"], "wait_seconds": 2}), page.evaluate(self.COUNTERS)
            finally:
                page.evaluate("() => { attach.splice(0, attach.length, ...window.kept); }")
        p, counters = self.flow(go)
        self.assertEqual([m["mr"] for m in p["chat"]["msgs"]],
                         [[], [None], ["failed"], ["failed"], ["failed"], [None], ["off"], [None], ["failed"]])
        self.assertEqual((p["collect"]["failed"], counters), ({"never_came": 3, "given_up": 1}, [3, 0, 0, 0, 0]))

    def test_a_menu_that_opens_late_is_closed_at_the_end(self):
        def go(page):
            page.evaluate("() => { window.chatClosed = 0; window.fakeNoMenu = [7]; window.fakeMenuMs = 3500; }")
            p = self.round(page, chat="Ekler Grubu", boundary=ALL_NEW, media_dir=os.path.join(self.tmp, "m-late"),
                           attachments={"kinds": ["document"], "wait_seconds": 10})
            return p, page.evaluate("() => [document.querySelectorAll('#ctxmenu').length, window.chatClosed]")
        p, left = self.flow(go)
        self.assertEqual((p["chat"]["msgs"][7]["mr"], left), (["failed"], [0, 0]))

    def test_older_rows_that_come_after_75_seconds_are_waited_for(self):
        p, _ = self.at_top({"at": 10, "ms": 75000}, top_sec=180, date_from="2026-11-14")
        self.assert_end(p, "new", 20, "from", "2026-11-13", True)

    def test_older_rows_that_need_a_larger_movement_are_loaded(self):
        p, _ = self.at_top({"at": 10, "move": 250}, date_from="2026-11-14")
        self.assert_end(p, "new", 20, "from", "2026-11-13", True)

    def test_older_rows_that_never_come_are_not_a_complete_round(self):
        p, seconds = self.at_top({"at": 10, "never": 1}, top_sec=0, date_from="2026-11-14")
        self.assert_end(p, "new", 10, "waited", "2026-11-14", False)
        self.assertTrue(180 <= seconds < 260, seconds)

    def test_a_chat_that_begins_after_the_asked_day_shows_it_by_its_first_line(self):
        p, _ = self.at_top({"at": 40, "notice": 1}, date_from="2026-11-01")
        self.assert_end(p, "new", 40, "chat_start", "2026-11-13", True)

    def test_a_chat_without_its_first_line_is_returned_and_not_certain(self):
        p, _ = self.at_top({"at": 40}, date_from="2026-11-01")
        self.assert_end(p, "new", 40, "waited", "2026-11-13", False)

    def test_older_messages_only_on_the_phone_are_said_and_not_waited_for_longer(self):
        p, seconds = self.at_top({"at": 10, "never": 1, "phone": 1}, top_sec=0, date_from="2026-11-14")
        self.assert_end(p, "new", 10, "phone", "2026-11-14", False)
        self.assertTrue(p["collect"]["olderOnPhone"])
        self.assertLess(seconds, 130)

    def test_stop_ends_the_wait_at_the_top_at_once(self):
        p, seconds = self.at_top({"at": 10, "never": 1}, date_from="2026-11-14", action="""() => { const timer = setInterval(() => {
            if (loaded !== 10 || msgsEl.scrollTop > 5 || (window.__waStatus || {}).phase !== 'collect') return;
            clearInterval(timer); setTimeout(() => { window.fakeFrom = Date.now(); window.__waCollect.stop(); }, 7000); }, 20); }""")
        self.assert_end(p, "new", 10, "stopped", "2026-11-14", False)
        self.assertLess(seconds, 8, "from Stop to the end of the round")

    def test_a_round_that_found_its_boundary_waits_no_longer_than_before(self):
        def before(page):
            r = self.round(page, boundary=ALL_NEW)
            return {"boundary": {"last5": r["last5"], "last_iso": r["last_iso"]}}
        p, seconds = self.at_top({"at": 40}, top_sec=0, before=before)
        self.assert_end(p, "none", 0, "boundary", "2026-11-13", True)
        self.assertLess(seconds, 130)

    def test_a_boundary_that_was_not_reached_is_not_complete(self):
        p, _ = self.at_top({"at": 10, "never": 1}, boundary={"last5": [], "last_iso": "2026-11-14T13:10"})
        self.assert_end(p, "new", 10, "waited", "2026-11-14", False)

    def test_a_chat_that_goes_away_is_refused_like_a_gap(self):
        p, seconds = self.at_top({"at": 10, "close": 1}, boundary={"last5": [], "last_iso": "2026-11-14T13:10"})
        self.assertEqual((p["state"], p.get("reason"), p["collect"].get("end"), p["collect"]["complete"]), ("mismatch", "gap", "lost", False))
        self.assertNotIn("chat", p)
        self.assertLess(seconds, 60)

    def test_a_viewer_that_closes_slowly_does_not_cost_the_chat(self):
        def go(page):
            page.evaluate("() => { window.chatClosed = 0; window.fakeCloseMs = 700; }")
            p = self.round(page, boundary=ALL_NEW, media_dir=os.path.join(self.tmp, "m-slow"))
            return p, page.evaluate("() => window.chatClosed")
        p, closed = self.flow(go, TEXTS)
        self.assertEqual((closed, p["n_new"], p["collect"]["media"], p["collect"]["missing"]), (0, 40, 16, 0))

    def test_errors_and_status_carry_no_name(self):
        def go(page):
            with self.assertRaises(wa_web.TabRoundError) as c:
                self.round(page, chat="deneme grup")
            return c.exception, page.evaluate("() => window.__waStatus")
        err, status = self.flow(go)
        self.assertEqual(err.kind, "collect")
        self.assertIn("More than one", err.detail)
        self.assertIn("2 candidates", err.detail)
        self.assertEqual([sorted(r) for r in status["results"]], [["error"]])
        text = "\n".join(self.crossed)
        self.assertNotIn("Deneme", text)
        self.assertNotIn("deneme", text)

    # ---- pictures at the end of a burst that are not loaded yet (issue #28)
    def assert_burst_pictures(self, boundary, burst):
        media = os.path.join(self.tmp, "media-burst")
        p = self.flow(lambda page: self.round(page, boundary=boundary, media_dir=media), burst=burst)
        n = 40 - burst["from"]
        self.assertEqual(p["state"], "new")
        msgs = p["chat"]["msgs"][-n:]
        self.assertEqual([x["mk"] for x in msgs], [["image"]] * n)
        saved = [x["mf"][0] in p["media_files"] for x in msgs]
        self.assertEqual(saved, [True] * n, "pictures of the burst saved, oldest first")

    def test_the_round_saves_pictures_still_loading_at_the_end_of_the_list(self):
        self.assert_burst_pictures({"last5": [], "last_iso": "2026-11-14T16:10"},
                                   {"from": 34, "lazyMs": 1500, "windowed": True})

    def test_a_request_for_the_minutes_of_the_burst_saves_its_pictures(self):
        self.assert_burst_pictures({"last5": [], "last_iso": "2026-11-14T16:10", "until_iso": "2026-11-14T17:31"},
                                   {"from": 34, "lazyMs": 1500, "windowed": True})

    def test_a_picture_that_arrives_after_the_download_wait_is_saved(self):
        self.assert_burst_pictures({"last5": [], "last_iso": "2026-11-14T17:20"}, {"from": 39, "slowDl": 5000})

    # ---- a download that WhatsApp gives up, and one that only takes long (issue #48)
    def spin_round(self, spin):
        """One picture at the end of the chat whose arrow turns into a spinner at the click. -> payload."""
        media = os.path.join(self.tmp, "media-spin")

        def go(page):
            return self.round(page, boundary=ALL_NEW, media_dir=media, attachments={"kinds": ["image"], "wait_seconds": 10})
        return self.flow(go, burst={"from": 39, "spin": spin})

    def test_a_picture_whose_arrow_comes_back_after_the_spinner_has_a_reason_of_its_own(self):
        p = self.spin_round({"ms": 2500})
        msg = p["chat"]["msgs"][-1]
        self.assertEqual((msg["mk"], msg["mr"], msg["mf"][0] in p["media_files"]), (["image"], ["failed"], False))
        self.assertEqual(p["collect"]["failed"], {"not_available": 1})
        self.assert_nothing_raw_crossed()

    # ---- the second look stays bounded (issue #28)
    def second_look(self, burst, action=None, boundary=ALL_NEW, seconds=None, unread_seconds=None, max_messages=40, rows=None):
        """A round with media on a burst chat. action: JS that sets window.fakeOnLook(i), called at every click on a
        thumbnail of message i during the second look. seconds: the time for pictures, unread_seconds: the
        time for messages never read. max_messages: fewer than 40 if rows stay empty, or the collector waits a minute for older
        ones at the top. -> (payload, the message numbers clicked in the second look, the scroll position of the message list afterwards)"""
        media = os.path.join(self.tmp, "media-look")

        def go(page):
            page.evaluate("""() => { window.fakeLook = []; window.fakeOnThumb = (th) => {
                if ((window.__waStatus || {}).phase !== 'revisit') return;
                const i = Number(th.closest('[data-id]').getAttribute('data-id').slice(2));
                window.fakeLook.push(i); if (window.fakeOnLook) window.fakeOnLook(i); }; }""")
            if action:
                page.evaluate(action)
            limits = "o.lookSec = %d; o.unreadSec = %d; o.emit =" % (seconds or 0, unread_seconds or 0)    # 0: the default
            run_js = wa_web._RUN_JS.replace("o.emit =", limits)
            with mock.patch.object(wa_web, "_RUN_JS", run_js):
                p = self.round(page, boundary=boundary, media_dir=media, max_messages=max_messages)
            page.evaluate("() => { window.fakeScans = null; }")
            return p, page.evaluate("() => window.fakeLook"), page.evaluate("() => document.getElementById('msgs').scrollTop")
        return self.flow(go, burst=burst, rows=rows)

    NEVER = {"from": 34, "lazyMs": 10 ** 9}     # six pictures at the end that never load

    def saved(self, p, *numbers):
        return [p["chat"]["msgs"][i]["mf"][0] in p["media_files"] for i in numbers]

    def picture_sizes(self, p, *numbers):
        files = [p["media_files"].get(p["chat"]["msgs"][i]["mf"][0]) for i in numbers]
        return [f and png_size(os.path.join(self.tmp, "media-look", f)) for f in files]

    def test_the_rough_preview_of_a_fresh_picture_is_never_saved(self):
        # the picture (120 px) comes 1.5 s after the preview (90 px) and stands behind it in the tile (issue #52)
        for more in ({}, {"button": True}):
            with self.subTest(more):
                p, clicked, _ = self.second_look(dict({"from": 38, "rough": 1500}, **more))
                self.assertEqual((p["state"], self.picture_sizes(p, 38, 39)), ("new", [120, 120]))
                if not more:
                    self.assertFalse({38, 39} & set(clicked), "no viewer while the picture is on its way")

    def test_a_picture_file_without_its_last_scans_is_not_saved(self):
        # the safety net: a preview without any mark on the page. low bits missing: one scan, a later scan, none
        for scans, whole in (([1], False), ([1, 0, 2], False), ([1, 0], True)):
            with self.subTest(scans):
                p, _, _ = self.second_look({"from": 39, "lazyMs": 100}, "() => { window.fakeScans = %s; }" % scans, seconds=10)
                self.assertEqual((p["state"], self.saved(p, 39), p["collect"]["missing"] == 0), ("new", [whole], whole))

    def test_a_picture_that_stays_a_preview_is_missing(self):
        p, clicked, _ = self.second_look({"from": 39, "rough": 0}, seconds=10)
        self.assertEqual((p["state"], self.picture_sizes(p, 39), 39 in clicked), ("new", [None], False))
        self.assertEqual(p["collect"]["missing"], 1)

    def test_pictures_that_never_load_end_with_the_time_budget(self):
        p, clicked, _ = self.second_look(self.NEVER, seconds=3)
        self.assertEqual((p["state"], self.saved(p, *range(34, 40))), ("new", [False] * 6))
        self.assertEqual(clicked, [39], "one thumbnail, the newest, fills a budget of 3 s: no further viewer after it")

    def test_a_message_never_read_is_not_under_the_time_budget(self):
        # message 20 has no content in the first look and gets it while the second look is at the newest picture, which
        # never loads and fills the budget; its row is out of the list by then
        p, _, _ = self.second_look(dict(self.NEVER, empty=[20], windowed="both"), """() => { window.fakeOnLook = () => {
            const el = [...msgsEl.children, ...below].map((n) => n.row || n).map((n) => n.querySelector('[data-late]')).find(Boolean);
            if (el) { el.innerHTML = decodeURIComponent(el.dataset.late); el.removeAttribute('data-late'); } }; }""", seconds=20)
        self.assertEqual((p["state"], len(p["chat"]["msgs"])), ("new", 40))

    # counts the visits (scrollIntoView) of each row in the second look: window.fakeVisits = {message number: visits};
    # window.fakeOnVisit(i, row) sees each of them
    VISITS = """() => { window.fakeVisits = {};
        const go = window.fakeScroll = window.fakeScroll || Element.prototype.scrollIntoView;    // the page is shared by the tests
        Element.prototype.scrollIntoView = function (...a) {
            const id = (window.__waStatus || {}).phase === 'revisit' && this.querySelector('[data-id]');
            if (id) { const i = Number(id.getAttribute('data-id').slice(2)); window.fakeVisits[i] = (window.fakeVisits[i] || 0) + 1;
                if (window.fakeOnVisit) window.fakeOnVisit(i, this); }
            return go.apply(this, a); }; %s }"""

    def visits(self, burst, more="", **limits):
        """second_look that also gives {message number: visits}"""
        seen = {}
        real = self.round

        def round_(page, **kw):
            p = real(page, **kw)
            seen.update(page.evaluate("() => window.fakeVisits"))
            return p
        with mock.patch.object(self, "round", round_):
            p, _, _ = self.second_look(burst, self.VISITS % more, **limits)
        return p, {int(i): n for i, n in seen.items()}

    def test_rows_that_stay_empty_do_not_use_up_the_time_of_the_pictures(self):
        # picture 5 arrives as the second look starts; the 25 newer rows without content take about 4 s, twice its time
        p, _, _ = self.second_look({"from": 40, "at": [5], "lazyMs": 10 ** 9, "empty": list(range(8, 33))}, """() => {
            const timer = setInterval(() => {
                if ((window.__waStatus || {}).phase !== 'revisit') return;
                clearInterval(timer);
                arrive(msgsEl.querySelector('[data-id$="00005"] [data-testid=image-thumb]')); }, 20); }""", seconds=2, unread_seconds=6, max_messages=15)
        self.assertEqual((p["state"], p["collect"]["emptyRows"], self.saved(p, 5)), ("new", 25, [True]))

    def test_a_row_that_stays_empty_is_visited_once_and_read_if_it_fills_later(self):
        # rows 9 and 30 never get content, row 20 gets it 2 s after its visit
        p, visits = self.visits({"from": 40, "empty": [9, 20, 30]}, """window.fakeOnVisit = (i, row) => {
            if (i !== 20 || window.fakeFills) return;
            window.fakeFills = true;
            setTimeout(() => { const el = row.querySelector('[data-late]');
                el.innerHTML = decodeURIComponent(el.dataset.late); el.removeAttribute('data-late'); }, 2000); };""", unread_seconds=8, max_messages=37)
        self.assertEqual([visits.get(i) for i in (9, 20, 30)], [1, 1, 1], "visits of the rows without content")
        self.assertEqual((p["state"], p["collect"]["emptyRows"]), ("new", 2))

    def test_the_time_for_rows_that_stay_empty_is_limited(self):
        empty = list(range(8, 33))      # about 4 s for one visit each
        p, visits = self.visits({"from": 40, "empty": empty}, unread_seconds=1, max_messages=15)
        self.assertEqual((p["state"], p["collect"]["emptyRows"]), ("new", 25))
        self.assertLess(sum(visits.get(i, 0) for i in empty), 15, "visits of rows without content in 1 s")

    def test_an_arrived_picture_is_saved_before_the_ones_that_never_load(self):
        # picture 20 arrives after the first look; the six newer ones never do and would fill the budget
        p, _, _ = self.second_look(dict(self.NEVER, at=[20]), """() => { const timer = setInterval(() => {
            if ((window.__waStatus || {}).phase !== 'revisit') return;
            clearInterval(timer);
            arrive(msgsEl.querySelector('[data-id$="00020"] [data-testid=image-thumb]')); }, 20); }""", seconds=10)
        self.assertEqual((p["state"], self.saved(p, 20, 39)), ("new", [True, False]))

    def test_stop_in_the_second_look_opens_no_further_picture(self):
        # stop at the first picture that never loads, in whatever order the second look comes to it
        p, clicked, _ = self.second_look(self.NEVER, "() => { window.fakeOnLook = (i) => { if (i >= 34) window.__waCollect.stop(); }; }")
        self.assertEqual(p["state"], "new")
        self.assertTrue(p["collect"]["stopped"])
        self.assertEqual(len([i for i in clicked if i >= 34]), 1, "a picture was opened after Stop: %s" % clicked)

    def test_another_chat_in_the_second_look_is_not_scrolled(self):
        p, clicked, top = self.second_look(self.NEVER, """() => { window.fakeOnLook = async () => {
            if (window.fakeSwitched) return;
            window.fakeSwitched = true; window.fakeBurst = null; window.fakeIdPrefix = 'XX';
            loading = true; await openChat('Sohbet 05'); msgsEl.scrollTop = 100; loading = false; }; }""")
        self.assertEqual(p["state"], "new")
        self.assertEqual((top, clicked), (100, [39]), "the other chat's list was moved")

    def test_another_chat_of_the_same_name_is_not_scrolled(self):
        p, clicked, top = self.second_look(self.NEVER, """() => { window.fakeOnLook = async () => {
            if (window.fakeSwitched) return;
            window.fakeSwitched = true; window.fakeBurst = null; window.fakeIdPrefix = 'XX';
            const name = document.querySelector('[data-testid=conversation-info-header-chat-title]').textContent;
            loading = true; await openChat(name); msgsEl.scrollTop = 100; loading = false; }; }""")
        self.assertEqual(p["state"], "new")
        self.assertEqual((top, clicked), (100, [39]), "the other chat's list was moved")

    def test_a_message_arriving_in_the_second_look_does_not_hide_the_older_rows(self):
        # picture 20 arrives, and so does a new message, while the second look is at picture 39: row 20 is out of the
        # list then (above the visible part), and the last row drawn is one the collector does not know
        p, _, _ = self.second_look({"from": 39, "at": [20], "lazyMs": 10 ** 9, "windowed": "both"}, """() => {
            window.fakeOnLook = async (i) => {
                if (i !== 39 || window.fakeSwitched) return;
                window.fakeSwitched = true;
                const row = [...msgsEl.children, ...below].map((n) => n.row || n).find((n) => n.querySelector('[data-id$="00020"]'));
                await arrive(row.querySelector('[data-testid=image-thumb]'));
                const box = document.createElement('div');
                box.innerHTML = await rowHtml({i: 40, day: '14.11.2026', out: false, who: 'Naime', hh: '18', mm: '00'});
                if (below.length) below.unshift(box.firstChild); else msgsEl.appendChild(box.firstChild);
            }; }""")
        self.assertEqual((p["state"], self.saved(p, 20, 39)), ("new", [True, False]))

    # ---- the export command
    def test_export_command_masks_in_the_tab_by_default(self):
        out = os.path.join(self.tmp, "out")
        args = Args(out=out, user_data_dir=self.udd, chats=CHAT + ",Sohbet 03", anonim=True, no_media=True, max_messages=40)
        state = os.environ.get("XDG_STATE_HOME")
        os.environ["XDG_STATE_HOME"] = os.path.join(self.tmp, "state")
        try:
            with mock.patch.object(wa_web, "export_chat_cdp", side_effect=AssertionError("the sealed path was used")), \
                    mock.patch.object(wa_web, "import_bundles", side_effect=AssertionError("import was used")), \
                    contextlib.redirect_stdout(io.StringIO()) as o, contextlib.redirect_stderr(io.StringIO()) as e:
                rc = wa_web.cmd_export(args)
        finally:
            if state is None:
                os.environ.pop("XDG_STATE_HOME", None)
            else:
                os.environ["XDG_STATE_HOME"] = state
        self.assertEqual(rc, 0, e.getvalue())
        self.assertEqual(sorted(os.listdir(out)), ["Chat-1", "Chat-2"])
        with open(os.path.join(out, "Chat-2", "Chat-2.md"), encoding="utf-8") as f:
            md = f.read()
        self.assertIn("# Chat-2", md)
        self.assertIn("Message count: 40", md)
        self.assertIn("**Person 1** 08:00\nMesaj 0", md)
        self.assertIn("Done: 2 chats written, 0 skipped/failed.", o.getvalue())
        self.assertIn("masked:", o.getvalue())
        self.assertNotIn("Naime", o.getvalue() + e.getvalue())


if __name__ == "__main__":
    unittest.main(verbosity=2)
