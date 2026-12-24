"""Reading the JSON of KnugiHK/WhatsApp-Chat-Exporter (`--json`, issue #14). The JSON is invented here, in the shape of
its data model (ChatStore.to_json / Message.to_json, see the module docstring of wa2md_json)."""
import io
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
import zipfile
from contextlib import redirect_stderr, redirect_stdout

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
import wa2md  # noqa: E402

ONE = "905000001122@s.whatsapp.net"
GROUP = "905000001122-1600000000@g.us"
T0 = 1794646800          # 2026-11-14 09:00:00 UTC
PRIVATE = ("Velko", "Darsun", "Brin", "Tamsel", "Orvan", "Keld", "5000001122", "500 000 11 22", "5000003344",
           "12.345678", "65.432109")


def msg(n, data=None, *, from_me=False, time=None, **kw):
    """One message as Message.to_json writes it; n: minutes after 2026-11-14 09:00 UTC; time: the wall clock the
    exporter wrote (default: UTC+3)."""
    d = {"from_me": from_me, "timestamp": T0 + 60 * n, "time": time or "12:%02d" % n, "media": False, "key_id": "K%d" % n,
         "meta": False, "data": data, "sender": None, "safe": False, "mime": None, "message_type": 0,
         "received_timestamp": None, "read_timestamp": None, "reply": None, "quoted_data": None, "caption": None,
         "thumb": None, "original_mime": None, "sticker": False, "reactions": {}, "poll": None, "edited": False}
    d.update(kw)
    return d


def chat(name, messages, **kw):
    d = {"name": name, "type": "android", "my_avatar": None, "their_avatar": None, "their_avatar_thumb": None,
         "status": "status text of Orvan Keld", "media_base": "WhatsApp/", "aliases": [],
         "messages": {str(i + 1): m for i, m in enumerate(messages)}}
    d.update(kw)
    return d


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()
        self.out = os.path.join(self.tmp, "out")
        self.export = os.path.join(self.tmp, "result")
        os.makedirs(self.export)

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def put(self, rel, data=b"x"):
        path = os.path.join(self.export, *rel.split("/"))
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(data)

    def load(self, data, anonymize):
        import wa2md_json
        path = os.path.join(self.export, "result.json")
        with open(path, "w", encoding="utf-8") as f:
            json.dump(data, f)
        return wa2md_json.read_json(path, anonymize=anonymize)

    def convert(self, data, anonymize=False, copy_docs=False):
        """read_json + the one writer, as the command line does it -> (result, [(folder, Markdown, console)])."""
        result = self.load(data, anonymize)
        done = []
        for n, c in enumerate(result.chats, 1):
            o, e = io.StringIO(), io.StringIO()
            with redirect_stdout(o), redirect_stderr(e):
                md_path = wa2md.write_chat(c.name, c.msgs, c.export, self.out, anonim=anonymize, chat_no=n, group=c.group,
                                           extra_names=c.extra_names, copy_docs=copy_docs,
                                           review_dir=os.path.join(self.tmp, "review"))[0]
            with open(md_path, encoding="utf-8") as f:
                done.append((os.path.basename(os.path.dirname(md_path)), f.read(), o.getvalue() + e.getvalue()))
        return result, done

    def only(self, data, **kw):
        result, done = self.convert(data, **kw)
        self.assertEqual(len(done), 1)
        return result, done[0][1]

    def count_out(self, md):
        return len(re.findall(r"(?m)^\*\*.+\*\* \d\d:\d\d$", md)) + len(re.findall(r"(?m)^_\d\d:\d\d \u2013 ", md))

    def assert_private_gone(self, md):
        for s in PRIVATE:
            self.assertNotIn(s, md)


