"""Reading a phone export: which txt is the chat (#25), one line format per file, day/month order, records with an
invalid date, export variants, and the group name of an iOS export that the file name does not say (#7). Invented
lines only."""
import io
import os
import shutil
import sys
import tempfile
import unittest
import zipfile
from contextlib import redirect_stderr, redirect_stdout

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
import wa2md  # noqa: E402

LRM = "\u200e"

# issue #25: an Android export in month/day order with one pasted iOS line
FOUR = ("12/3/26, 09:15 - Alice: see the old note below\n"
        "[28.04.2020 19:00:54] Bob: pasted line from another chat\n"
        "11/27/26, 21:40 - Bob: ok\n"
        "12/4/26, 08:05 - Alice: thanks\n")
OLD_ONE = "[10.07.2022 14:02:11] Alice: one old line\n"


def android(n, sender="Brin Tamsel", day=14):
    return "".join(f"{day}.11.2026 10:{i:02d} - {sender}: line {i}\n" for i in range(n))


class Base(unittest.TestCase):
    def setUp(self):
        self._env = {k: os.environ.get(k) for k in ("WA2MD_LANG", "WA2MD_PACKS", "XDG_STATE_HOME")}
        for k in ("WA2MD_LANG", "WA2MD_PACKS"):
            os.environ.pop(k, None)
        self.tmp = tempfile.mkdtemp()
        os.environ["XDG_STATE_HOME"] = os.path.join(self.tmp, "state")
        self.runs = 0

    def tearDown(self):
        for k, v in self._env.items():
            if v is None:
                os.environ.pop(k, None)
            else:
                os.environ[k] = v
        wa2md.use_pack(None)
        shutil.rmtree(self.tmp, ignore_errors=True)

    def folder(self, name, files):
        path = os.path.join(self.tmp, name)
        for rel, text in files.items():
            full = os.path.join(path, rel)
            os.makedirs(os.path.dirname(full), exist_ok=True)
            with open(full, "w", encoding="utf-8", newline="") as f:
                f.write(text)
        return path

    def zip(self, name, files):
        path = os.path.join(self.tmp, name)
        with zipfile.ZipFile(path, "w") as z:
            for rel, text in files.items():
                z.writestr(rel, text)
        return path

    def run_tool(self, inp, *argv, anon=False):
        """-> (exit code, stdout, stderr, the Markdown written or "", its folder)"""
        self.runs += 1
        out = os.path.join(self.tmp, f"out{self.runs}")
        o, e = io.StringIO(), io.StringIO()
        with redirect_stdout(o), redirect_stderr(e):
            code = wa2md.main([inp, "--out", out, *([] if anon else ["--no-anonymize"]), *argv])
        md, where = "", ""
        if os.path.isdir(out):
            for d in sorted(os.listdir(out)):
                where = os.path.join(out, d)
                with open(os.path.join(where, d + ".md"), encoding="utf-8") as f:
                    md += f.read()
        return code, o.getvalue(), e.getvalue(), md, where


