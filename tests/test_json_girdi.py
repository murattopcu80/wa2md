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


if __name__ == "__main__":
    unittest.main()
