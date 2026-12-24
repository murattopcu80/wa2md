//! `Anonymizer._scan` (name rules) and `Anonymizer._special` (listing rules: trade names, contact names, joins).
//! The nested closures of the Python methods are methods here; their shared locals live in `Sc` / `Sp`.

use super::anonymizer::Anonymizer;
use super::names::{dec, Dec, Lm, Tok, NAME_LINE, TITLE_BARE};
use super::patterns::DASH_CH;
use crate::pystr::*;
use std::collections::HashSet;

pub struct Sc<'l> {
    line: &'l [char],
    toks: Vec<Tok>,
    bases: Vec<String>,
    keys: Vec<String>,
    n: usize,
    out: Vec<Dec>,
    sec: Option<bool>,
    tcl: Option<bool>,
}

struct Sp {
    out: Vec<Dec>,
    skip: HashSet<usize>,
    starts: Vec<usize>,
    ends: Vec<usize>,
    tel_st: Vec<usize>,
    tel_en: Vec<usize>,
}

#[derive(Clone, Copy, Default)]
struct Free {
    firm: bool,
    place_ok: bool,
    low: bool,
    known: bool,
}

fn apos_head(w: &str) -> &str {
    match w.find(|c| c == '\'' || c == '’') {
        Some(i) => &w[..i],
        None => w,
    }
}

fn clen(s: &str) -> usize {
    s.chars().count()
}

fn bisect_left(v: &[usize], x: usize) -> usize {
    v.partition_point(|y| *y < x)
}

fn bisect_right(v: &[usize], x: usize) -> usize {
    v.partition_point(|y| *y <= x)
}

fn is_sp(line: &[char], a: usize, b: usize) -> bool {
    a < b && b <= line.len() && b - a == 1 && line[a] == ' '
}

impl Anonymizer {
    // ------------------------------------------------------------------ _special
    fn free(&self, sc: &Sc, sp: &Sp, j: usize, o: Free) -> bool {
        let a = &self.a;
        let (b, k) = (&sc.bases[j], &sc.keys[j]);
        if sp.skip.contains(&j) || sc.toks[j].men || !(o.low || first_upper(b)) || clen(b) < 2
            || (self.by_key.contains_key(k) && !o.known)
        {
            return false;
        }
        if a.lists.ilan.contains(k) || a.contact.contains(k) || a.filler.contains(k) || a.filler_pfx_hit(k)
            || a.legal_k.contains(k) || a.is_sector(k)
        {
            return false;
        }
        if !o.place_ok && a.pure_place(k) {
            return false;
        }
        if a.takvim.contains(k) || a.capword.contains(k) || a.sayin.contains(k) || a.sayin_stop.contains(k) || a.inst(k) {
            return false;
        }
        if a.hon.full_s(k) {
            return o.firm;
        }
        !a.hon_stop.contains(k)
    }

    /// -> Some('d') distinctive word, Some('t') transparent, None (breaks the chain). lowok None: ask the listing mark.
    fn firm_word(&mut self, w: &str, lowok: Option<bool>, hon: bool) -> Option<char> {
        let a = self.a.clone();
        let k = a.key(w);
        if clen(w) < 2 {
            return None;
        }
        if a.firm_stop.contains(&k) || a.lists.ilan.contains(&k) || a.pure_place(&k) {
            return Some('t');
        }
        if !(first_upper(w) || lowok == Some(true) || (lowok.is_none() && self.ad_ctx())) {
            return None;
        }
        if a.hon_sg.full_s(&k) {
            return if hon || self.ad_ctx() { Some('d') } else { None };
        }
        if a.contact.contains(&k) || a.filler.contains(&k) || a.filler_pfx_hit(&k) || a.legal_k.contains(&k) || a.is_sector(&k)
            || a.takvim.contains(&k) || a.capword.contains(&k) || a.sayin.contains(&k) || a.sayin_stop.contains(&k) || a.inst(&k)
        {
            return None;
        }
        if a.hon.full_s(&k) {
            return if a.hon_base.contains(&k) { Some('d') } else { None };
        }
        if a.hon_stop.contains(&k) || (!first_upper(w) && a.ordinary(&k)) {
            return None;
        }
        Some('d')
    }

    fn tel_after(&self, sc: &Sc, sp: &Sp, pos: usize) -> bool {
        let i = bisect_left(&sp.tel_st, pos);
        i < sp.tel_st.len() && self.a.k.ctx_gap_after.fullmatch_in(sc.line, pos, sp.tel_st[i]).is_some()
    }

    fn near_tel(&self, sc: &Sc, sp: &Sp, s: usize, e: usize) -> bool {
        if self.tel_after(sc, sp, e) {
            return true;
        }
        let i = bisect_right(&sp.tel_en, s);
        i >= 1 && self.a.k.ctx_gap_before.fullmatch_in(sc.line, sp.tel_en[i - 1], s).is_some()
    }

    fn take(&mut self, sc: &Sc, sp: &mut Sp, run: Vec<usize>, strong: bool, sig: bool, local: bool) {
        let a = self.a.clone();
        let (g, f, al) = (&a.lists.g, &a.lists.f, &a.lists.a);
        let keys = &sc.keys;
        let mut run = run;
        if (run.len() == 1 && self.by_key.contains_key(&keys[run[0]])) || run.iter().any(|x| self.single.contains(&keys[*x])) {
            return;
        }
        let last = run[run.len() - 1];
        let nx = last + 1;
        if a.org_unit.full_s(&keys[last])
            || (nx < sc.n && a.org_unit.full_s(&keys[nx]) && is_sp(sc.line, sp.ends[last], sc.toks[nx].st))
        {
            return;
        }
        if !sig && g.contains(&keys[run[0]]) && !al.contains(&keys[run[0]]) {
            if let Some(cut) = (1..run.len()).find(|i| a.ordinary(&keys[run[*i]])) {
                sp.skip.extend(run[cut..].iter().cloned());
                run.truncate(cut);
                if run.len() == 1 && self.by_key.contains_key(&keys[run[0]]) {
                    return;
                }
            }
        }
        let (s, e) = (sc.toks[run[0]].st, sp.ends[run[run.len() - 1]]);
        let k0 = &keys[run[0]];
        let strong = strong || self.near_tel(sc, sp, s, e) || (g.contains(k0) && run[1..].iter().any(|x| f.contains(&keys[*x])));
        let clean = !run.iter().filter(|x| !(**x == run[0] && g.contains(k0))).any(|x| a.ordinary(&keys[*x]));
        if !strong && !(clean && run.iter().filter(|x| !g.contains(&keys[**x]) && !f.contains(&keys[**x]))
            .all(|x| clen(&sc.bases[*x]) >= 4))
        {
            return;
        }
        let disp = join_ws_c(&sc.line[s..e]);
        let why = if sig && !strong { "signature" } else { "contact" };
        let act = if (strong && clean && !local) || why == "signature" { "rx" } else { "ctx" };
        sp.out.push(dec(s, e, &a.key(&disp), &disp, act, why));
        sp.skip.extend(run);
    }