class SeveralTxtFiles(Base):
    def test_issue_example_reads_the_longer_chat_and_says_so(self):
        inp = self.folder("in", {"WhatsApp Chat with Test.txt": FOUR, "_chat.txt": OLD_ONE})
        code, out, err, md, _ = self.run_tool(inp)
        self.assertEqual(code, 0)
        self.assertIn("see the old note below", md)
        self.assertNotIn("one old line", md)
        self.assertIn("Read: WhatsApp Chat with Test.txt", err)
        self.assertIn("Skipped: _chat.txt (1 ", err)

    def test_anonymous_console_has_counts_only(self):
        inp = self.folder("in", {"WhatsApp Chat with Velko Darsun.txt": android(5, "Velko Darsun"),
                                 "_chat.txt": OLD_ONE, "Velko Darsun notes.txt": "buy bread\n"})
        code, out, err, md, _ = self.run_tool(inp, anon=True)
        self.assertEqual(code, 0)
        self.assertIn("Skipped: 1 message lines", err)
        self.assertIn("1 other .txt", err)
        for word in ("Velko", "Darsun", "_chat", "notes", "Alice"):
            self.assertNotIn(word, out + err)

    def test_document_without_message_lines_is_not_the_chat(self):
        inp = self.folder("in", {"WhatsApp Chat with Brin Tamsel.txt": android(2),
                                 os.path.join("media", "list.txt"): "item\n" * 500})
        code, out, err, md, _ = self.run_tool(inp)
        self.assertEqual(code, 0)
        self.assertIn("line 1", md)
        self.assertIn("1 other .txt", err)

    def test_sent_txt_document_is_an_attachment_even_if_it_looks_like_a_longer_chat(self):
        chat = ("14.11.2026 10:00 - Brin Tamsel: old.txt (file attached)\n"
                "14.11.2026 10:01 - Brin Tamsel: notes.txt (file attached)\n")
        for make in (self.folder, self.zip):
            with self.subTest(make=make.__name__):
                name = "in.zip" if make == self.zip else "in"
                inp = make(name, {"WhatsApp Chat with Brin Tamsel.txt": chat, "old.txt": android(9, "Velko Darsun"),
                                  "notes.txt": "buy bread\n"})
                code, out, err, md, where = self.run_tool(inp)
                self.assertEqual(code, 0)
                self.assertNotIn("Velko Darsun", md)
                self.assertIn("](media/old.txt)", md)
                self.assertIn("](media/notes.txt)", md)
                self.assertTrue(os.path.isfile(os.path.join(where, "media", "old.txt")))
                self.assertIn("2 .txt attachment", err)

    def test_ios_sent_txt_document(self):
        chat = f"[14.11.2026 10:00:00] Brin Tamsel: {LRM}<attached: 00000002-old.txt>\n"
        inp = self.zip("WhatsApp Chat - Brin Tamsel.zip", {"_chat.txt": chat, "00000002-old.txt": android(9)})
        code, out, err, md, _ = self.run_tool(inp)
        self.assertEqual(code, 0)
        self.assertIn("](media/00000002-old.txt)", md)
        self.assertNotIn("line 8", md)

    def test_chat_file_option_and_its_turkish_alias(self):
        inp = self.folder("in", {"WhatsApp Chat with Test.txt": FOUR, "_chat.txt": OLD_ONE})
        for flag in ("--chat-file", "--sohbet-dosyasi"):
            with self.subTest(flag=flag):
                code, out, err, md, _ = self.run_tool(inp, flag, "_chat.txt")
                self.assertEqual(code, 0)
                self.assertIn("one old line", md)
                self.assertNotIn("see the old note", md)

    def test_chat_file_that_is_not_there(self):
        inp = self.folder("in", {"_chat.txt": OLD_ONE})
        code, out, err, md, _ = self.run_tool(inp, "--chat-file", "Velko.txt", anon=True)
        self.assertEqual(code, 1)
        self.assertEqual(md, "")
        self.assertIn("--chat-file", err)
        self.assertNotIn("Velko", out + err)