def group_chat():
    """A group with every personal-data field."""
    return {GROUP: chat("Harbour crew", [
        msg(0, "Velko Darsun added Brin Tamsel", meta=True, message_type=7),
        msg(1, "hello, my number is 0500 000 11 22 <br>bye", sender="Velko Darsun"),
        msg(2, "ok @905000003344 and @Orvan Keld", sender="Brin Tamsel", reply="K1",
            quoted_data="Velko Darsun said 0500 000 11 22"),
        msg(3, "noted", from_me=True, reactions={"Velko Darsun": "\U0001f44d", "Orvan Keld": "\u2764", "You": "\U0001f602"}),
        msg(4, "Media/Images/IMG-20261114-WA0001.jpg", sender="905000003344", media=True, mime="image/jpeg",
            caption="Brin at the pier"),
        msg(5, "The media is missing", sender="Velko Darsun", media=True, mime="media", meta=True, caption="Keld's van"),
        msg(6, 'This media include the following vCard file(s):<br><a href="vCards/OrvanKeld.vcf">Orvan Keld</a>',
            sender="Brin Tamsel", media=True, mime="text/x-vcard", meta=True),
        msg(7, "Location shared: (12.345678, 65.432109)", sender="Velko Darsun", meta=True, message_type=5),
        msg(8, "\U0001f4ca Who drives, Velko?", sender="Velko Darsun", message_type=46, poll={
            "type": "poll", "question": "Who drives, Velko?", "total_voters": 2,
            "options": [{"text": "Brin Tamsel", "vote_count": 1, "vote_pct": 100.0, "voters": ["Orvan Keld"]},
                        {"text": "nobody", "vote_count": 1, "vote_pct": 100.0, "voters": ["905000001122@s.whatsapp.net"]}]}),
        msg(9, "905000001122 changed their number to 905000003344", meta=True, message_type=7),
        msg(10, "Message deleted", sender="Brin Tamsel", meta=True, message_type=15),
        msg(11, "write to 905000001122@s.whatsapp.net", sender="Velko Darsun"),
        msg(12, "Orvan Keld changed the group name to &#34;Pier&#34;", meta=True, message_type=7),
    ]), "905000009900@s.whatsapp.net": chat("Orvan Keld", [])}


class Messages(Base):
    def test_every_message_and_its_order(self):
        self.put("WhatsApp/Media/Images/IMG-20261114-WA0001.jpg")
        result, md = self.only(group_chat())
        self.assertEqual(self.count_out(md), 13)
        self.assertEqual(result.skipped_empty, 1)
        self.assertEqual(result.unknown, {})
        self.assertIn("**Velko Darsun** 12:01\nhello, my number is 0500 000 11 22  \nbye", md)
        self.assertIn("**Me** 12:03\nnoted", md)
        self.assertIn("_12:00 \u2013 Velko Darsun added Brin Tamsel_", md)
        self.assertIn('_12:12 \u2013 Orvan Keld changed the group name to "Pier"_', md)
        self.assertIn("> Velko Darsun: Velko Darsun said 0500 000 11 22", md)
        self.assertIn("_Reactions: \U0001f44d Velko Darsun, \u2764 Orvan Keld, \U0001f602 Me_", md)
        self.assertIn("![](media/IMG-20261114-WA0001.jpg)  \nBrin at the pier", md)
        self.assertIn("_(media not included)_  \nKeld's van", md)
        self.assertIn("OrvanKeld.vcf", md)
        self.assertIn("Location shared: (12.345678, 65.432109)", md)
        self.assertIn("Poll: Who drives, Velko?", md)
        self.assertIn("- nobody (1: +905000001122)", md)
        self.assertIn("**Brin Tamsel** 12:10\nMessage deleted", md)

    def test_one_to_one_chat_uses_the_chat_name(self):
        _, md = self.only({ONE: chat("Velko Darsun", [msg(0, "hi"), msg(1, "yes", from_me=True)])})
        self.assertIn("- Participants: Velko Darsun, Me\n", md)

    def test_chat_without_a_name_uses_the_number(self):
        result, _ = self.convert({ONE: chat(None, [msg(0, "hi")])})
        self.assertEqual(result.chats[0].name, "+905000001122")

    def test_time_is_the_exporters_wall_clock(self):
        """09:00 UTC written as 02:30 is UTC-6:30; 09:01 UTC written as 22:01 is UTC+13; the date follows."""
        _, md = self.only({ONE: chat("A", [msg(0, "west", time="02:30")])})
        self.assertIn("## 2026-11-14", md)
        self.assertIn(" 02:30\n", md)
        late = msg(0, "east", time="01:00")
        late["timestamp"] = T0 + 3 * 3600      # 12:00 UTC, written as 01:00: UTC+13, the next day
        shutil.rmtree(self.out)
        _, md = self.only({ONE: chat("A", [late])})
        self.assertIn("## 2026-11-15", md)


