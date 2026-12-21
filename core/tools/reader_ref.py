"""Python reference of one incremental reader round (issue #26). PARITY ORACLE ONLY.

This file mirrors, as of 2026-12-21, the pure parts of the operator's incremental reader as it was before it moved
to `wa_web.tab_round` (a private script that is not part of this repository; state of that day: sha256 prefix
d11f5dee30a3): the message hash, the boundary cut, the `wa_web import` call it made, the header count and the leak
check over the written Markdown FILE. It exists so that the Rust op `tab_round` (core/src/tab.rs) can be compared
with that round (core/tools/record_tab.py records it, core/tests/tab_parity.rs replays it). Nothing imports it at run
time.

What it is independent of the core in: the hash, the cut, the header count and the leak check over the file (the
core checks the payload, see NOTES-port.md "Leak check"). What it is NOT independent in since the single-code-path
fix: the rows become messages in the core (wa_web.messages_from_rows) and `import` masks through the core and writes
through the one writer. core/tests/data/tab.jsonl.gz was recorded while those two were still Python code (commit
afc3471); this file reproduces it byte for byte on the core-backed path.

Differences from the reader, all outside the logic under test: the bundle is read unsealed from a folder the caller
prepared; the label language (`lang`) and an optional `--packs` value are parameters (the reader always uses 'tr' and
no --packs); `last5` is computed before the count and leak checks instead of after them; results are returned, not printed.
"""
import contextlib
import datetime as dt
import hashlib
import io
import os
import re

import wa2md
import wa_web


def msg_hash(m):
    texts = [wa2md.INVISIBLE.sub('', t).strip() for k, t in m['parts'] if k == 'text' and t]
    texts = [t for t in texts if t]
    return hashlib.sha256('\n'.join([m['id'], m['dt'].strftime('%Y-%m-%dT%H:%M')] + texts).encode('utf-8')).hexdigest()


def read_messages(stage):
    sessions = wa_web.find_bundle_files([stage])
    media = os.path.join(stage, 'tmpmedia')
    os.makedirs(media, exist_ok=True)
    (sid, parts), = sessions.items()
    final, files, complete, kid = wa_web.load_session(parts, media, wa_web.load_key)
    if not complete:
        raise ValueError('incomplete bundle')
    today = dt.date.fromisoformat(final['today']) if final.get('today') else dt.date.today()
    msgs = wa_web.messages_from_rows(final['rows'], final.get('chat') or sid, today, files, media, True)
    return final, msgs


def leak_input(rows, title):
    names = set()
    for r in rows:
        if r.get('author'):
            names.add(r['author'])
        if r.get('stamp'):
            g = wa_web.core_web('parse_pre_plain', r['stamp'])
            if g and g[1]:
                names.add(g[1])
    if title:
        names.add(title)
    tokens = set()
    for n in names:
        n = wa2md.INVISIBLE.sub('', n).strip()
        if len(n) >= 3:
            tokens.add(n)
        for w in re.split(r"[\s,.'’_@-]+", n):
            if len(w) >= 3:
                tokens.add(w)
    alltext = '\n'.join((r.get('text') or '') + '\n' + (r.get('quote') or '') + '\n' + (r.get('stamp') or '') for r in rows)
    emails = set(re.findall(r'[\w.+-]+@[\w-]+(?:\.[\w-]+)+', alltext))
    users = set(re.findall(r'@[\w.]{3,}', alltext))
    digs = set()
    for mm in re.finditer(r'(?<![\d])(?:\+?\d[\d\s().\-/]{6,}\d)', alltext):
        d = re.sub(r'\D', '', mm.group(0))
        if len(d) >= 7:
            digs.add(d)
    return sorted(tokens | emails | users), sorted(digs)


def norm(s):
    return s.replace('İ', 'i').replace('I', 'i').replace('ı', 'i').casefold()


