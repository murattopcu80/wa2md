//! Thin wrapper over `pyre` (the Python `re` dialect): the only place of the engine that touches the pyre API.
//! Text is `&[char]`, all offsets are code points; `pos`/`endpos` are clamped like Python does.

use crate::pyre;
use crate::pystr::cv;

pub type M = pyre::Match;

pub struct Rx {
    re: pyre::Regex,
    pub src: String,
}

/// span of group `i` when it took part in the match
pub fn g(m: &M, i: usize) -> Option<(usize, usize)> {
    m.span(i)
}

impl Rx {
    pub fn new(p: &str) -> Result<Rx, String> {
        Ok(Rx { re: pyre::Regex::new(p, 0).map_err(|e| format!("regex: {e}"))?, src: p.to_string() })
    }

    pub fn new_i(p: &str) -> Result<Rx, String> {
        Ok(Rx { re: pyre::Regex::new(p, pyre::I).map_err(|e| format!("regex: {e}"))?, src: p.to_string() })
    }

    pub fn search(&self, t: &[char]) -> Option<M> {
        self.re.search(t, 0, t.len())
    }

    pub fn search_in(&self, t: &[char], pos: usize, endpos: usize) -> Option<M> {
        let e = endpos.min(t.len());
        if pos > e {
            return None;
        }
        self.re.search(t, pos, e)
    }

    pub fn has(&self, t: &[char]) -> bool {
        self.search(t).is_some()
    }

    pub fn has_s(&self, t: &str) -> bool {
        self.search(&cv(t)).is_some()
    }

    pub fn match_at(&self, t: &[char], pos: usize) -> Option<M> {
        if pos > t.len() {
            return None;
        }
        self.re.match_at(t, pos, t.len())
    }

    pub fn fullmatch(&self, t: &[char]) -> Option<M> {
        self.re.fullmatch(t, 0, t.len())
    }

    pub fn full_s(&self, t: &str) -> bool {
        self.fullmatch(&cv(t)).is_some()
    }

    pub fn fullmatch_in(&self, t: &[char], pos: usize, endpos: usize) -> Option<M> {
        let e = endpos.min(t.len());
        if pos > e {
            return None;
        }
        self.re.fullmatch(t, pos, e)
    }

    pub fn find_iter(&self, t: &[char]) -> Vec<M> {
        self.re.find_iter(t, 0, t.len())
    }

    pub fn find_iter_in(&self, t: &[char], pos: usize, endpos: usize) -> Vec<M> {
        let e = endpos.min(t.len());
        if pos > e {
            return Vec::new();
        }
        self.re.find_iter(t, pos, e)
    }

    /// `rx.sub(f, t)`
    pub fn sub<F: FnMut(&M) -> Vec<char>>(&self, t: &[char], mut f: F) -> Vec<char> {
        let ms = self.find_iter(t);
        if ms.is_empty() {
            return t.to_vec();
        }
        let mut out = Vec::with_capacity(t.len());
        let mut pos = 0;
        for m in &ms {
            out.extend_from_slice(&t[pos..m.start()]);
            out.extend(f(m));
            pos = m.end();
        }
        out.extend_from_slice(&t[pos..]);
        out
    }

    /// `rx.sub(rep, s)` with a literal replacement, on a `str`
    pub fn sub_lit(&self, s: &str, rep: &str) -> String {
        let r = cv(rep);
        self.sub(&cv(s), |_| r.clone()).into_iter().collect()
    }

    /// `rx.split(t)` (pattern without capture groups)
    pub fn split(&self, t: &[char]) -> Vec<Vec<char>> {
        let mut out = Vec::new();
        let mut pos = 0;
        for m in self.find_iter(t) {
            out.push(t[pos..m.start()].to_vec());
            pos = m.end();
        }
        out.push(t[pos..].to_vec());
        out
    }

    pub fn split_s(&self, s: &str) -> Vec<String> {
        self.split(&cv(s)).into_iter().map(|x| x.into_iter().collect()).collect()
    }

    /// `rx.split(s, 1)[0]`
    pub fn head_s(&self, s: &str) -> String {
        let t = cv(s);
        match self.search(&t) {
            Some(m) => t[..m.start()].iter().collect(),
            None => s.to_string(),
        }
    }

    pub fn gi(&self, name: &str) -> Option<usize> {
        self.re.group_index(name)
    }

    /// span of the named group (None: no such group or it did not take part)
    pub fn named(&self, m: &M, name: &str) -> Option<(usize, usize)> {
        self.re.group_index(name).and_then(|i| m.span(i))
    }

    /// text of the named group, "" when absent (Python: `m.group(name) or ""`)
    pub fn text(&self, m: &M, t: &[char], name: &str) -> String {
        match self.named(m, name) {
            Some((a, b)) => t[a..b].iter().collect(),
            None => String::new(),
        }
    }
}