class Masking(Base):
    def test_nothing_personal_in_the_anonymized_output(self):
        self.put("WhatsApp/Media/Images/IMG-20261114-WA0001.jpg")
        result, done = self.convert(group_chat(), anonymize=True)
        folder, md, console = done[0]
        self.assertEqual((folder, self.count_out(md)), ("Chat-1", 13))
        self.assert_private_gone(md + console)
        self.assertIn("Location shared", md)
        self.assertIn("Person", md)

    def test_media_file_names_and_vcard(self):
        self.put("WhatsApp/Media/Documents/Orvan Keld 905000003344.pdf")
        self.put("WhatsApp/vCards/OrvanKeld.vcf", b"BEGIN:VCARD\nFN:Orvan Keld\nEND:VCARD\n")
        data = {ONE: chat("Velko Darsun", [
            msg(0, "Media/Documents/Orvan Keld 905000003344.pdf", media=True, mime="application/pdf"),
            msg(1, 'This media include the following vCard file(s):<br><a href="vCards/OrvanKeld.vcf">Orvan Keld</a>',
                media=True, mime="text/x-vcard", meta=True)])}
        _, md = self.only(data, anonymize=True, copy_docs=True)
        self.assert_private_gone(md)
        names = [n for _, _, files in os.walk(self.out) for n in files]
        self.assertEqual(len([n for n in names if n.endswith((".pdf", ".vcf"))]), 2, names)
        for n in names:
            self.assertFalse(re.search("Orvan|Keld|5000003344", n), n)

    def test_senders_without_a_name_mask_no_text(self):
        """Own messages and a group message without a sender have no name; nothing in a text may be taken for one."""
        texts = ["do you see me?", "yes?? you ?", "nobody else ??? me"]
        _, md = self.only({GROUP: chat("Crew", [msg(0, texts[0]), msg(1, texts[1], from_me=True),
                                                msg(2, texts[2], sender="Velko Darsun")])}, anonymize=True)
        self.assertIn("- Participants: Person 1, Person 2, Person 3\n", md)
        for text in texts:
            self.assertIn(text, md)
        self.assertNotIn("wa2md", md)


