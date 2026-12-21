"""Markdown of a masked chat (issue #26): the text `wa2md.render` writes for `--no-media`, built from the payload
the core's `tab_round` / `mask_chat` returns, {"code", "people", "msgs": [{"dt": "YYYY-MM-DDTHH:MM", "s": label or
null, "parts": [[kind, masked text]]}]}. Standard library only; from the tool it reads only the output label strings.

As a filter (the parity test uses it): one JSON object {"lang", "chat"} per input line -> one {"md"} per output line.
"""
import io
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))))
import wa2md_lang  # noqa: E402


def render(chat, lang):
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
            else:                       # omitted, and a file: media is not part of this output
                rendered.append(L.media_omitted)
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
