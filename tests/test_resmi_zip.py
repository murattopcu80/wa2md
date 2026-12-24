"""The zips the official clients write with "Export chat", built by hand with invented data (issue #16).

WhatsApp Web (no line format is published by WhatsApp; the form below is the one third parties describe from real files):
- official help, https://faq.whatsapp.com/1180414079177245/?cms_platform=web : "Your chat history will be exported as a
  ZIP file." / "Media isn't included, unlike exporting chats on your mobile device."
- https://github.com/AxiomLC/relate-comms-graph/blob/80ac197f325827d66464a4a9dd6737ce66c54fce/relate_comms/adapters/whatsapp.py
  (checked against two real exports): the zip is named after the chat and holds `chat.txt` plus a markdown twin;
  "[5/22/26, 8:45:50 AM] +1 (555) 000-0111: Hi", system rows "[..] - ...", the exporting person is "You",
  media as "<image omitted>", "<document omitted> name.docx", "<album message>", "[Forwarded]".
- https://github.com/gabrielsnamaro/whatsapp-chat-extractor/blob/3016b10a25342844ac91a2621ee39bd30c5acbb0/tests/chat-export-inspector.test.js
  : `_chat.txt` or `chat.txt`, each next to `chat.md`.

Phone zips: Android `WhatsApp Chat with <name>.txt` plus media, iOS `_chat.txt` plus media (docs/phone-export.md).

The class Faults holds the faults the reader had; the docstring of a test says what was wrong.
"""
import io
import os
import re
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
NOTICE = "Messages and calls are end-to-end encrypted. No one outside of this chat can read them."
MD_TWIN = "# Chat: Velko Darsun\n\n## 14 November 2026\n\n[09:02] **Velko Darsun:** Hi, are you there?\n"
HEADER = re.compile(r"^(\[\d{1,2}/\d{1,2}/\d{2},|\d{1,2}/\d{1,2}/\d{2}, )")

WEB = [
    "[11/14/26, 9:02:00 AM] - " + NOTICE,
    "[11/14/26, 9:02:11 AM] Velko Darsun: Hi, are you there?",
    "[11/14/26, 9:03:00 AM] You: Yes, I will call",
    "a second line",
    "[11/15/26, 2:32:33 PM] You: <image omitted>",
    "[11/15/26, 2:32:35 PM] Velko Darsun: <voice message omitted>",
    "[11/15/26, 2:32:36 PM] Velko Darsun: <document omitted> quote.pdf",
    "[11/15/26, 2:33:00 PM] You: [Forwarded] <video omitted>",
    "[11/15/26, 2:34:00 PM] Velko Darsun: <album message>",
    "[11/15/26, 2:35:00 PM] Velko Darsun: my number is 0500 000 11 22",
]
WEB_GROUP = [
    "[11/14/26, 9:00:00 AM] - " + NOTICE,
    "[11/14/26, 9:00:01 AM] - Velko Darsun created group 'Trip: Part 2'",
    "[11/14/26, 9:00:02 AM] - Velko Darsun added Brin Tamsel",
    "[11/14/26, 9:00:03 AM] - Brin Tamsel changed the group name to 'Trip: Part 2'",
    "[11/14/26, 9:01:00 AM] Brin Tamsel: hello all",
    "[11/14/26, 9:02:00 AM] You: hello",
    "[11/14/26, 9:03:00 AM] - Velko Darsun left",
]


def android_lines(who, n):
    return ["11/14/26, 09:%02d - %s: line %d" % (i, who, i) for i in range(n)]


def ios_lines(who, n):
    return ["[11/14/26, 9:%02d:00 AM] %s: line %d" % (i, who, i) for i in range(n)]


def txt(lines):
    return "\r\n".join(lines) + "\r\n"


def count_in(lines):
    return sum(1 for l in lines if HEADER.match(l))


