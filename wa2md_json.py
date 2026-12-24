"""Reader for the JSON of KnugiHK/WhatsApp-Chat-Exporter (`--json`, MIT, a separate program; issue #14). It only turns
that JSON into the messages wa2md.write_chat takes; the one Markdown writer and the one masking engine do the rest.
Nothing of the exporter is copied, imported or run here.

The format, from the exporter's source at commit 4fa76703e4ff2e6c771528100af9969d5340663f
(U = https://github.com/KnugiHK/WhatsApp-Chat-Exporter/blob/4fa76703e4ff2e6c771528100af9969d5340663f/Whatsapp_Chat_Exporter):
- U/__main__.py#L781-L810 : one object {chat id: chat} (the per-chat files have the same shape);
- U/data_model.py#L281-L290 : chat = {name, type, media_base, ..., messages: {message id: message}};
- U/data_model.py#L375-L425 : message = from_me, timestamp (Unix seconds), time ("HH:MM"), data, caption, meta, media,
  mime, sender, reply, quoted_data, reactions {name: emoji}, poll, message_type, ...;
- U/android_handler.py and U/ios_handler.py : line breaks in `data` are "<br>", media `data` is a path below the chat's
  media_base, group events are HTML-escaped sentences with `meta`, contact cards are <a href="...vcf">name</a> links.

Times: the output shows the exporter's own wall clock, the `time` it wrote (local time of the computer that ran the
exporter, or its --time-offset); the date comes from `timestamp` shifted by the same difference. The time zone of the
computer running wa2md plays no part.

Personal data: all of it goes to the writer as message parts, which the engine masks. What the engine would not
recognise by itself is prepared here: phone-number ids are written as "+<digits>" (the phone rule), the names this
JSON knows are passed as additional names, and when anonymizing the coordinates of a shared location are left out.
"""
import collections
import datetime as dt
import html
import json
import os
import posixpath
import re
import unicodedata
from dataclasses import dataclass, field

import wa2md

CALLS_CHAT = "000000000000000"          # the exporter's chat of call records
# Sender of own messages (the JSON has no name for the owner) and of a group message without one. A sender is learned as
# a name and masked wherever it stands in the text, so anonymized (the output says "Person N" anyway) it is a word that
# no message holds: "Me", "You" or "?" would be replaced inside the text.
OWNER, OWNER_MASKED = "Me", "wa2mdowner"
NOBODY, NOBODY_MASKED = "??", "wa2mdnobody"
KNOWN_FIELDS = frozenset("from_me timestamp time media key_id meta data sender safe mime message_type "
                         "received_timestamp read_timestamp reply quoted_data caption thumb original_mime sticker "
                         "reactions poll edited".split())
FIELD_TYPES = {"caption": str, "quoted_data": str, "reactions": dict, "poll": dict}      # `data`: see _body
MISSING_MEDIA = ("The media is missing", "The media has not been downloaded")
BINARY = "The message is binary data and its base64 is"
LOCATION = re.compile(r"^Location shared: \(")
BREAK = re.compile(r" ?<br\s*/?>")
LINK = re.compile(r'<a href="([^"]*)">(.*?)</a>', re.S)
JID = re.compile(r"\+?(?<![\w.])(\d{5,})(?:-\d+)?@(?:s\.whatsapp\.net|lid|g\.us)")
MENTION = re.compile(r"(?<!\w)@(\d{7,})(?!\w)")
BARE_NUMBER = re.compile(r"(?<![\w+])(\d{7,15})(?!\w)")


class JsonInputError(ValueError):
    """code: bad_json | telegram | not_exporter. The text never carries content of the file."""

    def __init__(self, code):
        super().__init__(code)
        self.code = code


@dataclass
class Chat:
    name: str               # chat name, as write_chat takes it
    msgs: list              # [{"dt", "sender" (None: system line), "parts": [(kind, text)]}]
    export: object          # wa2md.Export: the media files of this chat
    group: object           # True / False, None: let the writer decide
    extra_names: list       # names to mask besides the senders


@dataclass
class Result:
    chats: list = field(default_factory=list)
    skipped_empty: int = 0                              # chats without a message (the address book)
    unknown: dict = field(default_factory=collections.Counter)         # kind -> messages shown as "unsupported"
    unread_fields: dict = field(default_factory=collections.Counter)   # message field this reader does not know -> count
    media_outside: int = 0                              # media paths that leave the export folder (not read)
    messages: int = 0
    read: set = field(default_factory=set)              # paths of the media files found
    damaged: int = 0                                    # chats, messages and fields of an impossible shape: left out
    no_time: int = 0                                    # messages without a usable `time`: shown in UTC


