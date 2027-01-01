//! Payment cards (issue #57): card data never stays readable.
//! - A card number: 13 to 19 digits with a right check digit (Luhn), not starting with 0, written as one block, in the
//!   groups cards are printed in, or in groups of four or more; separators are blanks, dashes and dots. Also one that is
//!   split over lines or messages of one sender, each piece of four digits or more.
//! - NEAR such a number (its message, the `BEFORE` messages above and the `AFTER` below): an expiry date, a bare group
//!   of three or four digits, and the value after a word such as SKT or CVV.
//! - Away from a card number the rule changes nothing.
//!
//! The window is counted in messages: number, expiry date, code and the name on the card are four, and `AFTER` leaves
//! room for the talk in between. `BEFORE` is for a date or code that was sent just ahead of the number.
//!
//! The rule only finds places. `Anonymizer::masked` adds them to what the other rules mask in the text as written, so it
//! can add a mask and never take one away. Known cost: one long number in ten has a right check digit (an order number,
//! a barcode) and then counts as a card.

use super::patterns::DASH_CH;
use super::rx::Rx;
use std::collections::HashSet;

/// How many messages below and above the message of a card number are near it
pub const AFTER: usize = 6;
pub const BEFORE: usize = 2;

/// The most pieces of a number that is split over lines
const MAX_PIECES: usize = 5;

/// month 1 to 12
const MONTH: &str = r"(?:0?[1-9]|1[0-2])";

thread_local! {
    static OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static RULES: Rules = Rules::new();
}

/// Test hook (not reachable through `api::call` or the C ABI): the engine without this rule.
pub fn off_for_test(off: bool) {
    OFF.with(|x| x.set(off));
}

struct Rules {
    /// an IBAN and a link: their digits are no card
    iban: Rx,
    link: Rx,
    /// `MM/YY`, `MM/YYYY` anywhere
    expiry: Rx,
    /// `MM.YY`, `MM-YY`, `MM YY`: only when the line holds nothing else
    expiry_line: Rx,
    /// a word of a card with its value `v`
    word: Rx,
    /// three or four digits on their own
    bare: Rx,
    /// what makes a number before it an amount or a measure
    unit: Rx,
}

impl Rules {
    fn new() -> Rules {
        let rx = |s: &str| Rx::new(&s.replace("%M%", MONTH)).expect("card pattern");
        Rules {
            iban: rx(concat!(r"(?<![^\W_])(?:[A-Z]{2}\d{2}|(?i:tr)[ ]?\d{2})(?:[ \u00a0\-]?\d{4}){2,7}",
                             r"(?:[ \u00a0\-]?\d{1,3}(?!\d))?")),
            link: rx(r"(?i:https?://|www\.)\S*"),
            expiry: rx(r"(?<![\d./\-,])%M%[ \t]?/[ \t]?(?:20)?\d{2}(?![\w/]|[.,\-]\d)"),
            expiry_line: rx(r"^[ \t]*(?P<v>%M%(?:[ \t]?[.\-][ \t]?|[ \t]{1,2})(?:20)?[2-4]\d)[ \t]*[.!]?[ \t\r]*$"),
            word: rx(concat!(
                r"(?<![^\W\d_])(?i:s\.?k\.?t\.?|son[ \t]+kul(?:lan(?:ma|ım))?\.?|g[üu]venlik[ \t]+(?:kodu|numaras[ıi]|no)",
                r"|cvv2?|cvc2?|cv2|security[ \t]+code|expir(?:y|es|ation)|exp\.?|valid[ \t]+thru)",
                r"(?:['’]?[^\W\d_]{1,6})?(?:[ \t]+(?i:tarihi?|tar\.?|date|kodu|numaras[ıi]|is|da|de|si|ise|no))*",
                r"[ \t]*(?:[:=\-\u2013][ \t]*)?",
                r"(?P<v>%M%[ \t]?[/.\- ][ \t]?(?:20)?\d{2}(?!\d)|\d{3,4}(?!\d))")),
            bare: rx(r"(?<![\w+$€£₺#])(?<!\d[.,:/\-])(?<![$€£₺] )(?<!(?i:tl) )\d{3,4}(?!\w)(?![.,:/\-]\d)"),
            unit: rx(concat!(r"(?:[ \t.,]{0,2}\d+)*[ \t]?(?i:(?:tl|try|kg|gr|km|cm|mm|lt|ml|mg|m2|m²|dk)(?![^\W\d_])|₺|\$|€|£|%",
                             r"|lira|usd|dolar|eur|euro|avro|gbp|sterlin|adet|tane|kişi|gram|metre|litre|saat|dakika|gün|yaş)")),
        }
    }
}

