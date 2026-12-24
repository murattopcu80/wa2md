//! Name-rule helpers: `_tokens`, `_merge`, `_overlaps`, `_landmark`, `_route`, `_ad_line`.

use super::patterns::{Active, ROUTE_GAP};
use crate::pystr::*;
use crate::uni;

#[derive(Clone, Debug)]
pub struct Tok {
    pub st: usize,
    pub en: usize,
    pub w: String,
    pub ini: bool,
    pub men: bool,
}

/// A decision of `_scan`: (start, end, key, display, action, reason).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Dec {
    pub st: usize,
    pub en: usize,
    pub k: String,
    pub disp: String,
    pub act: &'static str,
    pub why: String,
}

pub fn dec(st: usize, en: usize, k: &str, disp: &str, act: &'static str, why: &str) -> Dec {
    Dec { st, en, k: k.to_string(), disp: disp.to_string(), act, why: why.to_string() }
}

/// `why` of a name that only the title after it shows (issue #40), or a word like 'ask for' before it (issue #5; both
/// counted as "honorific"): it spreads in its capitalised
/// forms only, and the first scan learns it after all other evidence, so no other label changes
pub const TITLE_BARE: &str = "honorific_bare";

/// `why` of a full name alone in a line (issue #49; counted as "dictionary"): without a known name in it, it spreads in its
/// capitalised forms only; the first scan learns it after all other evidence, like `TITLE_BARE`
pub const NAME_LINE: &str = "name_line";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lm {
    Yes,
    No,
    Unclear,
}

fn act_rank(a: &str) -> u8 {
    match a {
        "company" => 4,
        "join" => 3,
        "rx" => 2,
        "ctx" => 1,
        _ => 0,
    }
}

/// `_overlaps`
pub fn overlaps(sorted_spans: &[Dec], d: &Dec) -> bool {
    let i = sorted_spans.partition_point(|x| x.st < d.en);
    i > 0 && sorted_spans[i - 1].en > d.st
}

impl Active {
    /// `_tokens`
    pub fn tokens(&self, line: &[char]) -> Vec<Tok> {
        let mut out = Vec::new();
        let mut prev_end: Option<usize> = None;
        let n = line.len();
        for m in self.k.word.find_iter(line) {
            let (s, e) = (m.start(), m.end());
            let b = if s > 0 { Some(line[s - 1]) } else { None };
            let a = if e < n { Some(line[e]) } else { None };
            let a2 = if e + 1 < n { Some(line[e + 1]) } else { None };
            let men = b == Some('@') && (s < 2 || !(uni::is_alnum(line[s - 2]) || "._-+".contains(line[s - 2])));
            let w = st(&line[s..e]);
            if (!men && b.map_or(false, |c| uni::is_alnum(c) || "/@#_.-\\".contains(c)))
                || a.map_or(false, |c| uni::is_alnum(c) || "/@_\\".contains(c))
                || (a.map_or(false, |c| ".-".contains(c)) && a2.map_or(false, uni::is_alnum))
                || (w == self.person_word && self.label_after.match_at(line, e).is_some())
            {
                prev_end = Some(e);
                continue;
            }
            let ini = match prev_end {
                None => true,
                Some(p) => self.k.gap_ini.has(&line[p.min(s)..s]),
            };
            out.push(Tok { st: s, en: e, w, ini, men });
            prev_end = Some(e);
        }
        out
    }

    /// `_merge`
    pub fn merge(&self, line: &[char], spec: &[Dec], out: &[Dec]) -> Vec<Dec> {
        let marks: Vec<Dec> = spec.iter().filter(|d| d.act == "mark").cloned().collect();
        let mut masks: Vec<Dec> = spec.iter().chain(out.iter()).filter(|d| d.act != "mark" && d.act != "review").cloned().collect();
        masks.sort_by(|a, b| a.st.cmp(&b.st).then(b.en.cmp(&a.en)));
        let mut res: Vec<Dec> = Vec::new();
        let mut learn: Vec<Dec> = Vec::new();
        for d in masks {
            if res.is_empty() || d.st >= res[res.len() - 1].en {
                res.push(d);
                continue;
            }
            let li = res.len() - 1;
            let p = res[li].clone();
            if d.en <= p.en {
                if p.st == d.st && p.en == d.en && p.act == "rx" && d.act == "rx" && p.why == "signature" {
                    res[li] = d;
                    continue;
                }
                if d.act == "rx" && !(p.act == "rx" && p.st == d.st && p.en == d.en && p.why == d.why) {
                    learn.push(Dec { act: "learn", ..d.clone() });
                }
                continue;
            }
            // max(key=rank): the first of equals
            let top = if act_rank(d.act) > act_rank(p.act) { d.clone() } else { p.clone() };
            for x in [&p, &d] {
                if x.act == "rx" && top.act != "rx" {
                    learn.push(Dec { act: "learn", ..x.clone() });
                }
            }
            let disp = join_ws_c(&line[p.st.min(d.en)..d.en]);
            let k = if top.act == "join" {
                top.k.clone()
            } else if top.act == "company" {
                String::new()
            } else {
                self.key(&disp)
            };
            res[li] = Dec { st: p.st, en: d.en, k, disp, act: top.act, why: top.why.clone() };
        }
        let rev: Vec<Dec> = out.iter().filter(|d| d.act == "review" && !overlaps(&res, d)).cloned().collect();
        let mut all: Vec<Dec> = res;
        all.extend(rev);
        all.extend(learn);
        all.extend(marks);
        all.sort_by(|a, b| a.st.cmp(&b.st));
        all
    }

