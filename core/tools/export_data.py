"""Write core/data/packs.json from the language packs (run from the repository root: python core/tools/export_data.py).
With --check: exit 1 when the committed file differs (drift test, run by tests/test_core_module.py and CI).

The packs are authored in wa2md_lang/; wa2md_core.all_packs() serialises them. The module embeds packs.json: after a
change run this script, then core/build.sh, and commit both files."""
import json
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)
import wa2md_core  # noqa: E402

path = os.path.join(ROOT, "core", "data", "packs.json")
text = json.dumps(wa2md_core.all_packs(), ensure_ascii=False, indent=0, sort_keys=True) + "\n"
if "--check" in sys.argv:
    with open(path, encoding="utf-8") as f:
        same = f.read() == text
    if not same:
        print("core/data/packs.json differs from wa2md_lang/: run core/tools/export_data.py and core/build.sh",
              file=sys.stderr)
    sys.exit(0 if same else 1)
with open(path, "w", encoding="utf-8", newline="\n") as f:
    f.write(text)
print("wrote", os.path.relpath(path, ROOT), len(text.encode("utf-8")), "bytes")