class Unknown(Base):
    def test_unknown_kinds_are_counted_and_shown(self):
        binary = "The message is binary data and its base64 is <a href=\"x\">Vmxrbw==</a>"
        result, md = self.only({ONE: chat("A", [
            msg(0, None, message_type=99),
            msg(1, binary, meta=True, message_type=0),
            msg(2, None, meta=True, message_type=7),
            msg(3, {"odd": "Velko"}, message_type=120),
            msg(4, "plain", link_preview="https://example.com/Velko"),
        ])})
        self.assertEqual(self.count_out(md), 5)
        self.assertEqual(result.unknown, {"type 99": 1, "binary data": 1, "event without text (type 7)": 1,
                                          "type 120": 1})
        self.assertEqual(result.unread_fields, {"link_preview": 1})
        self.assertIn("_unsupported message (type 99)_", md)
        for s in ("Vmxrbw", "odd", "example.com"):
            self.assertNotIn(s, md)

    def test_media_path_cannot_leave_the_export_folder(self):
        secret = os.path.join(self.tmp, "secret.jpg")
        with open(secret, "wb") as f:
            f.write(b"x")
        result, md = self.only({ONE: chat("A", [msg(0, "../secret.jpg", media=True, mime="image/jpeg"),
                                                msg(1, secret, media=True, mime="image/jpeg")], media_base="")})
        self.assertEqual(result.media_outside, 2)
        self.assertFalse(os.path.exists(os.path.join(self.out, "A", "media")))
        self.assertEqual(md.count("file missing: secret.jpg"), 2)

    def refused(self, data, code):
        import wa2md_json
        with self.assertRaises(wa2md_json.JsonInputError) as cm:
            self.load(data, anonymize=True)
        self.assertEqual(cm.exception.code, code)
        self.assertNotIn("Velko", str(cm.exception))

    def test_telegram_format_is_refused(self):
        self.refused({"name": "Velko", "type": "personal_chat", "id": 1, "messages": []}, "telegram")

    def test_other_json_is_refused(self):
        for data in ({}, [], {"Velko": 1}, {ONE: {"messages": []}}, {ONE: chat("Velko", []) | {"messages": {"1": {}}}}):
            self.refused(data, "not_exporter")

    def test_broken_json_is_refused(self):
        import wa2md_json
        path = os.path.join(self.export, "result.json")
        with open(path, "w", encoding="utf-8") as f:
            f.write('{"Velko": ')
        with self.assertRaises(wa2md_json.JsonInputError) as cm:
            wa2md_json.read_json(path)
        self.assertEqual(cm.exception.code, "bad_json")
        self.assertNotIn("Velko", str(cm.exception))


