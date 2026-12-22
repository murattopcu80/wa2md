"""The ONE Markdown writer of wa2md (issue #26). Every path writes its chat text here:

- the phone export and `wa_web import` (wa2md.render): the parts come masked from the core (`mask_chat`) or, with
  --no-anonymize, as they are; attachments are the export's files (`attach`);
- the masked round of the WhatsApp Web tab (wa_web.write_masked): the payload the core's `tab_round` returned, media
  under the neutral keys the collector gave (`files`).

Input: {"code", "people", "msgs": [{"dt": "YYYY-MM-DDTHH:MM", "s": sender label or null, "parts": [[kind, text]],
"mk": [media kinds], "mf": [media key or null], "fk": [kind id per file part], "fr": [real file name or null per file
part]}]}; `mk` / `mf` (and with all attachments `mx`, the extension per item, issue #34) come from the tab, `fk` / `fr` from the export path.

Standard library and the label strings of the language packs only: no masking engine and no `wasmtime` here (for the
tab's payload the masking already happened in the tab). Proof that the tab path and the export path give the same
text: core/tests/tab_parity.rs ("render parity", which runs this file as a filter) and tests/test_masked.py.

As a filter: one JSON object {"lang", "chat"} per input line -> one {"md"} per output line.
"""
import io
import json
import os
import sys
from urllib.parse import quote

try:
    import wa2md_lang
except ImportError:     # run as a script from another folder: the package sits next to this file
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import wa2md_lang

IMAGE_EXT = {".jpg", ".jpeg", ".png", ".webp", ".gif"}   # shown inline
COPY_KINDS = {"image", "video", "audio"}    # kinds copied by default when anonymizing (allow list); the others (contact
#                                             card, PDF, office, archive, unknown) only with --copy-documents


def media_files(m, files):
    """The saved media files of one message, in the order of its media items: [(kind, file name)]."""
    out = []
    for kind, key in zip(m.get("mk") or [], m.get("mf") or []):
        if key and files.get(key):
            out.append((kind, files[key]))
    return out


def _items(m, L, files, media_dir_name):
    """All attachments (issue #34): one line per media item, its kind and extension, and its file when it was saved."""
    for kind, key, ext in zip(m["mk"], m.get("mf") or [None] * len(m["mk"]), m["mx"]):
        name, shown = (files or {}).get(key) if key else None, L.web_kinds.get(kind, L.kinds["other"])
        url = "%s/%s" % (media_dir_name, quote(name)) if name else ""
        text = L.attachment.format(kind=shown, ext=ext) if ext else L.attachment_bare.format(kind=shown)
        if name and os.path.splitext(name)[1].lower() in IMAGE_EXT:
            yield "![](%s)" % url
        else:
            yield "%s [%s](%s)" % (text, name, url) if name else text


def _attachment(m, n, shown, L, media_dir_name, attach):
    """The text of file part number n of a message on the export path, and its row in the attachments list.
    attach: {"masked", "no_media", "copy_docs", "manifest": {shown name: (kind, status)}, "used": {real name: True},
    "missing": count}; the last three are filled here."""
    real, kind = m["fr"][n], L.kinds[m["fk"][n]]
    manifest = attach["manifest"]
    if attach["no_media"]:
        manifest.setdefault(shown, (kind, L.status_no_media))
        return L.media_omitted
    if real is None:                # not in the export: its name is shown (masked like the name of a present file)
        attach["missing"] += 1
        manifest.setdefault(shown, (kind, L.status_missing))
        return L.file_missing.format(name=shown)
    if attach["masked"] and m["fk"][n] not in COPY_KINDS and not attach["copy_docs"]:
        manifest.setdefault(shown, (kind, L.status_not_copied))
        return L.attachment_not_copied.format(name=shown, kind=kind)
    attach["used"][real] = True
    manifest.setdefault(shown, (kind, L.status_copied))
    url = "%s/%s" % (media_dir_name, quote(shown))
    return "![](%s)" % url if os.path.splitext(real)[1].lower() in IMAGE_EXT else "[%s](%s)" % (shown, url)


def render(chat, lang=None, files=None, media_dir_name="media", labels=None, attach=None):
    """-> the Markdown text. labels: the label set to write with (default: that of the pack `lang`).
    files ({media key: file name in the media folder}; the tab's payload, only when media was requested): a message's
    saved files are referenced where the `--no-media` text has its placeholder; the placeholder stays for a message
    none of whose media was saved.
    attach (the export path, see _attachment): how the file parts of the messages are shown and listed."""
    L = labels or wa2md_lang.load_pack(lang).labels
    msgs, people = chat["msgs"], chat["people"]
    out = ["# %s\n" % chat["code"],
           "- %s: %s" % (L.participants, ", ".join(people) if people else "-"),
           "- %s: %d" % (L.message_count, sum(1 for m in msgs if m["s"]))]
    if msgs:
        out.append("- %s: %s – %s" % (L.date_range, msgs[0]["dt"][:-6], msgs[-1]["dt"][:-6]))
    out.append("")
    day = None
    for m in msgs:
        d, hm = m["dt"][:-6], m["dt"][-5:]
        if d != day:
            day = d
            out.append("## %s\n" % d)
        rendered, quoted, n_file = [], set(), 0
        for part in m["parts"]:
            kind, val = part[0], part[1]
            if kind == "text":
                rendered.append(val)
            elif kind == "quote":
                quoted.add(len(rendered))
                rendered.append("\n".join("> " + l for l in val.split("\n")))
            elif kind == "note":
                rendered.append("_%s_" % val)
            elif kind == "transcript":  # text taken from an attachment, masked with its message
                of = (m.get("mk") or [])[part[2]]
                quoted.update((len(rendered), len(rendered) + 1))
                rendered.append(L.attachment_text.format(kind=L.web_kinds.get(of, L.kinds["other"])))
                rendered.append("\n".join("> " + l for l in val.split("\n")))
            elif kind == "omitted" and m.get("mx"):
                rendered += _items(m, L, files, media_dir_name)
            elif attach is not None and kind != "omitted":
                rendered.append(_attachment(m, n_file, val, L, media_dir_name, attach))
                n_file += 1
            else:                       # media left out; the tab's payload: the files saved for this message
                saved = media_files(m, files) if files else []
                if not saved:
                    rendered.append(L.media_omitted)
                for _, name in saved:
                    url = "%s/%s" % (media_dir_name, quote(name))
                    rendered.append("![](%s)" % url if os.path.splitext(name)[1].lower() in IMAGE_EXT else "[%s](%s)" % (name, url))
        if m["s"] is None:
            out.append("_%s – %s_\n" % (hm, " ".join(rendered)))
        else:
            out.append("**%s** %s" % (m["s"], hm))
            if rendered:
                body = rendered[0]
                for i in range(1, len(rendered)):
                    body += ("\n\n" if (i - 1) in quoted else "  \n") + rendered[i]
                out.append(body)
            out.append("")
    return "\n".join(out)


def main():
    for line in io.TextIOWrapper(sys.stdin.buffer, encoding="utf-8", newline="\n"):
        if line.strip():
            q = json.loads(line)
            sys.stdout.buffer.write((json.dumps({"md": render(q["chat"], q["lang"])}, ensure_ascii=False) + "\n").encode("utf-8"))


if __name__ == "__main__":
    main()
