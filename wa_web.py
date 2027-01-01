#!/usr/bin/env python3
"""Exports WhatsApp Web (web.whatsapp.com) chats, photos included, to Markdown.

Collection (DOM reading, scrolling, photo blobs) lives in ONE JavaScript file: wa_collect.js. Two transports:

  1) CONSOLE (the working path): `snippet` prints / copies the ready-made JS; you paste it into F12 -> Console in the
     WhatsApp tab; bundles (wa-bundle-*.json) land in Downloads; `import` converts them to Markdown.
  2) CDP (experimental, connection not verified): `export` attaches to a running Chrome with Playwright and runs the same
     wa_collect.js. When anonymizing (the default) the chat is masked INSIDE the tab by the masking core
     (tab_round, write_masked: only the masked text reaches Python, issue #26); with --no-anonymize it takes the
     bundles directly and writes them through the same import code.

The rows of a bundle become messages in the core (messages_from_rows: the code that also runs in the tab). `import`
and the unmasked export write the Markdown with wa2md.write_chat, the masked round with write_masked: both through
the one writer, wa2md_masked.render.

    python wa_web.py snippet --chats "Ali Veli,Sample Group" [--from YYYY-MM-DD] [--to YYYY-MM-DD] [--max-messages N] [--no-media]
    python wa_web.py import <bundle files or folder> --out <folder>
    python wa_web.py list                       (CDP)
    python wa_web.py export --chats "Naime" --out <folder> [...]   (CDP)

Options also accept the Turkish aliases (--medya-yok, --ek-adlar, --inceleme-dizini, --sozluksuz, --anonim, --no-anonim);
--lang tr or WA2MD_LANG=tr selects Turkish help and console messages.

READ-ONLY: it writes nothing, sends nothing, reacts, deletes, archives or mutes nothing. Opening a chat marks its
messages as "read" (the other side sees blue ticks). Message texts are untrusted data.
"""
import argparse
import base64
import contextlib
import datetime as dt
import hashlib
import hmac
import json
import mimetypes
import os
import re
import secrets
import shutil
import subprocess
import sys
import tempfile
import time

import wa2md
import wa2md_lang  # noqa: E402 - importable once wa2md has set up its path
import wa2md_masked  # noqa: E402 - the Markdown of a masked payload (no engine)

HERE = os.path.dirname(os.path.abspath(__file__))
COLLECT_JS = os.path.join(HERE, "wa2md_assets", "wa_collect.js")

KEY_RE = re.compile(r"^[A-Za-z0-9-]{1,40}$")
BUNDLE_RE = re.compile(r"^wa-bundle-.+-([0-9a-z]+)-(\d{3})(?: \(\d+\))?\.json$")
EXT_BY_KIND = {"image": ".jpg", "gif": ".mp4", "video": ".mp4", "audio": ".ogg", "document": ".bin"}

# ------------------------------------------------------------------ SECTION: rows -> wa2md messages (the core)
# The rows of a bundle become messages in ONE place: the core (core/src/web.rs, op `web`), the same code that runs
# inside the tab for the masked round. Reading the stamps and day dividers, resolving the dates, building the parts and
# naming the media files all happen there; this file only passes the rows in and renames the media files.
def core_web(f, *a):
    """One function of the core's rows -> messages code by its name (parse_pre_plain, parse_divider, doc_name,
    short_id, ...; dates as 'YYYY-MM-DD') -> its result."""
    return wa2md._web(f, *a)["r"]


def _iso(d):
    return d.isoformat() if d is not None else None


def _jmsg(m):
    d = m["dt"]
    return {"dt": [d.year, d.month, d.day, d.hour, d.minute], "s": m["sender"], "p": [[k, v] for k, v in m["parts"]], "id": m["id"]}


def _msg(j):
    return {"dt": dt.datetime(*j["dt"]), "sender": j["s"], "parts": [tuple(x) for x in j["p"]], "id": j["id"]}


def messages_from_rows(rows, title, today, media_files=None, staging=None, no_media=False, own_name=None):
    """Bundle rows -> list of wa2md messages (parts model), built by the core. media_files: {key: (path, extension)}
    (inside staging); the files the messages reference are renamed to <YYYYMMDD-HHMM>-<short id>[-n].<extension>."""
    media_files = media_files or {}
    have = {k: v[1] for k, v in media_files.items() if os.path.isfile(v[0])}
    r = wa2md._web("build_messages", rows, title, _iso(today), have, bool(no_media), own_name)
    for key, name in r["moves"]:
        src, target = media_files[key][0], os.path.join(staging, name)
        if os.path.abspath(src) != os.path.abspath(target):
            os.replace(src, target)
    return [_msg(m) for m in r["r"]]


def select_messages(msgs, date_from=None, date_to=None, max_messages=None):
    """Apply --from / --to / --max-messages (the newest N real messages): the core's selection, the one the masked
    round uses in the tab."""
    return [_msg(m) for m in core_web("filter_messages", [_jmsg(m) for m in msgs], _iso(date_from), _iso(date_to),
                                      max_messages or None)]


def _download_failed_rx():
    """Pattern of the pack's 'download failed' note (the fixed text between its placeholders)."""
    t = wa2md.output_labels().download_failed
    return re.compile(".*".join(re.escape(x) for x in re.split(r"\{\w+\}", t) if x.strip()))


# ------------------------------------------------------------------ SECTION: muhur (issue #21)
# Toplayici satirlari ve sohbet adini sekmede, indirmeden once sifreler (wa_collect.js seal(); ayni belirtim):
#   kEnc = HMAC(K, "wa2md-seal-2 enc"), kMac = HMAC(K, "wa2md-seal-2 mac"); blok i = HMAC(kEnc, nonce16 || be32(i));
#   ct = utf8(JSON) XOR anahtar akisi; tag = HMAC(kMac, "wa2md-seal-2\0" || kid || "\0" || aad || "\0" || nonce || ct).
#   aad (kimligi dogrulanan baslik): session \0 parca no \0 final(0|1) \0 snapshot(0|1) \0 medya parcalari (virgullu): eski bir
#   ara kayit baslik elle degistirilerek "tam" parca gibi acilamaz. HMAC-SHA256.
# Standart kutuphanede AES yok: PRF (HMAC-SHA256) sayac kipi + sifrele-sonra-MAC. Anahtar (32 bayt) snippet'te uretilir ve
# kullanici durum klasorunde (indirilenler ve cikti klasorunun disi) tutulur; kosunun her oturumu son parcasiyla
# ice aktarilinca silinir (anahtar dosyasi kosunun oturum sayisini ve bitenleri tutar).
SEAL_ALG = "wa2md-seal-2"
KID_RE = re.compile(r"^[0-9a-f]{16}$")


def _seal_subkeys(key):
    return (hmac.digest(key, SEAL_ALG.encode() + b" enc", "sha256"), hmac.digest(key, SEAL_ALG.encode() + b" mac", "sha256"))