    /// `_landmark`
    pub fn landmark(&self, text: &[char], s: usize, en: usize, end: Option<usize>) -> Lm {
        if self.lm_hz.has(&text[s.saturating_sub(12)..s]) {
            return Lm::Yes;
        }
        let end = end.unwrap_or(en);
        let cap = end == en && text.get(s).map_or(false, |c| uni::is_upper(*c));
        let mut pos = end;
        let mut mid: Vec<String> = Vec::new();
        for _ in 0..4 {
            let mo = match self.k.lm_next.match_at(text, pos) {
                Some(m) => m,
                None => return Lm::No,
            };
            let (a, b) = mo.span(1).unwrap_or((pos, pos));
            let w = st(&text[a..b]);
            if self.inst_word(&w) {
                if !(cap && first_upper(&w)) {
                    return Lm::Unclear;
                }
                if mid.is_empty() {
                    return Lm::Yes;
                }
                let mut chain: Vec<String> = split_ws(&st(&text[s..en])).iter().map(|t| self.key(t)).collect();
                chain.extend(mid[..mid.len() - 1].iter().cloned());
                return if chain.iter().all(|t| self.lists.a.contains(t) || !self.lists.g.contains(t)) { Lm::Yes } else { Lm::Unclear };
            }
            if !(cap && first_upper(&w)) {
                return Lm::No;
            }
            mid.push(self.key(&w));
            pos = mo.end();
        }
        Lm::No
    }

    /// `_ad_line`
    pub fn ad_line(&self, line: &str) -> bool {
        if line.contains(self.tel.as_str()) {
            return true;
        }
        let c = cv(line);
        (self.k.phone_q.has(&c) && self.phone_ctx.has(&c)) || self.contact_field.has(&c)
    }

    /// `_route_adjacent`
    pub fn route_adjacent(&self, s: &[char], start: usize, end: usize) -> bool {
        let mut ws = end;
        while ws < s.len() && ws < end + 6 && ROUTE_GAP.contains(s[ws]) {
            ws += 1;
        }
        if self.phone_ctx.match_at(s, ws).is_some() || self.route_contact.match_at(s, ws).is_some() {
            return true;
        }
        let mut pre = &s[start.saturating_sub(40)..start];
        while let Some(c) = pre.last() {
            if ROUTE_GAP.contains(*c) {
                pre = &pre[..pre.len() - 1];
            } else {
                break;
            }
        }
        let tel = cv(&self.tel);
        if pre.ends_with(&tel) || self.route_contact_end.has(pre) {
            return true;
        }
        pre.last().map_or(false, |c| uni::is_digit(*c)) && self.phone_ctx.find_iter(pre).iter().any(|mo| mo.end() == pre.len())
    }

    /// `_route`
    pub fn route(&self, s: &[char], start: usize, en: usize, end: usize) -> bool {
        if self.route_adjacent(s, start, end) {
            return false;
        }
        if self.route_load.match_at(s, end).is_some() {
            return true;
        }
        let g1 = |m: &super::rx::M| m.span(1).map(|(a, b)| st(&s[a..b])).unwrap_or_default();
        if let Some(mo) = self.k.route_post.match_at(s, end) {
            if self.route_place(&g1(&mo)) {
                return true;
            }
        }
        if let Some(mo) = self.k.route_pre.search_in(s, start.saturating_sub(40), start) {
            if self.route_place(&g1(&mo)) {
                return true;
            }
        }
        let k = self.key_c(&s[en.min(end)..end]);
        let sfx = lstrip_of(&k, "'\u{2019}");
        if self.route_from_k.iter().any(|x| x == sfx) {
            return self.route_to.search_in(s, end, end + 60).map_or(false, |mo| self.route_place(&g1(&mo)));
        }
        if self.route_to_k.iter().any(|x| x == sfx) {
            return self.route_from.find_iter_in(s, start.saturating_sub(60), start).last()
                .map_or(false, |mo| self.route_place(&g1(mo)));
        }
        false
    }
}