/// A run of digits: `a..b` of the text
#[derive(Clone, Copy)]
struct Group {
    a: usize,
    b: usize,
}

impl Group {
    fn len(&self) -> usize {
        self.b - self.a
    }
}

fn dot(c: char) -> bool {
    matches!(c, '.' | '\u{b7}' | '_')
}

fn separator(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\u{a0}' | '\u{2007}' | '\u{2009}' | '\u{202f}') || DASH_CH.contains(c) || dot(c)
}

/// The runs of digits of a text, chained where only one to three separators stand between them
fn chains(c: &[char]) -> Vec<Vec<Group>> {
    let mut out: Vec<Vec<Group>> = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let a = i;
        while i < c.len() && c[i].is_ascii_digit() {
            i += 1;
        }
        let g = Group { a, b: i };
        match out.last_mut() {
            Some(x) if x.last().map_or(false, |p| a - p.b <= 3 && c[p.b..a].iter().all(|s| separator(*s))) => x.push(g),
            _ => out.push(vec![g]),
        }
    }
    out
}

fn luhn(c: &[char], groups: &[Group]) -> bool {
    let digits = groups.iter().rev().flat_map(|g| c[g.a..g.b].iter().rev()).filter_map(|d| d.to_digit(10));
    digits.enumerate().map(|(i, d)| if i % 2 == 0 { d } else if d > 4 { 2 * d - 9 } else { 2 * d }).sum::<u32>() % 10 == 0
}

/// Are these groups one card number? `whole`: they are a chain from end to end
fn card(c: &[char], g: &[Group], whole: bool) -> bool {
    let n: usize = g.iter().map(|x| x.len()).sum();
    if !(13..=19).contains(&n) || c[g[0].a] == '0' {
        return false;
    }
    // dates and amounts mix dots with blanks; a card is written one way
    let dotted = |w: &[Group]| c[w[0].b..w[1].a].iter().any(|x| dot(*x));
    let dots = g.windows(2).filter(|w| dotted(w)).count();
    if dots != 0 && dots + 1 != g.len() {
        return false;
    }
    let sizes: Vec<usize> = g.iter().map(|x| x.len()).collect();
    let printed = matches!(sizes[..], [_] | [4, 4, 4, 4] | [4, 4, 4, 1..=3] | [4, 4, 4, 4, 1..=3] | [4, 6, 4] | [4, 6, 5] | [6, 13]);
    (printed || whole && dots == 0 && sizes[..sizes.len() - 1].iter().all(|x| *x >= 4)) && luhn(c, g)
}

/// The places of the IBANs and links of a text
fn foreign(r: &Rules, c: &[char]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = r.iban.find_iter(c).iter().map(|m| (m.start(), m.end())).collect();
    out.extend(r.link.find_iter(c).iter().map(|m| (m.start(), m.end())));
    out
}

fn inside(places: &[(usize, usize)], a: usize, b: usize) -> bool {
    places.iter().any(|p| a < p.1 && p.0 < b)
}

