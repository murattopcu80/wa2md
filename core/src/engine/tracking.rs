//! Tracking parameters of a link query (issue #10): their values can tell who shared a link, so key and value are removed
//! from the link before anything else reads the text. They are not passwords: nothing is labelled or counted. Everything
//! else in a query is left to the masking rules, and a parameter whose removal could keep a rule from masking what follows
//! stays (`binds`).

use super::patterns::Active;
use crate::plain::{self, Plain};
use crate::uni;
use std::borrow::Cow;

/// Parameter names, compared without case
const NAMES: [&str; 17] = ["igsh", "igshid", "fbclid", "gclid", "gbraid", "wbraid", "dclid", "msclkid", "ttclid", "twclid",
                           "li_fat_id", "yclid", "mc_eid", "mc_cid", "_hsenc", "_hsmi", "mkt_tok"];
/// `si` is a tracking parameter on these hosts and their subdomains only
const SI_HOSTS: [&str; 5] = ["youtube.com", "youtu.be", "youtube-nocookie.com", "spotify.com", "spotify.link"];

/// How far behind a value a rule that starts in it is followed
const REACH: usize = 80;

/// A link does not go past a blank, an angle bracket or a double quote
fn ends_link(c: char) -> bool {
    uni::is_space(c) || matches!(c, '<' | '>' | '"' | '\u{201c}' | '\u{201d}')
}

fn starts_scheme(c: &[char]) -> Option<usize> {
    ["http://", "https://"].iter().find(|s| c.len() >= s.len() && s.chars().zip(c).all(|(a, b)| a == b.to_ascii_lowercase())).map(|s| s.len())
}

