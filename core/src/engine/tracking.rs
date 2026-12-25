//! Tracking parameters of a link query (issue #10): their values can tell who shared a link, so key and value are removed
//! from the link. This is the last step, after all masks: characters are only taken out of the masked text, so nothing that
//! the masking hides can come back, and the masking itself sees the text as it was written (names it learns, passwords it
//! expects on the next line). The places are found in the text as written and carried over to the masked text (`plain::
//! changes`). A parameter stays as the masking left it when a mask covers a part of it together with other text, or when
//! its value is not one of these values. A second run over the result removes nothing more (but for a line built to need
//! more than the passes of `AGAIN`), and where a removal would bring the digits on its two sides together into one number,
//! its `?` or `&` stays between them (issue #47).
//!
//! The tab round runs its leak check a second time on the text as it was before the removal (`Before`, issues #64 and
//! #67): the check clears a find by the whole word or the whole digit run around it, and a removal that cuts such a find
//! leaves a rest that is no find any more (`igsh=abc125DENİZ` has the value `abc125DEN`: `İZ` is no name;
//! `igsh=12 34567`: `34567` is no number of seven digits). The removal itself does not look for finds: it says what it
//! took out, and the round is the stricter of the check on both texts (`tab::clear_leaks`).

use super::patterns::Active;
use crate::packs::Pack;
use crate::plain::{self, Change, LabelShapes};
use crate::uni;

/// Parameter names, compared without case
const NAMES: [&str; 17] = ["igsh", "igshid", "fbclid", "gclid", "gbraid", "wbraid", "dclid", "msclkid", "ttclid", "twclid",
                           "li_fat_id", "yclid", "mc_eid", "mc_cid", "_hsenc", "_hsmi", "mkt_tok"];
/// `si` is a tracking parameter on these hosts and their subdomains only
const SI_HOSTS: [&str; 5] = ["youtube.com", "youtu.be", "youtube-nocookie.com", "spotify.com", "spotify.link"];