def count_out(md):
    return len(re.findall(r"(?m)^\*\*.+\*\* \d\d:\d\d$", md)) + len(re.findall(r"(?m)^_\d\d:\d\d \u2013 ", md))


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.out = os.path.join(self.tmp, "out")
        self.src = os.path.join(self.tmp, "in")
        os.makedirs(self.src)

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def zip_bytes(self, entries):
        buf = io.BytesIO()
        with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as z:
            for name, data in entries.items():
                z.writestr(name, data)
        return buf.getvalue()

    def make(self, name, entries):
        path = os.path.join(self.src, name)
        with open(path, "wb") as f:
            f.write(self.zip_bytes(entries))
        return path

    def run_main(self, path, anonymize=False, *argv):
        """-> (exit code, stderr, {chat folder: Markdown})"""
        o, e = io.StringIO(), io.StringIO()
        extra = ["--review-dir", os.path.join(self.tmp, "review")] if anonymize else ["--no-anonymize"]
        with redirect_stdout(o), redirect_stderr(e):
            code = wa2md.main([*([path] if isinstance(path, str) else path), "--out", self.out, "--lang", "en", "--packs", "en",
                               *extra, *argv])
        mds = {}
        if os.path.isdir(self.out):
            for d in os.listdir(self.out):
                with open(os.path.join(self.out, d, d + ".md"), encoding="utf-8") as f:
                    mds[d] = f.read()
        return code, e.getvalue(), mds

    def one(self, path, anonymize=False):
        code, err, mds = self.run_main(path, anonymize)
        self.assertEqual((code, len(mds)), (0, 1), err)
        return mds.popitem()


class Readable(Base):
    """Layouts that are read with every message, or refused with an error."""

    def test_web_zip_every_message(self):
        _, md = self.one(self.make("Velko Darsun.zip", {"chat.txt": txt(WEB), "chat.md": MD_TWIN}))
        self.assertEqual(count_out(md), count_in(WEB))
        self.assertIn("Yes, I will call  \na second line", md)
        for kept in ("<document omitted> quote.pdf", "[Forwarded] <video omitted>", "<album message>"):
            self.assertIn(kept, md)

    def test_web_zip_underscore_name(self):
        _, md = self.one(self.make("Velko Darsun.zip", {"_chat.txt": txt(WEB), "chat.md": MD_TWIN}))
        self.assertEqual(count_out(md), count_in(WEB))

    def test_web_group_zip_every_message(self):
        _, md = self.one(self.make("Trip.zip", {"chat.txt": txt(WEB_GROUP), "chat.md": MD_TWIN}))
        self.assertEqual(count_out(md), count_in(WEB_GROUP))

    def test_web_zip_masks_sender_and_number(self):
        _, md = self.one(self.make("Velko Darsun.zip", {"chat.txt": txt(WEB), "chat.md": MD_TWIN}), anonymize=True)
        self.assertEqual(count_out(md), count_in(WEB))
        for hidden in ("Velko", "Darsun", "0500 000 11 22"):
            self.assertNotIn(hidden, md)

    def test_android_zip_with_media(self):
        lines = android_lines("Orvan Keld", 3) + ["11/14/26, 09:10 - Orvan Keld: IMG-20261114-WA0001.jpg (file attached)",
                                                  "11/14/26, 09:11 - Orvan Keld: <Media omitted>"]
        name, md = self.one(self.make("WhatsApp Chat with Orvan Keld.zip",
                                      {"WhatsApp Chat with Orvan Keld.txt": txt(lines), "IMG-20261114-WA0001.jpg": "x"}))
        self.assertEqual((name, count_out(md)), ("Orvan Keld", count_in(lines)))
        self.assertIn("![](media/IMG-20261114-WA0001.jpg)", md)

    def test_ios_zip_with_media(self):
        photo = "00000002-PHOTO-2026-11-14-09-10-00.jpg"
        lines = ios_lines("Orvan Keld", 3) + ["[11/14/26, 9:10:00 AM] Orvan Keld: " + LRM + "<attached: %s>" % photo,
                                              "[11/14/26, 9:11:00 AM] Orvan Keld: " + LRM + "image omitted"]
        name, md = self.one(self.make("WhatsApp Chat - Orvan Keld.zip", {"_chat.txt": txt(lines), photo: "x"}))
        self.assertEqual((name, count_out(md)), ("Orvan Keld", count_in(lines)))
        self.assertIn("![](media/%s)" % photo, md)

    def test_chat_in_subfolder(self):
        lines = ios_lines("Orvan Keld", 4)
        _, md = self.one(self.make("Sub.zip", {"WhatsApp Chat - Orvan Keld/_chat.txt": txt(lines),
                                               "__MACOSX/WhatsApp Chat - Orvan Keld/._chat.txt": "junk"}))
        self.assertEqual(count_out(md), count_in(lines))

    def test_nested_zip_as_attachment(self):
        lines = android_lines("Orvan Keld", 3)
        inner = self.zip_bytes({"chat.txt": txt(ios_lines("Brin Tamsel", 2))})
        _, md = self.one(self.make("WhatsApp Chat with Orvan Keld.zip",
                                   {"WhatsApp Chat with Orvan Keld.txt": txt(lines), "Brin Tamsel.zip": inner}))
        self.assertEqual(count_out(md), count_in(lines))

    def refused(self, path, words):
        code, err, mds = self.run_main(path)
        self.assertNotEqual(code, 0)
        self.assertEqual(mds, {})
        self.assertIn(words, err)

    def test_only_nested_zips_is_an_error(self):
        inner = self.zip_bytes({"chat.txt": txt(ios_lines("Orvan Keld", 2))})
        self.refused(self.make("outer.zip", {"Orvan Keld.zip": inner}), "no chat (.txt) file found")

    def test_markdown_only_is_an_error(self):
        self.refused(self.make("Velko Darsun.zip", {"chat.md": MD_TWIN}), "no chat (.txt) file found")

    def test_unknown_line_format_is_an_error(self):
        lines = ["2026-11-14 09:00 | Orvan Keld | hi", "2026-11-14 09:01 | You | ho"]
        self.refused(self.make("Orvan Keld.zip", {"chat.txt": txt(lines)}), "Format not recognized")