/// The card numbers that stand whole in `c`
fn numbers(r: &Rules, c: &[char]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    if c.iter().filter(|x| x.is_ascii_digit()).take(13).count() < 13 {
        return out;
    }
    let not = foreign(r, c);
    for chain in chains(c) {
        let mut s = 0;
        while s < chain.len() {
            // a phone starts with a plus sign
            let plus = s == 0 && chain[0].a > 0 && c[chain[0].a - 1] == '+';
            // 19 digits are at most 19 groups
            let end = (s + 1..=chain.len().min(s + 19)).rev().find(|&e| {
                !plus && !inside(&not, chain[s].a, chain[e - 1].b) && card(c, &chain[s..e], s == 0 && e == chain.len())
            });
            match end {
                Some(e) => {
                    out.push((chain[s].a, chain[e - 1].b));
                    s = e;
                }
                None => s += 1,
            }
        }
    }
    out
}

/// One line of a chat as a piece of a number sees it
struct Line {
    msg: usize,
    sender: Option<String>,
    c: Vec<char>,
    /// the chain at the start of the line, the chain at its end, and whether they are the whole line
    lead: Vec<Group>,
    trail: Vec<Group>,
    whole: bool,
}

impl Line {
    fn new(r: &Rules, msg: usize, sender: Option<&str>, text: &[char]) -> Line {
        let c = text.to_vec();
        let edge = |x: &char| x.is_whitespace() || ".,;:!?*_~()".contains(*x);
        let (a, b) = (c.iter().position(|x| !edge(x)).unwrap_or(c.len()), c.iter().rposition(|x| !edge(x)).map_or(0, |i| i + 1));
        let not = foreign(r, &c);
        // a piece holds no dot: amounts and dates have them
        let piece = |g: &&Vec<Group>| {
            !inside(&not, g[0].a, g[g.len() - 1].b) && !c[g[0].a..g[g.len() - 1].b].iter().any(|x| dot(*x))
                && !(g[0].a > 0 && c[g[0].a - 1] == '+')
        };
        let all = chains(&c);
        let lead: Vec<Group> = all.first().filter(|g| g[0].a == a).filter(piece).cloned().unwrap_or_default();
        let trail: Vec<Group> = all.last().filter(|g| g[g.len() - 1].b == b).filter(piece).cloned().unwrap_or_default();
        let whole = !lead.is_empty() && lead[lead.len() - 1].b == b;
        Line { msg, sender: sender.map(str::to_string), c, lead, trail, whole }
    }
}

/// The digits of a piece as the next line gets them, and where its groups stand
fn add(all: &mut Vec<char>, groups: &mut Vec<Group>, line: &Line, piece: &[Group]) {
    if !groups.is_empty() {
        all.push(' ');
    }
    let (from, to) = (piece[0].a, piece[piece.len() - 1].b);
    let at = all.len();
    all.extend_from_slice(&line.c[from..to]);
    groups.extend(piece.iter().map(|g| Group { a: at + g.a - from, b: at + g.b - from }));
}

/// The numbers split over lines: per piece (message, its characters)
fn split(lines: &[Line]) -> Vec<(usize, Vec<char>)> {
    let mut out = Vec::new();
    let mut k = 0;
    while k < lines.len() {
        let first = &lines[k];
        k += 1;
        if first.trail.is_empty() || first.trail.iter().map(|g| g.len()).sum::<usize>() < 4 {
            continue;
        }
        let (mut all, mut groups) = (Vec::new(), Vec::new());
        add(&mut all, &mut groups, first, &first.trail);
        let mut found = None;
        for (n, next) in lines[k..].iter().take(MAX_PIECES - 1).enumerate() {
            if next.sender != first.sender || next.lead.is_empty() || next.lead.iter().map(|g| g.len()).sum::<usize>() < 4 {
                break;
            }
            add(&mut all, &mut groups, next, &next.lead);
            // pieces that are not printed groups of a card are fours (`card` takes `whole` for those)
            if card(&all, &groups, true) {
                found = Some(n + 1);
            }
            if !next.whole {
                break;
            }
        }
        if let Some(n) = found {
            for (i, line) in lines[k - 1..k + n].iter().enumerate() {
                let g = if i == 0 { &line.trail } else { &line.lead };
                out.push((line.msg, line.c[g[0].a..g[g.len() - 1].b].to_vec()));
            }
            k += n;
        }
    }
    out
}