class _Folder:
    """The export folder on disk that media paths point into."""

    def __init__(self, root):
        self.root = os.path.realpath(root)

    def find(self, base, rel):
        """-> (path, is it inside the export folder, (size, opener) or None)"""
        try:
            path = os.path.realpath(os.path.join(self.root, base, rel))
            inside = os.path.commonpath([self.root, path]) == self.root
        except ValueError:          # another drive, a NUL byte
            return rel, False, None
        there = inside and os.path.isfile(path)
        return path, inside, (os.path.getsize(path), (lambda: open(path, "rb"))) if there else None


class _Zipped:
    """The same in a zip. files: {path in the zip: (size, opener)}; folder: where the JSON lies in it."""

    def __init__(self, files, folder):
        self.files, self.folder = files, folder

    def find(self, base, rel):
        path = posixpath.normpath(posixpath.join(self.folder, base.replace("\\", "/"), rel))
        return path, not path.startswith(("../", "/")) and path != "..", self.files.get(wa2md.nfc(path))


class _Media:
    """The media files of one chat, only from inside the export folder, under unique base names."""

    def __init__(self, root, base, result):
        self.root = root
        if base.startswith("file://"):
            base = re.sub(r"^/(?=[A-Za-z]:)", "", base[len("file://"):])
        self.base, self.result, self.files, self.names = base, result, {}, {}

    def add(self, rel):
        """-> the name the writer finds the file by (also when it is not there: then nothing is found by it)."""
        path, inside, there = self.root.find(self.base, rel.replace("\\", "/"))
        if not inside:
            self.result.media_outside += 1
        name = self.names.get(path)
        if name is None:
            stem, ext = os.path.splitext(wa2md.nfc(os.path.basename(path.replace("\\", "/"))) or "file")
            name, n = stem + ext, 1
            used = {v.lower() for v in self.names.values()}
            while name.lower() in used:
                n += 1
                name = "%s-%d%s" % (stem, n, ext)
            self.names[path] = name
            if there:
                self.files[name] = there
                self.result.read.add(wa2md.nfc(path))
        return name


def _number(name):
    """A sender, reactor or voter known only by the number (or the id) -> "+<digits>"."""
    name = JID.sub(r"+\1", wa2md.INVISIBLE.sub("", str(name))).strip()
    return "+" + name if name.isdigit() and len(name) >= 7 else name


def _clean(text):
    text = JID.sub(r"+\1", wa2md.INVISIBLE.sub("", text))
    return MENTION.sub(r"@+\1", text)


def _lines(text):
    """Exporter text -> its non-empty lines."""
    return [l for l in (l.strip() for l in BREAK.sub("\n", _clean(text)).replace("\r", "\n").split("\n")) if l]


def _utc(stamp):
    """timestamp -> datetime, or None when it is no time at all."""
    if isinstance(stamp, bool) or not isinstance(stamp, (int, float)):
        return None
    try:
        utc = dt.datetime(1970, 1, 1) + dt.timedelta(seconds=int(stamp / 1000 if stamp > 9999999999 else stamp))    # ms
    except (OverflowError, ValueError):     # out of range, NaN
        return None
    return utc if 1 < utc.year < 9999 else None


def _when(m, result):
    utc = _utc(m["timestamp"])
    clock = re.match(r"^(\d{1,2}):(\d{2})$", str(m.get("time")))
    if not clock:
        result.no_time += 1
        return utc
    diff = (int(clock[1]) * 60 + int(clock[2]) - utc.hour * 60 - utc.minute) % 1440
    if diff >= 14 * 60:         # the clock says only the time of day: UTC-10:00 .. UTC+13:59
        diff -= 1440
    return utc + dt.timedelta(minutes=diff)


def _person(name, people, anonymize):
    """A reactor or voter -> the name to show; `people` gets it for the engine. A name without a letter or digit is one
    the engine could only mask together with every such sign of the texts: anonymized it is not shown."""
    if name == "You":
        return OWNER
    name = wa2md.nfc(_number(name))
    people.add(name)
    return name if _worth_masking(name) or not anonymize else NOBODY


def _list(value, result):
    if value and not isinstance(value, list):
        result.damaged += 1
        return []
    return value or []


def _poll(poll, people, result, anonymize):
    out = [("text", l) for l in _lines("Poll: %s" % poll.get("question"))]
    for o in _list(poll.get("options"), result):
        if isinstance(o, str):
            o = {"text": o}
        elif not isinstance(o, dict):
            result.damaged += 1
            continue
        voters = [_person(v, people, anonymize) for v in _list(o.get("voters"), result)]
        line = "- %s (%d%s)" % (o.get("text"), len(voters), ": " + ", ".join(voters) if voters else "")
        out += [("text", l) for l in _lines(line)]
    return out


