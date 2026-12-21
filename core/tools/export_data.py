"""Write core/data/packs.json from the language packs (run from the repository root: python core/tools/export_data.py).
With --check: exit 1 when the committed file differs (drift test for CI)."""
import json
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
sys.path.insert(0, ROOT)
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import wa2md  # noqa: E402
import packdata  # noqa: E402

path = os.path.join(ROOT, "core", "data", "packs.json")
text = json.dumps(packdata.all_packs(wa2md), ensure_ascii=False, indent=0, sort_keys=True) + "\n"
if "--check" in sys.argv:
    sys.exit(0 if os.path.exists(path) and open(path, encoding="utf-8").read() == text else 1)
os.makedirs(os.path.dirname(path), exist_ok=True)
with open(path, "w", encoding="utf-8", newline="\n") as f:
    f.write(text)
print("packs.json", len(text))