class OneLineFormat(Base):
    def test_issue_example(self):
        code, out, err, md, _ = self.run_tool(self.folder("in", {"WhatsApp Chat with Test.txt": FOUR}))
        self.assertEqual(code, 0)
        # three Android lines are the messages; the pasted iOS line is a line of the first one
        self.assertIn("3 messages", out)
        self.assertNotIn("2020-04-28", md)
        for day in ("2026-12-03", "2026-12-04", "2026-11-27"):
            self.assertIn(day, md)
        self.assertIn("see the old note below  \n[28.04.2020 19:00:54] Bob: pasted line from another chat", md)
        self.assertIn("1 line(s) in another export format", err)

    def test_pasted_block_longer_than_the_first_real_lines(self):
        pasted = "".join(f"[28.04.2020 19:0{i}:00] Odalys Fenwick: old {i}\n" for i in range(5))
        text = "14.11.2026 09:00 - Brin Tamsel: look\n" + pasted + android(8)
        msgs, _ = wa2md.parse(wa2md.decode(text.encode()))
        self.assertEqual(len(msgs), 9)
        self.assertEqual(len(msgs[0]["lines"]), 6)

    def test_a_line_before_the_first_message_is_kept(self):
        inp = self.folder("in", {"WhatsApp Chat with Brin Tamsel.txt": "saved from the old phone\n" + android(3)})
        code, out, err, md, _ = self.run_tool(inp)
        self.assertEqual(code, 0)
        self.assertIn("3 messages", out)
        self.assertIn("saved from the old phone", md)
        self.assertIn("1 line(s) before the first message", err)

    def test_names_of_pasted_lines_stay_masked(self):
        text = ("14.11.2026 09:00 - Brin Tamsel: see below\n"
                "[28.04.2020 19:00:50] Zorbek Tuvaq: on top\n"
                "[28.04.2020 19:00:54] Qorvid Plennet: pasted\n"
                "[28.04.2020 19:01:00] Freight Desk: Yelda Vortumak added Ruzgan Peltek\n"
                "14.11.2026 09:05 - Harriet Plimm: did Qorvid Plennet or Zorbek Tuvaq call? ask Yelda Vortumak\n")
        inp = self.folder("in", {"WhatsApp Chat with Brin Tamsel.txt": text})
        code, out, err, md, _ = self.run_tool(inp, anon=True)
        self.assertEqual(code, 0)
        for word in ("Zorbek", "Tuvaq", "Qorvid", "Plennet", "Yelda", "Vortumak", "Ruzgan", "Peltek"):
            self.assertNotIn(word, md)

    def test_secrets_in_pasted_lines_stay_masked(self):
        # asked for in one message, sent in the "next one": the pasted line still counts as the next one
        for ask, secret in (("wifi password?", "Xk92!abQz"), ("what is the verification code", "482913")):
            with self.subTest(ask=ask):
                text = (f"14.11.2026 09:00 - Brin Tamsel: {ask}\n[28.04.2020 19:00:54] Harriet Plimm: {secret}\n"
                        "14.11.2026 09:05 - Zorbek Tuvaq: ok\n")
                inp = self.folder(f"in{self.runs}", {"WhatsApp Chat with Brin Tamsel.txt": text})
                code, out, err, md, _ = self.run_tool(inp, anon=True)
                self.assertEqual(code, 0)
                self.assertNotIn(secret, md)
                self.assertNotIn("Harriet", md)
                self.assertIn("[28.04.2020 19:00:54] Person ", md)
                self.assertIn("- Participants: Person 1, Person 3\n", md)
                self.assertIn("- Message count: 2\n", md)


    def chat(self, text, *argv, name="WhatsApp Chat with Brin Tamsel", anon=False):
        inp = self.zip(f"in{self.runs}.zip", {name + ".txt": text})
        code, out, err, md, _ = self.run_tool(inp, *argv, anon=anon)
        self.assertEqual(code, 0)
        return out, err, md

    def test_more_pasted_lines_than_real_ones(self):
        text = ("14.11.2026 09:00 - Brin Tamsel: look\n"
                + "".join(f"[28.04.2020 19:0{i}:00] Odalys Fenwick: old {i}\n" for i in range(6))
                + "14.11.2026 09:05 - Harriet Plimm: I see\n14.11.2026 09:06 - Brin Tamsel: good\n")
        out, err, md = self.chat(text)
        self.assertIn("3 messages", out)
        self.assertIn("- Participants: Brin Tamsel, Harriet Plimm\n", md)
        self.assertNotIn("## 2020", md)
        self.assertIn("6 line(s) in another export format", err)
        self.assertNotIn("Odalys", self.chat(text, anon=True)[2])

    def test_typed_line_with_another_date_shape_is_text(self):
        android_chat = "14.11.2026 09:00 - Brin Tamsel: note\n{}\n14.11.2026 09:05 - Harriet Plimm: ok\n"
        ios_chat = "[14.11.2026 09:00:00] Brin Tamsel: note\n{}\n[14.11.2026 09:05:00] Harriet Plimm: ok\n"
        for chat, line, shown in (
                (android_chat, "2026-11-20 10:00 - wifi password: Xk92!abQz", "10:00 - wifi password: [password]"),
                (android_chat, "20-11-2026 10:00 - wifi password: Xk92!abQz", "10:00 - wifi password: [password]"),
                (android_chat, "2026-11-20 10:00 - 11:00 budget review", "2026-11-20 10:00 - 11:00 budget review"),
                (ios_chat, "[2026-11-14 10:00:05] ERROR: disk full", "[2026-11-14 10:00:05] ERROR: disk full")):
            with self.subTest(line=line):
                out, err, md = self.chat(chat.format(line), anon=True)
                self.assertNotIn("Xk92", md)
                self.assertIn("- Message count: 2\n", md)
                self.assertIn(shown, md)

    def test_each_part_of_the_shape(self):
        first = "14.11.2026 09:00 - Brin Tamsel: a\n"
        for line in ("14/11/2026 09:01 - ", "14.11.26 09:01 - ", "14.11.2026, 09:01 - ", "14.11.2026 09:01:00 - ",
                     "14.11.2026 09.01 - ", "14.11.2026 9:01 AM - ", "[14.11.2026 09:01] "):
            with self.subTest(line=line):
                self.assertEqual(len(wa2md.parse(first + line + "Harriet Plimm: b\n")[0]), 1)
        for first, line in (("9/11/26, 9:59 AM - ", "10/1/26, 12:00 PM - "), ("[1.11.2026, 9:59:00] ", "[10.1.2026, 12:00:00] ")):
            with self.subTest(line=line):
                self.assertEqual(len(wa2md.parse(f"{first}Brin Tamsel: a\n{line}Harriet Plimm: b\n")[0]), 2)

    def test_two_exports_pasted_together(self):
        second = "".join(f"[28.04.2020 19:0{i}:00] Odalys Fenwick: old {i}\n" for i in range(9))
        out, err, md = self.chat(android(3) + second)
        self.assertIn("3 messages", out)
        self.assertIn("9 line(s) in another export format", err)
        self.assertIn("old 8", md)

    def test_pasted_group_event_does_not_make_a_group(self):
        text = ("14.11.2026 09:00 - Brin Tamsel: look what happened\n"
                "[28.04.2020 19:01:00] Freight Desk: Yelda Vortumak added Ruzgan Peltek\n"
                "14.11.2026 09:05 - Harriet Plimm: oh\n")
        out, err, md = self.chat(text)
        self.assertIn("2 messages", out)
        self.assertIn("**Brin Tamsel** 09:00\nlook what happened", md)
        out, err, md = self.chat(text, anon=True)
        self.assertIn("**Person 1** 09:00\nlook what happened", md)
        for word in ("Yelda", "Vortumak", "Ruzgan", "Peltek", "Freight"):
            self.assertNotIn(word, md)

    def test_people_of_a_typed_event_stay_masked_when_only_pasted_lines_look_like_a_group(self):
        text = ("14.11.2026 09:00 - Brin Tamsel: Odalys Fenwick left\n"
                "14.11.2026 09:01 - Harriet Plimm: see you\n"
                "[28.04.2020 19:00:00] Qorvid Plennet: old line\n"
                "14.11.2026 09:05 - Harriet Plimm: ask Odalys Fenwick\n")
        out, err, md = self.chat(text, anon=True)
        for word in ("Odalys", "Fenwick", "Qorvid"):
            self.assertNotIn(word, md)
        self.assertIn("**Person 1** 09:00\n", md)

    def test_questions_to_the_core_do_not_grow_with_the_pasted_lines(self):
        real, calls = wa2md.wa2md_core.call, []

        def count(op, **kw):
            calls.append(op)
            return real(op, **kw)

        def used(n):
            calls.clear()
            self.chat("14.11.2026 09:00 - Brin Tamsel: look\n"
                      + "".join(f"[28.04.2020 19:{i:02d}:00] Odalys Fenwick: old {i}\n" for i in range(n)) + android(60), anon=True)
            return len(calls)

        wa2md.wa2md_core.call = count
        try:
            used(5)
            self.assertEqual(used(5), used(50))
        finally:
            wa2md.wa2md_core.call = real