    fn fwd(&self, sc: &Sc, sp: &Sp, j0: usize, low_ok: bool) -> Vec<usize> {
        let a = &self.a;
        let (n, mut j) = (sc.n, j0);
        let low = low_ok && j < n && !first_upper(&sc.bases[j]) && a.lists.g.contains(&sc.keys[j]) && !a.lists.a.contains(&sc.keys[j]);
        let mut run: Vec<usize> = Vec::new();
        while j < n && run.len() < 3
            && self.free(sc, sp, j, Free { place_ok: !run.is_empty(), low, known: true, ..Default::default() })
            && (run.is_empty() || is_sp(sc.line, sp.ends[run[run.len() - 1]], sc.toks[j].st))
        {
            if !run.is_empty() && low && !first_upper(&sc.bases[j]) && a.ordinary(&sc.keys[j]) {
                break;
            }
            run.push(j);
            if sc.bases[j] != sc.toks[j].w {
                break;
            }
            j += 1;
        }
        run
    }

    fn back(&self, sc: &Sc, sp: &Sp, j0: isize, single: bool) -> Vec<usize> {
        let a = &self.a;
        if j0 < 0 || sc.bases[j0 as usize] != sc.toks[j0 as usize].w {
            return Vec::new();
        }
        let mut j = j0;
        let mut run: Vec<usize> = Vec::new();
        while j >= 0 && run.len() < 3
            && self.free(sc, sp, j as usize, Free { place_ok: true, known: true, ..Default::default() })
            && (run.is_empty() || is_sp(sc.line, sp.ends[j as usize], sc.toks[run[0]].st))
        {
            run.insert(0, j as usize);
            j -= 1;
        }
        while !run.is_empty() && a.pure_place(&sc.keys[run[0]]) {
            run.remove(0);
        }
        if !run.is_empty() && (run.len() > 1 || a.lists.g.contains(&sc.keys[run[0]]) || a.lists.f.contains(&sc.keys[run[0]]) || single) {
            run
        } else {
            Vec::new()
        }
    }