/// What a chat says about its texts: which are near a card number, and which hold a piece of one
#[derive(Default)]
pub struct Context {
    /// the messages near a card number, by their number in the anonymizer
    near: HashSet<usize>,
    /// their texts, for a text that comes without its message (a quote)
    texts: HashSet<String>,
    pieces: HashSet<Vec<char>>,
}

impl Context {
    /// `msgs`: (sender, texts as they are read) of every message in order; the first `before` of them went out earlier
    /// (the web round): they count for the window and have no number here.
    pub fn new(msgs: &[(Option<&str>, Vec<(String, Vec<char>)>)], before: usize) -> Context {
        let mut out = Context::default();
        if OFF.with(|x| x.get()) {
            return out;
        }
        RULES.with(|r| {
            let mut holds: Vec<bool> = msgs.iter().map(|m| m.1.iter().any(|t| !numbers(r, &t.1).is_empty())).collect();
            let lines: Vec<Line> = msgs.iter().enumerate().flat_map(|(i, m)| {
                m.1.iter().flat_map(move |t| t.1.split(|x| *x == '\n').map(move |l| (i, m.0, l)))
            }).filter(|x| x.2.iter().any(|c| !c.is_whitespace())).map(|(i, s, l)| Line::new(r, i, s, l)).collect();
            for (i, piece) in split(&lines) {
                holds[i] = true;
                out.pieces.insert(piece);
            }
            for i in (0..msgs.len()).filter(|i| holds[*i]) {
                for j in i.saturating_sub(BEFORE)..(i + AFTER + 1).min(msgs.len()) {
                    if j >= before {
                        out.near.insert(j - before);
                        out.texts.extend(msgs[j].1.iter().map(|t| t.0.clone()));
                    }
                }
            }
        });
        out
    }

    /// Is the text `s` of message `m` near a card number of the chat?
    pub fn near(&self, s: &str, m: Option<usize>) -> bool {
        match m {
            Some(m) => self.near.contains(&m),
            None => self.texts.contains(s),
        }
    }

    /// The places of one reading of a text: (those that are card data whatever else masks them, the bare groups of
    /// digits, which are card data only where nothing else is masked). `near`: the chat says so (`Context::near`).
    pub fn spans(&self, c: &[char], near: bool) -> (Vec<(usize, usize)>, Vec<(usize, usize)>) {
        let (mut sure, mut bare) = (Vec::new(), Vec::new());
        if OFF.with(|x| x.get()) || !c.iter().any(|x| x.is_ascii_digit()) {
            return (sure, bare);
        }
        RULES.with(|r| {
            sure = numbers(r, c);
            for p in &self.pieces {
                let alone = |i: usize| !c.get(i).map_or(false, |x| x.is_ascii_digit());
                sure.extend(c.windows(p.len()).enumerate().filter(|(i, w)| *w == &p[..] && alone(i.wrapping_sub(1)) && alone(i + p.len()))
                    .map(|(i, _)| (i, i + p.len())));
            }
            if !(near || !sure.is_empty()) {
                return;
            }
            sure.extend(r.expiry.find_iter(c).iter().map(|m| (m.start(), m.end())));
            sure.extend(r.word.find_iter(c).iter().filter_map(|m| r.word.named(m, "v")));
            let mut from = 0;
            for line in c.split(|x| *x == '\n') {
                if let Some((a, b)) = r.expiry_line.match_at(line, 0).and_then(|m| r.expiry_line.named(&m, "v")) {
                    sure.push((from + a, from + b));
                }
                from += line.len() + 1;
            }
            let not = foreign(r, c);
            bare = r.bare.find_iter(c).iter().map(|m| (m.start(), m.end()))
                .filter(|&(a, b)| !inside(&not, a, b) && r.unit.match_at(c, b).is_none()).collect();
        });
        (sure, bare)
    }
}