class DayMonthOrder(Base):
    def dates(self, text, notes=None):
        msgs, _ = wa2md.parse(wa2md.decode(text.encode()), *([notes] if notes is not None else []))
        return [m["dt"].strftime("%Y-%m-%d") for m in msgs]

    def test_the_larger_count_wins_and_the_conflict_is_said(self):
        text = ("12/3/26, 09:00 - Brin Tamsel: a\n"
                "28/4/26, 19:00 - Brin Tamsel: pasted in the same format\n"
                "11/27/26, 09:00 - Brin Tamsel: b\n"
                "11/28/26, 09:00 - Brin Tamsel: c\n"
                "12/14/26, 09:00 - Brin Tamsel: d\n")
        self.assertEqual(self.dates(text), ["2026-12-03", "2026-11-27", "2026-11-28", "2026-12-14"])
        inp = self.folder("in", {"WhatsApp Chat with Brin Tamsel.txt": text})
        code, out, err, md, _ = self.run_tool(inp)
        self.assertEqual(code, 0)
        self.assertIn("1 date(s) only work as day/month, 3 only as month/day", err)
        self.assertIn("pasted in the same format", md)

    def test_no_number_above_12_time_order_decides(self):
        head = " 09:00 - Brin Tamsel: x\n"
        month_first = "".join(d + head for d in ("1/11/26,", "1/12/26,", "2/1/26,", "3/2/26,"))
        self.assertEqual(self.dates(month_first), ["2026-01-11", "2026-01-12", "2026-02-01", "2026-03-02"])
        day_first = "".join(d + head for d in ("11.01.26,", "12.01.26,", "01.02.26,", "02.03.26,"))
        self.assertEqual(self.dates(day_first), ["2026-01-11", "2026-01-12", "2026-02-01", "2026-03-02"])
        inp = self.folder("in", {"WhatsApp Chat with Brin Tamsel.txt": month_first})
        code, out, err, md, _ = self.run_tool(inp)
        self.assertIn("time order", err)
        self.assertIn("2026-02-01", md)

    def test_a_pasted_date_does_not_turn_day_and_month(self):
        real = [d + " 09:00 - Brin Tamsel: x\n" for d in ("1/11/26,", "1/12/26,", "2/1/26,", "3/2/26,")]
        want = ["2026-01-11", "2026-01-12", "2026-02-01", "2026-03-02"]
        self.assertEqual(self.dates("".join(real) + "28.04.2020 19:00 - Bob Test: old line\n"), want)
        # in the same shape it is a message line like any other and its count wins, but not silently
        for i, (old, warned) in enumerate((("28/4/20,", True), ("4/28/20,", False))):
            with self.subTest(old=old):
                text = "".join(real) + old + " 19:00 - Bob Test: old line\n"
                inp = self.folder(f"in{i}", {"WhatsApp Chat with Brin Tamsel.txt": text})
                code, out, err, md, _ = self.run_tool(inp)
                self.assertEqual(code, 0)
                self.assertEqual("go back in time more often" in err, warned)

    def test_without_any_hint_the_old_defaults_stay(self):
        self.assertEqual(self.dates("1.2.26 09:00 - Brin Tamsel: x\n"), ["2026-02-01"])
        self.assertEqual(self.dates("1/2/26, 9:00 AM - Brin Tamsel: x\n"), ["2026-01-02"])