    /// `_special` -> decisions (the skip set is only used inside)
    fn special(&mut self, sc: &Sc) -> Vec<Dec> {
        let a = self.a.clone();
        let k = a.k.clone();
        let (line, toks, bases, keys, n) = (sc.line, &sc.toks, &sc.bases, &sc.keys, sc.n);
        let mut sp = Sp { out: Vec::new(), skip: HashSet::new(), starts: Vec::new(), ends: Vec::new(), tel_st: Vec::new(),
                          tel_en: Vec::new() };
        let il = &a.lists.ilan;
        let ls = st(line);
        let firm = (n > 0 && (keys.iter().any(|x| a.legal_strong.contains(x)) || keys.iter().any(|x| a.is_sector(x))
            || (ls.contains('.') && a.legal_glued.has(line)) || (a.as_q.has(line) && a.as_.has(line))))
            || (k.dash_rx.has(line) && a.firm_hyph.has(line));
        let contact = n > 0 && keys.iter().any(|x| a.contact.contains(x));
        if !firm && !contact && !bases.iter().zip(keys).any(|(b, kk)| first_upper(b) && !il.contains(kk)) {
            return sp.out;
        }
        let phone = n > 0 && (ls.contains(a.tel.as_str()) || (!self.compiled && k.phone_q.has(line)));
        let join = n > 0 && if self.compiled { ls.contains(a.person_prefix.as_str()) } else { keys.iter().any(|x| self.pkeys.contains(x)) };
        let sig = self.sigok && (2..=3).contains(&n) && a.lists.g.contains(&keys[0]);
        if !(firm || contact || phone || join || sig) {
            return sp.out;
        }
        let (g, f) = (&a.lists.g, &a.lists.f);
        sp.starts = toks.iter().map(|t| t.st).collect();
        sp.ends = toks.iter().zip(bases).map(|(t, b)| t.st + clen(b)).collect();

        // D: trade names
        let tails = if firm { a.firm_tail.find_iter(line) } else { Vec::new() };
        for m in &tails {
            let chain = &line[m.start()..m.end()];
            let hon = chain.first().map_or(false, |c| crate::uni::is_upper(*c));
            let ck: HashSet<String> = k.letters.find_iter(chain).iter().map(|w| a.key_c(&chain[w.start()..w.end()])).collect();
            let has = |s: &HashSet<String>| ck.iter().any(|x| s.contains(x));
            let legal = has(&a.legal_form) || a.as_.has(chain) || (has(&a.san) && has(&a.tic)) || a.legal_pair.iter().all(|x| ck.contains(x));
            let strong = legal || ck.iter().any(|x| a.is_strong_sector(x));
            if !strong && !((has(&a.legal_strong) || ck.iter().any(|x| a.is_sector(x))) && self.ad_ctx()) {
                continue;
            }
            let mut lowok: Option<bool> = if legal { Some(true) } else { None };
            if legal && hon && !a.lcc {
                lowok = Some(false);
            }
            let mut el: Vec<(usize, usize, char)> = Vec::new();
            let mut pos = m.start();
            while el.len() < 6 {
                if let Some(lm) = a.label_end.search_in(line, pos.saturating_sub(24), pos) {
                    el.push((lm.start(), lm.start(), 'l'));
                    pos = lm.start();
                    continue;
                }
                let wm = match k.firm_prev.search_in(line, pos.saturating_sub(64), pos) {
                    Some(x) => x,
                    None => break,
                };
                let (ws, we) = wm.span(1).unwrap_or((wm.start(), wm.start()));
                let word = st(&line[ws..we]);
                let base = apos_head(&word).to_string();
                if base != word && !el.is_empty() {
                    break;
                }
                let parts = k.dash_rx.split_s(&base);
                let bk = a.key(&base);
                let mut kinds: Vec<Option<char>> = Vec::new();
                for x in &parts {
                    kinds.push(self.firm_word(x, lowok, hon));
                }
                let kind;
                if parts.len() == 1 && self.by_key.contains_key(&bk) && base == word && (!self.capk.contains(&bk) || first_upper(&base)) {
                    kind = 'l';
                } else if a.kin.contains(&bk) && (!el.is_empty() || first_upper(&base)) {
                    kind = 'k';
                } else if !kinds.contains(&None) {
                    kind = if kinds.contains(&Some('d')) { 'd' } else { 't' };
                } else {
                    break;
                }
                // in a chat of several languages lower-case words join a trade name, but an ordinary English word before its
                // capitalised word does not ('send it to Quillfield Haulage Ltd', issue #5)
                if kind == 'd' && legal && hon && a.lcc && a.cap_rules() && !first_upper(&base) && a.lists.c.contains(&bk)
                    && !a.lists.g.contains(&bk) && !a.lists.f.contains(&bk)
                    && el.iter().any(|e| e.2 == 'd' && line.get(e.0).map_or(false, |c| crate::uni::is_upper(*c)))
                {
                    break;
                }
                if kind == 'd' && a.hon_sg.full_s(&bk) {
                    if let Some(pw) = k.firm_prev.search_in(line, ws.saturating_sub(64), ws) {
                        let (pa, pb) = pw.span(1).unwrap_or((0, 0));
                        if a.addr_adj.contains(&a.key(apos_head(&st(&line[pa..pb])))) {
                            break;
                        }
                    }
                }
                el.push((ws, we, kind));
                pos = ws;
            }
            el.reverse();
            for i in 1..el.len() {
                if el[i].2 == 't' && (el[i - 1].2 == 'l' || el[i - 1].2 == 'd') && a.pure_place(&a.key_c(&line[el[i].0..el[i].1])) {
                    el[i].2 = 'd';
                }
            }
            if legal && !el.iter().any(|e| e.2 == 'd') {
                for i in (0..el.len()).rev() {
                    let w = st(&line[el[i].0..el[i].1]);
                    if el[i].2 != 't' || !first_upper(&w) || k.apos.has_s(&w) || a.firm_func.contains(&a.key(&w)) {
                        break;
                    }
                    el[i].2 = 'd';
                }
            }
            let fam = el.iter().any(|e| e.2 == 'k' && !a.kin_join.contains(&a.key_c(&line[e.0..e.1])));
            while !el.is_empty() && ((el[0].2 == 't' && !fam)
                || (el[0].2 == 'k' && !line.get(el[0].0).map_or(false, |c| crate::uni::is_upper(*c))))
            {
                el.remove(0);
            }
            // 'YÜK ŞAHIS NAKLİYECİ': the kind of carrier alone is no trade name
            if !legal && el.iter().all(|e| a.firm_category.contains(&a.key_c(&line[e.0..e.1]))) {
                continue;
            }
            if el.iter().any(|e| e.2 == 'd') || (fam && el.iter().any(|e| e.2 != 'l')) {
                let s = el[0].0;
                // the words between the name and the legal form belong to it: 'Quillfield Haulage' of 'Quillfield Haulage Ltd'
                let mut e = m.start();
                if legal && a.cap_rules() {
                    let words = k.letters.find_iter(chain);
                    let key = |w: &super::rx::M| a.key_c(&chain[w.start()..w.end()]);
                    let form = words.iter().position(|w| a.legal_form.contains(&key(w))).unwrap_or(0);
                    let n = words[..form].iter().take_while(|w| a.firm_descriptive.contains(&key(*w))).count();
                    if n > 0 {
                        // up to the legal form itself, so the dot of 'Trading Co. Ltd' is covered too
                        e += if n == form { words[form].start() } else { words[n - 1].end() };
                    }
                }
                while e > 0 && (line[e - 1] == ' ' || line[e - 1] == '\t' || DASH_CH.contains(line[e - 1])) {
                    e -= 1;
                }
                let (s2, e2) = (s.min(e), e);
                sp.out.push(dec(s, e, "", &st(&line[s2..e2]), "company", "company"));
                let (x, y) = (bisect_left(&sp.starts, s), bisect_left(&sp.starts, e));
                sp.skip.extend(x..y);
            }
        }

        // B: contact names
        let tel: Vec<(usize, usize)> = if phone {
            (if self.compiled { &a.tel_mask } else { &a.phone_ctx }).find_iter(line).iter().map(|mo| (mo.start(), mo.end())).collect()
        } else {
            Vec::new()
        };
        sp.tel_st = tel.iter().map(|t| t.0).collect();
        sp.tel_en = tel.iter().map(|t| t.1).collect();
        let has_tel = !tel.is_empty();
        let inlist = |x: usize| g.contains(&keys[x]) || f.contains(&keys[x]);
        if contact {
            for j0 in 0..n {
                if !a.contact.contains(&keys[j0]) || bases[j0] != toks[j0].w {
                    continue;
                }
                let fm = a.contact_field.match_at(line, toks[j0].st);
                let sep = fm.is_some();
                let direct = self.tel_after(sc, &sp, toks[j0].en);
                if (sep || has_tel || self.ad_ctx()) && j0 > 0
                    && k.ctx_gap_before.fullmatch_in(line, sp.ends[j0 - 1], toks[j0].st).is_some()
                {
                    let run = self.back(sc, &sp, j0 as isize - 1, (sep || direct) && has_tel);
                    if !run.is_empty() {
                        let strong = (sep || direct) && (run.len() > 1 || inlist(run[0]));
                        self.take(sc, &mut sp, run, strong, false, false);
                    }
                }
                if let Some(fm) = &fm {
                    let j = bisect_left(&sp.starts, fm.end());
                    if j < n && k.ctx_gap_after.fullmatch_in(line, fm.end(), toks[j].st).is_some() {
                        let run = self.fwd(sc, &sp, j, true);
                        if !run.is_empty() {
                            self.take(sc, &mut sp, run, true, false, false);
                            continue;
                        }
                    }
                }
                let j = j0 + 1;
                if j >= n || k.ctx_gap_after.fullmatch_in(line, toks[j0].en, toks[j].st).is_none() {
                    continue;
                }
                let mut run: Option<Vec<usize>> = None;
                let mut strong = sep;
                for c in j..(j + 3).min(n) {
                    if c > j && !is_sp(line, toks[c - 1].en, toks[c].st) {
                        break;
                    }
                    if let Some(cm) = k.colon.match_at(line, toks[c].en) {
                        strong = true;
                        let nx = c + 1;
                        let mut r = if nx < n && k.ctx_gap_after.fullmatch_in(line, cm.end(), toks[nx].st).is_some() {
                            self.fwd(sc, &sp, nx, true)
                        } else {
                            Vec::new()
                        };
                        if r.is_empty() && (j..=c).all(|x| self.free(sc, &sp, x, Free::default())) {
                            r = self.fwd(sc, &sp, j, false);
                        }
                        run = Some(r);
                        break;
                    }
                }
                let run = match run {
                    Some(r) => r,
                    None => self.fwd(sc, &sp, j, false),
                };
                if !run.is_empty() && (strong || has_tel || (self.ad_ctx() && (run.len() > 1 || inlist(run[0])))) {
                    self.take(sc, &mut sp, run, strong, false, false);
                }
            }
        }
        for (st_, en_) in &tel {
            let j = bisect_left(&sp.starts, *en_);
            if j < n && k.ctx_gap_after.fullmatch_in(line, *en_, toks[j].st).is_some() {
                let lab = (a.contact.contains(&keys[j]) || a.filler.contains(&keys[j])) && j + 1 < n
                    && k.ctx_gap_after.fullmatch_in(line, sp.ends[j], toks[j + 1].st).is_some();
                let mut run = self.fwd(sc, &sp, if lab { j + 1 } else { j }, false);
                if !run.is_empty() && lab && g.contains(&keys[j]) && bases[j] == toks[j].w && first_upper(&bases[j])
                    && is_sp(line, sp.ends[j], toks[j + 1].st)
                {
                    run.insert(0, j);
                }
                if !run.is_empty() && (!lab || run.iter().any(|x| g.contains(&keys[*x]))) {
                    self.take(sc, &mut sp, run, true, false, lab);
                }
            }
            let j = bisect_right(&sp.ends, *st_) as isize - 1;
            if j >= 0 && k.ctx_gap_before.fullmatch_in(line, sp.ends[j as usize], *st_).is_some() {
                let run = self.back(sc, &sp, j, true);
                if !run.is_empty() {
                    self.take(sc, &mut sp, run, true, false, false);
                }
            }
        }

        // L5: signature line
        if sig && sp.out.is_empty() && g.contains(&keys[0])
            && (0..n).all(|j| self.free(sc, &sp, j, Free::default()) && bases[j] == toks[j].w)
            && (0..n - 1).all(|j| is_sp(line, sp.ends[j], toks[j + 1].st))
            && k.alnum.search_in(line, 0, toks[0].st).is_none()
            && k.alnum.search_in(line, sp.ends[n - 1], line.len()).is_none()
            && self.sig_ctx(&ls)
        {
            self.take(sc, &mut sp, (0..n).collect(), false, true, false);
        }

        // C: a single name part next to a participant label / name part
        if !join {
            return sp.out;
        }
        let mut last: isize = -9;
        for j in 0..n {
            if !self.compiled {
                let nb: Vec<usize> = [j as isize - 1, j as isize + 1].iter().filter(|o| **o >= 0 && (**o as usize) < n)
                    .map(|o| *o as usize)
                    .filter(|o| self.participant(self.by_key.get(&keys[*o]).map(|x| x.as_str()))).collect();
                if nb.is_empty() || !self.free(sc, &sp, j, Free::default()) || g.contains(&keys[j]) {
                    continue;
                }
                let (s, e) = (toks[j].st, sp.ends[j]);
                for o in nb {
                    let (lo, hi) = if o < j { (toks[o].en, s) } else { (e, toks[o].st) };
                    if lo <= hi && k.join_gap.fullmatch(&line[lo..hi]).is_some() {
                        sp.out.push(dec(s, e, "", &bases[j], "mark", ""));
                        break;
                    }
                }
                continue;
            }
            if !self.free(sc, &sp, j, Free::default()) || g.contains(&keys[j]) {
                continue;
            }
            let (s, e) = (toks[j].st, sp.ends[j]);
            if (s as isize) < last + 2 {
                continue;
            }
            let gr = k.join_gap.match_at(line, e);
            let lr = gr.as_ref().and_then(|x| a.label_at.match_at(line, x.end()));
            if let (Some(gr), Some(lr)) = (&gr, &lr) {
                let lab = st(&line[lr.start()..lr.end()]);
                if self.people.contains(&lab)
                    && !(j > 0 && self.free(sc, &sp, j - 1, Free::default()) && sp.ends[j - 1] + 1 == s && line[sp.ends[j - 1]] == ' ')
                {
                    let gap = &line[gr.start()..gr.end()];
                    let solo = blank(&line[..s]) && blank(&line[lr.end()..]);
                    let sig_tail = a.sig_tail.fullmatch_in(line, lr.end(), line.len()).is_some();
                    if gap.contains(&'+') || gap.contains(&'&') || solo || ((!toks[j].ini || sig_tail) && self.ad_ctx()) {
                        sp.out.push(dec(s, lr.end(), &lab, &bases[j], "join", ""));
                        sp.skip.insert(j);
                        last = lr.end() as isize;
                        continue;
                    }
                }
            }
            if bases[j] != toks[j].w {
                continue;
            }
            if let Some(ll) = a.label_before.search_in(line, s.saturating_sub(24), s) {
                let (la, lb) = ll.span(1).unwrap_or((ll.start(), ll.start()));
                let lab = st(&line[la..lb]);
                if self.people.contains(&lab)
                    && !(j + 1 < n && self.free(sc, &sp, j + 1, Free::default()) && toks[j + 1].st == e + 1 && line[e] == ' ')
                {
                    let gap = &line[lb..s];
                    let solo = blank(&line[..ll.start()]) && blank(&line[e..]);
                    if gap.contains(&'+') || gap.contains(&'&') || solo || self.ad_ctx() {
                        sp.out.push(dec(ll.start(), e, &lab, &bases[j], "join", ""));
                        sp.skip.insert(j);
                        last = e as isize;
                    }
                }
            }
        }
        sp.out
    }

