#!/usr/bin/env python3
"""Write the differential test data for the Rust `pyre` engine.

Run from the repository root with the reference interpreter (CPython 3.12):

    python3 core/tools/pyre_cases.py

Outputs
* core/tests/data/pyre_cases.json - every (pattern, flags) the masking engine
  compiles, a subject pool, and the expected CPython results per case
  (finditer spans, match, fullmatch, search/finditer with pos/endpos, sub
  with a marker function, split).
* core/tests/data/uni_expected.json - str predicates and case mappings for
  every code point, as computed by str methods (independent of the tables
  that gen_unicode.py writes).

Everything is deterministic (fixed seeds, sorted inputs); the data is the
repository's own synthetic test data.
"""
import ast
import contextlib
import glob
import hashlib
import io
import json
import os
import random
import re
import signal
import sys
import time
import unittest

import _sre

ROOT = os.getcwd()
DATA = os.path.join(ROOT, "core", "tests", "data")
OUT = os.path.join(DATA, "pyre_cases.json")
UNI_OUT = os.path.join(DATA, "uni_expected.json")

LONG_PATTERN = 400          # patterns longer than this are sampled
LONG_KEEP = 150             # how many long engine patterns to keep
REL_STATIC, IRR_STATIC = 80, 10
REL_DYN, IRR_DYN = 24, 6
SCAN_BUDGET = 1500          # subjects scanned per pattern looking for relevant ones
HASH_OVER = 240             # results with more numbers than this are stored as a hash
SCAN_LIMIT = 0.02           # seconds CPython may spend on one ordinary subject
STRESS_LIMIT = 0.05         # seconds CPython may spend on one stress line
TEXT_OVER = 100             # sub/split results longer than this are stored as a hash