class Faults(Base):
    """Faults found in issue #16: a wrong or silently shortened chat. The docstrings say what was wrong."""

    def web(self, name, lines):
        return self.make(name, {"chat.txt": txt(lines), "chat.md": MD_TWIN})

    def test_web_chat_is_named_after_the_zip(self):
        """process() takes the chat name from the txt stem unless it is `_chat`: every Web export is named "chat"."""
        name, _ = self.one(self.web("Velko Darsun.zip", WEB))
        self.assertEqual(name, "Velko Darsun")

    def test_two_web_zips_in_a_folder_both_survive(self):
        """Both are written to out/chat/chat.md (--no-anonymize): one chat overwrites the other without a word."""
        self.web("Orvan Keld.zip", ios_lines("Orvan Keld", 5))
        self.web("Brin Tamsel.zip", ios_lines("Brin Tamsel", 2))
        _, _, mds = self.run_main(self.src)
        self.assertEqual(sum(count_out(md) for md in mds.values()), 7)

    def test_web_contact_name_is_masked_when_the_contact_never_wrote(self):
        """The name of the zip is not the chat name, so the contact stays readable in the anonymized text."""
        lines = ["[11/14/26, 9:00:00 AM] You: Dear friend, call Orvan Keld tomorrow"]
        _, md = self.one(self.web("Orvan Keld.zip", lines), anonymize=True)
        self.assertNotIn("Keld", md)

    def test_web_system_row_with_a_colon_is_not_a_sender(self):
        """parse() splits "- Velko Darsun created group 'Trip: Part 2'" at ": " into a sender and a text."""
        _, md = self.one(self.web("Trip.zip", WEB_GROUP))
        self.assertIn("- Participants: Brin Tamsel, You\n", md)

    def test_web_system_row_has_no_leading_dash(self):
        """The "- " that marks a system row in a Web export stays in the system line."""
        _, md = self.one(self.web("Velko Darsun.zip", WEB))
        self.assertIn("_09:02 \u2013 Messages and calls", md)

    def test_web_own_name_does_not_mask_the_word_you(self):
        """The sender "You" is learned as a person: every "you" in the text becomes "Person N"."""
        _, md = self.one(self.web("Velko Darsun.zip", WEB), anonymize=True)
        self.assertIn("are you there?", md)

    def test_web_message_before_the_notice(self):
        """The first row of a real file can be a message: then `chat.md` beside the file settles the form."""
        lines = [WEB[1], WEB[0], *WEB[2:]]
        _, md = self.one(self.web("Velko Darsun.zip", lines), anonymize=True)
        self.assertIn("are you there?", md)
        self.assertIn("_09:02 \u2013 Messages and calls", md)

    def test_web_system_rows_with_a_colon_hide_what_the_phone_rules_hid(self):
        """As a "sender" the text before the colon was masked whole; as a system row its names must stay hidden."""
        rows = ["Zerrin Uvak's security code changed: tap to learn more", "Missed voice call from Halvor Prenk: tap",
                "Velko Darsun changed the group name from 'Selmin Dorvak: old' to 'Trip: Part 2'",
                "You changed the group name from 'Quendra: old' to 'Trip: Part 2'"]
        lines = WEB_GROUP + ["[11/14/26, 9:1%d:00 AM] - %s" % x for x in enumerate(rows)]
        _, md = self.one(self.web("Trip.zip", lines), anonymize=True)
        self.assertEqual(count_out(md), count_in(lines))
        self.assertIn("- Message count: 2\n", md)
        for hidden in ("Zerrin", "Uvak", "Halvor", "Prenk", "Velko", "Darsun", "Selmin", "Dorvak", "Quendra", "Brin"):
            self.assertNotIn(hidden, md)

    def test_phone_group_is_never_read_by_the_web_rules(self):
        """A member called "You", one whose name starts with a dash, pasted Web rows and a sent chat.md."""
        lines = ["[11/14/26, 9:00:00 AM] Crew: " + LRM + "Velko Darsun created this group",
                 "[11/14/26, 9:01:00 AM] You: hello", "[11/14/26, 9:02:00 AM] - Orvan: here",
                 "[11/14/26, 9:03:00 AM] - Velko Darsun left", "[11/14/26, 9:04:00 AM] Brin Tamsel: are you there"]
        bare = [x.replace(LRM, "") for x in lines]
        for entries in ({"_chat.txt": txt(lines)}, {"_chat.txt": txt(lines), "chat.md": "x"}, {"_chat.txt": txt(bare)}):
            with self.subTest(entries=sorted(entries)):
                shutil.rmtree(self.out, ignore_errors=True)
                _, md = self.one(self.make("WhatsApp Chat - Crew.zip", entries), anonymize=True)
                self.assertNotIn("are you there", md)       # "You" is a person of this chat
                self.assertIn("- Message count: 3\n", md)      # "- Orvan" is a sender

    def same_name(self, *argv, anonymize=False):
        """Three chats of one name in one run -> (folders, messages in all of them, review files)."""
        paths = []
        for n in (1, 2, 3):
            os.makedirs(os.path.join(self.src, str(n)))
            paths.append(self.make("%d/WhatsApp Chat - Orvan Keld.zip" % n, {"_chat.txt": txt(ios_lines("Orvan Keld", n))}))
        code, err, mds = self.run_main(paths, anonymize, *argv)
        self.assertEqual(code, 0, err)
        review = os.path.join(self.tmp, "review")
        return sorted(mds), sum(count_out(md) for md in mds.values()), os.listdir(review) if os.path.isdir(review) else []

    def test_chats_of_one_name_never_overwrite_each_other(self):
        """All were written to one folder; the last one stayed."""
        self.assertEqual(self.same_name()[:2], (["Orvan Keld", "Orvan Keld (2)", "Orvan Keld (3)"], 6))

    def test_name_given_by_hand_never_overwrites(self):
        """--name gives every input of the run the same label, also when anonymizing."""
        folders, messages, _ = self.same_name("--name", "Pier", anonymize=True)
        self.assertEqual((folders, messages), (["Pier", "Pier (2)", "Pier (3)"], 6))

    TWO = {"Orvan Keld/_chat.txt": txt(ios_lines("Orvan Keld", 5)),
           "Orvan Keld/00000001-PHOTO-2026-11-14-09-10-00.jpg": "first",
           "Brin Tamsel/_chat.txt": txt(ios_lines("Brin Tamsel", 2) + [
               "[11/14/26, 9:10:00 AM] Brin Tamsel: " + LRM + "<attached: 00000001-PHOTO-2026-11-14-09-10-00.jpg>"]),
           "Brin Tamsel/00000001-PHOTO-2026-11-14-09-10-00.jpg": "second"}

    def counts(self, mds):
        return {name: count_out(md) for name, md in mds.items()}

    def test_two_chats_in_folders_of_one_zip(self):
        """load_zip() keys files by base name: of two `_chat.txt` the last wins, silently."""
        code, err, mds = self.run_main(self.make("two.zip", self.TWO))
        self.assertEqual((code, self.counts(mds)), (0, {"Orvan Keld": 5, "Brin Tamsel": 3}), err)
        with open(os.path.join(self.out, "Brin Tamsel", "media", "00000001-PHOTO-2026-11-14-09-10-00.jpg")) as f:
            self.assertEqual(f.read(), "second")        # its own file, not the one of the other chat

    def test_two_chats_in_folders_of_a_folder(self):
        """The same in an extracted folder with a text file at its top."""
        for name, data in {**self.TWO, "read me.txt": "two chats"}.items():
            path = os.path.join(self.src, *name.split("/"))
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w", encoding="utf-8", newline="") as f:
                f.write(data)
        code, err, mds = self.run_main(self.src)
        self.assertEqual((code, self.counts(mds)), (0, {"Orvan Keld": 5, "Brin Tamsel": 3}), err)

    def test_older_chat_of_the_same_file_name_in_a_folder_below(self):
        """`_chat.txt` at the top and in a folder below: one replaced the other before anything was counted."""
        _, err, mds = self.run_main(self.make("WhatsApp Chat - Orvan Keld.zip", {
            "_chat.txt": txt(ios_lines("Orvan Keld", 2)), "old/_chat.txt": txt(ios_lines("Orvan Keld", 5))}))
        self.assertEqual(self.counts(mds), {"Orvan Keld": 2, "old": 5}, err)

    def test_chat_file_names_one_of_the_folders(self):
        path = self.make("two.zip", self.TWO)
        code, err, mds = self.run_main(path, False, "--chat-file", "Brin Tamsel/_chat.txt")
        self.assertEqual((code, self.counts(mds)), (0, {"Brin Tamsel": 3}), err)

    def test_sent_chat_file_in_a_folder_is_no_chat_of_its_own(self):
        name, md = self.one(self.make("WhatsApp Chat with Orvan Keld.zip", {
            "WhatsApp Chat with Orvan Keld.txt": txt(["11/14/26, 09:00 - Orvan Keld: old.txt (file attached)"]),
            "media/old.txt": txt(android_lines("Brin Tamsel", 5))}))
        self.assertEqual((name, count_out(md)), ("Orvan Keld", 1))
        self.assertIn("](media/old.txt)", md)

    def test_two_chat_files_side_by_side_in_one_zip(self):
        """The other chat was dropped silently. Side by side their attachments cannot be told apart, and a chat file can
        be one that was sent: one is read, the console names the other and the way to read it (issue #25)."""
        code, err, mds = self.run_main(self.make("two.zip", {
            "WhatsApp Chat with Orvan Keld.txt": txt(android_lines("Orvan Keld", 5)),
            "WhatsApp Chat with Brin Tamsel.txt": txt(android_lines("Brin Tamsel", 2))}))
        self.assertEqual((code, self.counts(mds)), (0, {"Orvan Keld": 5}))
        self.assertIn("Skipped: WhatsApp Chat with Brin Tamsel.txt (2 message lines", err)
        self.assertIn("--chat-file", err)


