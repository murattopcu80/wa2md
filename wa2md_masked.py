"""Markdown of a masked chat (issue #26): the ONE writer of the text for the payload that the core's `tab_round`
returns from the WhatsApp Web tab, {"code", "people", "msgs": [{"dt": "YYYY-MM-DDTHH:MM", "s": label or null,
"parts": [[kind, masked text]], "mk": [media kinds], "mf": [media key or null]}]}.

Without media it is byte for byte the text `wa2md.render` writes for `--no-media` (proof: core/tests/tab_parity.rs,
"render parity", which runs this file as a filter, and tests/test_masked.py). Standard library and the label strings
of the language packs only: no masking engine and no `wasmtime` on this path (the masking already happened in the tab).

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

IMAGE_EXT = {".jpg", ".jpeg", ".png", ".webp", ".gif"}   # as wa2md.IMAGE_EXT: shown inline


def media_files(m, files):
    """The saved media files of one message, in the order of its media items: [(kind, file name)]."""
    out = []
    for kind, key in zip(m.get("mk") or [], m.get("mf") or []):
        if key and files.get(key):
            out.append((kind, files[key]))
    return out


def render(chat, lang, files=None, media_dir_name="media"):
    """-> the Markdown text. files ({media key: file name in the media folder}, only when media was requested): a
    message's saved files are referenced where the `--no-media` text has its placeholder; the placeholder stays for a
    message none of whose media was saved."""
    L = wa2md_lang.load_pack(lang).labels
    msgs, people = chat["msgs"], chat["people"]
    out = ["# %s\n" % chat["code"],
           "- %s: %s" % (L.participants, ", ".join(people) if people else "-"),
           "- %s: %d" % (L.message_count, sum(1 for m in msgs if m["s"] is not None))]
    if msgs:
        out.append("- %s: %s – %s" % (L.date_range, msgs[0]["dt"][:-6], msgs[-1]["dt"][:-6]))
    out.append("")
    day = None
    for m in msgs:
        d, hm = m["dt"][:-6], m["dt"][-5:]
        if d != day:
            day = d
            out.append("## %s\n" % d)
        rendered, quoted = [], set()
        for kind, val in m["parts"]:
            if kind == "text":
                rendered.append(val)
            elif kind == "quote":
                quoted.add(len(rendered))
                rendered.append("\n".join("> " + l for l in val.split("\n")))
            elif kind == "note":
                rendered.append("_%s_" % val)
            else:                       # omitted, and a file: without media the placeholder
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