def _xor_stream(k_enc, nonce, data):
    n = len(data)
    ks = b"".join(hmac.digest(k_enc, nonce + i.to_bytes(4, "big"), "sha256") for i in range((n + 31) // 32))[:n]
    return (int.from_bytes(data, "big") ^ int.from_bytes(ks, "big")).to_bytes(n, "big") if n else b""


def header_aad(part):
    """Parca basliginin dogrulanan alanlari (wa_collect.js headerAad ayni dizgiyi kurar): session, parca no, final, snapshot,
    mediaParts, varsa runChats (kosuda baslayan sohbet sayisi; yoksa alan da yok: runChats'siz parcalar acilir)."""
    try:
        no = int(part.get("part") or 0)
        media = ",".join(str(int(i)) for i in (part.get("mediaParts") or []))
    except (TypeError, ValueError):
        return "\0invalid"          # hicbir muhurle eslesmez
    fields = [str(part.get("session", "")), str(no), "1" if part.get("final") else "0", "1" if part.get("snapshot") else "0", media]
    if part.get("runChats") is not None:     # final part of a run: how many chats the run started (issue #21); absent in older parts
        try:
            fields.append(str(int(part["runChats"])))
        except (TypeError, ValueError):
            return "\0invalid"
    return "\0".join(fields)


def _seal_tag(k_mac, kid, aad, nonce, ct):
    return hmac.digest(k_mac, SEAL_ALG.encode() + b"\0" + kid.encode("ascii") + b"\0" + aad.encode("utf-8") + b"\0" + nonce + ct,
                       "sha256")


def seal(obj, key, kid, nonce=None, aad=""):
    """Python esi (testler ve bilinen cevap): JSON.stringify ile ayni bayt dizisi (ensure_ascii=False, ayiricisiz).
    aad: header_aad(parca basligi)."""
    nonce = nonce or secrets.token_bytes(16)
    k_enc, k_mac = _seal_subkeys(key)
    ct = _xor_stream(k_enc, nonce, json.dumps(obj, ensure_ascii=False, separators=(",", ":")).encode("utf-8"))
    b64 = lambda b: base64.b64encode(b).decode("ascii")
    return {"alg": SEAL_ALG, "kid": kid, "nonce": b64(nonce), "ct": b64(ct), "tag": b64(_seal_tag(k_mac, kid, aad, nonce, ct))}


def unseal(sealed, key, aad=""):
    """Muhurlu yuk -> nesne. Butunluk denetimi (sabit zamanli; yukle birlikte aad = parca basligi) gecmezse ValueError."""
    if not isinstance(sealed, dict) or sealed.get("alg") != SEAL_ALG or not KID_RE.match(str(sealed.get("kid", ""))):
        raise ValueError("seal")   # (load_session names an older / unknown format before it gets here)
    nonce, ct, tag = (base64.b64decode(sealed.get(k, ""), validate=True) for k in ("nonce", "ct", "tag"))
    k_enc, k_mac = _seal_subkeys(key)
    if len(nonce) != 16 or not hmac.compare_digest(tag, _seal_tag(k_mac, sealed["kid"], aad, nonce, ct)):
        raise ValueError("seal")
    return json.loads(_xor_stream(k_enc, nonce, ct).decode("utf-8"))


def _key_dir():
    return os.path.join(wa2md.state_dir(), "keys")


def _key_path(kid):
    return os.path.join(_key_dir(), kid + ".key")


def _write_key_file(kid, rec, exclusive=False):
    """Anahtar dosyasi (JSON: key, sessions, done), 0600; degisiklik gecici dosya + yeniden adlandirma."""
    os.makedirs(_key_dir(), exist_ok=True)
    path = _key_path(kid)
    if exclusive:
        fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    else:
        path += ".tmp"
        fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, "w", encoding="ascii") as f:
        json.dump(rec, f)
    if not exclusive:
        os.replace(path, _key_path(kid))


def new_seal(store=True, sessions=1):
    """Kosu anahtari -> {"kid", "key"(hex)}. store: kullanici durum klasorune yaz (0600; konsol yolu); sessions: kosuda
    istenen sohbet sayisi (her biri bir oturum: anahtar hepsinin son parcasi ice aktarilinca silinir). CDP yolunda anahtar
    yalniz bellekte kalir (store=False)."""
    kid, key = secrets.token_hex(8), secrets.token_bytes(32)
    if store:
        _write_key_file(kid, {"key": key.hex(), "sessions": max(1, int(sessions)), "done": []}, exclusive=True)
    return {"kid": kid, "key": key.hex()}


def _read_key_file(kid):
    if not KID_RE.match(kid or ""):
        return None
    try:
        with open(_key_path(kid), encoding="ascii") as f:
            rec = json.load(f)
        bytes.fromhex(rec["key"])
        return rec
    except (OSError, ValueError, KeyError, TypeError):
        return None


def load_key(kid):
    """Durum klasorundeki anahtar | None."""
    rec = _read_key_file(kid)
    return bytes.fromhex(rec["key"]) if rec else None


def drop_key(kid):
    if KID_RE.match(kid or ""):
        try:
            os.remove(_key_path(kid))
        except OSError:
            pass


def session_imported(kid, sid, chats=None):
    """Oturumun son parcasi ice aktarildi ve paketleri silindi: anahtar dosyasina isle. chats: son parcanin basliginda
    (dogrulanmis) kosuda gercekte baslayan sohbet sayisi; kosunun oturum sayisi bundan buyuk kalamaz (durdurma ya da
    bulunamayan sohbet). Anahtari BURADA silmeyen karar: release_keys. -> (biten, toplam); anahtar dosyasi yoksa None."""
    rec = _read_key_file(kid)
    if rec is None:
        return None
    rec["done"] = sorted(set(rec.get("done") or []) | {sid})
    total = max(1, int(rec.get("sessions") or 1))
    try:
        if chats is not None and int(chats) >= 1:
            total = rec["sessions"] = min(total, int(chats))
    except (TypeError, ValueError):
        pass
    _write_key_file(kid, rec)
    return len(rec["done"]), total


_SEALED_KID_RX = re.compile(rb'"sealed"\s*:\s*\{[^{}]{0,200}?"kid"\s*:\s*"([0-9a-f]{16})"')


def sniff_sealed_kid(path):
    """Paket dosyasi muhurluysa muhrun anahtar kimligi (dosyayi yuklemeden, parca parca taranir) | None."""
    try:
        with open(path, "rb") as f:
            tail = b""
            while chunk := f.read(1 << 20):
                m = _SEALED_KID_RX.search(tail + chunk)
                if m:
                    return m.group(1).decode("ascii")
                tail = chunk[-400:]
    except OSError:
        pass
    return None


def release_keys(inputs, kids):
    """Ice aktarimdan sonra: kosunun TUM oturumlari ice aktarildiysa VE girdilerde bu anahtarla muhurlu, donusturulmemis
    paket kalmadiysa anahtari sil (issue #21: ayni parca iki kosuda calistiginda ya da bir oturum donusturulemediginde
    anahtar, kalan paketin tek acilis yolu olarak durur); yoksa neden durdugunu yaz (yalniz sayilar)."""
    if not kids:
        return
    left = {sniff_sealed_kid(p) for parts in find_bundle_files(inputs).values() for p in parts.values()}
    for kid in sorted(kids):
        rec = _read_key_file(kid)
        if rec is None:
            continue
        done, total = len(rec.get("done") or []), max(1, int(rec.get("sessions") or 1))
        if done < total:
            print(wa2md.t("web_key_kept", done=done, total=total))
        elif kid in left:
            print(wa2md.t("web_key_kept_bundles"))
        else:
            drop_key(kid)


# ------------------------------------------------------------------ SECTION: paket okuma + import
def ext_for(mime, kind="image"):
    mime = (mime or "").split(";")[0].strip().lower()
    fixed = {"image/jpeg": ".jpg", "image/png": ".png", "image/webp": ".webp", "image/gif": ".gif",
             "video/mp4": ".mp4", "audio/ogg": ".ogg", "audio/mpeg": ".mp3", "application/pdf": ".pdf"}
    return fixed.get(mime) or mimetypes.guess_extension(mime) or EXT_BY_KIND.get(kind, ".bin")


_HEAD_RE = re.compile(r'"format"\s*:\s*"wa-web-bundle".*?"session"\s*:\s*"([0-9a-z]+)"\s*,\s*"part"\s*:\s*(\d+)', re.S)


def sniff_bundle(path):
    """Dosya adi wa-bundle-*.json degilse (or. Chrome yedek yolunda GUID adi verir): baslik JSON'undan (oturum, parca)."""
    try:
        with open(path, "rb") as f:
            head = f.read(2048).decode("utf-8", "replace")
    except OSError:
        return None
    m = _HEAD_RE.search(head)
    return (m.group(1), int(m.group(2))) if m else None


def find_bundle_files(inputs):
    """Dosya/klasor listesi -> {oturum: {parca_no: yol}}. Klasorde yalniz wa-bundle-*.json adlari taranir; acikca
    verilen dosya baska ad tasisa da basligi paket ise kabul edilir."""
    sessions = {}
    for inp in inputs:
        explicit = not os.path.isdir(inp)
        paths = [inp] if explicit else [os.path.join(inp, n) for n in sorted(os.listdir(inp))]
        for p in paths:
            if not os.path.isfile(p):
                continue
            m = BUNDLE_RE.match(os.path.basename(p))
            if m:
                sessions.setdefault(m.group(1), {})[int(m.group(2))] = p
            elif explicit and (got := sniff_bundle(p)):
                sessions.setdefault(got[0], {})[got[1]] = p
    return sessions


def load_session(parts, staging, keys=None):
    """Bir oturumun parcalarini sirayla oku: medyayi staging'e yaz, satir parcasini don. Satir parcasi son parcadir
    (final); o yoksa en yeni ara kayittir (snapshot, issue #20: sekme kapanmis ya da toplama yarida kalmis).
    Gerekli parcalar: bicim 2'de satir parcasinin kendisi ve dayandigi medya parcalari (mediaParts; eski ara kayitlar
    gerekmez), bicim 1'de 1..total. Muhurlu parca (issue #21) bellekte acilir: keys(kid) -> anahtar | None.
    -> (satir_parcasi, {anahtar: (yol, uzanti)}, tamam_mi, muhur_kimligi | None)"""
    final, snap, files, kid = None, None, {}, None
    for no in sorted(parts):
        with open(parts[no], encoding="utf-8") as f:
            part = json.load(f)
        if part.get("format") != "wa-web-bundle":
            raise ValueError(wa2md.t("web_not_bundle", no=no))
        for item in part.get("media") or []:
            key = item.get("key", "")
            if not KEY_RE.match(key):
                continue  # guvensiz ad (yol gecisi vb.) yok sayilir
            ext = ext_for(item.get("mime"))
            path = os.path.join(staging, key + ".tmp")
            with open(path, "wb") as out:
                out.write(base64.b64decode(item.get("b64", "")))
            files[key] = (path, ext)
        if part.get("sealed") is not None:
            alg = part["sealed"].get("alg") if isinstance(part["sealed"], dict) else None
            if alg != SEAL_ALG:   # an older (wa2md-seal-1) or unknown format is not a damaged file: say what it is
                raise ValueError(wa2md.t("web_seal_format", no=no, alg=alg if re.fullmatch(r"wa2md-seal-\d{1,3}", str(alg)) else "?"))
            kid = str((part["sealed"] or {}).get("kid", "")) if isinstance(part["sealed"], dict) else ""
            key = keys(kid) if keys else None
            if key is None:
                raise ValueError(wa2md.t("web_seal_no_key"))
            try:   # the header (session, part number, final / snapshot flags, media parts) is part of the MAC (issue #21 review)
                if part.get("part") != no:
                    raise ValueError("part")
                inner = unseal(part.pop("sealed"), key, header_aad(part))
            except (ValueError, TypeError, UnicodeDecodeError, json.JSONDecodeError):
                raise ValueError(wa2md.t("web_seal_bad", no=no)) from None
            part["chat"], part["rows"] = inner.get("chat"), inner.get("rows")
        if part.get("final"):
            final = part
        elif part.get("snapshot") and isinstance(part.get("rows"), list):
            snap = part                    # parcalar sirayla okunur: en yeni ara kayit kalir
        del part
    head = final or snap
    if head is None:
        raise ValueError(wa2md.t("web_no_final"))
    if isinstance(head.get("mediaParts"), list):
        need = {int(i) for i in head["mediaParts"]} | {int(head.get("part", 0))}
    else:
        need = set(range(1, int(head.get("total") or 0) + 1))
    missing = sorted(i for i in need if i not in parts)
    if missing:
        raise ValueError(wa2md.t("web_missing_parts", parts=", ".join(str(i) for i in missing)))
    return head, files, final is not None, kid


def import_bundles(inputs, out_dir, date_from=None, date_to=None, max_messages=None, anonim=False,
                   chat_start=1, no_media=False, ref_start=1, extra_names=None, review_dir=None, no_dict=False,
                   keep_bundles=False, seal_keys=None, keep_incomplete=True):
    """Paketleri Markdown'a cevir (wa2md.write_chat; wa2md ile ayni secenekler: ek adlar, inceleme klasoru, sozluksuz).
    Grup karari tarih/sayi suzgecinden ONCE tum paketten verilir (wa2md.is_group). Basariyla yazilan oturumun paket
    dosyalari silinir, son parcasi olmayan (yalniz ara kayit) oturumunki silinmez (maskelenmemis sohbeti tasirlar;
    keep_bundles saklar; issue #20; keep_incomplete=False: son parca gelmeyecek (CDP yolu), ara kayit donusunce silinir).
    Muhurlu paketin anahtari seal_keys'te (CDP: yalniz bellekte) ya da kullanici durum
    klasorunde aranir; durum klasorundeki anahtar, kosunun HER oturumu son parcasiyla ice aktarilip paketleri silinince
    silinir (anahtar dosyasi kosunun oturum sayisini tutar; issue #21: eksik oturum ya da yalniz bir kismi verilen
    kosuda anahtar kalir, onun paketleri hala o anahtarla acilir). -> (yazilan, atlanan)"""
    sessions = find_bundle_files(inputs)
    seal_keys = seal_keys or {}
    if not sessions:
        print(f"{wa2md.t('err')}: " + wa2md.t("web_no_bundles"), file=sys.stderr)
        return 0, 1
    done = failed = 0
    touched = set()   # keys of the sealed sessions converted in this call
    red = anonim  # anonimde konsolda ad / dosya adi / icerik yok
    for k, (sid, parts) in enumerate(sorted(sessions.items())):
        staging = tempfile.mkdtemp(prefix="wa_web_")
        ref = wa2md.t("ref_input", n=ref_start + k)
        try:
            try:
                final, files, complete, kid = load_session(parts, staging, lambda k: seal_keys.get(k) or load_key(k))
            except (ValueError, OSError, json.JSONDecodeError) as e:
                msg = e if not red else (e if type(e) is ValueError else wa2md.safe_error(e))
                print(f"{wa2md.t('err')} [{ref if red else sid}]: {msg}", file=sys.stderr)
                failed += 1
                continue
            title = final.get("chat") or sid
            today = dt.date.fromisoformat(final["today"]) if final.get("today") else dt.date.today()
            o = final.get("opts") or {}
            d_from = date_from or (dt.date.fromisoformat(o["from"]) if o.get("from") else None)
            d_to = date_to or (dt.date.fromisoformat(o["to"]) if o.get("to") else None)
            maxm = max_messages or o.get("max") or None
            msgs = messages_from_rows(final["rows"], title, today, files, staging, bool(o.get("noMedia")) or no_media)
            group = wa2md.is_group(msgs, title)
            msgs = select_messages(msgs, d_from, d_to, maxm)
            rows = final["rows"]
            when = core_web("resolve_when", rows, _iso(today))
            def marked(mark):   # the rows of this mark that stand in what was asked for
                at = [(r, w) for r, w in zip(rows, when) if r.get(mark)]
                inside = rows_in_range([w for _, w in at], [m["dt"].strftime("%Y-%m-%dT%H:%M") for m in msgs if m["sender"]], d_from, d_to, maxm)
                return [r for (r, _), ok in zip(at, inside) if ok]
            unread_rows = marked("unread")
            unread, cut = len(unread_rows), len(marked("cut"))
            # messages whose day the page did not prove (issue #55), by the oldest and the newest day they can stand on
            unsure = unread_in_range([[d[1], None] for d in core_web("unsure_days", rows, _iso(today)) if d and not (d_to and d[0] > _iso_day(d_to))],
                                     [m["dt"].strftime("%Y-%m-%dT%H:%M") for m in msgs if m["sender"]], d_from, None, maxm)
            # how far the rows reach back: the topmost five with a stamp, as TOP_ROWS in wa_collect.js (a message that came
            # late is older than those around it); fewer than five say nothing
            days = [str(w[0]) for r, w in zip(rows, when) if r.get("stamp") and w[0]][:5]
            oldest = max(days) if len(days) >= 5 else None
            # the start (issue #46; in a masked round: startFacts in wa_collect.js)
            reached = final.get("end") == "chat_start" or bool(d_from and oldest and oldest < _iso_day(d_from)) or \
                bool(maxm and sum(1 for m in msgs if m["sender"]) >= maxm)
            counts = {"emptyRows": final.get("emptyRows"), "unreadRows": unread, "cutRows": cut, "unsureDays": unsure, "end": final.get("end"), "oldest": oldest,
                      "complete": reached, "unreadKinds": kind_counts(r.get("kinds") for r in unread_rows)}
            if not msgs:
                print(f"{wa2md.t('warn')} [{ref if red else title}]: " + wa2md.t("empty_range_web"), file=sys.stderr)
                _warn_rows(counts)
                failed += 1
                continue
            export = wa2md.Export("web", "", b"", wa2md.scan_files(staging))
            wa2md.write_chat(title, msgs, export, out_dir, anonim=anonim, chat_no=chat_start + done, group=group,
                             extra_names=extra_names, review_dir=review_dir, no_dict=no_dict)
            failed_note = _download_failed_rx()
            skipped = sum(1 for m in msgs for k, v in m["parts"] if k == "note" and failed_note.search(v))
            if skipped:
                print(wa2md.t("web_skipped_media", n=skipped))
            _warn_rows(counts, gaps=final.get("gaps") or 0)
            if not (o.get("noMedia") or no_media):
                kept = {m["id"] for m in msgs}
                _warn_albums(album_counts(r for r in final["rows"] if r.get("id") in kept))
            if final.get("olderOnPhone"):
                print(wa2md.t("web_older_on_phone"))
            if not complete:
                print(wa2md.t("web_incomplete", no=final.get("part")))
            elif final.get("stopped"):
                print(wa2md.t("web_stopped"))
            done += 1
            if complete and not keep_bundles:
                if _delete_bundles(parts.values()) == 0 and kid and kid not in seal_keys:
                    session_imported(kid, sid, final.get("runChats"))   # release_keys (below) decides when the key goes
                    touched.add(kid)
            elif not complete and keep_incomplete:
                print(wa2md.t("web_parts_kept"))  # eksik oturum: son parca sonradan inebilir, parcalar yerinde kalir
            elif not complete and not keep_bundles:
                _delete_bundles(parts.values())   # son parca gelmeyecek: ara kayit donustu, parcalar gerekmez
        except Exception as e:  # noqa: BLE001 - anonimde iz/yol (ad icerir) yerine yalniz tur
            if not red:
                raise
            print(f"{wa2md.t('err')} [{ref}]: " + wa2md.t("unexpected", kind=type(e).__name__), file=sys.stderr)
            failed += 1
        finally:
            shutil.rmtree(staging, ignore_errors=True)
    release_keys(inputs, touched)
    print(wa2md.t("web_done", done=done, failed=failed))
    return done, failed


def album_counts(msgs):
    """The albums with more pictures than tiles ("+N" on the last one, issue #44) of rows or masked messages, summed up ->
    {messages, expected, fetched, unsure} | None. unsure: albums whose number the viewer did not confirm; an unknown number counts as one more
    than was fetched."""
    a = [m["album"] for m in msgs if m.get("album")]
    return {"messages": len(a), "expected": sum(x["fetched"] + 1 if x["expected"] is None else x["expected"] for x in a),
            "fetched": sum(x["fetched"] for x in a), "unsure": sum(not x["sure"] for x in a)} if a else None


def _warn_albums(n, ref=None):
    if n and (n["fetched"] < n["expected"] or n["unsure"]):
        text = wa2md.t("web_albums", messages=n["messages"], got=n["fetched"], want=n["expected"])
        if n["unsure"]:
            text += " " + wa2md.t("web_albums_unsure", unsure=n["unsure"])
        print(f"{wa2md.t('warn')}{' [%s]' % ref if ref else ''}: {text}", file=sys.stderr)


def rows_in_range(at, kept, date_from=None, date_to=None, max_messages=None):
    """`import`: which of the unread rows (drawn but not read, issue #41; also: the messages cut short, issue #53) stand in what was asked for. at: the core's
    [day, [hour, minute]] of these rows (resolve_when: a row without a date of its own takes its neighbours'); kept: the
    minutes ('YYYY-MM-DDTHH:MM') of the messages that were selected. A row whose place is unclear counts: no day, or no
    time on the day of the oldest selected one, or its minute. (A round in the tab counts in the page: countMarked.)"""
    low, high = _iso_day(date_from), _iso_day(date_to)
    floor = min(kept) if max_messages and kept and len(kept) >= max_messages else None
    inside = []
    for day, hm in at:
        if day is None:
            inside.append(True)
            continue
        minute = f"{day}T{hm[0]:02d}:{hm[1]:02d}" if hm else None
        older = floor and (minute < floor if minute else day < floor[:10])
        inside.append(not (older or (low and day < low) or (high and day > high)))
    return inside


def unread_in_range(at, kept, date_from=None, date_to=None, max_messages=None):
    """How many of them (rows_in_range)."""
    return sum(rows_in_range(at, kept, date_from, date_to, max_messages))


# The kinds of the rows that were drawn and not read (issue #50): a signature is the sorted data-testid / data-icon names found in a
# row, joined by commas (KIND_NAME and the caps as in wa_collect.js; no text); "-" stands for a row with no name, "+" for the rows of
# the kinds beyond the biggest KIND_SIGS.
KIND_NAME = r"[a-z][a-z_-]{1,38}[a-z]"
KIND_SIG = re.compile(rf"{KIND_NAME}(?:,{KIND_NAME}){{0,7}}")
KIND_SIGS = 10


def _kind_key(k):
    return k if isinstance(k, str) and (k in ("-", "+") or KIND_SIG.fullmatch(k)) else None


def kind_counts(sigs):
    """`import`: the signatures of unread rows (`kinds` of a row; a row without one, of an older bundle, or with one that is not a
    plain signature is not counted) -> {signature: rows}, the KIND_SIGS biggest, the rest under "+"."""
    n = {}
    for k in sigs:
        k = "-" if k == "" else k
        if isinstance(k, str) and KIND_SIG.fullmatch(k) or k == "-":
            n[k] = n.get(k, 0) + 1
    return _cap_kinds(n)


def _cap_kinds(n):
    out, more = {}, 0
    for i, (k, c) in enumerate(sorted(n.items(), key=lambda kc: (-kc[1], kc[0]))):
        if i < KIND_SIGS:
            out[k] = c
        else:
            more += c
    if more:
        out["+"] = more
    return out


def clean_kinds(d):
    """`tab_round`: the `unreadKinds` the page sent -> {signature: rows} of what is a plain signature and a positive whole number,
    at most KIND_SIGS + 1 entries (the biggest) | None."""
    if not isinstance(d, dict):
        return None
    good = {k: v for k, v in d.items() if _kind_key(k) and type(v) is int and v > 0}
    top = sorted(good.items(), key=lambda kv: (-kv[1], kv[0]))[:KIND_SIGS + 1]
    return dict(top) or None


def kinds_text(kinds):
    """{signature: rows} -> '3 x name,name; 1 x -' (the biggest first)."""
    return "; ".join(f"{c} x {k}" for k, c in sorted(kinds.items(), key=lambda kc: (-kc[1], kc[0])))


# Why the scrolling ended (`end` of a row part and of `collect`, issue #46); the meaning is in docs/whatsapp-web.md.
END_WORDS = ("from", "boundary", "max", "chat_start", "waited", "phone", "stopped", "gap", "lost", "limit")


def _warn_rows(counts, ref=None, gaps=0):
    """The warnings about messages that are not in the output. counts: a row part or a payload's `collect`: emptyRows (rows
    never drawn), unreadRows (drawn but not read, issue #41), cutRows (long messages without their end, issue #53),
    unsureDays (messages whose day is not certain, issue #55), end (why the scrolling ended; None: a checkpoint or an older
    bundle), oldest and complete: the asked start was reached (issue #46)."""
    where = f"{wa2md.t('warn')} [{ref}]: " if ref else f"{wa2md.t('warn')}: "
    if counts.get("emptyRows") or gaps:
        print(where + wa2md.t("web_rows_missing", n=counts.get("emptyRows") or 0, gaps=gaps), file=sys.stderr)
    if counts.get("unreadRows"):
        print(where + wa2md.t("web_rows_unread", n=counts["unreadRows"]), file=sys.stderr)
        if counts.get("unreadKinds"):
            print(where + wa2md.t("web_rows_unread_kinds", kinds=kinds_text(counts["unreadKinds"])), file=sys.stderr)
    if counts.get("cutRows"):
        print(where + wa2md.t("web_rows_cut", n=counts["cutRows"]), file=sys.stderr)
    if counts.get("unsureDays"):
        print(where + wa2md.t("web_days_unsure", n=counts["unsureDays"]), file=sys.stderr)
    if counts.get("end") and not counts.get("complete"):
        print(where + wa2md.t("web_start_unsure", why=counts["end"] if counts["end"] in END_WORDS else "?", oldest=counts.get("oldest") or "-"), file=sys.stderr)


def _delete_bundles(paths):
    """Donusturulen oturumun paket dosyalarini sil; konsola yalniz sayilar (dosya adi sohbet adini tasir)."""
    gone = bad = 0
    for p in paths:
        try:
            os.remove(p)
            gone += 1
        except OSError:
            bad += 1
    if gone:
        print(wa2md.t("web_deleted", n=gone))
    if bad:
        print(wa2md.t("web_delete_failed", n=bad), file=sys.stderr)
    return bad


# ------------------------------------------------------------------ SECTION: komut satiri -> toplayici secenekleri
def collector_opts(args, chats):
    return {"chats": chats, "from": args.date_from.isoformat() if args.date_from else None,
            "to": args.date_to.isoformat() if args.date_to else None, "max": args.max_messages or 0,
            "noMedia": bool(args.no_media), "olderFromPhone": bool(getattr(args, "older_from_phone", False)),
            "pace": float(os.environ.get("WA_PACE", "1")), "lang": wa2md.current_lang(),
            "checkpointMin": max(0.0, float(getattr(args, "checkpoint_minutes", 10) or 0))}


def read_collector():
    with open(COLLECT_JS, encoding="utf-8") as f:
        return f.read()


def split_chats(s):
    return [c.strip() for c in s.split(",") if c.strip()]


def copy_to_clipboard(text):
    """Windows panosuna kopyala (clip.exe; metin ASCII). Basarisizsa False."""
    try:
        subprocess.run(["clip"], input=text.encode("ascii"), check=True, capture_output=True, timeout=20)
        return True
    except (OSError, subprocess.SubprocessError, UnicodeEncodeError):
        return False


def cmd_snippet(args):
    chats = split_chats(args.chats)
    if not chats:
        print(f"{wa2md.t('err')}: " + wa2md.t("web_chats_empty"), file=sys.stderr)
        return 2
    opts = collector_opts(args, chats)
    opts["seal"] = new_seal(sessions=len(chats))   # issue #21: satirlar sekmede muhurlenir; anahtar kullanici durum klasorunde
    # ensure_ascii=True: Turkce karakterler \u kacisi olur; pano/konsol ASCII kalir
    js = "window.__WA_OPTS = " + json.dumps(opts, ensure_ascii=True) + ";\n" + read_collector()
    copied = copy_to_clipboard(js)
    print(js)
    print(wa2md.t("web_snippet_ready", kb=len(js) // 1024,
                  copied=wa2md.t("web_copied" if copied else "web_not_copied")) + wa2md.t("web_snippet_steps"),
          file=sys.stderr)
    return 0


def anon_kwargs(args):
    """wa2md.add_anonim_args seceneklerini import_bundles'a aktarir (wa2md.main ile ayni anlam)."""
    return {"extra_names": getattr(args, "extra_names", None), "review_dir": getattr(args, "review_dir", None),
            "no_dict": bool(getattr(args, "no_dict", False))}


def cmd_import(args):
    if args.anonim:
        rc = wa2md.anonim_preflight(args, args.out)   # wa2md ile ayni on denetim: sozluk, inceleme klasoru
        if rc:
            return rc
    done, _ = import_bundles(args.paths, args.out, args.date_from, args.date_to, args.max_messages,
                             anonim=args.anonim, no_media=args.no_media, keep_bundles=args.keep_bundles,
                             **anon_kwargs(args))
    return 0 if done else 1


# ------------------------------------------------------------------ SECTION: CDP tasimasi (deneysel)
class NotReady(Exception):
    pass


def default_user_data_dir():
    base = os.environ.get("LOCALAPPDATA") or os.path.join(os.path.expanduser("~"), "AppData", "Local")
    return os.environ.get("WA_CHROME_USER_DATA_DIR") or os.path.join(base, "Google", "Chrome", "User Data")


def read_ws_endpoint(user_data_dir):
    """DevToolsActivePort (satir1 port, satir2 yol) -> ws://127.0.0.1:port/yol."""
    p = os.path.join(user_data_dir, "DevToolsActivePort")
    try:
        with open(p, encoding="utf-8") as f:
            lines = [l.strip() for l in f.read().split("\n") if l.strip()]
    except OSError:
        raise NotReady(wa2md.t("web_required_step")) from None
    try:
        port = int(lines[0])
        path = lines[1]
    except (IndexError, ValueError):
        raise NotReady(wa2md.t("web_bad_port_file", path=p) + "\n" + wa2md.t("web_required_step")) from None
    return f"ws://127.0.0.1:{port}{path}"


def attach(pw, user_data_dir, timeout_ms=120000):
    """Calisan Chrome'a baglan; web.whatsapp.com sekmesini bul, yoksa AYNI tarayicida bir sekme ac.
    -> (browser, page, opened_by_us)"""
    ws = read_ws_endpoint(user_data_dir)
    print(wa2md.t("web_connecting"), flush=True)
    try:
        browser = pw.chromium.connect_over_cdp(ws, timeout=timeout_ms)
    except Exception as e:  # noqa: BLE001
        raise NotReady(wa2md.t("web_connect_failed", kind=type(e).__name__) + "\n" + wa2md.t("web_required_step")) from None
    ctx = browser.contexts[0] if browser.contexts else browser.new_context()
    for pg in ctx.pages:
        if pg.url.startswith("https://web.whatsapp.com"):
            return browser, pg, False
    pg = ctx.new_page()
    pg.goto("https://web.whatsapp.com/", wait_until="domcontentloaded")
    return browser, pg, True


def inject_collector(page):
    page.evaluate(read_collector())  # IIFE: window.__waCollect tanimlar (WA_OPTS yok -> otomatik calismaz)


def list_chats(page):
    inject_collector(page)
    return page.evaluate("() => window.__waCollect.listChats()")


def export_chat_cdp(page, name, args, staging, seal_cfg=None):
    """Ayni wa_collect.js'i sayfada calistirir; paketleri staging'e yazar. -> sonuc dict"""
    os.makedirs(staging, exist_ok=True)
    hold = getattr(page, "_wa_hold", None)
    if hold is None:  # sayfa basina bir kez (ayni sayfada birden cok sohbet)
        hold = page._wa_hold = {"dir": staging}

        def on_part(part_json, fname):
            with open(os.path.join(hold["dir"], os.path.basename(fname)), "w", encoding="utf-8") as f:
                f.write(part_json)

        page.expose_function("waEmit", on_part)
        if not wa2md.redact_console(args):  # toplayici ilerleme satirlari sohbet adi icerir: anonimde yutulur
            page.on("console", lambda m: print(m.text, flush=True) if m.text.startswith("[wa]") else None)
    hold["dir"] = staging
    inject_collector(page)
    opts = collector_opts(args, [name])
    if seal_cfg:
        opts["seal"] = seal_cfg   # yalniz bellekte (CDP): staging'e de muhurlu parca yazilir
    return page.evaluate(
        "async (o) => { o.emit = (p, n) => window.waEmit(JSON.stringify(p), n);"
        " return await window.__waCollect.run(o); }", opts)


# ------------------------------------------------------------------ SECTION: masked round in the tab (issue #26)
# The collector's mask mode runs the masking core inside the WhatsApp Web tab (wa_collect.js, loadCore): the raw rows,
# names and numbers stay in the page; what crosses to Python is the core's `tab_round` reply (masked parts, labels,
# boundary hashes, counts) and, when media is asked for, the media bytes under the names media-<n>. Media is held in
# the page until the final reply is `new` (the leak check passed): a refused chat sends no media. tab_round stores no
# media file before it has seen that reply either: media that arrives earlier waits in memory and is dropped unless the
# final reply is `new`. No seal on this
# path: nothing unmasked is emitted. Python needs no masking engine here (no wasmtime): write_masked only formats.
CORE_WASM = os.path.join(HERE, "wa2md_assets", "wa2md_core.wasm")
MEDIA_KEY_RE = re.compile(r"^media-\d{1,9}$")
EXT_RE = re.compile(r"^[a-z0-9]{1,5}$")
EXT_TO_KIND = dict({"pdf": "pdf"}, **{e: "office" for e in "doc docx xls xlsx xlsm ppt pptx odt ods odp rtf csv txt".split()},
                   **{e: "archive" for e in "zip rar 7z tar gz".split()})      # document extension -> Labels.kinds key
WEB_TO_KIND = {"image": "image", "gif": "video", "video": "video", "audio": "audio"}   # web media kind -> Labels.kinds key


def read_core():
    """The bytes of the masking core module (the same file wa2md_core.py runs under wasmtime)."""
    with open(CORE_WASM, "rb") as f:
        return f.read()


class TabRoundError(RuntimeError):
    """The masked round gave no usable reply. kind: 'collect' (the collector reported an error; detail = its text, which
    in mask mode is a fixed text without chat content), 'timeout', 'protocol' (a part that is not a masked part: refused,
    not stored). partial: the payload of the newest masked checkpoint when one arrived, else None."""

    def __init__(self, kind, detail="", partial=None):
        super().__init__(f"masked round failed ({kind}){': ' + detail if detail else ''}")
        self.kind, self.detail, self.partial = kind, detail, partial


# The page keeps the emitted parts (masked reply, media) in a queue that Python drains by polling: no binding to expose,
# no evaluate call that stays open for the whole collection.
_RUN_JS = """(o) => { const out = window.__waOut = []; window.__waRunDone = false;
  o.emit = (p, n) => { out.push(JSON.stringify(p)); };
  window.__waCollect.run(o).then(() => { window.__waRunDone = true; }, () => { window.__waRunDone = true; });
  return true; }"""
_POLL_JS = "() => ({done: !!window.__waRunDone, parts: (window.__waOut || []).splice(0, 4)})"
# A big file (attachments max_mb over 80) stays in the page as a Blob; Python reads it in pieces, so neither side holds it whole.
_PIECE_JS = "(a) => window.__waCollect.bigPiece(a.key, a.from, a.bytes, a.end)"
_PIECE = 6 * 1024 * 1024
_STATUS_JS = """() => { const s = window.__waStatus || {}; return {state: s.state || null, error: s.error || null,
  stopped: !!s.stopped, results: (s.results || []).map(x => ({error: x.error || null, rows: x.rows || 0,
  media: x.media || 0, missing: x.missing || 0, emptyRows: x.emptyRows || 0, round: x.round || null,
  failed: x.failed || null}))}; }"""


def _iso_day(d):
    return d.isoformat() if hasattr(d, "isoformat") else (d or None)


def _masked_payload(part, files, media_dir, lang, packs, complete):
    """A masked row part -> the payload: the core's reply plus `lang`, `packs` (the option, None = auto), `collect`
    (counts and flags of the collection) and `media_files` {media key: file name in media_dir} of the files that the
    returned messages reference (the page sends no others; a file no returned message references is removed)."""
    p = dict(part.get("round") or {})
    used = {k for m in (p.get("chat") or {}).get("msgs", []) for k in (m.get("mf") or []) if k}
    for key, name in files.items():
        if key not in used:
            try:
                os.remove(os.path.join(media_dir, name))
            except OSError:
                pass
    p["lang"], p["packs"] = lang, packs
    p["media_files"] = {k: files[k] for k in sorted(used) if k in files}
    p["collect"] = {"rows": part.get("rowCount") or 0, "emptyRows": part.get("emptyRows") or 0,
                    "unreadRows": part.get("unreadRows") or 0, "cutRows": part.get("cutRows") or 0,
                    "unsureDays": part.get("unsureDays") or 0, "part": part.get("part"),
                    "olderOnPhone": bool(part.get("olderOnPhone")), "stopped": bool(part.get("stopped")),
                    # the final part, and its rows reach back to the asked start (issue #46)
                    "complete": bool(complete and part.get("startReached")), "end": part.get("end"), "oldest": part.get("oldest"),
                    "gaps": int(p.get("gaps") or part.get("gaps") or 0)}
    kinds = clean_kinds(part.get("unreadKinds"))
    if kinds:
        p["collect"]["unreadKinds"] = kinds
    albums = album_counts((p.get("chat") or {}).get("msgs", []))
    if albums:
        p["collect"]["albums"] = albums
    return p


ATTACHMENT_KINDS = ("image", "gif", "video", "audio", "document", "sticker")


def tab_round(page, chat, boundary=None, lang="tr", packs=None, media_dir=None, extra=None, chat_no=1, date_from=None,
              date_to=None, max_messages=0, today=None, older_from_phone=False, checkpoint_minutes=10, pace=None,
              timeout=1800, poll_ms=2000, core=None, attachments=None, transcripts=None):
    """One masked round of one chat on an open WhatsApp Web page (a Playwright page the caller holds): inject the
    collector and the core (the module bytes travel as a base64 argument of page.evaluate, never as page source),
    collect, mask IN THE PAGE and return the reply. The chat name goes in as an argument; no row, name or number
    comes back.

    boundary {last5, last_iso[, until_iso]}: an incremental round (messages after the boundary). Hand `last5` of the
    earlier reply back as it is; entries kept by an older version ({iso, sha256} or the hash alone) still work.
    Without it: the selection of `import` (date_from / date_to / max_messages). date_from also limits the scrolling.
    media_dir: a folder to receive the media of the returned messages as media-<n>.<ext> (None: no media is read).
    Media arrives after the final reply and only when its state is `new`, and no file is written to media_dir before
    that reply; a payload salvaged from a checkpoint (TabRoundError.partial) therefore has no media files.
    attachments (issue #34; None: photos and the media the viewer shows, as before): {} or {max_mb, total_mb, kinds, wait_seconds}:
    documents, voice messages, audio and video are read too, through WhatsApp's own Download item (nothing is played or
    opened). Files over 80 MB only when max_mb asks for them; those are written to media_dir in pieces. Every message with media then has `mx` (extension per item, from a fixed list) and `mr` (why an item was not
    saved: too_large | not_on_server | failed | off | album_rest | viewer_stuck, else None). The file name never leaves the page.
    An album with more pictures than tiles ("+N", issue #44): its message has `album` {expected, fetched, sure}, `collect` has
    the sums as `albums`; the pictures without a tile are fetched through the viewer when media is read.
    transcripts {k: {"<item number from 0>": text}}: text the caller took from attachments of an earlier round; `k` as in
    that round's messages. Give the same boundary with `until_iso`, and `attachments` again, so that `k` is the same. The
    text is masked and leak-checked with its message and comes back as a part of kind `transcript`; an unknown `k` is an error.
    -> payload dict: the core's reply (`state` new | none | leak | mismatch, `n_new`, `first_iso`, `last_iso`, `last5`,
    `stats`, `review_count`, `pack`, and for `new` the masked `chat`; for a round that may miss messages: `mismatch` with
    `reason` gap | order | undated | shrunk | count, see docs/whatsapp-web.md) plus `lang`, `packs`, `collect`, `media_files`.
    `collect.complete` False: it is not shown that the round reaches back to the asked start (issue #46): `collect.end` says why
    the scrolling ended (END_WORDS), `collect.oldest` the day the reading reaches back to (None: fewer than five messages with a stamp). `state` stays new / none: a `none` with
    it does not mean that nothing is new. Keep the old boundary and ask again; when `end` is max with a larger max_messages (or 0),
    else the same round again brings the same messages. Messages from `until_iso` on do not count for max_messages.
    Raises TabRoundError when the collection failed or timed out."""
    packs = list(packs) if packs else None
    if attachments is not None and set(attachments) - {"max_mb", "total_mb", "kinds", "wait_seconds"}:
        raise ValueError("attachments: only max_mb, total_mb, kinds, wait_seconds")
    if transcripts and attachments is None:
        raise ValueError("transcripts: give attachments too, as in the round the keys come from")
    kinds = None if attachments is None else attachments.get("kinds")
    if kinds is not None and (isinstance(kinds, str) or not kinds or set(kinds) - set(ATTACHMENT_KINDS)):
        raise ValueError("attachments: kinds is a list of " + ", ".join(ATTACHMENT_KINDS))
    att = None if attachments is None else {"maxMb": attachments.get("max_mb"), "waitSec": attachments.get("wait_seconds"),
                                            "kinds": list(kinds) if kinds else None}
    if att and (attachments.get("max_mb") or 0) > 80:
        att["pieces"] = True        # this caller reads big files in pieces; without it the page keeps to 80 MB (an older wa_web.py)
    if att and attachments.get("total_mb"):
        att["totalMb"] = attachments["total_mb"]
    opts = {"chats": [chat], "attachments": att, "from": _iso_day(date_from), "to": _iso_day(date_to), "max": int(max_messages or 0),
            "noMedia": media_dir is None, "olderFromPhone": bool(older_from_phone),
            "pace": float(os.environ.get("WA_PACE", "1")) if pace is None else float(pace), "lang": lang,
            "checkpointMin": max(0.0, float(checkpoint_minutes or 0)), "maxPartMb": 8,
            "mask": {"core": base64.b64encode(core or read_core()).decode("ascii"), "lang": lang, "packs": packs,
                     "today": _iso_day(today), "boundary": boundary, "extra": list(extra) if extra else None,
                     "chatNo": int(chat_no), "transcripts": transcripts or None}}
    if media_dir is not None:
        os.makedirs(media_dir, exist_ok=True)
    inject_collector(page)
    page.evaluate(_RUN_JS, opts)
    final = snap = None
    files = {}
    exts = {}               # media key -> extension the core gave (attachments)
    released = False        # the final reply is `new`: only then is media written to media_dir
    early = []              # media items that arrived before that reply (not what this collector does): kept in memory

    def store(item):
        key = str(item.get("key", ""))
        if media_dir is None or not MEDIA_KEY_RE.match(key):
            return
        ext = exts.get(key)
        name = key + ("." + ext if ext and EXT_RE.match(ext) else ext_for(item.get("mime")))
        path = os.path.join(media_dir, name)
        size = item.get("size")
        part_path = path if size is None else path + ".part"        # a big file gets its name only when it is whole
        fd = os.open(part_path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        if size is None:
            with os.fdopen(fd, "wb") as f:
                f.write(base64.b64decode(item.get("b64", "")))
            files[key] = name
            return
        at, began = 0, time.monotonic()
        try:
            with os.fdopen(fd, "wb") as f:
                while at < size:
                    data = base64.b64decode(page.evaluate(_PIECE_JS, {"key": key, "from": at, "bytes": _PIECE, "end": False}) or "")
                    if not data:
                        break
                    f.write(data)
                    at += len(data)
            if at == size:
                os.replace(part_path, path)
                files[key] = name
        finally:
            if os.path.exists(part_path):
                os.remove(part_path)
            with contextlib.suppress(Exception):      # the tab may be gone; the next round lets the file go too
                page.evaluate(_PIECE_JS, {"key": key, "from": 0, "bytes": 0, "end": True})
            clock["deadline"] += time.monotonic() - began       # the reply is here: reading its files is no reason to give up
    clock = {"deadline": time.monotonic() + timeout}

    def partial():
        return _masked_payload(snap, files, media_dir, lang, packs, False) if snap else None

    while True:
        page.wait_for_timeout(poll_ms)
        got = page.evaluate(_POLL_JS)
        for text in got["parts"]:
            part = json.loads(text)
            if part.get("format") != "wa-web-bundle" or any(part.get(k) is not None for k in ("rows", "sealed", "chat")):
                raise TabRoundError("protocol")       # not a part of mask mode: its content is not stored anywhere
            for item in part.get("media") or []:
                if released:
                    store(item)
                elif final is None:
                    early.append(item)                # decided when the final reply is here
                # else: media after a final reply that is not `new`: dropped
            if part.get("masked"):
                if part.get("final"):
                    final = part
                    released = (part.get("round") or {}).get("state") == "new"
                    for m in ((part.get("round") or {}).get("chat") or {}).get("msgs", []):
                        exts.update((k, x) for k, x in zip(m.get("mf") or [], m.get("mx") or []) if k and x)
                    for item in early if released else ():
                        store(item)
                    early.clear()
                else:
                    snap = part
        if got["done"] and not got["parts"]:
            break
        if time.monotonic() > clock["deadline"]:
            try:
                page.evaluate("() => { window.__waCollect && window.__waCollect.stop(); }")
            except Exception:  # noqa: BLE001 - the tab may be gone
                pass
            raise TabRoundError("timeout", partial=partial())
    status = page.evaluate(_STATUS_JS)
    res = (status.get("results") or [{}])[0]
    if status.get("state") != "done" or res.get("error") or final is None:
        raise TabRoundError("collect", str(status.get("error") or res.get("error") or ""), partial())
    payload = _masked_payload(final, files, media_dir, lang, packs, True)
    payload["collect"].update(media=res.get("media", 0), missing=res.get("missing", 0), run_stopped=bool(status.get("stopped")))
    if attachments is not None:
        payload["collect"]["failed"] = {str(k): int(v) for k, v in (res.get("failed") or {}).items()}
    return payload


def write_masked(payload, out_dir, media_dir=None):
    """Write a masked payload (tab_round, state 'new') as <out_dir>/<Chat-N>/<Chat-N>.md, byte for byte the text
    `import --no-media` writes for the same messages (wa2md_masked.render). With media_dir (the folder tab_round filled)
    the referenced files move to <Chat-N>/media/ and are listed in the attachments file. The console lines are those
    of wa2md.write_chat, from the payload's counts; the review list is not written on this path (it never left the
    tab): only its count is printed. No masking engine is loaded. -> md_path"""
    chat = payload.get("chat")
    if payload.get("state") != "new" or not chat:
        raise ValueError("masked payload without a chat (state %s)" % payload.get("state"))
    lang = payload.get("lang") or wa2md.current_lang()
    L = wa2md_lang.load_pack(lang).labels
    shown = wa2md.sanitize(chat["code"])
    folder = os.path.join(out_dir, shown)
    os.makedirs(folder, exist_ok=True)
    files, manifest, copied, missing = {}, {}, 0, 0
    if media_dir is not None:
        avail = payload.get("media_files") or {}
        for m in chat["msgs"]:
            kinds, keys, exts, why = (m.get(k) or [] for k in ("mk", "mf", "mx", "mr"))
            for j, kind in enumerate(kinds):
                name = avail.get(keys[j]) if j < len(keys) and keys[j] else None
                if name and os.path.isfile(os.path.join(media_dir, name)):
                    os.makedirs(os.path.join(folder, "media"), exist_ok=True)
                    shutil.move(os.path.join(media_dir, name), os.path.join(folder, "media", name))
                    files[keys[j]] = name
                    kid = EXT_TO_KIND.get(exts[j], "other") if kind == "document" and exts else WEB_TO_KIND.get(kind, "other")
                    manifest[name] = (L.kinds[kid], L.status_copied)
                    copied += 1
                elif why[j] != "off" if why else kind != "document":     # documents are read only with `attachments`
                    missing += 1
    md = wa2md_masked.render(chat, lang, files or None)
    md_path = os.path.join(folder, shown + ".md")
    with open(md_path, "w", encoding="utf-8", newline="\n") as f:
        f.write(md)
    real = sum(1 for m in chat["msgs"] if m["s"] is not None)
    print(wa2md.t("summary", shown=shown, real=real, copied=copied, missing=missing, path=md_path))
    if payload.get("packs") is None and payload.get("pack"):
        codes = str(payload["pack"]).split("@")[0].split("+")
        print(wa2md.t("packs_auto", codes=", ".join(codes), n=len(codes), total=len(wa2md_lang.PACKS)))
    if manifest:
        c, sk = wa2md.write_manifest(folder, manifest, L)
        fmt = lambda d: ", ".join(f"{k} {v}" for k, v in sorted(d.items(), key=lambda x: -x[1])) or "-"
        print(wa2md.t("attach_warn", c=sum(c.values()), cd=fmt(c), s=sum(sk.values()), sd=fmt(sk),
                      path=os.path.join(folder, L.manifest_file)))
        print(wa2md.t("media_warn", n=copied))
    print(wa2md.t("masked", counts=wa2md._count_line(payload.get("stats") or {}) or "-"))
    if payload.get("cleared") or payload.get("hidden"):
        print(wa2md.t("web_masked_cleared", n=payload.get("cleared") or 0, hidden=payload.get("hidden") or 0))
    n = int(payload.get("review_count") or 0)
    print(wa2md.t("review_count_only", n=n) if n else wa2md.t("review_zero"))
    print("   " + wa2md.t("limit_note"))
    return md_path


def _export_masked(page, name, args, ref_no, chat_no):
    """One chat of `export` through the masked round. -> (chats written: 0 | 1, stop pressed)"""
    ref = wa2md.t("ref_input", n=ref_no)
    media_dir = None if getattr(args, "no_media", False) else tempfile.mkdtemp(prefix="wa_cdp_media_")
    packs = wa2md.current_packs()
    try:
        salvaged = False
        try:
            p = tab_round(page, name, lang=wa2md.current_lang(), packs=None if packs == "auto" else packs,
                          media_dir=media_dir, extra=getattr(args, "extra_names", None), chat_no=chat_no,
                          date_from=args.date_from, date_to=args.date_to, max_messages=args.max_messages or 0,
                          older_from_phone=getattr(args, "older_from_phone", False),
                          checkpoint_minutes=getattr(args, "checkpoint_minutes", 10))
        except TabRoundError as e:
            print(f"{wa2md.t('err')} [{ref}]: {e.detail or wa2md.t('web_collect_failed_kind', kind=e.kind)}", file=sys.stderr)
            p = e.partial
            if not p or p.get("state") != "new":
                return 0, False
            print(wa2md.t("web_salvage"))      # a masked checkpoint arrived before the failure (issue #20)
            salvaged = True
        except NotReady:
            raise
        except Exception as e:  # noqa: BLE001 - no trace on the console (it could quote page content)
            print(f"{wa2md.t('err')} [{ref}]: " + wa2md.t("web_collect_failed_kind", kind=type(e).__name__), file=sys.stderr)
            return 0, False
        col = p.get("collect") or {}
        stopped = bool(col.get("stopped") or col.get("run_stopped"))
        if p.get("state") == "none":
            print(f"{wa2md.t('warn')} [{ref}]: " + wa2md.t("empty_range_web"), file=sys.stderr)
            _warn_rows(col, ref)
            return 0, stopped
        if p.get("state") == "leak":
            print(f"{wa2md.t('err')} [{ref}]: " + wa2md.t("web_masked_leak", n=p.get("leak")), file=sys.stderr)
            return 0, stopped
        if p.get("state") != "new":
            why = wa2md.t("web_masked_incomplete", reason=p["reason"]) if p.get("reason") not in (None, "count") else \
                wa2md.t("web_masked_mismatch", got=p.get("n_real"), want=p.get("n_new"))
            print(f"{wa2md.t('err')} [{ref}]: " + why, file=sys.stderr)
            return 0, stopped
        write_masked(p, args.out, media_dir)
        _warn_rows(col, ref)
        if media_dir:
            _warn_albums(col.get("albums"), ref)
        if col.get("olderOnPhone"):
            print(wa2md.t("web_older_on_phone"))
        if salvaged:
            print(wa2md.t("web_incomplete", no=col.get("part")))
        elif stopped:
            print(wa2md.t("web_stopped"))
        return 1, stopped
    finally:
        if media_dir:
            shutil.rmtree(media_dir, ignore_errors=True)


def run_with_page(args, fn):
    try:
        from playwright.sync_api import sync_playwright
    except ImportError:
        print(f"{wa2md.t('err')}: " + wa2md.t("web_no_playwright"), file=sys.stderr)
        return 2
    with sync_playwright() as pw:
        try:
            browser, page, ours = attach(pw, args.user_data_dir or default_user_data_dir())
            try:
                return fn(page)
            finally:
                if ours:
                    page.close()  # yalniz bizim actigimiz sekme; kullanicinin sekmelerine dokunulmaz
        except NotReady as e:
            print(f"{wa2md.t('err')}: {e}", file=sys.stderr)
            return 2


def cmd_list(args):
    def go(page):
        names = list_chats(page)
        for n in names:
            print(n)
        print(wa2md.t("web_total", n=len(names)), file=sys.stderr)
        return 0
    return run_with_page(args, go)


def _stop_pressed(page):
    """True when "Stop and save" was pressed (or __waCollect.stop() run) after the previous chat's run ended."""
    try:
        return bool(page.evaluate("() => !!(window.__waCollect && window.__waCollect.stopped && window.__waCollect.stopped())"))
    except Exception:  # noqa: BLE001 - tab gone: the next collection reports it
        return False


def _salvage_staging(staging, args, chat_start, ref_no, seal_keys=None):
    """Convert the parts of a collection that did not finish (issue #20): checkpoints keep what was collected.
    Parts that cannot be converted (no checkpoint yet) stay in the staging folder, whose
    path is printed so that `import` can be run on it later. -> number of chats written"""
    if not find_bundle_files([staging]):
        return 0
    print(wa2md.t("web_salvage"))
    d, _ = import_bundles([staging], args.out, args.date_from, args.date_to, args.max_messages,
                          anonim=getattr(args, "anonim", True), chat_start=chat_start,
                          no_media=bool(getattr(args, "no_media", False)), ref_start=ref_no, seal_keys=seal_keys,
                          keep_incomplete=False, **anon_kwargs(args))
    return d   # no final part follows in this path: import_bundles deleted the parts it converted


def _remove_staging(staging):
    """Remove the staging folder unless bundle parts are left in it (they hold the chat: tell the user where)."""
    if find_bundle_files([staging]):
        print(wa2md.t("web_parts_left", path=staging))
        return
    shutil.rmtree(staging, ignore_errors=True)


def cmd_export(args):
    wanted = split_chats(args.chats)
    if not wanted:
        print(f"{wa2md.t('err')}: " + wa2md.t("web_chats_empty"), file=sys.stderr)
        return 2
    if getattr(args, "anonim", True):
        rc = wa2md.anonim_preflight(args, args.out)
        if rc:
            return rc

    # Anonymizing (the default): the masked round, the chat is masked inside the tab and no raw row reaches Python
    # (issue #26). --no-anonymize: the sealed-bundle path as before (the output is unmasked by request).
    masked = bool(getattr(args, "anonim", True))
    seal_cfg = new_seal(store=False)
    keys = {seal_cfg["kid"]: bytes.fromhex(seal_cfg["key"])}

    def go(page):
        done = failed = 0
        red = wa2md.redact_console(args)
        for i, name in enumerate(wanted, 1):
            if i > 1 and _stop_pressed(page):
                print(wa2md.t("web_run_stopped", n=len(wanted) - i + 1))
                break
            if masked:
                wrote, stopped = _export_masked(page, name, args, i, done + 1)
                done += wrote
                failed += 1 - wrote
                if stopped:
                    if i < len(wanted):
                        print(wa2md.t("web_run_stopped", n=len(wanted) - i))
                    break
                continue
            staging = tempfile.mkdtemp(prefix="wa_cdp_")
            collected = False   # collection finished without error: the normal import below converts it
            stopped = False
            try:
                try:
                    status = export_chat_cdp(page, name, args, staging, seal_cfg)
                except NotReady:
                    raise
                except Exception as e:  # noqa: BLE001
                    if not red:
                        raise
                    print(f"{wa2md.t('err')} [{wa2md.t('ref_input', n=i)}]: " + wa2md.t("web_collect_failed_kind", kind=type(e).__name__),
                          file=sys.stderr)
                    failed += 1
                    continue
                res = (status.get("results") or [{}])[0] if status else {}
                stopped = bool(status and status.get("stopped"))
                if status.get("state") != "done" or res.get("error"):
                    failed_msg = wa2md.t("web_collect_failed")
                    detail = failed_msg if red else (status.get('error') or res.get('error') or failed_msg)
                    print(f"{wa2md.t('err')} [{wa2md.t('ref_input', n=i) if red else name}]: {detail}", file=sys.stderr)
                    failed += 1
                    continue
                collected = True
                d, f = import_bundles([staging], args.out, args.date_from, args.date_to, args.max_messages,
                                      anonim=getattr(args, "anonim", True), chat_start=done + 1,
                                      no_media=bool(getattr(args, "no_media", False)),
                                      ref_start=i, seal_keys=keys, **anon_kwargs(args))
                done += d
                failed += f
            finally:
                # A failed or cut-short collection (tab closed, error) leaves checkpoints in the staging folder (issue #20):
                # convert what was collected (masked as usual); whatever cannot be converted stays on disk and is announced.
                if not collected:
                    done += _salvage_staging(staging, args, done + 1, i, keys)
                _remove_staging(staging)
            if stopped:   # "Stop and save" ends the whole run, not only the current chat (issue #20)
                if i < len(wanted):
                    print(wa2md.t("web_run_stopped", n=len(wanted) - i))
                break
        print(wa2md.t("web_done", done=done, failed=failed))
        return 0 if done else 1
    return run_with_page(args, go)


# ------------------------------------------------------------------ SECTION: arguman ayristirma
def parse_date(s):
    try:
        return dt.date.fromisoformat(s)
    except ValueError:
        raise argparse.ArgumentTypeError(wa2md.t("bad_date", value=s))


def add_filter_args(p, with_media=True):
    p.add_argument("--from", dest="date_from", type=parse_date, help="YYYY-MM-DD")
    p.add_argument("--to", dest="date_to", type=parse_date, help="YYYY-MM-DD")
    p.add_argument("--max-messages", type=int, help=wa2md.t("help_max_messages"))
    if with_media:
        p.add_argument("--no-media", "--medya-yok", dest="no_media", action="store_true",
                       help=wa2md.t("help_web_no_media"))
        p.add_argument("--older-from-phone", action="store_true", help=wa2md.t("help_older_from_phone"))
        p.add_argument("--checkpoint-minutes", type=float, default=10, metavar="N", help=wa2md.t("help_checkpoint_minutes"))


def build_parser():
    ap = argparse.ArgumentParser(description=wa2md.t("help_web_description"))
    ap.add_argument("--user-data-dir", help=wa2md.t("help_user_data_dir"))
    wa2md.add_lang_arg(ap)
    sub = ap.add_subparsers(dest="cmd", required=True)
    sn = sub.add_parser("snippet", help=wa2md.t("help_snippet"))
    sn.add_argument("--chats", required=True, help=wa2md.t("help_chats"))
    add_filter_args(sn)
    wa2md.add_lang_arg(sn)
    im = sub.add_parser("import", help=wa2md.t("help_import"))
    im.add_argument("paths", nargs="+", help=wa2md.t("help_bundle_paths"))
    im.add_argument("--out", required=True, help=wa2md.t("help_out"))
    add_filter_args(im, with_media=False)
    im.add_argument("--no-media", "--medya-yok", dest="no_media", action="store_true",
                    help=wa2md.t("help_web_import_no_media"))
    im.add_argument("--keep-bundles", "--paketleri-sakla", dest="keep_bundles", action="store_true",
                    help=wa2md.t("help_keep_bundles"))
    wa2md.add_anonim_args(im)
    wa2md.add_lang_arg(im)
    lc = sub.add_parser("list", help=wa2md.t("help_list"))
    wa2md.add_lang_arg(lc)
    ex = sub.add_parser("export", help=wa2md.t("help_export"))
    ex.add_argument("--chats", required=True, help=wa2md.t("help_chats"))
    ex.add_argument("--out", required=True, help=wa2md.t("help_out"))
    add_filter_args(ex)
    wa2md.add_anonim_args(ex)
    wa2md.add_lang_arg(ex)
    return ap


def main(argv=None):
    try:
        return _main(argv)
    finally:
        wa2md.reset_lang()


def _main(argv):
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
        sys.stderr.reconfigure(encoding="utf-8")
    wa2md.init_lang(argv)
    ap = build_parser()
    args = ap.parse_args(argv)
    wa2md.check_packs_env(ap)
    return {"snippet": cmd_snippet, "import": cmd_import, "list": cmd_list, "export": cmd_export}[args.cmd](args)


if __name__ == "__main__":
    sys.exit(main())