class InvalidDates(Base):
    TEXT = ("31.02.2026 09:00 - Qorvid Plennet: before the first good line\n"
            "14.11.2026 09:00 - Brin Tamsel: a\n"
            "99.99.2026 09:01 - Zorbek Tuvaq: record with a broken date\n"
            "and its second line\n"
            "14.11.2026 09:02 - Brin Tamsel: Zorbek Tuvaq wrote that\n")

    def test_counted_and_kept(self):
        inp = self.folder("in", {"WhatsApp Chat with Brin Tamsel.txt": self.TEXT})
        code, out, err, md, _ = self.run_tool(inp)
        self.assertEqual(code, 0)
        self.assertIn("2 record(s) with an invalid date", err)
        for piece in ("before the first good line", "record with a broken date", "and its second line"):
            self.assertIn(piece, md)
        self.assertIn("2 messages", out)

    def test_anonymous_counts_only_and_masks_the_names(self):
        inp = self.folder("in", {"WhatsApp Chat with Brin Tamsel.txt": self.TEXT})
        code, out, err, md, _ = self.run_tool(inp, anon=True)
        self.assertIn("2 record(s) with an invalid date", err)
        self.assertIn("record with a broken date", md)
        for word in ("Zorbek", "Tuvaq", "Qorvid", "Plennet", "Brin", "Tamsel"):
            self.assertNotIn(word, md + out + err)
        self.assertNotIn("broken", out + err)

    def test_attachment_of_a_record_with_a_broken_date_is_copied(self):
        text = "14.11.2026 09:00 - Brin Tamsel: a\n99.99.2026 09:01 - Brin Tamsel: list.pdf (file attached)\n"
        inp = self.folder("in", {"WhatsApp Chat with Brin Tamsel.txt": text, "list.pdf": "x"})
        code, out, err, md, where = self.run_tool(inp)
        self.assertEqual(code, 0)
        self.assertIn("99.99.2026 09:01 - Brin Tamsel:  \n[list.pdf](media/list.pdf)", md)
        self.assertTrue(os.path.isfile(os.path.join(where, "media", "list.pdf")))

    def test_every_date_invalid_fails_and_says_how_many(self):
        inp = self.folder("in", {"WhatsApp Chat with Brin Tamsel.txt": "99.99.2026 09:00 - Brin Tamsel: a\n"})
        code, out, err, md, _ = self.run_tool(inp)
        self.assertEqual(code, 1)
        self.assertIn("1 record(s) with an invalid date", err)
        self.assertNotIn("looks empty", err)


class ExportVariants(Base):
    def one(self, line):
        msgs, unparsed = wa2md.parse(wa2md.decode((line + "\n").encode("utf-8")))
        self.assertEqual((len(msgs), unparsed), (1, []), ascii(line))
        self.assertEqual(msgs[0]["sender"], "Brin Tamsel")
        return msgs[0]["dt"].strftime("%Y-%m-%d %H:%M:%S")

    def test_variants(self):
        cases = {
            "11/14/26, 9:05\u202fPM - Brin Tamsel: x": "2026-11-14 21:05:00",
            "[11/14/26, 12:05:07\u202fAM] Brin Tamsel: x": "2026-11-14 00:05:07",
            "14-11-2026 21:05 - Brin Tamsel: x": "2026-11-14 21:05:00",
            "14-11-26 09:05 - Brin Tamsel: x": "2026-11-14 09:05:00",
            "14.11.26, 21:05 - Brin Tamsel: x": "2026-11-14 21:05:00",
            f"{LRM}[14.11.2026 21:05:07] Brin Tamsel: x": "2026-11-14 21:05:07",
            "2026-11-14, 21:05 - Brin Tamsel: x": "2026-11-14 21:05:00",
            "2026/11/14 21:05 - Brin Tamsel: x": "2026-11-14 21:05:00",
            "[2026-03-04, 21:05:07] Brin Tamsel: x": "2026-03-04 21:05:07",
        }
        for line, want in cases.items():
            with self.subTest(line=ascii(line)):
                self.assertEqual(self.one(line), want)

    def test_year_first_is_month_then_day_without_any_hint(self):
        msgs, _ = wa2md.parse("2026-01-02, 09:00 - Brin Tamsel: a\n2026-01-03, 09:00 - Brin Tamsel: b\n")
        self.assertEqual([m["dt"].strftime("%m-%d") for m in msgs], ["01-02", "01-03"])


