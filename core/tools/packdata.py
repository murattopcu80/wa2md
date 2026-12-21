"""Language packs as plain JSON for the Rust core (one source: wa2md_lang/; this file only serialises).

The two callables of a pack (phone_national, phone_mobile) are evaluated here with the engine's building blocks, so the
core receives regex source text only. Sets become sorted lists, tuples become lists, sequences keep their order.
"""
import dataclasses
import types


def _plain(v):
    if isinstance(v, (frozenset, set)):
        return sorted(v)
    if isinstance(v, (list, tuple)):
        return [_plain(x) for x in v]
    if isinstance(v, dict) or hasattr(v, "items"):
        return {k: _plain(x) for k, x in v.items()}
    return v


def phone_blocks(wa2md, pack):
    glued = "".join(f"|(?<={''.join(f'[{c.upper()}{c}]' for c in w)})" for w in pack.phone_glued_words)
    return types.SimpleNamespace(dl=wa2md._dl, DG=wa2md._DG, DG0=wa2md._DG0, GS=wa2md._GS, GS0=wa2md._GS0,
                                 GS_T=wa2md._GS_T, SEP=wa2md._SEP, DATE_AHEAD=wa2md._DATE_AHEAD, GLUED=glued,
                                 after=wa2md._after_words)


def pack_json(wa2md, pack):
    out = {}
    b = phone_blocks(wa2md, pack)
    for f in dataclasses.fields(pack):
        v = getattr(pack, f.name)
        if f.name == "labels":
            out["labels"] = {g.name: _plain(getattr(v, g.name)) for g in dataclasses.fields(v)}
        elif f.name in ("phone_national", "phone_mobile"):
            out[f.name] = list(v(b))
        else:
            out[f.name] = _plain(v)
    return out


def all_packs(wa2md):
    """{'packs': {code: pack}, 'sets': {'<codes joined by +>@<label language>': merged pack}, 'order': [...]}"""
    L = wa2md.wa2md_lang
    sets = {}
    combos = [c for n in range(1, len(L.PACKS) + 1) for c in __import__("itertools").combinations(L.PACKS, n)]
    for codes in combos:
        for lang in L.PACKS:
            sets["+".join(codes) + "@" + lang] = pack_json(wa2md, L.merge(codes, labels=lang))
    return {"order": list(L.PACKS), "default": L.DEFAULT_PACK, "never": L.NEVER,
            "packs": {c: pack_json(wa2md, L.load_pack(c)) for c in L.PACKS}, "sets": sets}