class CommandLine(Base):
    """`wa2md <input>` with the JSON as a file, in a folder, in a zip."""
    PHOTO = "WhatsApp/Media/Images/IMG-20261114-WA0001.jpg"

    def write(self, rel, data):
        self.put(rel, json.dumps(data).encode("utf-8"))
        return os.path.join(self.export, *rel.split("/"))

    def zipped(self, entries):
        path = os.path.join(self.tmp, "in.zip")
        with zipfile.ZipFile(path, "w") as z:
            for name, data in entries.items():
                z.writestr(name, data if isinstance(data, str) else json.dumps(data))
        return path

    def run_main(self, path, *argv, anonymize=False):
        """-> (exit code, stdout, stderr, {folder: Markdown})"""
        shutil.rmtree(self.out, ignore_errors=True)
        o, e = io.StringIO(), io.StringIO()
        extra = ["--review-dir", os.path.join(self.tmp, "review")] if anonymize else ["--no-anonymize"]
        with redirect_stdout(o), redirect_stderr(e):
            code = wa2md.main([path, "--out", self.out, "--lang", "en", *extra, *argv])
        mds = {}
        for d in os.listdir(self.out) if os.path.isdir(self.out) else []:
            with open(os.path.join(self.out, d, d + ".md"), encoding="utf-8") as f:
                mds[d] = f.read()
        return code, o.getvalue(), e.getvalue(), mds

    def counts(self, mds):
        return {d: self.count_out(md) for d, md in mds.items()}

    def test_file_folder_and_zip_give_the_same(self):
        self.put(self.PHOTO, b"photo")
        self.put("WhatsApp/Media/Documents/WhatsApp Chat with Brin Tamsel.txt", b"11/14/26, 09:00 - Brin Tamsel: hi\n")
        path = self.write("result.json", group_chat())
        first = self.run_main(path)
        self.assertEqual((first[0], self.counts(first[3])), (0, {"Harbour crew": 13}), first[2])
        self.assertIn("1 chat(s), 13 messages; 1 chat(s) without messages skipped", first[1])
        packed = self.zipped({"result/result.json": group_chat(), "result/" + self.PHOTO: "photo",
                              "result/WhatsApp/Media/Documents/a.txt": "11/14/26, 09:00 - Brin Tamsel: hi\n"})
        for source in (self.export, packed):
            with self.subTest(source=os.path.basename(source)):
                code, _, err, mds = self.run_main(source)
                self.assertEqual((code, mds), (0, first[3]), err)
                with open(os.path.join(self.out, "Harbour crew", "media", "IMG-20261114-WA0001.jpg"), "rb") as f:
                    self.assertEqual(f.read(), b"photo")

    def test_anonymized_run_shows_no_name_anywhere(self):
        self.put(self.PHOTO)
        path = self.write("Velko Darsun.json", group_chat())
        for argv in ((), ("--name", "Pier"), ("--from", "2026-11-14")):
            with self.subTest(argv=argv):
                code, out, err, mds = self.run_main(path, *argv, anonymize=True)
                self.assertEqual((code, list(self.counts(mds).values())), (0, [13]), err)
                self.assert_private_gone(out + err + "".join(mds.values()))

    def test_sender_outside_the_dates_and_the_chat_name_stay_masked(self):
        old = msg(0, "hi", sender="Orvan Keld")
        old["timestamp"] -= 5 * 86400
        path = self.write("result.json", {GROUP: chat("Crew", [old, msg(1, "Orvan Keld left", sender="Velko Darsun")]),
                                          ONE: chat("Brin Tamsel", [msg(1, "I am Brin", from_me=True)])})
        code, _, err, mds = self.run_main(path, "--from", "2026-11-14", "--name", "Pier", anonymize=True)
        self.assertEqual((code, self.counts(mds)), (0, {"Pier": 1, "Pier (2)": 1}), err)
        self.assert_private_gone("".join(mds.values()))

    def test_one_file_per_chat_and_two_chats_of_one_name(self):
        self.write("a.json", {ONE: chat("Velko Darsun", [msg(0, "a"), msg(1, "b")])})
        self.write("b.json", {"905000003344@s.whatsapp.net": chat("Velko Darsun", [msg(2, "c")])})
        self.write("package.json", {"name": "x", "version": "1"})
        code, _, err, mds = self.run_main(self.export)
        self.assertEqual((code, self.counts(mds)), (0, {"Velko Darsun": 2, "Velko Darsun (2)": 1}), err)
        code, _, err, mds = self.run_main(self.export, "--only", "brin")
        self.assertEqual((code, mds), (1, {}))

    def test_unsupported_messages_are_reported(self):
        path = self.write("result.json", {ONE: chat("A", [msg(0, None, message_type=99), msg(1, "x", Velko="Darsun")])})
        _, _, err, _ = self.run_main(path, anonymize=True)
        self.assertIn('1 message(s) of kinds that are not read stand in the output as "unsupported message" (type 99: 1)', err)
        self.assertIn("1 detail(s) of messages in fields this version does not know were left out.", err)
        self.assert_private_gone(err)

    def test_other_json_has_a_clear_error(self):
        for data, words in (({"Velko": 1}, "not the JSON of WhatsApp-Chat-Exporter"),
                            ({"name": "Velko", "type": "personal_chat", "id": 1, "messages": []}, "--telegram"),
                            ({ONE: chat("Velko", [])}, "no chat in it has a message")):
            for anonymize in (True, False):
                code, _, err, mds = self.run_main(self.write("x.json", data), anonymize=anonymize)
                self.assertEqual((code, mds), (1, {}))
                self.assertIn(words, err)
                self.assertNotIn("Velko", err)
        self.put("x.json", b'{"Velko": ')
        self.assertIn("not valid JSON", self.run_main(os.path.join(self.export, "x.json"))[2])

    def test_phone_export_with_such_a_json_stays_a_phone_export(self):
        entries = {"WhatsApp Chat with Orvan Keld.txt": "11/14/26, 09:00 - Orvan Keld: result.json (file attached)\n",
                   "result.json": group_chat()}
        code, _, err, mds = self.run_main(self.zipped(entries))
        self.assertEqual((code, self.counts(mds)), (0, {"Orvan Keld": 1}))
        self.assertIn("1 JSON file(s) of WhatsApp-Chat-Exporter beside the chat were not read", err)
        for name, data in entries.items():
            self.put(name, (data if isinstance(data, str) else json.dumps(data)).encode("utf-8"))
        code, _, err, mds = self.run_main(self.export)
        self.assertEqual((code, self.counts(mds)), (0, {"Orvan Keld": 1}))
        self.assertIn("1 JSON file(s)", err)

    def test_unreadable_json_does_not_stop_the_chat(self):
        path = self.zipped({"_chat.txt": "[11/14/26, 9:00:00 AM] Orvan Keld: hi\n", "a.json": "UNIQUE-CONTENT"})
        with open(path, "rb") as f:
            data = f.read()
        with open(path, "wb") as f:
            f.write(data.replace(b"UNIQUE-CONTENT", b"BROKEN-CONTENT", 1))       # the checksum does not fit any more
        code, _, err, mds = self.run_main(path)
        self.assertEqual((code, self.counts(mds)), (0, {"in": 1}), err)

    def test_as_a_script_in_isolated_mode(self):
        path = self.write("result.json", {ONE: chat("Velko Darsun", [msg(0, "a")])})
        r = subprocess.run([sys.executable, "-I", os.path.join(os.path.dirname(HERE), "wa2md.py"), path, "--out", self.out,
                            "--no-anonymize"], capture_output=True, timeout=120)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertTrue(os.path.isfile(os.path.join(self.out, "Velko Darsun", "Velko Darsun.md")))