def group_export(mark=LRM):
    g = "Delivery Crew"
    system = lambda t, hm: f"[11/14/26, {hm} AM] {g}: {mark}{t}\n"
    return (system("Messages and calls are end-to-end encrypted. No one outside of this chat, not even WhatsApp, can "
                   "read or listen to them.", "9:00:00")
            + system("Harriet Plimm created group \u201c" + g + "\u201d", "9:00:01")
            + system("Zorbek Tuvaq added Odalys Fenwick", "9:03:00")
            + "[11/14/26, 9:05:00 AM] Harriet Plimm: hello, this is the Delivery Crew\n"
            + "[11/14/26, 9:06:00 AM] Zorbek Tuvaq: hi\n"
            + "[11/14/26, 9:07:00 AM] Odalys Fenwick: hi\n"
            + system("Harriet Plimm changed this group's icon", "9:08:00")
            + system("Odalys Fenwick left", "9:09:00"))


class GroupNameFromTheLines(Base):
    """#7: the file title differs from the group name written on the system lines."""

    def check(self, text):
        inp = self.zip("WhatsApp Chat - Crew Archive.zip", {"_chat.txt": text})
        code, out, err, md, _ = self.run_tool(inp)
        self.assertEqual(code, 0)
        self.assertIn("- Participants: Harriet Plimm, Zorbek Tuvaq, Odalys Fenwick\n", md)
        self.assertIn("_09:03 \u2013 Zorbek Tuvaq added Odalys Fenwick_", md)
        self.assertIn("_09:09 \u2013 Odalys Fenwick left_", md)
        self.assertNotIn("**Delivery Crew**", md)
        code, out, err, md, _ = self.run_tool(inp, anon=True)
        self.assertEqual(code, 0)
        self.assertIn("- Participants: Person 1, Person 2, Person 3\n", md)
        self.assertIn("_09:03 \u2013 Person 2 added Person 3_", md)
        self.assertIn("_09:09 \u2013 Person 3 left_", md)
        for word in ("Delivery", "Crew", "Harriet", "Plimm", "Zorbek", "Tuvaq", "Odalys", "Fenwick"):
            self.assertNotIn(word, md + out + err)

    def test_issue_example(self):
        self.check(group_export())

    def test_without_the_direction_mark(self):
        self.check(group_export(mark=""))

    def test_history_that_starts_in_the_middle(self):
        lines = group_export().split("\n")
        self.check("\n".join(lines[3:]) + lines[2] + "\n")

    def stays(self, text, name):
        inp = self.zip("WhatsApp Chat - Crew Archive.zip", {"_chat.txt": text})
        code, out, err, md, _ = self.run_tool(inp)
        self.assertEqual(code, 0)
        self.assertIn(f"**{name}**", md)

    def test_a_member_who_writes_like_a_system_line_stays_a_member(self):
        other = "[11/14/26, 9:00:00 AM] Harriet Plimm: hello\n[11/14/26, 9:01:00 AM] Zorbek Tuvaq: hi\n"
        for body in (["Brin left"], ["Brin added Velko"], ["Brin left", "Velko added Brin"],
                     ["Brin added Velko", "see you"]):
            with self.subTest(body=body):
                mine = "".join(f"[11/14/26, 9:1{i}:00 AM] Odalys Fenwick: {t}\n" for i, t in enumerate(body))
                self.stays(other + mine, "Odalys Fenwick")

    def test_a_member_who_writes_first(self):
        text = ("[11/14/26, 9:00:00 AM] Odalys Fenwick: Brin added Velko\n"
                "[11/14/26, 9:01:00 AM] Harriet Plimm: hello\n")
        self.stays(text, "Odalys Fenwick")

    def test_a_person_with_the_encryption_notice_is_not_the_group(self):
        notice = "Messages and calls are end-to-end encrypted."
        for mark in (LRM, ""):
            for third in ("", "[11/14/26, 9:03:00 AM] Zorbek Tuvaq: hi\n")[:2 if mark else 1]:
                with self.subTest(mark=ascii(mark), third=third):
                    text = (f"[11/14/26, 9:00:00 AM] Odalys Fenwick: {mark}{notice}\n"
                            "[11/14/26, 9:01:00 AM] Harriet Plimm: hello\n"
                            "[11/14/26, 9:02:00 AM] Odalys Fenwick: Brin added Velko\n" + third)
                    inp = self.zip("WhatsApp Chat - Archive.zip", {"_chat.txt": text})
                    code, out, err, md, _ = self.run_tool(inp)
                    self.assertEqual(code, 0)
                    self.assertIn("- Participants: Odalys Fenwick, Harriet Plimm", md)
                    self.assertIn("**Odalys Fenwick** 09:02\nBrin added Velko", md)

    def test_one_to_one_chat_is_untouched(self):
        text = ("[11/14/26, 9:00:00 AM] Odalys Fenwick: Messages and calls are end-to-end encrypted.\n"
                "[11/14/26, 9:01:00 AM] Harriet Plimm: hello\n"
                "[11/14/26, 9:02:00 AM] Odalys Fenwick: Brin left\n")
        self.stays(text, "Odalys Fenwick")


