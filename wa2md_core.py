"""Host of the masking core (issue #26).

Every masking rule of wa2md lives in ONE engine: the Rust crate in core/, built to wa2md_assets/wa2md_core.wasm
(core/build.sh). This file runs that module under the `wasmtime` runtime (the same bytes run inside the WhatsApp Web
tab, loaded by wa2md_assets/wa_collect.js); it only loads the module and passes JSON in and out, and holds no rule.

    call("unit", f="_key", a=["Çelik"])   ->  {"r": "celik"}

The module is loaded on first use. It has no imports: the core cannot read files, the network, the clock or the
environment; the dictionaries (adlar/) and the exported language packs (core/data/packs.json) are embedded in it.
"""
import dataclasses
import itertools
import json
import os
import types

try:
    import wa2md_lang
except ImportError:     # run as a script in isolated mode (python -I wa2md.py): the package sits next to this file
    import sys
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import wa2md_lang

WASM = os.path.join(os.path.dirname(os.path.abspath(__file__)), "wa2md_assets", "wa2md_core.wasm")
_CORE = []          # [[store, memory, alloc, free, call, request buffer, its size]] once loaded
_RELEASED = []      # (handle, generation) of collected anonymizers, freed before the next request
GENERATION = [0]    # counts the loads: handles and state of an earlier instance are gone after a reload


class CoreError(RuntimeError):
    """The core refused a request (its message carries no chat text) or stopped (trap)."""


class CoreUnavailable(CoreError):
    """The module or its runtime cannot be loaded; .reason is 'wasmtime' (package not installed) or 'module'."""

    def __init__(self, reason, detail=""):
        super().__init__(f"masking core unavailable ({reason}){': ' + detail if detail else ''}")
        self.reason = reason


def _load():
    try:
        import wasmtime
    except ImportError as e:
        raise CoreUnavailable("wasmtime", type(e).__name__) from None
    try:
        config = wasmtime.Config()
        try:                # compiled copy of the module in the user's cache folder (code only, never chat data):
            config.cache = True     # start-up drops from over a second to milliseconds
        except Exception:  # noqa: BLE001 - no usable cache folder: compile on every start
            pass
        engine = wasmtime.Engine(config)
        module = wasmtime.Module.from_file(engine, WASM)
        store = wasmtime.Store(engine)
        ex = wasmtime.Instance(store, module, []).exports(store)
        GENERATION[0] += 1
        return [store, ex["memory"], ex["wa2md_alloc"], ex["wa2md_free"], ex["wa2md_call_keep"], 0, 0]
    except Exception as e:  # noqa: BLE001 - missing or damaged module file, runtime refusal
        raise CoreUnavailable("module", type(e).__name__) from None


def available():
    """Load the module now. -> None, or the reason it cannot be loaded ('wasmtime' | 'module')."""
    try:
        if not _CORE:
            _CORE.append(_load())
        return None
    except CoreUnavailable as e:
        return e.reason


def _encode(req):
    text = json.dumps(req, ensure_ascii=False, separators=(",", ":"))
    try:
        return text.encode("utf-8")
    except UnicodeEncodeError:      # a lone surrogate (damaged text) cannot cross as UTF-8: it becomes U+FFFD
        return "".join("\ufffd" if 0xD800 <= ord(c) <= 0xDFFF else c for c in text).encode("utf-8")


def release(handle, generation):
    """Free an anonymizer of the core before the next request. Only notes it: the garbage collector calls this at any
    moment, also between the steps of a request in progress, whose buffers a nested request would overwrite."""
    _RELEASED.append((handle, generation))


def call(op, **args):
    """One request to the core: op and its arguments -> the reply dict. A refusal raises CoreError."""
    while _RELEASED:
        handle, generation = _RELEASED.pop()
        if _CORE and generation == GENERATION[0]:
            _request("anon_free", id=handle)
    return _request(op, **args)


