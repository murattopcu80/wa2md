"""Reading the JSON of KnugiHK/WhatsApp-Chat-Exporter (`--json`, issue #14). The JSON is invented here, in the shape of
its data model (ChatStore.to_json / Message.to_json, see the module docstring of wa2md_json)."""
import io
import json
import os
import re
import shutil
import sys
import tempfile
import unittest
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

    def test_two_chats_of_one_name_get_two_folders(self):
        _, done = self.convert({ONE: chat("Velko Darsun", [msg(0, "a"), msg(1, "b")]),
                                "905000003344@s.whatsapp.net": chat("Velko Darsun", [msg(2, "c")])})
        self.assertEqual(sorted(d for d, _, _ in done), ["Velko Darsun", "Velko Darsun (2)"])
        self.assertEqual(sum(self.count_out(md) for _, md, _ in done), 3)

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


if __name__ == "__main__":
    unittest.main()