thread_local! {
    static OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test hook (not reachable through `api::call` or the C ABI): links keep their tracking parameters, so that a test can
/// compare with the masking alone.
pub fn off_for_test(off: bool) {
    OFF.with(|x| x.set(off));
}

thread_local! {
    static BEFORE_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test hook (not reachable through `api::call` or the C ABI): the leak check of the tab round does not read the text
/// before the removal, as before issue #64 (exactly that round), so that a test can compare with it.
pub fn before_off_for_test(off: bool) {
    BEFORE_OFF.with(|x| x.set(off));
}

pub(crate) fn before_off() -> bool {
    BEFORE_OFF.with(|x| x.get())
}

thread_local! {
    static PLACES_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test hook (not reachable through `api::call` or the C ABI): the places of `Before` come in falling order, which the
/// removal never gives, so that a test can see what the tab round does with places that say nothing (`tab::carried`:
/// a find anywhere in the text before the removal takes the whole text).
pub fn before_places_off_for_test(off: bool) {
    PLACES_OFF.with(|x| x.set(off));
}

/// A masked text as it was before the removal took its tracking parameters out, for the leak check of the tab round
/// (crate::tab, `clear_leaks`): `at[i]` is the place in `text` of character i of the text without them. The removal only
/// takes characters out, so `at` rises.
#[derive(Clone)]
pub struct Before {
    pub text: Vec<char>,
    pub at: Vec<usize>,
}

/// A link does not go past a blank, an angle bracket or a double quote
fn ends_link(c: char) -> bool {
    uni::is_space(c) || matches!(c, '<' | '>' | '"' | '\u{201c}' | '\u{201d}')
}

fn starts_scheme(c: &[char]) -> Option<usize> {
    ["http://", "https://"].iter().find(|s| c.len() >= s.len() && s.chars().zip(c).all(|(a, b)| a == b.to_ascii_lowercase())).map(|s| s.len())
}

/// The characters of tracking values
fn in_value(c: char) -> bool {
    c.is_ascii_alphanumeric() || "-_.=%+".contains(c)
}

/// One parameter `start..end` of a query, up to the `&` or the end of the query
struct Param {
    start: usize,
    end: usize,
    /// it is a tracking parameter that ends here (before `end` when other text is glued to the last value)
    gone: Option<usize>,
}

/// The query of a link: the place of its `?`, its parameters
struct Query {
    q: usize,
    si: bool,
    params: Vec<Param>,
}

impl Query {
    /// The parameter `start..end`; `more`: another one follows, `text_ends`: the link ends here
    fn add(&mut self, c: &[char], start: usize, end: usize, more: bool, text_ends: bool) {
        self.params.push(Param { start, end, gone: self.tracking_end(c, start, end, more, text_ends) });
    }

    fn tracking_end(&self, c: &[char], start: usize, end: usize, more: bool, text_ends: bool) -> Option<usize> {
        let eq = start + c[start..end].iter().position(|x| *x == '=')?;
        let name = c[start..eq].iter().collect::<String>().to_ascii_lowercase();
        if !(NAMES.contains(&name.as_str()) || self.si && name == "si") {
            return None;
        }
        let from = eq + 1;
        let mut e = from;
        while e < end && in_value(c[e]) && starts_scheme(&c[e..end]).is_none() {
            e += 1;
        }
        // other text is glued to the value: without a value, or with a query that goes on behind it, it is no tracking value
        if e < end && (more || e == from) {
            return None;
        }
        // the full stop of the sentence around the link
        while (e < end || text_ends) && e > from && c[e - 1] == '.' {
            e -= 1;
        }
        Some(e)
    }

    /// The places to remove so that a correct query is left, in the order of the text
    fn cuts(&self, cuts: &mut Vec<(usize, usize)>) {
        let p = &self.params;
        if p.iter().all(|x| x.gone.is_none()) {
            return;
        }
        if p.iter().all(|x| x.gone.is_some() || x.start == x.end) {
            // no query is left
            if let Some(last) = p.last() {
                cuts.push((self.q, last.gone.unwrap_or(last.end)));
            }
            return;
        }
        // a removed parameter takes the `&` before it, the first ones the `&` after them
        let mut kept = false;
        for (n, x) in p.iter().enumerate() {
            match x.gone {
                None => kept = true,
                Some(end) if kept => cuts.push((x.start - 1, end)),
                Some(_) => cuts.push((x.start, p[n + 1].start)),
            }
        }
    }
}

/// The place in the masked text of `a..b`, or None when a mask covers one of its ends. What a mask adds right at an end
/// is outside.
fn carried(changes: &[Change], a: usize, b: usize, len: usize, masked_len: usize) -> Option<(usize, usize)> {
    let i = changes.partition_point(|x| x.en <= a);
    let j = changes.partition_point(|x| x.st < b);
    if changes.get(i).map_or(false, |x| x.st < a) || j > 0 && changes[j - 1].en > b {
        return None;
    }
    let from = if i == 0 { a } else { changes[i - 1].to_en + (a - changes[i - 1].en) };
    let to = changes.get(j).map_or(masked_len - (len - b), |x| x.to_st - (x.st - b));
    Some((from, to))
}

/// Is the first character of `text` that does not stand inside a number a digit? None without such a character. Inside a
/// number stand the characters of a digit run of the tab round's leak check (`crate::tab`, `LeakRx::digits`), dashes and
/// what shows nothing. With each character comes whether it stands in a label of `digit_labels`: such a character is a
/// digit here too.
fn digit_first<'a>(mut text: impl Iterator<Item = (&'a char, &'a bool)>) -> Option<bool> {
    let inside = |x: char| uni::is_space(x) || "().-/\u{ff08}\u{ff09}\u{ff0d}\u{ff0e}\u{ff0f}".contains(x)
        || ('\u{2010}'..='\u{2015}').contains(&x) || plain::is_hidden(x) || plain::is_mark(x);
    text.find(|(x, _)| !inside(**x)).map(|(x, label)| *label || uni::is_decimal(*x))
}

/// `label[i]`: character i of the masked text `m` stands in a label that the leak check of the tab round reads as digits
/// (`crate::tab::digit_run_labels`). Digits brought next to such a label would be cleared there as the rest of its number,
/// so a cut treats the label as the number it stands for. The location label is not among them: beside it the round
/// cleared the digits before issue #62 too, and a sign left between them would end the run and show them.
fn digit_labels(m: &[char], p: &Pack) -> Vec<bool> {
    let marks: Vec<Vec<char>> = crate::tab::digit_run_labels(p).iter().map(|l| l.chars().collect()).collect();
    let mut label = vec![false; m.len()];
    for i in 0..m.len() {
        if let Some(l) = marks.iter().find(|l| m[i] == l[0] && m[i..].starts_with(l.as_slice())) {
            label[i..i + l.len()].fill(true);
        }
    }
    label
}

/// Does a label start in `a..=b` and go on behind `b`? In the output of a run that is a mask that went on behind a value,
/// and it keeps the parameter as the mask did.
fn label_behind(c: &[char], a: usize, b: usize, shapes: &LabelShapes) -> bool {
    let digit = |x: &char| uni::is_decimal(*x) || *x == '?';
    (a..=b.min(c.len().saturating_sub(1))).any(|i| {
        shapes.marks.iter().any(|m| i + m.len() > b && c[i..].starts_with(m))
            // `Kişi 1`, `Chat-2`
            || shapes.words.iter().any(|w| !w.is_empty() && c[i..].starts_with(w) && i + w.len() + 1 >= b
                && matches!(c.get(i + w.len()), Some(' ' | '-')) && c.get(i + w.len() + 1).map_or(false, digit))
    })
}

/// How often a result is run again at most: the bound for a line built to nest what a removal uncovers
const AGAIN: usize = 8;

impl Active {
    /// `masked`, the masked form of `s`, without the tracking parameters of the links of `s`; and the replacements that
    /// went with them. The result is run again until nothing more goes, at most `AGAIN` times (issue #47): what a removal
    /// uncovers (a `?` behind a removed value, a value with other text whose followers went) and what a mask changed (a
    /// label with a blank ends the link) shows only there. Last, when something went: `masked` as it came in, with the
    /// place of every character that is left (`Before`).
    pub fn drop_tracking(&self, s: &str, masked: String, shapes: &LabelShapes) -> (String, Vec<Vec<char>>, Option<Before>) {
        let (mut out, gone, mut before) = self.drop_once(s, masked, shapes);
        for _ in 0..AGAIN {
            let (next, _, step) = self.drop_once(&out, out.clone(), shapes);
            if next == out {
                break;
            }
            // the places of this pass are places in the result of the one before
            before = match (before, step) {
                (Some(b), Some(step)) => Some(Before { at: step.at.iter().map(|i| b.at[*i]).collect(), text: b.text }),
                (b, step) => b.or(step),
            };
            out = next;
        }
        if PLACES_OFF.with(|x| x.get()) {
            if let Some(b) = before.as_mut() {
                b.at.reverse();
            }
        }
        (out, gone, before)
    }

    fn drop_once(&self, s: &str, masked: String, shapes: &LabelShapes) -> (String, Vec<Vec<char>>, Option<Before>) {
        if !s.contains(['?', '\u{ff1f}', '\u{fe56}']) || OFF.with(|x| x.get()) {
            return (masked, Vec::new(), None);
        }
        let o: Vec<char> = s.chars().collect();
        // a link with characters that show nothing is read as a person reads it (issue #37)
        let p = plain::plain(&o, plain::Form::Composed);
        let c = p.as_ref().map_or(&o, |p| &p.c);
        let mut queries = self.queries(c);
        if queries.iter().all(|q| q.params.iter().all(|x| x.gone.is_none())) {
            return (masked, Vec::new(), None);
        }
        let m: Vec<char> = masked.chars().collect();
        let changes = plain::changes(&o, &m, shapes);
        let place = |a: usize, b: usize| {
            let (a, b) = p.as_ref().map_or((a, b), |p| plain::origin(&o, p, a, b));
            carried(&changes, a, b, o.len(), m.len()).map(|to| (a, b, to))
        };
        let mut cuts = Vec::new();
        for q in &mut queries {
            for x in &mut q.params {
                x.gone = x.gone.filter(|end| place(x.start, *end).is_some() && !label_behind(c, x.start, *end, shapes));
            }
            q.cuts(&mut cuts);
        }
        let (mut out, mut pos, mut gone) = (String::with_capacity(masked.len()), 0, Vec::new());
        let cuts: Vec<_> = cuts.into_iter().filter_map(|(a, b)| place(a, b)).collect();
        if cuts.is_empty() {
            return (masked, Vec::new(), None);
        }
        // the place in `m` of every character of `out`
        let mut at: Vec<usize> = Vec::with_capacity(m.len());
        // does a number go on behind each cut, in the text without the later cuts? From right to left, so that every
        // character is looked at once however many cuts there are
        let label = digit_labels(&m, &self.p);
        let read = |a: usize, b: usize| m[a..b].iter().zip(&label[a..b]);
        let (mut after, mut next, mut end) = (vec![false; cuts.len()], false, m.len());
        for (n, &(_, _, (from, to))) in cuts.iter().enumerate().rev() {
            next = digit_first(read(to.min(end), end)).unwrap_or(next);
            after[n] = next;
            end = from;
        }
        // does `out` end inside a number or with a digit?
        let mut before = false;
        for (&(a, b, (from, to)), after) in cuts.iter().zip(after) {
            let kept = &m[pos..from.max(pos)];
            out.extend(kept);
            at.extend(pos..from.max(pos));
            before = digit_first(read(pos, from.max(pos)).rev()).unwrap_or(before);
            pos = to.max(pos);
            // a removal that would bring two numbers together leaves its `?` or `&` between them (issue #47)
            if before && after {
                let sign = &m[from..(from + 1).min(m.len())];
                out.extend(sign);
                at.extend(from..(from + 1).min(m.len()));
                before = digit_first(read(from, (from + 1).min(m.len()))).unwrap_or(before);
            }
            gone.extend(changes[changes.partition_point(|x| x.st < a)..].iter().take_while(|x| x.en <= b).filter(|x| x.en > x.st)
                .map(|x| m[x.to_st..x.to_en].to_vec()));
        }
        out.extend(&m[pos..]);
        at.extend(pos..m.len());
        (out, gone, Some(Before { text: m, at }))
    }

    /// The queries of the links of `c`, in one pass over the text. A query ends with its link, at a `#` and at the `?` of
    /// another link inside it.
    fn queries(&self, c: &[char]) -> Vec<Query> {
        let mut all: Vec<Query> = Vec::new();
        // where the run without blanks starts, where its part after the last `?` or `#` starts, the open parameter
        let (mut word, mut part, mut open) = (0, 0, None);
        for i in 0..=c.len() {
            let x = c.get(i).copied().unwrap_or('\n');
            let text_ends = ends_link(x);
            let host = if x == '?' { self.link_host(&c[part..i], part > word) } else { None };
            if text_ends || x == '#' || x == '&' || host.is_some() {
                if let (Some(start), Some(q)) = (open.take(), all.last_mut()) {
                    q.add(c, start, i, x == '&', text_ends);
                    open = if x == '&' { Some(i + 1) } else { None };
                }
            }
            if let Some(h) = host {
                let si = SI_HOSTS.iter().any(|x| h.strip_suffix(x).map_or(false, |x| x.is_empty() || x.ends_with('.')));
                all.push(Query { q: i, si, params: Vec::new() });
                open = Some(i + 1);
            }
            if text_ends {
                word = i + 1;
            }
            if text_ends || x == '?' || x == '#' {
                part = i + 1;
            }
        }
        all
    }

    /// Does a line hold a link? Every part that `queries` can take for the head of a query is asked (the parts between
    /// blanks, `?` and `#`), so a line with a query of `queries` holds a link here. `line` is in the form `drop_once` reads.
    pub fn has_link(&self, line: &[char]) -> bool {
        line.split(|x| ends_link(*x) || matches!(x, '?' | '#')).any(|part| !part.is_empty() && self.link_host(part, false).is_some())
    }

    /// For each line of `s`: does it hold a link, as it is written or as `drop_once` reads it? A rule that changes the masked
    /// text only in the other lines (the typed surnames of issue #58) changes nothing for the parameters of a link.
    pub fn link_lines(&self, s: &str) -> Vec<bool> {
        let o: Vec<char> = s.chars().collect();
        let lines = |c: &[char]| c.split(|x| *x == '\n').map(|l| self.has_link(l)).collect::<Vec<bool>>();
        let mut all = lines(&o);
        if let Some(p) = plain::plain(&o, plain::Form::Composed) {
            let read = lines(&p.c);
            if read.len() == all.len() {
                all.iter_mut().zip(read).for_each(|(x, y)| *x |= y);
            } else {
                all.fill(true);
            }
        }
        all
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
}