    // ------------------------------------------------------------------ _scan
    fn emit(&mut self, sc: &mut Sc, s: usize, e: usize, k: &str, disp: &str, act: &'static str, why: &str) {
        let a = self.a.clone();
        let d0 = split_ws(disp);
        let first = d0.first().map(|x| a.key(x)).unwrap_or_default();
        if !self.participant(self.by_key.get(&first).map(|x| x.as_str())) {
            let lm = a.landmark(sc.line, s, e, None);
            if lm == Lm::Yes {
                return;
            }
            if lm == Lm::Unclear && self.counting {
                self.place_unclear();
            }
        }
        sc.out.push(dec(s, e, k, disp, act, why));
    }

    fn pfull(&self, sc: &Sc, j: usize, people: bool) -> bool {
        let a = &self.a;
        let mut parts: Vec<(usize, usize, String)> = Vec::new();
        for t in sc.toks.iter().skip(j).take(4) {
            if let Some(p) = parts.last() {
                if !blank(&sc.line[p.1.min(t.st)..t.st]) {
                    break;
                }
            }
            let tb = apos_head(&t.w).to_string();
            parts.push((t.st, t.st + clen(&tb), tb.clone()));
            let lab = if parts.len() > 1 {
                self.by_key.get(&a.key(&parts.iter().map(|p| p.2.as_str()).collect::<Vec<_>>().join(" ")))
            } else {
                None
            };
            if self.participant(lab.map(|x| x.as_str())) && !(people && lab.map_or(false, |l| *l == self.code)) {
                return true;
            }
            if tb != t.w {
                break;
            }
        }
        false
    }