def lines(*stamps):
    return "".join(f"{s} - Brin Tamsel: line {i}\n" for i, s in enumerate(stamps))


class JumpsBackInTime(Base):
    """Review of #25: a pasted line of the file's own shape is a message like any other; a large jump back says so."""

    TEXT = ("13.11.2026 09:00 - Brin Tamsel: see this\n"
            "05.02.2024 11:00 - Odalys Fenwick: forwarded A\n"
            "13.11.2026 09:05 - Brin Tamsel: real\n"
            "07.03.2023 11:00 - Odalys Fenwick: forwarded B\n"
            "13.11.2026 09:06 - Brin Tamsel: real again\n")

    def test_pasted_lines_of_the_own_shape_are_warned_about(self):
        inp = self.folder("in", {"WhatsApp Chat with Brin Tamsel.txt": self.TEXT})
        code, out, err, md, _ = self.run_tool(inp)
        self.assertEqual(code, 0)
        self.assertIn("5 messages", out)        # they cannot be told apart: messages as before
        self.assertIn("2 large jump(s) back in time", err)
        self.assertIn("the first to 2024-02-05", err)
        code, out, err, md, _ = self.run_tool(inp, "--lang", "tr", anon=True)
        self.assertIn("zamanda 2 büyük geri sıçrama", err)
        self.assertIn("2024-02-05", err)
        for word in ("Brin", "Tamsel", "Odalys", "Fenwick", "forwarded"):
            self.assertNotIn(word, out + err)

    def test_small_steps_back_give_no_warning(self):
        # one hour (clock change) and 30 days (the longest WhatsApp holds an undelivered message); 31 days is more
        for i, (old, warned) in enumerate((("14.11.2026 08:00", False), ("15.10.2026 09:00", False),
                                           ("14.10.2026 09:00", True))):
            with self.subTest(old=old):
                text = lines("14.11.2026 09:00", old, "14.11.2026 09:05")
                inp = self.folder(f"in{i}", {"WhatsApp Chat with Brin Tamsel.txt": text})
                code, out, err, md, _ = self.run_tool(inp)
                self.assertEqual(code, 0)
                self.assertEqual("jump(s) back in time" in err, warned)


class NotReadProperly(Base):
    """Review of #25: the first message line is not the export's own, so the whole chat becomes its text."""

    REAL = "".join(f"11/{i}/26, 09:15 - Brin Tamsel: line {i}\n" for i in range(1, 29))

    def chat(self, text, *argv, anon=False):
        inp = self.folder(f"in{self.runs}", {"WhatsApp Chat with Brin Tamsel.txt": text})
        return self.run_tool(inp, *argv, anon=anon)

    def test_no_message_at_all_is_an_error(self):
        code, out, err, md, _ = self.chat("28.04.2020 19:00 - exported from my old phone\n" + self.REAL)
        self.assertEqual((code, md), (1, ""))
        self.assertNotIn("0 messages", out)
        self.assertIn("NOT READ PROPERLY", err)
        self.assertIn("28 line(s) in another export format outnumber the 1 line(s)", err)
        self.assertIn("ERROR", err)
        self.assertIn("nothing was written", err)

    def test_more_other_lines_than_own_ones_warn_strongly(self):
        text = "28.04.2020 19:00 - Old Phone: exported from my old phone\n" + self.REAL
        code, out, err, md, _ = self.chat(text)
        self.assertEqual(code, 0)
        self.assertIn("1 messages", out)
        self.assertIn("NOT READ PROPERLY", err)
        self.assertIn("28 line(s) in another export format outnumber the 1 line(s)", err)
        code, out, err, md, _ = self.chat(text, "--lang", "tr", anon=True)
        self.assertIn("SOHBET DOĞRU OKUNMADI", err)
        for word in ("Brin", "Tamsel", "Old Phone", "exported"):
            self.assertNotIn(word, out + err)

    def test_as_many_other_lines_as_own_ones_is_no_alarm(self):
        code, out, err, md, _ = self.chat(android(2) + self.REAL[:self.REAL.index("11/3/26")])
        self.assertEqual(code, 0)
        self.assertNotIn("NOT READ PROPERLY", err)
        self.assertIn("2 line(s) in another export format", err)

    def test_only_system_lines_of_a_healthy_export_are_converted(self):
        code, out, err, md, _ = self.chat("14.11.2026 09:00 - Messages and calls are end-to-end encrypted.\n")
        self.assertEqual(code, 0)
        self.assertIn("end-to-end encrypted", md)
        self.assertNotIn("nothing was written", err)

    def test_the_warning_says_that_names_can_be_readable(self):
        code, out, err, md, _ = self.chat("28.04.2020 19:00 - Old Phone: a note\n" + self.REAL, anon=True)
        self.assertIn("names in them can still be readable", err)