class Review(CommandLine):
    """Findings of the review of issue #14. The docstrings say what was wrong."""

    def masked(self, data, *argv):
        code, out, err, mds = self.run_main(self.write("result.json", data), *argv, anonymize=True)
        self.assertEqual(code, 0, err)
        return "\n".join(mds.values()), out + err

    def test_names_of_any_length_from_identity_fields_are_masked(self):
        """Reactors and voters with two letters stayed readable."""
        md, _ = self.masked({GROUP: chat("Crew", [
            msg(0, "hello", sender="Velko Darsun", reactions={"Jo": "\U0001f44d", "\u674e\u96f7": "\u2764", "Q": "\U0001f602",
                                                              "1907": "\U0001f602", "\U0001f33b": "\U0001f44d"}),
            msg(1, None, sender="Velko Darsun", poll={"question": "When?", "options": [{"text": "now", "voters": ["Ez", "\u738b"]}]}),
            msg(2, "yes", sender="Velko Darsun", reply="K3", quoted_data="ok"), msg(3, "ok", sender="Uy"),
            msg(4, "ask Mo", sender="Velko Darsun")]), "905000009900@s.whatsapp.net": chat("Mo", [])})
        for name in ("Jo", "\u674e\u96f7", "Q", "1907", "\U0001f33b", "Ez", "\u738b", "Uy", "Mo"):
            self.assertNotRegex(md, r"(?<!\w)%s(?!\w)" % name)
        self.assertIn("Reactions: \U0001f44d Person", md)

    def test_address_book_names_are_masked_in_every_spelling(self):
        """They were passed on only when the full name stood in the text under casefold()."""
        book = {"905000009900@s.whatsapp.net": chat("\u0130pekx Y\u0131ld\u0131r\u0131mx", []),
                "905000009901@s.whatsapp.net": chat("Zo\u00eb Bj\u00f8rnvik", [])}
        texts = ("ipekx y\u0131ld\u0131r\u0131mx", "IPEKX YILDIRIMX", "\u0130pekx", "ipekx", "ask \u0130PEKX'e", "Yildirimx",
                 "\u0130pekx\u00adYildirimx", "zoe bjornvik", "BJORNVIK", "\U0001d40f\U0001d428\U0001d41e zo\u00eb")
        for text in texts:
            with self.subTest(text=text):
                md, _ = self.masked({**book, ONE: chat("Velko Darsun", [msg(0, text, from_me=True)])}, "--packs", "tr,en")
                self.assertNotRegex(md.lower(), "ipekx|\u0131pekx|y[i\u0131]ld[i\u0131]r|zo[e\u00eb]|bj[o\u00f8]rn")

    def test_people_of_system_rows_with_a_colon_are_masked(self):
        """The phone rules mask all that stands before the colon; as a system row only what the engine found."""
        md, _ = self.masked({GROUP: chat("Crew", [
            msg(0, "Missed voice call from qorvex velm: tap to call back", meta=True, message_type=7),
            msg(1, "You added zalvi to the group &#39;Dorvak: x&#39;", meta=True, message_type=7),
            msg(2, "hi Qorvex, zalvi and velm: join the group", sender="Halvor Prenk")])})
        self.assertNotRegex(md.lower(), "qorvex|velm|zalvi|dorvak")
        self.assertIn("join the group", md)

    def test_a_name_that_is_also_a_word_of_the_system_rows(self):
        md, _ = self.masked({GROUP: chat("Crew", [
            msg(0, "You added Can to the group &#39;Trip: x&#39;", meta=True, message_type=7),
            msg(1, "hello there", sender="Halvor Prenk")])})
        self.assertNotRegex(md, r"\bCan\b")

    def test_turkish_letters_in_an_english_chat(self):
        """The packs follow the messages: read with the English one alone, "\u0131" is not "i"."""
        texts = ["hello there, I will be with you and the others in the morning", "are you going to see them at the harbour"]
        md, _ = self.masked({GROUP: chat("Crew", [
            *(msg(i, x, sender="Orvan Y\u0131ld\u0131r\u0131mx") for i, x in enumerate(texts * 3)),
            msg(8, "ask YILDIRIMX and yildirimx about the \u0130pekx", from_me=True)])})
        self.assertNotIn("yildirimx", md.lower())

    def test_group_titles_of_the_address_book_are_no_people(self):
        md, _ = self.masked({"905000001122-1700000000@g.us": chat("Harbour crew", []),
                             GROUP: chat("Pier", [msg(0, "the harbour is open", sender="Velko Darsun")])})
        self.assertIn("the harbour is open", md)

    IOS = "[11/14/26, 9:00:00 AM] Orvan Keld: hi\n[11/14/26, 9:01:00 AM] Brin Tamsel: ho\n"

    def test_every_chat_beside_a_json_is_converted_or_named(self):
        """Only the JSON at the top was converted; the others were left without a word."""
        one, two = {ONE: chat("Velko Darsun", [msg(0, "a")])}, {GROUP: chat("Crew", [msg(0, "b", sender="Orvan Keld")])}
        inputs = (({"result.json": one, "Halvor Prenk/_chat.txt": self.IOS}, "Halvor Prenk/_chat.txt", "Halvor Prenk"),
                  ({"a/result.json": one, "b/c/result.json": two}, "b/c/result.json", "Crew"),
                  ({"readme.txt": "no chat", "a/result.json": one, "b/c/_chat.txt": self.IOS}, "b/c/_chat.txt", "c"))
        for entries, path, name in inputs:
            for folder in (False, True):
                with self.subTest(path=path, folder=folder):
                    shutil.rmtree(self.export)
                    for rel, data in entries.items():
                        self.put(rel, (data if isinstance(data, str) else json.dumps(data)).encode("utf-8"))
                    source = self.export if folder else self.zipped(entries)
                    code, _, err, mds = self.run_main(source)
                    self.assertEqual((code, "Velko Darsun" in mds), (0, True), err)
                    self.assertTrue(name in mds or path in err, (sorted(mds), err))
                    code, out, err, masked = self.run_main(source, anonymize=True)
                    self.assertEqual((code, len(masked)), (0, len(mds)), err)
                    self.assertTrue(name in mds or "1 more file(s) with a chat" in err, err)
                    self.assertNotRegex(out + err, "Halvor|Prenk|result.json|Velko")

    def test_a_damaged_json_never_costs_the_one_beside_it(self):
        good = json.dumps({ONE: chat("Velko Darsun", [msg(0, "a")])})
        entries = {"a.json": good[:-20], "b.json": good}
        for name, data in entries.items():
            self.put(name, data.encode("utf-8"))
        for source in (self.export, self.zipped(entries)):
            for anonymize in (False, True):
                code, _, err, mds = self.run_main(source, anonymize=anonymize)
                self.assertEqual((code, len(mds)), (0, 1), err)
                self.assertEqual((err.count("not valid JSON"), err.count("more file(s)")), (1, 0), err)

    def test_a_chat_file_sent_in_a_json_chat_is_an_attachment(self):
        rel = "Media/Documents/WhatsApp Chat with Brin Tamsel.txt"
        data = {ONE: chat("Velko Darsun", [msg(0, rel, media=True, mime="text/plain")])}
        entries = {"result.json": data, "WhatsApp/" + rel: self.IOS}
        for name, content in entries.items():
            self.put(name, (content if isinstance(content, str) else json.dumps(content)).encode("utf-8"))
        for source in (self.export, self.zipped(entries)):
            code, _, err, mds = self.run_main(source)
            self.assertEqual((code, list(mds)), (0, ["Velko Darsun"]), err)
            self.assertNotIn("more file(s)", err)

    def test_a_broken_field_never_costs_the_chats(self):
        """One field of an unexpected type raised an error that lost every chat of the file."""
        poll = lambda options: {"poll": {"question": "Who?", "options": options}}
        kept = {"text option": poll(["Halvor", {"text": "me", "voters": ["Orvan Keld"]}]), "number of voters": poll([{"text": "a", "voters": 3}]),
                "no list": poll(7), "null option": poll([None]), "caption": {"caption": 5}, "reactions": {"reactions": ["x"]},
                "reply": {"reply": {"a": 1}, "quoted_data": 5}, "time": {"time": [1]}, "mime": {"mime": {}, "media": 1},
                "lone surrogate": {"caption": "cut \ud83d"}, "surrogate reactor": {"reactions": {"Orvan \ud83d": "x"}}, "sender": {"sender": ["x"]}}
        lost = {"huge": {"timestamp": 10 ** 400}, "far": {"timestamp": 10 ** 18}, "nan": {"timestamp": float("nan")},
                "inf": {"timestamp": float("inf")}, "word": {"timestamp": "x"}, "digits": {"timestamp": "DIGITS"}}
        for what, broken in {**kept, **lost}.items():
            with self.subTest(what=what):
                data = {GROUP: chat("Crew", [msg(0, "first", sender="Velko Darsun"), msg(1, "odd", **{"sender": "Velko Darsun", **broken}),
                                             msg(2, "last", sender="Velko Darsun")]), ONE: chat("Brin Tamsel", [msg(0, "other")])}
                self.put("result.json", json.dumps(data).replace('"DIGITS"', "9" * 6000).encode("utf-8"))
                for anonymize in (False, True):
                    code, _, err, mds = self.run_main(os.path.join(self.export, "result.json"), anonymize=anonymize)
                    self.assertEqual((code, sorted(self.counts(mds).values())), (0, [1, 2 if what in lost else 3]), err)
                    self.assertIn("first", "".join(mds.values()))
                if what in lost or what in ("number of voters", "no list", "null option", "caption", "reactions"):
                    self.assertIn("1 message(s) or field(s) of the JSON are damaged", err)

    def test_a_broken_chat_or_message_never_costs_the_others(self):
        for broken in (5, None, {"name": "x"}, {"name": "x", "messages": [1]}, {"name": "x", "messages": {"1": 5, "2": {}}}):
            with self.subTest(broken=broken):
                path = self.write("result.json", {ONE: chat("Velko Darsun", [msg(0, "a")]), GROUP: broken})
                code, _, err, mds = self.run_main(path)
                self.assertEqual((code, self.counts(mds)), (0, {"Velko Darsun": 1}), err)
                self.assertIn("of the JSON are damaged", err)

    def test_the_contact_of_a_json_chat_is_masked_with_name(self):
        data = {ONE: chat("Qorvex Velm", [msg(0, "dear Qorvex, tell qorvex velm", from_me=True)])}
        for argv in ((), ("--name", "Pier")):
            self.assertNotRegex(self.masked(data, *argv)[0].lower(), "qorvex|velm")


if __name__ == "__main__":
    unittest.main()