    fn sector_line(&self, sc: &mut Sc) -> bool {
        if sc.sec.is_none() {
            sc.sec = Some(sc.keys.iter().any(|x| self.a.is_strong_sector(x)));
        }
        sc.sec.unwrap()
    }

    fn title_case_line(&self, sc: &mut Sc) -> bool {
        if sc.tcl.is_none() {
            let a = &self.a;
            let ws: Vec<&String> = sc.toks.iter().zip(&sc.keys).skip(1)
                .filter(|(t, kk)| clen(&t.w) >= 2 && first_alpha(&t.w) && !a.takvim.contains(*kk) && !a.lists.g.contains(*kk)
                    && !a.lists.f.contains(*kk) && !self.by_key.contains_key(*kk))
                .map(|(t, _)| &t.w).collect();
            sc.tcl = Some(ws.len() >= 4 && ws.iter().filter(|w| first_upper(w)).count() * 2 > ws.len());
        }
        sc.tcl.unwrap()
    }

    /// Token `x` (key `title`) may be another word than the title, by the word after it: 'beyin ameliyatı' (issue #40).
    fn unsure_title(&self, sc: &Sc, x: usize, title: &str) -> bool {
        match sc.toks.get(x + 1) {
            Some(t) if blank(&sc.line[sc.toks[x].en.min(t.st)..t.st]) => {
                self.a.hon_name_unsure.full_s(&format!("{title} {}", self.a.key(apos_head(&t.w))))
            }
            _ => false,
        }
    }

    fn surname_like(&mut self, sc: &mut Sc, nb: &str, nk: &str, k: &str, j: usize) -> u8 {
        let a = self.a.clone();
        let (g, f, al) = (&a.lists.g, &a.lists.f, &a.lists.a);
        if !first_upper(nb) || clen(nb) < 3 || a.takvim.contains(nk) || a.capword.contains(nk) || a.hon.full_s(nk)
            || a.hon_stop.contains(nk)
        {
            return 0;
        }
        if f.contains(nk) || (g.contains(nk) && !al.contains(nk)) || a.surname_sfx.has_s(nk) {
            return 1;
        }
        let own = nb == sc.toks[j].w || !a.lcc;
        if !(g.contains(k) && !al.contains(k) && own) || clen(nb) < 4 || a.ordinary(nk) {
            return 0;
        }
        if !a.lcc {
            return if !is_upper(nb) && !a.lists.c.contains(nk) && !self.title_case_line(sc) { 2 } else { 0 };
        }
        let e = sc.toks[j].st + clen(nb);
        let cnext = j + 1 < sc.n && a.contact.contains(&sc.keys[j + 1]) && blank(&sc.line[e.min(sc.toks[j + 1].st)..sc.toks[j + 1].st]);
        if !(cnext || a.surname_pos.match_at(sc.line, e).is_some() || {
            let h = a.k.hws.match_at(sc.line, e).map_or(e, |m| m.end());
            a.phone_ctx.match_at(sc.line, h).is_some()
        }) {
            return 0;
        }
        if a.lists.gcap.contains(k) && !is_upper(nb) && !a.lists.c.contains(nk) {
            return 2;
        }
        if cnext || self.sector_line(sc) || self.ad_ctx() { 2 } else { 0 }
    }

    /// `pair`: given name + surname (+ a capitalized third part) -> next token index
    fn pair(&mut self, sc: &mut Sc, i: usize, s: usize, nxt: usize, nb: &str, why: &str, weak: bool) -> usize {
        let a = self.a.clone();
        let (g, f) = (&a.lists.g, &a.lists.f);
        let nt = sc.toks[nxt].clone();
        let mut end = nt.st + clen(nb);
        let mut j = i + 1;
        if nt.w == nb && j < sc.n && blank(&sc.line[end.min(sc.toks[j].st)..sc.toks[j].st]) {
            let tj = sc.toks[j].clone();
            let tb = apos_head(&tj.w).to_string();
            let tk = a.key(&tb);
            if first_upper(&tb) && clen(&tb) >= 3 && !is_upper(&tb) && !a.hon_stop.contains(&tk) && !a.takvim.contains(&tk)
                && !a.capword.contains(&tk) && !a.hon.full_s(&tk) && (!g.contains(&tk) || f.contains(&tk))
                && a.inst_any.match_at(&cv(&tk), 0).is_none() && a.inst_cap.match_at(&cv(&tk), 0).is_none() && !self.pfull(sc, j, false)
            {
                end = tj.st + clen(&tb);
                j += 1;
            }
        }
        let disp = st(&sc.line[s..end]);
        self.emit(sc, s, end, &a.key(&disp), &join_ws(&disp), if weak { "ctx" } else { "rx" }, why);
        j
    }

    /// Is the unit name at token `j` a duration ('LOGO 2 SANİYE EKRANDA'), not a person? Only after a thing that lasts (an
    /// allow list), a number and the bare unit, and before a duration word; with minutes in between ('VİDEO 2 DAKİKA 5
    /// SANİYE') the end of the line will do. Everything else is a name: a number also stands before a person ('34 ABC 123
    /// Saniye sürecek', 'Toplantı odası 2 Saniye içinde', a numbered list).
    fn duration(&self, sc: &Sc, j: usize, nxt: Option<usize>) -> bool {
        let a = &self.a;
        let numbered = |i: usize| i > 0 && sc.bases[i] == sc.toks[i].w
            && a.k.number_gap.fullmatch_in(sc.line, sc.toks[i - 1].en, sc.toks[i].st).is_some();
        if !a.unit_names.contains(&sc.keys[j]) || !numbered(j) {
            return false;
        }
        let minutes = a.unit_before.contains(&sc.keys[j - 1]) && numbered(j - 1);
        let subject = &sc.keys[if minutes { j - 2 } else { j - 1 }];
        if !a.unit_subjects.contains(subject) || self.by_key.contains_key(subject) {
            return false;
        }
        match nxt {
            Some(x) => a.unit_after.contains(&sc.keys[x]) && !self.by_key.contains_key(&sc.keys[x]),
            None => minutes && blank(&sc.line[sc.toks[j].en..]),
        }
    }