def fnv(values):
    """FNV-1a 64 over a sequence of ints (mirrored in pyre_diff.rs)."""
    h = 0xcbf29ce484222325
    for v in values:
        v &= 0xFFFFFFFFFFFFFFFF
        for _ in range(8):
            h ^= v & 0xFF
            h = (h * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
            v >>= 8
    return "%016x" % h


def has_surrogate(s):
    return any(0xD800 <= ord(c) <= 0xDFFF for c in s)


# --------------------------------------------------------------------------
# 1. patterns

def collect_patterns():
    seen = {}
    phase = ["static"]
    orig = re._compile

    re_dir = os.path.dirname(os.path.abspath(re.__file__))

    def origin():
        f = sys._getframe(2)
        while f is not None and os.path.dirname(os.path.abspath(f.f_code.co_filename)) == re_dir:
            f = f.f_back
        fn = os.path.abspath(f.f_code.co_filename) if f is not None else ""
        if not fn.startswith(ROOT + os.sep):
            return "<stdlib>", False
        rel = os.path.relpath(fn, ROOT).replace(os.sep, "/")
        return rel, rel in ("wa2md.py", "wa_web.py") or rel.startswith("wa2md_lang/")

    def wrap(pattern, flags):
        r = orig(pattern, flags)
        if isinstance(pattern, str):
            key = (pattern, int(flags))
            where, engine = origin()
            old = seen.get(key)
            if old is None or (engine and not old[2]):
                seen[key] = (phase[0] if old is None else old[0], where, engine)
        return r

    re._compile = wrap
    sys.path.insert(0, ROOT)
    try:
        import wa2md
        import wa_web  # noqa: F401
        for codes in (("tr",), ("en",), ("tr", "en")):
            for lang in ("en", "tr"):
                wa2md.use_pack(wa2md.wa2md_lang.merge(codes, labels=lang))
        wa2md.use_pack(None)
        phase[0] = "dynamic"
        cwd = os.getcwd()
        suite = unittest.defaultTestLoader.discover(os.path.join(ROOT, "tests"))
        sink = io.StringIO()
        t0 = time.time()
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            res = unittest.TextTestRunner(stream=sink, verbosity=0).run(suite)
        os.chdir(cwd)
        print("suite: %d tests, %d failures, %d errors, %.0fs"
              % (res.testsRun, len(res.failures), len(res.errors), time.time() - t0))
    finally:
        re._compile = orig
    pats = [(p, f, ph, where, engine) for (p, f), (ph, where, engine) in seen.items()
            if not has_surrogate(p)]
    pats.sort(key=lambda x: (x[2] != "static", x[0], x[1]))
    short = [x for x in pats if len(x[0]) <= LONG_PATTERN]
    # long patterns are run-time name alternations: sample the engine's, drop the tests' own
    long_ = [x for x in pats if len(x[0]) > LONG_PATTERN and x[4]]
    long_.sort(key=lambda x: hashlib.sha256((x[0] + "\0" + str(x[1])).encode()).hexdigest())
    kept_long = sorted(long_[:LONG_KEEP], key=lambda x: (x[2] != "static", x[0], x[1]))
    print("patterns: %d collected (%d from the engine), %d short, %d long from the engine (kept %d)"
          % (len(pats), sum(1 for x in pats if x[4]), len(short), len(long_), len(kept_long)))
    return short + kept_long, len(pats)


# --------------------------------------------------------------------------
# 2. subjects

def json_strings(obj, out):
    if isinstance(obj, str):
        out.append(obj)
    elif isinstance(obj, dict):
        for k, v in obj.items():
            json_strings(k, out)
            json_strings(v, out)
    elif isinstance(obj, list):
        for v in obj:
            json_strings(v, out)


TR_SWAP_A = str.maketrans({"i": "İ", "I": "ı", "ı": "I", "İ": "i"})
TR_SWAP_B = str.maketrans({"i": "ı", "I": "İ"})
FULLWIDTH = str.maketrans({str(d): chr(0xFF10 + d) for d in range(10)})
MATHDIGIT = str.maketrans({str(d): chr(0x1D7CE + d) for d in range(10)})
ARABIC = str.maketrans({str(d): chr(0x0660 + d) for d in range(10)})
ZW = ["\u200b", "\u200c", "\u200d", "\u2060", "\ufeff", "\u200e"]


def collect_subjects():
    subs = []
    for path in sorted(glob.glob(os.path.join(ROOT, "tests", "*.py"))):
        with open(path, encoding="utf-8") as f:
            tree = ast.parse(f.read())
        for node in ast.walk(tree):
            if isinstance(node, ast.Constant) and isinstance(node.value, str):
                subs.append(node.value)
    for path in sorted(glob.glob(os.path.join(ROOT, "tests", "fixtures", "**", "*"), recursive=True)):
        if path.endswith(".txt"):
            with open(path, encoding="utf-8", errors="replace") as f:
                subs.extend(f.read().splitlines())
        elif path.endswith(".json"):
            with open(path, encoding="utf-8") as f:
                json_strings(json.load(f), subs)
    base = []
    seen = set()
    for s in subs:
        if s and s not in seen and not has_surrogate(s):
            seen.add(s)
            base.append(s)
    rng = random.Random(2600)
    sample = rng.sample(base, min(600, len(base)))
    muts = []
    for s in sample:
        muts.append(s.swapcase())
        muts.append(s.translate(TR_SWAP_A))
        muts.append(s.translate(TR_SWAP_B))
        muts.append(s.upper())
        muts.append(s.replace(" ", "\u00a0"))
        muts.append(s.replace(" ", "\u2009"))
        pos = rng.randrange(len(s) + 1)
        muts.append(s[:pos] + rng.choice(ZW) + s[pos:])
        muts.append(s + "\n")
        muts.append(s.translate(FULLWIDTH))
        muts.append(s.translate(MATHDIGIT))
        muts.append(s.translate(ARABIC))
    stress = []
    words = [w for w in " ".join(base[:400]).split() if w]
    rng2 = random.Random(26)
    parts = []
    while sum(len(p) + 1 for p in parts) < 20000:
        parts.append(rng2.choice(words))
    stress.append(" ".join(parts)[:20000])
    stress.append(("ab1 c-2 x.y_z 0532 " * 1100)[:20000])
    for s in muts:
        if s and s not in seen:
            seen.add(s)
            base.append(s)
    print("subjects: %d (+%d stress lines)" % (len(base), len(stress)))
    return base, stress


# --------------------------------------------------------------------------
# 3. cases

def flat(m, ngroups):
    if m is None:
        return None
    out = []
    for g in range(ngroups + 1):
        a, b = m.span(g)
        out += [a, b]
    return out


def fi_result(rx, s, *args):
    out = [flat(m, rx.groups) for m in rx.finditer(s, *args)]
    n = sum(len(x) for x in out)
    if n > HASH_OVER:
        return {"n": len(out), "h": fnv(v for x in out for v in x)}
    return out


def marker(m):
    return "<" + m.group(0)[::-1] + "|" + str(m.start()) + ">"


def text_result(s):
    if len(s) > TEXT_OVER:
        return {"len": len(s), "h": fnv(ord(c) for c in s)}
    return s


def split_result(rx, s):
    parts = rx.split(s)
    total = sum(len(p) for p in parts if p is not None)
    if total > TEXT_OVER:
        vals = []
        for p in parts:
            if p is None:
                vals.append(-2)
            else:
                vals.extend(ord(c) for c in p)
                vals.append(-1)
        return {"n": len(parts), "h": fnv(vals)}
    return parts


class _Slow(Exception):
    pass


_ARMED = [False]


def _alarm(signum, frame):
    if _ARMED[0]:
        _ARMED[0] = False
        raise _Slow()


def within(limit, fn, *args):
    """(True, fn(*args)) if CPython finishes within `limit` seconds, else (False, None).
    sre checks for signals while matching, so a timer interrupts slow backtracking.
    (Which pairs count as slow depends on machine speed; everything else is deterministic.)"""
    if signal.getsignal(signal.SIGALRM) is not _alarm:
        signal.signal(signal.SIGALRM, _alarm)
    try:
        _ARMED[0] = True
        signal.setitimer(signal.ITIMER_REAL, limit)
        return True, fn(*args)
    except _Slow:
        return False, None
    finally:
        _ARMED[0] = False
        signal.setitimer(signal.ITIMER_REAL, 0)


def has_lookaround(p):
    return "(?=" in p or "(?!" in p or "(?<=" in p or "(?<!" in p


def make_cases(patterns, subjects, stress):
    all_subjects = subjects + stress
    stress_idx = list(range(len(subjects), len(all_subjects)))
    out = []
    ncases = nchecks = 0
    slow_pairs = 0
    t0 = time.time()
    for k, (p, flags, phase, where, engine) in enumerate(patterns):
        rx = re.compile(p, flags)
        static = phase == "static"
        rel_want, irr_want = (REL_STATIC, IRR_STATIC) if static else (REL_DYN, IRR_DYN)
        seed = int(hashlib.sha256((p + "\0" + str(flags)).encode()).hexdigest()[:12], 16)
        rng = random.Random(seed)
        order = list(range(len(subjects)))
        rng.shuffle(order)
        rel, irr = [], []
        for i in order[:SCAN_BUDGET]:
            ok, found = within(SCAN_LIMIT, rx.search, subjects[i])
            if not ok:
                slow_pairs += 1
                continue
            if found:
                if len(rel) < rel_want:
                    rel.append(i)
            elif len(irr) < irr_want:
                irr.append(i)
            if len(rel) >= rel_want and len(irr) >= irr_want:
                break
        picks = rel + irr
        # stress lines: every static pattern, a sample of the others
        if static or rng.random() < 0.15:
            picks += stress_idx
        cases = []
        for n, i in enumerate(picks):
            s = all_subjects[i]
            L = len(s)
            pos = rng.randrange(L + 1)
            endpos = rng.randrange(pos, L + 1)
            # keep a pair only where CPython itself is fast on it
            ok, _ = within(STRESS_LIMIT if i in stress_idx else SCAN_LIMIT * 4, rx.findall, s)
            if not ok:
                slow_pairs += 1
                continue
            c = [i,
                 fi_result(rx, s),
                 flat(rx.match(s), rx.groups),
                 flat(rx.fullmatch(s), rx.groups),
                 [pos, endpos, flat(rx.search(s, pos, endpos), rx.groups), fi_result(rx, s, pos, endpos)]]
            checks = 5
            if L <= 5000:
                c.append(text_result(rx.sub(marker, s)))
                checks += 1
            else:
                c.append(None)
            if not has_lookaround(p) and n < 3 and L <= 5000:
                c.append(split_result(rx, s))
                checks += 1
            cases.append(c)
            ncases += 1
            nchecks += checks
        out.append({"p": p, "f": flags, "static": static, "origin": where, "engine": engine,
                    "groups": rx.groups,
                    "names": sorted(rx.groupindex.items(), key=lambda x: x[1]), "cases": cases})
        if k % 250 == 0:
            print("  %d/%d patterns, %d cases, %.0fs" % (k, len(patterns), ncases, time.time() - t0))
    print("cases: %d (pattern x subject), %d checks, %d slow pattern/subject pairs skipped"
          % (ncases, nchecks, slow_pairs))
    return out, ncases, nchecks


# --------------------------------------------------------------------------
# 4. Unicode expectations (str methods over every code point)

def uni_expected():
    def runs(pred):
        out = []
        state = False
        for c in range(0x110000):
            if 0xD800 <= c <= 0xDFFF:
                v = state  # surrogates are skipped by the Rust side
            else:
                v = pred(chr(c))
            if v != state:
                out.append(c)
                state = v
        return out

    preds = {
        "isalpha": str.isalpha, "isdecimal": str.isdecimal, "isdigit": str.isdigit,
        "isnumeric": str.isnumeric, "isalnum": str.isalnum, "isspace": str.isspace,
        "isupper": str.isupper, "islower": str.islower,
    }
    data = {"predicates": {k: runs(f) for k, f in preds.items()}}
    for name, meth in (("lower", str.lower), ("upper", str.upper), ("casefold", str.casefold)):
        rows = []
        for c in range(0x110000):
            if 0xD800 <= c <= 0xDFFF:
                continue
            m = meth(chr(c))
            if m != chr(c):
                rows.append([c, m])
        data[name] = rows
    data["sre_lower"] = [[c, _sre.unicode_tolower(c)] for c in range(0x110000)
                         if not 0xD800 <= c <= 0xDFFF and _sre.unicode_tolower(c) != c]
    ctx = ["ΑΣ", "ΑΣΑ", "Σ", "ΣΑ", "Α.Σ", "Α\u0345Σ", "ΑΣ\u0345", "ΑΣ\u0345Α", "ΣΣ", "ΑΣΣ ΣΑ",
           "İSTANBUL", "ıIİi", "ﬃ ß ŉ ǰ", "ΌΣΟΣ ΟΔΌΣ.", "a\u0300Σb", "Σ\u00ad", "x\u00adΣ"]
    data["context"] = [[s, s.lower(), s.upper(), s.casefold()] for s in ctx]
    return data


def main():
    if sys.version_info[:2] != (3, 12):
        print("warning: reference is CPython 3.12, running", sys.version.split()[0])
    cache = os.environ.get("PYRE_CASES_CACHE")  # optional: reuse the collected patterns
    if cache and os.path.exists(cache):
        with open(cache, encoding="utf-8") as f:
            patterns, ncollected = json.load(f)
        patterns = [tuple(x) for x in patterns]
    else:
        patterns, ncollected = collect_patterns()
        if cache:
            with open(cache, "w", encoding="utf-8") as f:
                json.dump([patterns, ncollected], f)
    subjects, stress = collect_subjects()
    out, ncases, nchecks = make_cases(patterns, subjects, stress)
    # keep only the subjects some case uses, renumbered in order
    all_subjects = subjects + stress
    used = sorted({c[0] for p in out for c in p["cases"]})
    remap = {old: new for new, old in enumerate(used)}
    for p in out:
        for c in p["cases"]:
            c[0] = remap[c[0]]
    os.makedirs(DATA, exist_ok=True)
    doc = {"python": sys.version.split()[0], "collected": ncollected, "cases": ncases, "checks": nchecks,
           "subjects": [all_subjects[i] for i in used], "patterns": out}
    with open(OUT, "w", encoding="utf-8", newline="\n") as f:
        json.dump(doc, f, ensure_ascii=False, separators=(",", ":"))
    print("wrote %s (%.1f MB)" % (os.path.relpath(OUT), os.path.getsize(OUT) / 1e6))
    with open(UNI_OUT, "w", encoding="utf-8", newline="\n") as f:
        json.dump(uni_expected(), f, ensure_ascii=False, separators=(",", ":"))
    print("wrote %s (%.1f MB)" % (os.path.relpath(UNI_OUT), os.path.getsize(UNI_OUT) / 1e6))


if __name__ == "__main__":
    main()