def _body(m, media, people, result, anonymize):
    """-> (parts of the message itself, is it a system line)."""
    data, caption, meta, mime = m.get("data"), m.get("caption"), bool(m.get("meta")), str(m.get("mime") or "")
    kind = "type %s" % (m["message_type"] if isinstance(m.get("message_type"), int) else "unknown")
    links = LINK.findall(data) if mime == "text/x-vcard" and isinstance(data, str) else []
    system, parts, unknown = False, [], None
    if isinstance(m.get("poll"), dict):
        parts = _poll(m["poll"], people, result, anonymize)
    elif data is not None and not isinstance(data, str):
        unknown = kind
    elif data and data.startswith(BINARY):
        unknown = "binary data"
    elif links:
        for href, label in links:
            people.add(wa2md.nfc(html.unescape(label)))
            parts.append(("file", media.add(html.unescape(href))))
    elif data and mime == "media" and data in MISSING_MEDIA:
        parts = [("omitted", None)]
    elif data and m.get("media"):
        parts = [("file", media.add(data))]
    elif data and meta and LOCATION.match(data):
        parts = [("text", "Location shared" if anonymize else data)]
    elif data and meta and data != "Message deleted":
        system = True
        parts = [("text", BARE_NUMBER.sub(r"+\1", l)) for l in _lines(html.unescape(data))]
    elif data:
        parts = [("text", l) for l in _lines(data)]
    elif caption:
        parts = [("omitted", None)]
    else:
        unknown = "event without text (%s)" % kind if meta else kind
        system = meta
    if unknown:
        result.unknown[unknown] += 1
        shown = unknown if unknown == "binary data" else kind
        parts = [("text" if system else "note", "unsupported message (%s)" % shown)]
    if isinstance(caption, str) and caption != data:
        parts += [("text", l) for l in _lines(caption)]
    return parts, system


def _chat(jid, chat, root, result, anonymize):
    """-> (name, msgs, export, group, people named in it)."""
    name = chat.get("name")
    name = wa2md.nfc(_number(name if isinstance(name, str) and name.strip() else jid.split("@")[0]))
    group = None if jid == "ExportedChat" else not jid.endswith(("@s.whatsapp.net", "@lid"))
    media = _Media(root, str(chat.get("media_base") or ""), result)
    raw = sorted(chat["messages"].values(), key=lambda m: m["timestamp"])
    by_key = {str(m.get("key_id")): m for m in raw}
    owner, nobody = (OWNER_MASKED, NOBODY_MASKED) if anonymize else (OWNER, NOBODY)
    msgs, people = [], set()

    def author(m):
        if m.get("from_me"):
            return owner
        if m.get("sender"):
            return wa2md.nfc(_number(m["sender"]))
        return name if group is False else nobody

    for m in raw:
        for k, v in m.items():
            if k not in KNOWN_FIELDS and v not in (None, False, "", [], {}):
                result.unread_fields[k if re.fullmatch(r"\w{1,40}", k) else "?"] += 1
        parts, system = _body(m, media, people, result, anonymize)
        quoted = m.get("quoted_data")
        if m.get("reply") and isinstance(quoted, str) and _lines(quoted):
            of = by_key.get(str(m["reply"]))
            who = author(of) if of and not of.get("meta") else None
            lines = _lines(quoted)
            if who and who not in (OWNER_MASKED, nobody, NOBODY_MASKED):
                people.add(who)
                lines[0] = "%s: %s" % (who, lines[0])
            parts.insert(0, ("quote", "\n".join(lines)))
        reactions = m.get("reactions")
        if isinstance(reactions, dict) and reactions:
            shown = ["%s %s" % (emoji, _person(who, people, anonymize)) for who, emoji in reactions.items()]
            parts.append(("note", "Reactions: " + ", ".join(shown)))
        sender = None if system or (jid == CALLS_CHAT and m.get("meta")) else author(m)
        msgs.append({"dt": _when(m, result), "sender": sender, "parts": parts})

    export = wa2md.Export(name, "", b"", media.files)
    return name, msgs, export, group, people


def _check(data, result):
    """-> the chats that have the shape of the format, with their messages that have it. The file is refused only when
    there is none; what is damaged is left out and counted."""
    if isinstance(data, dict) and isinstance(data.get("messages"), list):
        raise JsonInputError("telegram")        # --telegram writes another shape
    chats, damaged = {}, 0
    for jid, chat in data.items() if isinstance(data, dict) else ():
        msgs = chat.get("messages") if isinstance(chat, dict) and "name" in chat else None
        if not isinstance(msgs, dict):
            damaged += 1
            continue
        good = {}
        for key, m in msgs.items():
            if isinstance(m, dict) and "from_me" in m and _utc(m.get("timestamp")):
                bad = [f for f, kind in FIELD_TYPES.items() if m.get(f) and not isinstance(m[f], kind)]
                good[key] = {f: v for f, v in m.items() if f not in bad} if bad else m
                damaged += len(bad)
            else:
                damaged += 1
        if good or not msgs:
            chats[jid] = dict(chat, messages=good)
    if not chats:
        raise JsonInputError("not_exporter")
    result.damaged = damaged
    return chats