    /// Up to three capitalised words from token `x` that are a name because of the words before them (issue #5): 'Ask for
    /// Kowalczyk', 'tell Zorvelt'. -> (end, next token, one of the words is an ordinary word too or only `name_after` stands
    /// before it). After `name_ask` a listed surname or a word of no list, after `name_after` ('from') a listed surname that
    /// is nothing else. Not a trade name: 'call Ordway Freight'.
    fn asked_name(&self, sc: &Sc, x: usize) -> Option<(usize, usize, bool)> {
        let a = &self.a;
        let s = sc.toks[x].st;
        if sc.out.last().map_or(false, |d| d.en > s) {
            return None;
        }
        let asked = a.name_ask.search_in(sc.line, s.saturating_sub(80), s).is_some();
        if !asked && a.name_after.search_in(sc.line, s.saturating_sub(80), s).is_none() {
            return None;
        }
        let (mut end, mut j, mut unsure) = (s, x, !asked);
        while j < sc.n && j < x + 3 {
            let (t, b, k) = (&sc.toks[j], &sc.bases[j], &sc.keys[j]);
            if (j > x && !is_sp(sc.line, end, t.st)) || t.men || !first_upper(b) || clen(b) < 3 || a.lists.g.contains(k)
                || self.by_key.contains_key(k) || a.name_ask_stop.contains(k)
            {
                break;
            }
            let word = a.lists.c.contains(k);
            let listed = a.lists.f.contains(k) && !a.lists.p.contains_key(k) && !a.ordinary(k);
            if !(listed && (asked || !word) || asked && !is_upper(b) && a.unlisted(k) && !a.ordinary(k)) {
                break;
            }
            unsure |= word;
            end = t.st + clen(b);
            j += 1;
            if *b != t.w {
                break;
            }
        }
        if j == x || (j < sc.n && blank(&sc.line[end.min(sc.toks[j].st)..sc.toks[j].st])
            && (a.legal_k.contains(&sc.keys[j]) || a.is_sector(&sc.keys[j])))
        {
            return None;
        }
        Some((end, j, unsure))
    }

    /// Is token `x`, a name that is an everyday word too, joined to a name ('Pat and Chris both said yes', issue #5)? That is
    /// a given name that is no word, a name the chat knows, or a person label. 'Grace and Hope are virtues' has none.
    fn joined_name(&self, sc: &Sc, x: usize) -> bool {
        let a = &self.a;
        if sc.bases[x] != sc.toks[x].w {
            return false;
        }
        let at = match a.name_join.match_at(sc.line, sc.toks[x].en) {
            Some(m) => m.end(),
            None => return false,
        };
        if a.label_at.match_at(sc.line, at).is_some() {
            return true;
        }
        (x + 1..sc.n.min(x + 3)).find(|j| sc.toks[*j].st == at).map_or(false, |j| {
            let k = &sc.keys[j];
            first_upper(&sc.bases[j]) && clen(&sc.bases[j]) >= 2 && !a.takvim.contains(k) && !a.capword.contains(k)
                && ((a.lists.g.contains(k) && !a.lists.a.contains(k)) || (self.by_key.contains_key(k) && !self.title_only.contains(k)))
        })
    }

    /// Token `x`, an English given name that is an everyday word of the other language only ('Ben' is Turkish for 'I'), before
    /// an English verb ('Ben said he would be late', issue #5). A verb that is also a word there ('is' is 'iş' without its
    /// cedilla) counts only before a word of the common list ('Ben is late', not 'Ben is yerindeyim').
    fn before_verb(&self, sc: &Sc, x: usize) -> bool {
        let a = &self.a;
        if !a.lists.x.contains(&sc.keys[x]) || !a.lists.gcap.contains(&sc.keys[x]) || sc.bases[x] != sc.toks[x].w {
            return false;
        }
        let next = |i: usize| sc.toks.get(i + 1).filter(|t| t.st > sc.toks[i].en && blank(&sc.line[sc.toks[i].en..t.st]));
        let v = match next(x) {
            Some(t) if !first_upper(&t.w) => a.key(&t.w.replace('’', "'")),
            _ => return false,
        };
        a.name_verbs.contains(&v)
            || (a.name_verbs_unsure.contains(&v) && next(x + 1).is_some() && a.lists.c.contains(&sc.keys[x + 2]))
    }

    /// The full name that is all of the line, with or without a list number (issue #49)
    fn name_line(&self, sc: &Sc) -> Option<Dec> {
        let a = &self.a;
        // the rule belongs to the packs whose lower case can be a name; in a chat of another language it is off
        if !a.lcc || sc.line.len() > 120 || self.dom.as_ref().map_or(false, |d| !a.lists.lcc.contains(d))
            || !sc.line.iter().find(|c| crate::uni::is_alpha(**c)).map_or(false, |c| crate::uni::is_upper(*c))
        {
            return None;
        }
        let m = a.k.name_line.fullmatch(sc.line)?;
        let (s, e) = m.span(1)?;
        let disp = join_ws_c(&sc.line[s..e]);
        let k = a.key(&disp);
        if self.by_key.contains_key(&k) || (0..sc.n).any(|j| self.pfull(sc, j, false)) {
            return None;
        }
        let sure = self.dom.is_none() && a.p.code().contains('+');
        if !a.name_line(&split_ws(&disp), sure, &|p: &str| self.pkeys.contains(p)) {
            return None;
        }
        Some(dec(s, e, &k, &disp, "rx", NAME_LINE))
    }