def _request(op, **args):
    if not _CORE:
        _CORE.append(_load())
    core = _CORE[0]
    store, memory, alloc, free, run, buf, cap = core
    data = _encode(dict(args, op=op))
    try:
        if len(data) > cap:         # one request buffer, kept and grown: a call into the module is the expensive part
            if cap:
                free(store, buf, cap)
            core[6] = 0
            cap = max(len(data) * 2, 1 << 16)
            buf = core[5] = alloc(store, cap)
            core[6] = cap
        memory.write(store, data, buf)
        packed = run(store, buf, len(data))         # the reply stays in the module until the next request
        rptr, rlen = (packed >> 32) & 0xFFFFFFFF, packed & 0xFFFFFFFF
        out = bytes(memory.read(store, rptr, rptr + rlen))
    except Exception as e:  # noqa: BLE001 - a trap leaves the instance unusable: the next call loads a fresh one
        _CORE.clear()
        raise CoreError(f"masking core stopped ({type(e).__name__})") from None
    reply = json.loads(out)
    if isinstance(reply, dict) and reply.get("error") is not None:
        if reply.get("reset"):      # the core dropped its engine state (regex step budget): start from a fresh instance,
            _CORE.clear()           # so that the configuration is sent again and older handles are void
        raise CoreError(str(reply["error"]))
    return reply


def unit(f, *a):
    """One pure engine function by its name -> its result."""
    return call("unit", f=f, a=list(a))["r"]


# ---------------------------------------------------------------- language packs as data for the core
# The packs are authored in wa2md_lang/ (one source). The core reads them as plain JSON: core/data/packs.json for the
# shipped packs and pack sets (written by core/tools/export_data.py, embedded in the module) and the same shape at run
# time for a pack object pinned with wa2md.use_pack(). The callables of a pack (phone_national, phone_mobile, phone_rest) are
# evaluated here with the engine's building blocks, which the core hands out, so the core receives regex text only.
def _plain(v):
    if isinstance(v, (frozenset, set)):
        return sorted(v)
    if isinstance(v, (list, tuple)):
        return [_plain(x) for x in v]
    if isinstance(v, dict) or hasattr(v, "items"):
        return {k: _plain(x) for k, x in v.items()}
    return v


def phone_blocks(pack):
    glued = "".join(f"|(?<={''.join(f'[{c.upper()}{c}]' for c in w)})" for w in pack.phone_glued_words)
    b = unit("_blocks")
    return types.SimpleNamespace(dl=lambda *ds: unit("_dl", *ds), DG=b["DG"], DG0=b["DG0"], GS=b["GS"], GS0=b["GS0"],
                                 GS_T=b["GS_T"], SEP=b["SEP"], DATE_AHEAD=b["DATE_AHEAD"], GLUED=glued,
                                 after=lambda words, links: unit("_after_words", list(words), list(links)))


def pack_json(pack):
    out = {}
    b = phone_blocks(pack)
    for f in dataclasses.fields(pack):
        v = getattr(pack, f.name)
        if f.name == "labels":
            out["labels"] = {g.name: _plain(getattr(v, g.name)) for g in dataclasses.fields(v)}
        elif f.name in ("phone_national", "phone_mobile", "phone_rest"):
            out[f.name] = list(v(b))
        else:
            out[f.name] = _plain(v)
    return out


def all_packs():
    """{'packs': {code: pack}, 'sets': {'<codes joined by +>@<label language>': merged pack}, 'order': [...]}"""
    L = wa2md_lang
    sets = {}
    for n in range(1, len(L.PACKS) + 1):
        for codes in itertools.combinations(L.PACKS, n):
            for lang in L.PACKS:
                sets["+".join(codes) + "@" + lang] = pack_json(L.merge(codes, labels=lang))
    return {"order": list(L.PACKS), "default": L.DEFAULT_PACK, "never": L.NEVER,
            "packs": {c: pack_json(L.load_pack(c)) for c in L.PACKS}, "sets": sets}