class Review(Base):
    """Findings of the review of issue #16. The docstrings say what was wrong."""

    def web(self, name, lines):
        return self.make(name, {"chat.txt": txt(lines), "chat.md": MD_TWIN})

    def test_people_of_web_system_rows_with_a_colon_are_masked_in_every_spelling(self):
        """"You" or a quoted title was enough to call a row known: a lower-case name in it was not passed on."""
        rows = {'You added qorvex to the group "Trip: Part 2"': "qorvex",
                'Brin Tamsel added jo to the group "Trip: Part 2"': "jo",
                "You added 'zalvi: home'": "zalvi",
                "You removed velm harnok from 'Trip: Part 2'": "harnok",
                "wendrik turned on disappearing messages: tap to change": "wendrik",
                "You changed the group name from 'old' to 'dorvak: new'": "dorvak",
                "You made ulmek an admin:": "ulmek", "You changed the group name from 'Trip: Halvor Prenk' to 'x'": "halvor"}
        for row, name in rows.items():
            with self.subTest(row=row):
                shutil.rmtree(self.out, ignore_errors=True)
                lines = [*WEB_GROUP, "[11/14/26, 9:10:00 AM] - " + row, "[11/14/26, 9:11:00 AM] You: hi %s, are you there" % name]
                _, md = self.one(self.web("Trip.zip", lines), anonymize=True)
                self.assertEqual(count_out(md), count_in(lines))
                self.assertIsNone(re.search(r"\b%s\b" % name, md, re.I), md)
                self.assertIn("are you there", md)

    def test_a_name_that_is_also_a_word_of_the_system_rows(self):
        """"Can" and "Will" are names too: WhatsApp's own word is exempt only as WhatsApp writes it."""
        rows = {'You added Can to the group "Trip: Part 2"': "Can", 'You added Can Yurtsev to the group "Trip: Part 2"': "Can",
                "Brin Tamsel added Can: welcome": "Can", "Will created group 'Trip: Part 2'": "Will",
                "can added you to the group 'Trip: Part 2'": "can", "You removed will from 'Trip: Part 2'": "will",
                "You added qorvex and can to the group 'Trip: Part 2'": "can"}
        for row, name in rows.items():
            with self.subTest(row=row):
                shutil.rmtree(self.out, ignore_errors=True)
                lines = [*WEB_GROUP, "[11/14/26, 9:10:00 AM] - " + row, "[11/14/26, 9:11:00 AM] You: hi there"]
                _, md = self.one(self.web("Trip.zip", lines), anonymize=True)
                line = [x for x in md.splitlines() if "09:10" in x]
                self.assertEqual(len(line), 1, md)
                self.assertIsNone(re.search(r"\b%s\b" % name, line[0]), line[0])

    def test_can_and_will_anywhere_in_a_system_row_are_names(self):
        """They were masked only right after a word such as "added" or "by"."""
        rows = {'Zundal and can joined "Trip: Part 2"': "can", 'You approved can\'s request to join "Trip: Part 2"': "can",
                'You unblocked will in "Trip: Part 2"': "will"}
        for row, name in rows.items():
            with self.subTest(row=row):
                shutil.rmtree(self.out, ignore_errors=True)
                lines = [*WEB_GROUP, "[11/14/26, 9:10:00 AM] - " + row, "[11/14/26, 9:11:00 AM] You: hey can, will"]
                _, md = self.one(self.web("Trip.zip", lines), anonymize=True)
                late = [x for x in md.splitlines() if "09:10" in x or "09:11" in x or "hey" in x]
                self.assertIn("hey", "".join(late), md)
                self.assertIsNone(re.search(r"\b%s\b" % name, "\n".join(late)), late)

    def test_can_and_will_of_whatsapps_own_phrases_stay_readable(self):
        """A row such as "Only admins can edit ..." names nobody: it must not mask every "can" of the chat."""
        for row in ("Only admins can edit this group's info: Trip", "All members can add others: tap to change",
                    "New messages will disappear from this chat: tap to change", "You can now send messages: tap to change"):
            with self.subTest(row=row):
                shutil.rmtree(self.out, ignore_errors=True)
                lines = [*WEB_GROUP, "[11/14/26, 9:10:00 AM] - " + row, "[11/14/26, 9:11:00 AM] You: I can come and it will rain"]
                _, md = self.one(self.web("Trip.zip", lines), anonymize=True)
                self.assertIn("I can come and it will rain", md)

    def test_text_of_a_web_system_row_counts_for_the_language(self):
        """The language packs follow the texts. The phone rules read what stands behind the colon as one; without it
        the Turkish pack was missing and a Turkish name in the only message stayed readable."""
        lines = ["[11/14/26, 9:00:00 AM] - Messages and calls are end-to-end encrypted.",
                 "[11/14/26, 9:01:00 AM] - You blocked al: \u0130pekx Y\u0131ld\u0131r\u0131mx", "[11/14/26, 9:02:00 AM] You: Can Yurt?"]
        code, err, mds = self.run_main(self.web("Trip.zip", lines), True, "--packs", "auto")
        self.assertEqual((code, len(mds)), (0, 1), err)
        md = mds.popitem()[1]
        self.assertNotRegex(md, "Can|Yurt")

    def test_words_of_a_web_system_row_stay_readable(self):
        """What the row itself says is no name."""
        lines = [*WEB_GROUP, '[11/14/26, 9:10:00 AM] - You added qorvex to the group "Trip: Part 2"',
                 "[11/14/26, 9:11:00 AM] You: I added the link to the group"]
        _, md = self.one(self.web("Trip.zip", lines), anonymize=True)
        self.assertIn("I added the link to the group", md)

    THREE = {"Orvan Keld/_chat.txt": txt(ios_lines("Orvan Keld", 5)), "Brin Tamsel/_chat.txt": txt(ios_lines("Brin Tamsel", 2)),
             "Velko Darsun/_chat.txt": "14 Nov 2026 09.00 | Velko Darsun | hello\r\n"}

    def test_a_chat_file_that_cannot_be_read_is_named(self):
        """A and B were converted, C in an unknown date format was dropped without a word."""
        for only in ((), ("--only", "brin")):
            code, err, mds = self.run_main(self.make("three.zip", self.THREE), False, *only)
            self.assertEqual(code, 0, err)
            self.assertIn("Velko Darsun/_chat.txt", err)
        shutil.rmtree(self.out)
        code, err, mds = self.run_main(self.make("three.zip", self.THREE), True)
        self.assertEqual((code, len(mds)), (0, 2), err)
        self.assertIn("1 other .txt file(s)", err)
        self.assertNotRegex(err, "Velko|Darsun|Orvan|Brin")

    def test_an_unreadable_file_never_replaces_a_chat_of_the_same_name(self):
        """Files are keyed by base name: the unreadable `_chat.txt` won and the chat was reported as empty."""
        entries = {k: v for k, v in self.THREE.items() if not k.startswith("Brin")}
        for names in (sorted(entries), sorted(entries, reverse=True)):
            with self.subTest(names=names):
                shutil.rmtree(self.out, ignore_errors=True)
                code, err, mds = self.run_main(self.make("two.zip", {k: entries[k] for k in names}))
                self.assertEqual((code, [count_out(md) for md in mds.values()]), (0, [5]), err)
                self.assertIn("Velko Darsun/_chat.txt", err)

    def test_contact_who_never_wrote_is_masked_with_and_without_name(self):
        """--name hid the name of the contact from the engine: it stayed readable in the texts."""
        who, text = "Qorvex Velm", "dear Qorvex, tell qorvex velm that Velm called"
        web = txt(["[11/14/26, 9:00:00 AM] - " + NOTICE, "[11/14/26, 9:01:00 AM] You: " + text])
        android = txt(["11/14/26, 09:00 - " + NOTICE, "11/14/26, 09:01 - Brin Tamsel: " + text])
        ios = txt(["[11/14/26, 9:00:00 AM] %s: %s%s" % (who, LRM, NOTICE), "[11/14/26, 9:01:00 AM] Brin Tamsel: " + text])
        inputs = {"%s.zip": {"chat.txt": web, "chat.md": MD_TWIN},
                  "WhatsApp Chat with %s.zip": {"WhatsApp Chat with %s.txt" % who: android},
                  "%s ile WhatsApp Sohbeti.zip": {"%s ile WhatsApp Sohbeti.txt" % who: android},
                  "WhatsApp Chat - %s.zip": {"_chat.txt": ios},
                  "WhatsApp Chat - %s (1).zip": {"_chat.txt": ios},
                  "WhatsApp Chat with %s(2).zip": {"chat.txt": android}}
        for name, entries in inputs.items():
            for argv in ((), ("--name", "Pier")):
                with self.subTest(name=name, argv=argv):
                    shutil.rmtree(self.out, ignore_errors=True)
                    code, err, mds = self.run_main(self.make(name % who, entries), True, *argv)
                    self.assertEqual((code, len(mds)), (0, 1), err)
                    self.assertNotRegex("".join(mds.values()).lower(), "qorvex|velm")

    def test_group_title_given_up_for_name_is_no_person(self):
        lines = android_lines("Orvan Keld", 2) + android_lines("Brin Tamsel", 2) + ["11/14/26, 09:20 - Orvan Keld: the harbour is open"]
        _, _, mds = self.run_main(self.make("WhatsApp Chat with Harbour.zip", {"WhatsApp Chat with Harbour.txt": txt(lines)}),
                                  True, "--name", "Pier")
        self.assertIn("the harbour is open", mds["Pier"])


if __name__ == "__main__":
    unittest.main()