def leak_count(md_path, tokens, digs):
    """How many names / e-mails / handles / numbers of the raw chat the anonymized output shows (a count only)."""
    text = open(md_path, encoding='utf-8').read()
    nt = norm(text)
    hit_tok = sum(nt.count(norm(t)) for t in tokens)
    seqs = {re.sub(r'\D', '', m.group(0)) for m in re.finditer(r'(?<![\d])(?:\+?\d[\d\s().\-/]{6,}\d)', text)}
    hit_dig = sum(1 for d in digs if any(d in s or s in d for s in seqs if len(s) >= 7))
    email = len(re.findall(r'[\w.+-]+@[\w-]+(?:\.[\w-]+)+', text))
    phone = len([s for s in seqs if len(s) >= 10])
    return hit_tok + hit_dig + email + phone


def round_ref(stage, last_iso, last5_old, out_dir, lang='tr', packs=None):
    """One round on the bundle in `stage` against the boundary (`last_iso`, set `last5_old`); writes under `out_dir`
    (outside any git work tree). -> dict in the shape of the `tab_round` reply, plus 'md' (the Markdown text),
    'headers' (message headers counted in it) and 'meta' (per new message: time, direction, person label, media kinds:
    what the reader keeps next to the Markdown for its media pass)."""
    lang_argv = ['--lang', lang] + (['--packs', packs] if packs else [])
    wa2md.init_lang(lang_argv)
    final, msgs = read_messages(stage)
    real = [m for m in msgs if m['sender']]
    hashes = [msg_hash(m) for m in real]
    idx = [i for i, h in enumerate(hashes) if h in last5_old]
    if idx:
        cut = max(idx) + 1
        kind = 'hash'
    else:
        lim = dt.datetime.fromisoformat(last_iso)
        cut = sum(1 for m in real if m['dt'] <= lim)
        kind = 'time'
    new = real[cut:]
    out = {'state': 'none', 'n_new': len(new), 'boundary_kind': kind, 'collected': len(real),
           'last_iso': real[-1]['dt'].strftime('%Y-%m-%dT%H:%M') if real else None}
    if not new:
        return out
    n_new = len(new)
    tokens, digs = leak_input(final['rows'], final.get('chat'))
    labels = wa2md.wa2md_lang.load_pack(lang).labels
    code = labels.chat.format(n=1)
    buf = io.StringIO()
    with contextlib.redirect_stdout(buf), contextlib.redirect_stderr(buf):
        irc = wa_web.main(['import', stage, '--out', out_dir + '/anonim', '--no-media', *lang_argv,
                           '--from', new[0]['dt'].date().isoformat(), '--max-messages', str(n_new),
                           '--review-dir', out_dir + '/ozel/inceleme'])
    md = '%s/anonim/%s/%s.md' % (out_dir, code, code)
    if irc != 0 or not os.path.exists(md):
        return dict(out, state='error', console=buf.getvalue())
    head = re.compile(r'^\*\*(%s%s\d+)\*\* \d\d:\d\d$' % (re.escape(labels.person_word), re.escape(labels.person_sep)))
    people = [head.match(l.rstrip('\n')).group(1) for l in open(md, encoding='utf-8') if head.match(l.rstrip('\n'))]
    out.update(headers=len(people), first_iso=new[0]['dt'].strftime('%Y-%m-%dT%H:%M'), last_iso=new[-1]['dt'].strftime('%Y-%m-%dT%H:%M'),
               last5=[{'iso': m['dt'].strftime('%Y-%m-%dT%H:%M'), 'sha256': h} for m, h in zip(real[-5:], hashes[-5:])],
               md=open(md, encoding='utf-8', newline='').read())
    if len(people) != n_new:      # the reader stops here (message count differs) and removes the output
        return dict(out, state='mismatch')
    sz = leak_count(md, tokens, digs)
    rows_by = {r['id']: r for r in final['rows']}
    out.update(state='leak' if sz else 'new', leak=sz,
               meta=[{'dt': m['dt'].strftime('%Y-%m-%dT%H:%M'), 'own': bool(rows_by.get(m['id'], {}).get('out')),
                      's': people[i],
                      'mk': [x.get('kind') for x in (rows_by.get(m['id'], {}).get('media') or [])]} for i, m in enumerate(new)])
    return out