thread_local! {
    static OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test hook (not reachable through `api::call` or the C ABI): links keep their tracking parameters, so that a test can
/// compare with the masking alone.
pub fn off_for_test(off: bool) {
    OFF.with(|x| x.set(off));
}

/// The text as it stands, where what is read (`c` below) is its plain form
type Stands<'a> = Option<(&'a [char], &'a Plain)>;

/// The end of a tracking value that starts at `from`: these values are letters, digits, `-_.=%+`; at anything that can
/// start something else they end, and what follows is read as before.
fn value_end(c: &[char], from: usize) -> usize {
    let mut e = from;
    while e < c.len() && !ends_link(c[e]) && !"&#,;|()[]{}'`\u{2018}\u{2019}\u{ab}\u{bb}".contains(c[e])
        && !(e > from && starts_scheme(&c[e..]).is_some()) {
        e += 1;
    }
    // punctuation of the sentence around the link
    while e > from && ".:!?\u{2026}*~".contains(c[e - 1]) {
        e -= 1;
    }
    e
}

impl Active {
    /// `s` without the tracking parameters of its links
    pub fn drop_tracking<'a>(&self, s: &'a str) -> Cow<'a, str> {
        if !s.contains(['?', '\u{ff1f}', '\u{fe56}']) || OFF.with(|x| x.get()) {
            return Cow::Borrowed(s);
        }
        let o: Vec<char> = s.chars().collect();
        // a link with characters that show nothing is read as a person reads it (issue #37)
        let p = plain::plain(&o, plain::Form::Composed);
        let cuts = self.tracking_cuts(p.as_ref().map_or(&o, |p| &p.c), p.as_ref().map(|p| (&o[..], p)));
        if cuts.is_empty() {
            return Cow::Borrowed(s);
        }
        let mut out = String::with_capacity(s.len());
        let mut pos = 0;
        for (a, b) in cuts {
            let (a, b) = p.as_ref().map_or((a, b), |p| plain::origin(&o, p, a, b));
            out.extend(&o[pos..a.max(pos)]);
            pos = b.max(pos);
        }
        out.extend(&o[pos..]);
        Cow::Owned(out)
    }

    /// The places of `c` to remove, in the order of the text
    fn tracking_cuts(&self, c: &[char], stands: Stands) -> Vec<(usize, usize)> {
        let mut cuts = Vec::new();
        // where the run without blanks starts, and where its part after the last `?` or `#` starts
        let (mut word, mut part) = (0, 0);
        for (i, x) in c.iter().enumerate() {
            if ends_link(*x) {
                (word, part) = (i + 1, i + 1);
            } else if *x == '?' || *x == '#' {
                if *x == '?' {
                    if let Some(host) = self.link_host(&c[part..i], part > word) {
                        self.query_cuts(c, stands, i, &host, &mut cuts);
                    }
                }
                part = i + 1;
            }
        }
        cuts
    }

    /// The host, if `head` (the text before a `?`) is a link: with a scheme, or `www.` or a bare `host.tld` form. After
    /// an earlier `?` or `#` of the same run only a new link with a scheme counts.
    fn link_host(&self, head: &[char], later: bool) -> Option<String> {
        let scheme = (0..head.len()).rev().find_map(|i| starts_scheme(&head[i..]).map(|n| i + n));
        let host: String = match scheme {
            Some(from) => {
                let rest: String = head[from..].iter().take_while(|c| **c != '/').collect();
                rest.rsplit('@').next().unwrap_or("").to_string()
            }
            None if later => return None,
            None => {
                let m = self.k.link_bare.search(head)?;
                head[m.start()..m.end()].iter().collect()
            }
        };
        let host = host.split(':').next().unwrap_or("").trim_end_matches('.').to_ascii_lowercase();
        if host.is_empty() { None } else { Some(host) }
    }

    /// The query that starts after the `?` at `q`
    fn query_cuts(&self, c: &[char], stands: Stands, q: usize, host: &str, cuts: &mut Vec<(usize, usize)>) {
        let si = SI_HOSTS.iter().any(|h| host.strip_suffix(h).map_or(false, |x| x.is_empty() || x.ends_with('.')));
        // (start, end, is it removed) of every parameter
        let mut all: Vec<(usize, usize, bool)> = Vec::new();
        let mut i = q + 1;
        loop {
            let mut eq = i;
            while eq < c.len() && !ends_link(c[eq]) && !matches!(c[eq], '=' | '&' | '#') {
                eq += 1;
            }
            let name: String = c[i..eq].iter().collect::<String>().to_ascii_lowercase();
            let mut gone = c.get(eq) == Some(&'=') && (NAMES.contains(&name.as_str()) || si && name == "si");
            let mut end = eq;
            if gone {
                end = value_end(c, eq + 1);
                // a character that shows nothing can end a word where the plain form has none, so both forms are asked
                gone = !self.binds(c, eq + 1, end) && !stands.map_or(false, |(o, p)| {
                    let (a, b) = plain::origin(o, p, eq + 1, end);
                    self.binds(o, a, b)
                });
            }
            if !gone {
                end = eq;
                while end < c.len() && !ends_link(c[end]) && !matches!(c[end], '&' | '#') {
                    end += 1;
                }
            }
            if end > i {
                all.push((i, end, gone));
            }
            if c.get(end) != Some(&'&') {
                break;
            }
            i = end + 1;
        }
        if all.iter().all(|p| p.2) {
            // no query is left
            if let Some(last) = all.last() {
                cuts.push((q, last.1));
            }
            return;
        }
        // a removed parameter takes the `&` before it, the first ones the `&` after them
        let mut kept = false;
        for (n, &(start, end, gone)) in all.iter().enumerate() {
            if !gone {
                kept = true;
            } else if kept {
                cuts.push((all[n - 1].1, end));
            } else {
                cuts.push((start, all[n + 1].0));
            }
        }
    }

    /// Does a masking rule that starts in the value `v..e` reach what follows it? Then the value is no tracking value and
    /// the rules see it as before: a password keyword with its value (on this line or the next ones), `Bearer`, a one-time
    /// code word, a phone number, IBAN or plate that goes on.
    fn binds(&self, c: &[char], v: usize, e: usize) -> bool {
        let line_end = c[v..].iter().position(|x| *x == '\n').map_or(c.len(), |n| v + n);
        // what a rule needs after the value is short: a line with many links must not be read once for each
        let (tail, n) = (&c[v..line_end.min(e + REACH)], e - v);
        let filled = |x: &[char]| x.iter().any(|c| !uni::is_space(*c));
        self.otp_kw.has(&c[v..e])
            || self.kw_rx.search(tail).map_or(false, |m| m.start() < n && filled(&tail[m.end()..]))
            || v + tail.len() == line_end && self.kw_end.search(tail).map_or(false, |m| m.start() < n) && filled(&c[line_end..])
            || [&self.k.bearer, &self.phone_rx, &self.iban_rx, &self.plaka_rx].iter()
                .any(|r| r.find_iter(tail).iter().any(|m| m.start() < n && m.end() > n))
    }
}