class DayPartBeforeTheTime(Base):
    """CLDR tr "hm": "a h:mm" (a Turkish phone on the 12-hour clock). No real export of it was seen."""

    def times(self, text):
        msgs, unparsed = wa2md.parse(wa2md.decode(text.encode("utf-8")))
        self.assertEqual(unparsed, [])
        return [m["dt"].strftime("%d.%m %H:%M") for m in msgs]

    def test_android_and_ios(self):
        stamps = ("3.11.2026 ÖÖ 12:05", "3.11.2026 ÖÖ 9:05", "3.11.2026 ÖS 12:05", "3.11.2026 ÖS 1:05")
        want = ["03.11 00:05", "03.11 09:05", "03.11 12:05", "03.11 13:05"]
        self.assertEqual(self.times(lines(*stamps)), want)
        self.assertEqual(self.times("".join(f"[{s}:07] Brin Tamsel: x\n" for s in stamps)), want)
        self.assertEqual(self.times(lines("3.11.2026, öö\u00a09:05", "3.11.2026, ös\u202f1:05")), want[1::2])

    def test_day_comes_first_when_nothing_else_says_so(self):
        self.assertEqual(self.times(lines("3.11.2026 ÖS 1:05")), ["03.11 13:05"])

    def test_one_shape_per_file(self):
        text = lines("3.11.2026 ÖÖ 9:05") + "[28.04.2020 ÖS 1:05:00] Odalys Fenwick: pasted\n" + lines("3.11.2026 ÖS 1:05")
        msgs, _ = wa2md.parse(text)
        self.assertEqual(len(msgs), 2)
        self.assertEqual(len(msgs[0]["lines"]), 2)

    def test_the_whole_run(self):
        inp = self.folder("in", {"WhatsApp Chat with Brin Tamsel.txt": lines("3.11.2026 ÖÖ 9:05", "13.11.2026 ÖS 1:05")})
        code, out, err, md, _ = self.run_tool(inp)
        self.assertEqual(code, 0)
        self.assertIn("2 messages", out)
        self.assertIn("**Brin Tamsel** 13:05", md)

    def test_a_pasted_line_in_a_24_hour_chat_stays_text_and_masked(self):
        # as before: a unit of its own would take "wifi password" for the sender and leave the secret without it
        text = ("14.11.2026 09:00 - Brin Tamsel: note\n"
                "14.11.2026 ÖS 1:05 - wifi password: Xk92!abQz\n"
                "14.11.2026 09:05 - Harriet Plimm: ok\n")
        inp = self.folder("in", {"WhatsApp Chat with Brin Tamsel.txt": text})
        code, out, err, md, _ = self.run_tool(inp, anon=True)
        self.assertEqual(code, 0)
        self.assertNotIn("Xk92", md)
        self.assertIn("- Message count: 2\n", md)


class RunSummary(Base):
    def test_messages_first_and_last_date(self):
        text = lines("14.11.2026 09:00", "16.11.2026 09:00", "02.12.2026 09:00")
        inp = self.folder("in", {"WhatsApp Chat with Brin Tamsel.txt": text})
        for argv, want in (((), "   first 2026-11-14, last 2026-12-02: "),
                           (("--lang", "tr"), "   ilk 2026-11-14, son 2026-12-02: "),
                           (("--from", "2026-11-15"), "   first 2026-11-16, last 2026-12-02: ")):
            with self.subTest(argv=argv):
                code, out, err, md, _ = self.run_tool(inp, *argv, anon=True)
                self.assertEqual(code, 0)
                self.assertIn(want, out)
                self.assertEqual(out.count("2026-12-02"), 1)


if __name__ == "__main__":
    unittest.main()