    /// `_scan` -> decisions of one line
    pub fn scan(&mut self, line: &[char]) -> Vec<Dec> {
        let a = self.a.clone();
        let (g, f, al) = (&a.lists.g, &a.lists.f, &a.lists.a);
        let empty: HashSet<String> = HashSet::new();
        let dom_x: &HashSet<String> = self.dom.as_ref().and_then(|d| a.lists.xo.get(d)).unwrap_or(&empty);
        let toks = a.tokens(line);
        let bases: Vec<String> = toks.iter().map(|t| apos_head(&t.w).to_string()).collect();
        let keys: Vec<String> = bases.iter().map(|b| a.key(b)).collect();
        let n = toks.len();
        let mut sc = Sc { line, toks, bases, keys, n, out: Vec::new(), sec: None, tcl: None };
        let mut spec = self.special(&sc);
        let cal = |k: &str| a.takvim.contains(k) || a.capword.contains(k);

        let mut mo: Option<(usize, usize)> = None;
        if let Some(sign_off) = &a.sign_off {
            if n == 1 && self.prev_line.as_ref().map_or(false, |p| !p.is_empty() && a.sign_alone.full_s(p)) {
                mo = a.sign_lone.fullmatch(line).and_then(|m| a.sign_lone.named(&m, "w"));
            } else if (2..=4).contains(&n) {
                mo = sign_off.fullmatch(line).and_then(|m| sign_off.named(&m, "w"));
            }
        }
        if let Some((ws, we)) = mo {
            let w = st(&line[ws..we]);
            let wk = a.key(&w);
            if !is_upper(&w) && (n > 1 || first_upper(&w)) && !self.by_key.contains_key(&wk) && !a.lists.c.contains(&wk)
                && !a.ordinary(&wk) && !a.sayin_stop.contains(&wk) && !a.sayin.contains(&wk) && !a.hon.full_s(&wk)
            {
                self.emit(&mut sc, ws, we, &wk, &w, "ctx", "signature");
            }
        }
        let mut i = 0;
        while i < n {
            let t = sc.toks[i].clone();
            let (s, en, w, ini, men) = (t.st, t.en, t.w.as_str(), t.ini, t.men);
            let base = sc.bases[i].clone();
            let k = sc.keys[i].clone();
            let blen = clen(&base);
            i += 1;
            if self.lazy.contains(&k) && (!self.capk.contains(&k) || first_upper(&base)) {
                let why = self.by_key.get(&k).and_then(|l| self.origin.get(l)).cloned().unwrap_or_else(|| "dictionary".to_string());
                self.emit(&mut sc, s - men as usize, s + blen, &k, &base, "rx", &why);
                continue;
            }
            let cap = first_upper(&base);
            if men {
                if !self.known(&k) && blen >= 2 && (cap || g.contains(&k) || f.contains(&k)) {
                    self.emit(&mut sc, s - 1, s + blen, &k, &base, "rx", "mention");
                }
                continue;
            }
            if a.sayin.contains(&k) {
                let mut run: Vec<String> = Vec::new();
                let (mut j, mut prev) = (i, en);
                while j < n && run.len() < 3 {
                    let tj = sc.toks[j].clone();
                    let gap = st(&line[prev.min(tj.st)..tj.st]);
                    let gap = strip(&gap);
                    if (gap != "" && gap != ".") || (!run.is_empty() && !gap.is_empty()) {
                        break;
                    }
                    let tb = apos_head(&tj.w).to_string();
                    let tk = a.key(&tb);
                    if !first_upper(&tb) || a.hon_stop.contains(&tk) || a.sayin_stop.contains(&tk) || a.hon.full_s(&tk)
                        || (a.takvim.contains(&tk) && !a.cal_names.contains(&tk)) || a.not_name_sfx.has_s(&tk) || self.known(&tk)
                        || clen(&tb) < 2
                    {
                        break;
                    }
                    prev = tj.st + clen(&tb);
                    j += 1;
                    let stop = tj.w != tb;
                    run.push(tb);
                    if stop {
                        break;
                    }
                }
                if !run.is_empty() {
                    let s0 = sc.toks[i].st;
                    let disp = st(&line[s0..prev]);
                    self.emit(&mut sc, s0, prev, &a.key(&disp), &disp, "rx", "honorific");
                    i = j;
                }
                continue;
            }
            // 'abide' and 'beyda' are names too, though they read as 'abi' and 'bey' with an ending
            if blen < 3 || (a.hon.full_s(&k) && !a.hon_name_look.contains(&k)) {
                continue;
            }
            let nxt: Option<usize> = if i < n && blank(&line[en.min(sc.toks[i].st)..sc.toks[i].st]) { Some(i) } else { None };
            let nb: String = nxt.map(|x| apos_head(&sc.toks[x].w).to_string()).unwrap_or_default();
            let nk = a.key(&nb);
            // issue #40: a name of no list that only the title after it shows; before 'müdür' (issue #49), which is no form
            // of address, also a listed name that is an everyday word ('deniz müdüre sor')
            // the word before, when only blanks are between: 'satın alma müdürü'
            let before: Option<&str> = if i >= 2 && blank(&line[sc.toks[i - 2].en.min(s)..s]) { Some(sc.keys[i - 2].as_str()) } else { None };
            let named = nxt.is_some() && (!g.contains(&k) || (al.contains(&k) && a.office_title(&nk)))
                && a.name_before_title(&base, &k, &nk, before);
            let doubt = named && !self.by_key.contains_key(&k) && self.unsure_title(&sc, i, &nk);
            let bare = named && !doubt;
            if !cap && !g.contains(&k) && !bare {
                if doubt {
                    // listed for review; the line is read again when the rest of the chat is known
                    self.emit(&mut sc, s, s + blen, &k, &base, "review", "honorific");
                }
                continue;
            }
            if self.mstart.contains(&k) && self.pfull(&sc, i - 1, true) {
                continue;
            }
            if self.by_key.contains_key(&k) {
                let sl = if cap && nxt.is_some() { self.surname_like(&mut sc, &nb, &nk, &k, i) } else { 0 };
                if sl != 0 && !self.known(&a.key(&format!("{base} {nb}"))) && !self.pfull(&sc, i, false) {
                    i = self.pair(&mut sc, i, s, nxt.unwrap(), &nb, "dictionary", sl == 2);
                    continue;
                }
                // a name that spreads capitalised only is still masked in lower case before its title
                if self.known(&k) && (cap || !bare) {
                    continue;
                }
            }
            if cap && g.contains(&k) && !al.contains(&k) && (!a.lcc || a.lists.gcap.contains(&k)) && !is_upper(&base) {
                if let Some(mc) = a.k.compound_surname.match_at(line, s + blen) {
                    let (ca, cb) = mc.span(1).unwrap_or((0, 0));
                    let g1 = st(&line[ca..cb]);
                    if a.k.apos_dash.split_s(&g1).iter().all(|x| first_upper(x)) && !self.known(&a.key(&g1)) {
                        let disp = st(&line[s..cb]);
                        self.emit(&mut sc, s, cb, &a.key(&disp), &disp, "ctx", "dictionary");
                        while i < n && sc.toks[i].st < cb {
                            i += 1;
                        }
                        continue;
                    }
                }
            }
            let mut sl = if g.contains(&k) && cap && !cal(&k) && nxt.is_some() { self.surname_like(&mut sc, &nb, &nk, &k, i) } else { 0 };
            if sl != 0 && ini && al.contains(&k) && g.contains(&nk) && !al.contains(&nk) && !a.lcc {
                sl = 0;
            }
            if sl == 0 && a.cal_names.contains(&k) && cap && nxt.is_some() && f.contains(&nk)
                && self.surname_like(&mut sc, &nb, &nk, &k, i) == 1
            {
                sl = 1;
            }
            if sl != 0 && !self.pfull(&sc, i, false) {
                i = self.pair(&mut sc, i, s, nxt.unwrap(), &nb, "dictionary", sl == 2);
                continue;
            }
            if nxt.is_some() && (bare || a.hon.full_s(&nk)) {
                if g.contains(&k) {
                    self.emit(&mut sc, s, s + blen, &k, &base, if al.contains(&k) { "ctx" } else { "rx" }, "honorific");
                } else if (cap || bare) && !a.hon_stop.contains(&k) && !a.takvim.contains(&k) && !a.hon_org.full_s(&nk) {
                    // at the start of a sentence a capital says nothing: without the title rule the word is only listed
                    let unsure = cap && ini && !f.contains(&k);
                    let act = if unsure && self.capparts.contains_key(&k) {
                        "ctx"
                    } else if unsure && !bare {
                        "review"
                    } else {
                        "rx"
                    };
                    let only_title = bare && (!cap || (unsure && act == "rx"));
                    self.emit(&mut sc, s, s + blen, &k, &base, act, if only_title { TITLE_BARE } else { "honorific" });
                }
                continue;
            }
            // an initial before a listed surname, and before a word of no list (issue #5); in a chat of several languages
            // unless a language whose names can be lower case prevails
            let surname = if a.cap_rules() && !self.dom.as_ref().map_or(false, |d| a.lists.lcc.contains(d)) {
                // 'plan B. Invoices follow': the letter (token i - 2) belongs to the word before it
                f.contains(&k) || (a.unlisted(&k) && !(i >= 3 && a.letter_words.contains(&sc.keys[i - 3])))
            } else {
                f.contains(&k) && !a.lcc
            };
            if cap && surname && !is_upper(&base) && s >= 3 {
                if let Some(ib) = a.k.initial_before.search_in(line, 0, s) {
                    let s0 = ib.span(1).map_or(ib.start(), |x| x.0);
                    let disp = st(&line[s0..s + blen]);
                    self.emit(&mut sc, s0, s + blen, &a.key(&disp), &disp, "ctx", "dictionary");
                    continue;
                }
            }
            if cap && !g.contains(&k) && a.cap_rules() {
                if let Some((end, j, unsure)) = self.asked_name(&sc, i - 1) {
                    let disp = join_ws_c(&line[s..end]);
                    let (act, why) = if unsure { ("ctx", "dictionary") } else { ("rx", TITLE_BARE) };
                    self.emit(&mut sc, s, end, &a.key(&disp), &disp, act, why);
                    i = j;
                    continue;
                }
            }
            if !g.contains(&k) || a.takvim.contains(&k)
                || (w != base && a.contraction.contains(&a.key(&w.chars().skip(blen + 1).collect::<String>())))
            {
                continue;
            }
            if self.duration(&sc, i - 1, nxt) {
                continue;
            }
            let prv: Option<usize> = if i >= 2 && blank(&line[sc.toks[i - 2].en.min(s)..s]) { Some(i - 2) } else { None };
            let mut titled = [prv, nxt].iter().flatten().any(|x| {
                let tw = &sc.toks[*x].w;
                let tk = a.key(apos_head(tw));
                first_upper(tw) && (!g.contains(&tk) || al.contains(&tk))
            });
            if a.capword.contains(&k) {
                titled = true;
            }
            let near_known = |z: &Anonymizer, sc: &Sc| [prv, nxt].iter().flatten()
                .map(|x| a.key(apos_head(&sc.toks[*x].w)))
                .any(|k| z.by_key.contains_key(&k) && !z.title_only.contains(&k));
            if !al.contains(&k) && !cap && a.lists.c.contains(&k) && (!a.lcc || a.lists.lw.contains(&k)) {
                self.emit(&mut sc, s, s + blen, &k, &base, "review", "dictionary");
            } else if !al.contains(&k) {
                self.emit(&mut sc, s, s + blen, &k, &base, "rx", "dictionary");
            } else if cap && !is_upper(&base) && (w != base || (!ini && !titled && !dom_x.contains(&k))) {
                self.emit(&mut sc, s, s + blen, &k, &base, "ctx", "dictionary");
            } else if cap && !is_upper(&base) && a.cap_rules() && (self.joined_name(&sc, i - 1) || self.before_verb(&sc, i - 1)) {
                self.emit(&mut sc, s, s + blen, &k, &base, "ctx", "dictionary");
            } else if self.compiled && cap && self.word_people.contains(&k) && !dom_x.contains(&k) && (self.dom.is_some() || !a.lists.x.contains(&k))
                && !(a.filler.contains(&k) && a.filler.contains(&nk))
            {
                // issue #9: at the start of a sentence a capital says nothing, but the chat shows elsewhere that it is a person
                // (but 'Sabit Hat' is a landline, whoever is called Sabit).
                // Not in the first scan: its finds are put in before the learned names, and the word alone would hide the full
                // name that begins with it.
                self.emit(&mut sc, s, s + blen, &k, &base, "ctx", "dictionary");
            } else if !cap && (w != base || (a.lcc && !a.lists.x.contains(&k) && near_known(self, &sc))) {
                self.emit(&mut sc, s, s + blen, &k, &base, "ctx", "dictionary");
            } else {
                self.emit(&mut sc, s, s + blen, &k, &base, "review", "dictionary");
            }
        }
        if spec.is_empty() {
            spec.extend(self.name_line(&sc));
        }
        if spec.is_empty() { sc.out } else { a.merge(line, &spec, &sc.out) }
    }
}
