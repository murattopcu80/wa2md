"""Smoke test of the WebAssembly build of the core (issue #26) under wasmtime, through the C ABI the browser loader
(loadCore in wa2md_assets/wa_collect.js) uses. Run from anywhere with a Python that has the `wasmtime` package, after

    cargo build --release --example call      (in core/; the module is the committed wa2md_assets/wa2md_core.wasm,
                                               built by core/build.sh; WA2MD_WASM names another file)

Checks: the module imports nothing; `unit _key`; every round of tests/data/tab.jsonl.gz replayed in recording order
gives the recorded reply of the Python reference (a recorded `leak` may also be a round whose hits were masked, issue #35:
the check alone is compared in tab_parity.rs; the planted-leak rounds marked "raw" need a test hook that is not
exported: they run only to carry the pack state forward); one 200-message `tab_round` gives byte for byte the reply
of the native build. Prints the timings and one line `wasm smoke: ... ok`; exit code 1 on any difference.
"""
import gzip
import json
import os
import subprocess
import sys
import time

import wasmtime

CORE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WASM = os.environ.get("WA2MD_WASM") or os.path.join(os.path.dirname(CORE), "wa2md_assets", "wa2md_core.wasm")   # the committed module
NATIVE = os.path.join(CORE, "target", "release", "examples", "call")


class Core:
    def __init__(self, path):
        t0 = time.perf_counter()
        engine = wasmtime.Engine()
        module = wasmtime.Module.from_file(engine, path)
        self.imports = [i.name for i in module.imports]
        self.store = wasmtime.Store(engine)
        x = wasmtime.Instance(self.store, module, []).exports(self.store)
        self.mem, self.alloc, self.free, self.fn = x["memory"], x["wa2md_alloc"], x["wa2md_free"], x["wa2md_call"]
        self.load_s = time.perf_counter() - t0

    def call_text(self, text):
        req = text.encode("utf-8")
        ptr = self.alloc(self.store, len(req))
        self.mem.write(self.store, req, ptr)
        packed = self.fn(self.store, ptr, len(req)) & 0xFFFFFFFFFFFFFFFF
        self.free(self.store, ptr, len(req))
        rptr, rlen = packed >> 32, packed & 0xFFFFFFFF
        reply = bytes(self.mem.read(self.store, rptr, rptr + rlen)).decode("utf-8")
        self.free(self.store, rptr, rlen)
        return reply

    def call(self, obj):
        return json.loads(self.call_text(json.dumps(obj, ensure_ascii=False)))


def timed(f, *a):
    t0 = time.perf_counter()
    r = f(*a)
    return r, (time.perf_counter() - t0) * 1000


def native(lines):
    """Replies and call times (ms) of the native build for these request lines, in one fresh process."""
    p = subprocess.run([NATIVE], input=("\n".join(lines) + "\n").encode("utf-8"), capture_output=True, check=True)
    times = [int(l[3:]) / 1000 for l in p.stderr.decode("ascii").split() if l.startswith("us=")]
    return p.stdout.decode("utf-8").splitlines(), times


# Records in which the name rules made after the recording (issues #49, #9) mask more. The native replay (tab_parity.rs) runs
# without these rules; the module has no such switch.
NEWER = {"chat-19/all-new", "chat-42/all-new", "bench-200/all-new"}


def more_names(k, was, now):
    """Do the counts differ in more masked names and fewer words to review only?"""
    if k == "review_count":
        return now < was
    names = ("dictionary", "honorific")
    return (k == "stats" and all(now.get(c, 0) >= was.get(c, 0) for c in names)
            and {c: n for c, n in now.items() if c not in names} == {c: n for c, n in was.items() if c not in names})


def main():
    with gzip.open(os.path.join(CORE, "tests", "data", "tab.jsonl.gz"), "rt", encoding="utf-8") as f:
        recs = [json.loads(l) for l in f]
    bad = []
    core = Core(WASM)
    if core.imports:
        bad.append("module has imports: %s" % core.imports)
    key, first_ms = timed(core.call, {"op": "unit", "f": "_key", "a": ["ÇĞİ ı"]})
    if key != {"r": "cgi i"}:
        bad.append("unit _key: %r" % (key,))
    n = diffs = 0
    for r in recs:
        got = core.call(r["q"])
        if r["raw"]:
            continue
        n += 1
        exp = dict(r["r"])
        for x in got.get("last5") or []:        # the row hashes of issue #36 (tab_parity.rs checks their form)
            x.pop("rid", None)
            x.pop("above", None)
        if exp["state"] == "leak" and got.get("state") == "new":
            if got["leak"] != 0:
                diffs += 1
                bad.append("%s: let through without masking" % r["name"])
            continue
        if exp["state"] == "mismatch" and got.get("state") == "new" and got["n_new"] == got["n_real"] == exp["n_new"]:
            continue                            # complete since issue #36 (start day; tab_parity.rs)
        d = [k for k, v in exp.items() if got.get(k) != v and not (r["name"] in NEWER and more_names(k, v, got.get(k)))]
        if exp["state"] != "new" and ("chat" in got or "md" in got):
            d.append("chat present")
        if d:
            diffs += 1
            bad.append("%s: %s" % (r["name"], d))
    # one 200-message round, wasm against native, each from a fresh engine: first call, the round, the round again
    bench = next(r for r in recs if r["name"].startswith("bench-200"))
    lines = [json.dumps({"op": "unit", "f": "_key", "a": ["ÇĞİ ı"]}), json.dumps(bench["q"], ensure_ascii=False)]
    lines.append(lines[1])
    fresh = Core(WASM)
    w = [timed(fresh.call_text, l) for l in lines]
    nat, nat_ms = native(lines)
    same = [a[0] == b for a, b in zip(w, nat)]
    if not all(same) or len(nat) != len(lines):
        bad.append("wasm and native replies differ: %s" % same)
    n_msgs = sum(1 for m in json.loads(w[1][0])["chat"]["msgs"] if m["s"] is not None)
    print("wasm file: %d bytes; module load (compile + instantiate) %.0f ms" % (os.path.getsize(WASM), fresh.load_s * 1000))
    print("first call (engine start): wasm %.0f ms, native %.0f ms" % (w[0][1], nat_ms[0]))
    print("tab_round, %d messages: wasm %.0f ms then %.0f ms, native %.0f ms then %.0f ms" % (n_msgs, w[1][1], w[2][1], nat_ms[1], nat_ms[2]))
    for b in bad[:10]:
        print("DIFF", b)
    print("wasm smoke: unit _key %s, tab rounds replayed=%d mismatches=%d, tab_round wasm == native %s: %s" % (
        "ok" if key == {"r": "cgi i"} else "DIFF", n, diffs, "yes" if all(same) else "NO", "FAILED" if bad else "ok"))
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