def _known_names(data):
    """Every contact name and phone number the JSON knows (chats without messages are the address book), and the titles
    of its groups -> (people, titles)."""
    people, titles = set(), set()
    for jid, chat in data.items():
        if isinstance(chat, dict) and isinstance(chat.get("name"), str):
            (titles if jid.endswith("@g.us") else people).add(wa2md.nfc(_number(chat["name"])))
        user = jid.split("@")[0]
        if jid.endswith("@s.whatsapp.net") and jid != CALLS_CHAT and user.isdigit():
            people.add(user)
    return people, titles


def _folding():
    """Letters that some language pack reads as one ("\u0131" and "\u0130" as "i", "\u00f8" as "o"), for str.translate."""
    packs = [wa2md.wa2md_lang.load_pack(code) for code in wa2md.wa2md_lang.PACKS]
    table = {c: "i" for p in packs for c in p.fold_i}
    table.update((c, base) for p in packs for base, cs in p.fold_pairs.items() for c in cs)
    return str.maketrans(table)


def _bare(text, table):
    """Only the letters and digits of a text, without case, accents and look-alikes."""
    text = unicodedata.normalize("NFKC", text).translate(table)
    return "".join(filter(str.isalnum, unicodedata.normalize("NFKD", text).casefold()))


def _named_in(text, known, table):
    """The known names a chat needs: with a whole address book the engine takes seconds per chat. It decides what is
    masked, so this only leaves out a name that it cannot find: no word of it is in the text, in any spelling (a title
    of a group is no person: only the whole of it counts)."""
    text = _bare(text, table)
    for name in known[0]:
        words = [_bare(w, table) for w in name.split()]
        if any(w in text for w in [w for w in words if len(w) > 1] or words if w):
            yield name
    for title in known[1]:
        if _bare(title, table) in text:
            yield title


def _worth_masking(name):
    """These names come from the fields that say who somebody is: a short one is a name like any other."""
    return name not in (OWNER, OWNER_MASKED, NOBODY, NOBODY_MASKED, "You", "Unknown") and any(map(str.isalnum, name))


STRING = r'"(?:[^"\\]|\\.)*"'
HEAD = re.compile(r'\s*\{\s*%s\s*:\s*\{\s*"name"\s*:\s*(?:null|%s)\s*,\s*"type"\s*:' % (STRING, STRING))


def is_export(opener):
    """Does this file begin like the exporter's JSON ({chat id: {"name": ..., "type": ...)? It picks the JSON to read
    out of a folder or zip; read_json checks the whole file."""
    try:
        with opener() as f:
            return HEAD.match(f.read(65536).decode("utf-8-sig", errors="replace")) is not None
    except Exception:  # noqa: BLE001 - unreadable, damaged or encrypted: an attachment must not stop the chat
        return False


def read_json(path, anonymize=True, zipped=None):
    """-> Result. anonymize: must be what write_chat is called with. Media paths may only point into the folder of the
    JSON file. zipped: {path: (size, opener)} of the zip that `path` lies in. Raises JsonInputError, OSError."""
    try:
        with (zipped[path][1]() if zipped else open(path, "rb")) as f:
            # a number of thousands of digits is an error for int() and would cost the whole file
            data = json.loads(f.read().decode("utf-8-sig"), parse_int=lambda digits: int(digits[:99]))
    except (ValueError, RecursionError):
        raise JsonInputError("bad_json") from None
    result = Result()
    chats = _check(data, result)
    root = _Zipped(zipped, posixpath.dirname(path)) if zipped else _Folder(os.path.dirname(os.path.abspath(path)))
    known, table = _known_names(data), _folding()
    for jid, chat in chats.items():
        if not chat["messages"]:
            result.skipped_empty += 1
            continue
        name, msgs, export, group, people = _chat(jid, chat, root, result, anonymize)
        people.update(_named_in("\n".join(v for m in msgs for _, v in m["parts"] if v), known, table))
        senders = {m["sender"] for m in msgs}
        extra = sorted(p for p in people - senders if _worth_masking(p))
        result.messages += len(msgs)
        result.chats.append(Chat(name, msgs, export, group, extra))
    return result
