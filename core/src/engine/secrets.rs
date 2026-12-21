//! Password / secret heuristics: `_cred_like`, `_mask_tok`, `_next_line_value`, `_cred_line`.

use super::patterns::{Active, EDGE};
use crate::pystr::*;
use crate::uni;
use std::collections::BTreeSet;

pub type Sink = BTreeSet<String>;

impl Active {
    /// `_cred_like(tok, digits)` (digits 0 = False)
    pub fn cred_like(&self, tok: &str, digits: u32) -> bool {
        let core = strip_of(tok, EDGE);
        let k = &self.k;
        if k.wa_media.full_s(core) {
            return false;
        }
        if digits != 0 && k.digits_full(digits, core) {
            return true;
        }
        if core.chars().count() < 6 || core.contains("://") || lower(core).starts_with("www.")
            || core.starts_with('[') || core.starts_with('#') || core.starts_with('@')
        {
            return false;
        }
        let cc = cv(core);
        if self.not_secret.fullmatch(&cc).is_some() || k.email.fullmatch(&cc).is_some() {
            return false;
        }
        if [&self.phone_rx, &self.plaka_rx, &self.tckn_rx, &self.iban_rx].iter().any(|r| r.fullmatch(&cc).is_some()) {
            return false;
        }
        let low = cc.iter().any(|c| uni::is_lower(*c));
        let mut up = cc.iter().any(|c| uni::is_upper(*c));
        let dig = cc.iter().any(|c| uni::is_digit(*c));
        let sym = cc.iter().any(|c| !uni::is_alnum(*c) && *c != '\'' && *c != '’');
        if cc.iter().all(|c| uni::is_alpha(*c)) && !cc[1..].iter().any(|c| uni::is_upper(*c)) {
            up = false;
        }
        (low as u8 + up as u8 + dig as u8 + sym as u8) >= 2
    }

    /// `_mask_tok`
    pub fn mask_tok(&self, tok: &str, sink: Option<&mut Sink>) -> String {
        let core = rstrip_of(tok, ".,;");
        if let Some(s) = sink {
            if self.cred_like(core, 4) {
                s.insert(strip_of(core, EDGE).to_string());
            }
        }
        format!("{}{}", self.p.labels.mask("password"), &tok[core.len()..])
    }

    /// `_next_line_value`
    pub fn next_line_value(&self, line: &str) -> bool {
        let t = strip(line);
        let e = strip_of(t, EDGE);
        t.chars().count() >= 4 && !t.chars().any(uni::is_space) && !t.contains("://") && !t.starts_with('[')
            && !t.starts_with('#') && !self.k.email.full_s(t) && !self.stop.contains(&self.key(e))
            && !self.k.wa_media.full_s(e)
    }

    /// `_cred_line` -> (line, a value is expected on the next line)
    pub fn cred_line(&self, line: &str, sink: &mut Sink) -> (String, bool) {
        let k = &self.k;
        let mut l = cv(line);
        if k.bearer.has(&l) {
            let src = l.clone();
            l = k.bearer.sub(&src, |m| {
                let (a, b) = m.span(1).unwrap_or((m.start(), m.start()));
                let mut o = src[a..b].to_vec();
                o.extend(self.mask_tok(&st(&src[b..m.end()]), Some(sink)).chars());
                o
            });
        }
        for rx in [&k.secret, &k.random] {
            if rx.has(&l) {
                let src = l.clone();
                l = rx.sub(&src, |m| cv(&self.mask_tok(&st(&src[m.start()..m.end()]), Some(sink))));
            }
        }
        let mut spans: Vec<(usize, usize, String)> = Vec::new();
        let mut pos = 0;
        for m in self.kw_rx.find_iter(&l) {
            if m.start() < pos {
                continue;
            }
            let v = match k.nonspace.match_at(&l[m.end()..], 0) {
                Some(v) => v,
                None => continue,
            };
            let tok = st(&l[m.end()..m.end() + v.end()]);
            let sep = self.kw_rx.text(&m, &l, "sep");
            let loose = sep.contains(':') || sep.contains('=');
            let core = strip_of(&tok, EDGE);
            if self.kw_any.full_s(core) || tok.contains("://") || tok.starts_with('[') || self.stop.contains(&self.key(core))
                || k.wa_media.full_s(core)
            {
                continue;
            }
            let digits = if self.key_c(&l[m.start()..m.end()]).starts_with(self.p.s("pin_word")) { 4 } else { 0 };
            if if loose { core.chars().count() >= 3 } else { self.cred_like(&tok, digits) } {
                let n = tok.chars().count();
                spans.push((m.end(), m.end() + n, tok));
                pos = m.end() + n;
            }
        }
        for (a, b, tok) in spans.iter().rev() {
            let mut n = l[..*a].to_vec();
            n.extend(self.mask_tok(tok, Some(sink)).chars());
            n.extend_from_slice(&l[*b..]);
            l = n;
        }
        if self.otp_kw.has(&l) {
            let ph: Vec<(usize, usize)> = if k.phone_q.has(&l) {
                self.phone_rx.find_iter(&l).iter().map(|m| (m.start(), m.end())).collect()
            } else {
                Vec::new()
            };
            let src = l.clone();
            let code = cv(self.p.labels.mask("code"));
            l = self.otp_num.sub(&src, |mo| {
                if ph.iter().any(|(a, b)| *a <= mo.start() && mo.start() < *b) {
                    src[mo.start()..mo.end()].to_vec()
                } else {
                    code.clone()
                }
            });
        }
        let pending = spans.is_empty() && self.kw_end.has(&l);
        (st(&l), pending)
    }
}
