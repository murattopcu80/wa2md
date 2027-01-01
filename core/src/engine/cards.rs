//! Payment cards (issue #57): card data never stays readable.
//! - A card number: 13 to 19 digits with a right check digit (Luhn) that start like a payment card (2 to 6, or 9792),
//!   written as one block or in the groups cards are printed in; separators are blanks, dashes, dots, commas, slashes.
//!   Grouped any other way, or split over lines or messages of one sender, it also has to have the length of the network
//!   it starts like (`network`).
//! - NEAR such a number (its message, the `BEFORE` messages above and the `AFTER` below): an expiry date, a bare group
//!   of three or four digits, and the value after a word such as SKT or CVV.
//! - Away from a card number the rule changes nothing.
//!
//! The window is counted in messages: number, expiry date, code and the name on the card are four, and `AFTER` leaves
//! room for the talk in between. `BEFORE` is for a date or code that was sent just ahead of the number.
//!
//! The rule only finds places. `Anonymizer::masked` adds them to what the other rules mask in the text as written, so it
//! can add a mask and never take one away. Known cost: one long number in ten that starts like a card has a right check
//! digit (an order number, a barcode) and then counts as a card.

use super::anonymizer::iban_checks;
use super::patterns::DASH_CH;
use super::rx::Rx;
use std::collections::HashSet;

/// How many messages below and above the message of a card number are near it
pub const AFTER: usize = 6;
pub const BEFORE: usize = 2;

/// The most pieces of a number that is split over lines, and the most lines without a digit between them
const MAX_PIECES: usize = 5;
const SKIP: usize = 2;

/// How many messages before a text can decide about it: the window, and the pieces of a number above it
pub const HISTORY: usize = AFTER + MAX_PIECES + SKIP;

/// 19 digits are at most 19 groups
const MOST: usize = 19;

const MONTHS: &str = concat!("ocak|şubat|mart|nisan|mayıs|haziran|temmuz|ağustos|eylül|ekim|kasım|aralık|january|february|",
                             "march|april|may|june|july|august|september|october|november|december|jan|feb|mar|apr|jun|jul|",
                             "aug|sept|sep|oct|nov|dec");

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
    /// `MM.YY`, `MM-YY`, `MM YY`: only when the line holds nothing else, or a code behind it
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
        let rx = |s: &str| Rx::new(&s.replace("%M%", MONTH).replace("%N%", MONTHS)).expect("card pattern");
        Rules {
            iban: rx(concat!(r"(?<![^\W_])(?:[A-Z]{2}\d{2}|(?i:tr)[ ]?\d{2})(?:[ \u00a0\-]?\d{4}){2,7}",
                             r"(?:[ \u00a0\-]?\d{1,3}(?!\d))?")),
            link: rx(r"(?i:https?://|www\.)\S*"),
            // behind it, a code may be joined by a sign
            expiry: rx(concat!(r"(?<![\d./\-,])%M%[ \t]?/[ \t]?(?:20)?\d{2}",
                               r"(?!\w|/(?!\d{3}(?![\d/]))|[.,\-](?!\d{3,4}(?!\d))\d)")),
            expiry_line: rx(concat!(r"^[ \t]*(?P<v>%M%(?:[ \t]?[.\-][ \t]?|[ \t]{1,2})(?:20)?[2-4]\d)",
                                    r"(?:[ \t]*[,;/\-]?[ \t]*\d{3,4})?[ \t]*[.!]?[ \t\r]*$")),
            word: rx(concat!(
                r"(?<![^\W\d_])(?i:s\.?k\.?t\.?|son[ \t]+kul(?:lan(?:ma|ım))?\.?|g[üu]venlik[ \t]+(?:kodu|numaras[ıi]|no)",
                r"|cvv2?|cvc2?|cv2|security[ \t]+code|expir(?:y|es|ation)|exp\.?|valid[ \t]+thru)",
                r"(?:['’]?[^\W\d_]{1,6})?(?:[ \t]+(?i:tarihi?|tar\.?|date|kodu|numaras[ıi]|is|da|de|si|ise|no))*",
                r"[ \t]*(?:[:=\-\u2013][ \t]*)?",
                r"(?P<v>\d{1,2}[/.\-]\d{1,2}[/.\-](?:20)?\d{2}(?!\d)|(?i:%N%)[ \t]*['’]?(?:20)?\d{2}(?!\d)",
                r"|%M%[ \t]?[/.\- ][ \t]?(?:20)?\d{2}(?!\d)|\d{3,4}(?!\d))")),
            bare: rx(r"(?<![\w+$€£₺])(?<!\d[.,:/\-])(?<![$€£₺] )(?<!(?i:tl) )\d{3,4}(?!\w)(?![.,:/\-]\d)"),
            unit: rx(concat!(r"(?:[ \t.,]{1,2}\d+){0,6}[ \t]?(?i:(?:tl|try|kg|gr|km|cm|mm|lt|ml|mg|m2|m²|dk)(?![^\W\d_])|₺|\$|€|£|%",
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

/// The signs that may stand between the groups of a number when every gap of it has the same one
fn sign(c: char) -> Option<char> {
    match c {
        c if dot(c) => Some('.'),
        ',' | '/' => Some(c),
        _ => None,
    }
}

fn blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\u{a0}' | '\u{2007}' | '\u{2009}' | '\u{202f}')
}

/// Do two runs of digits belong to one chain: up to eight blanks, dashes and signs, at most three of them not blank
fn joins(gap: &[char]) -> bool {
    gap.len() <= 8 && gap.iter().all(|c| blank(*c) || DASH_CH.contains(*c) || sign(*c).is_some())
        && gap.iter().filter(|c| !blank(**c)).count() <= 3
}

/// The runs of digits of a text, chained where only separators stand between them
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
            Some(x) if x.last().map_or(false, |p| joins(&c[p.b..a])) => x.push(g),
            _ => out.push(vec![g]),
        }
    }
    out
}

fn digits(c: &[char], groups: &[Group]) -> String {
    groups.iter().flat_map(|g| c[g.a..g.b].iter()).collect()
}

fn luhn(d: &str) -> bool {
    let all = d.chars().rev().filter_map(|d| d.to_digit(10));
    all.enumerate().map(|(i, d)| if i % 2 == 0 { d } else if d > 4 { 2 * d - 9 } else { 2 * d }).sum::<u32>() % 10 == 0
}

/// Do the digits start like a payment card? 1, 7, 8 and 9 are other kinds of cards, but for Troy (9792).
fn payment(d: &str) -> bool {
    matches!(d.as_bytes()[0], b'2'..=b'6') || d.starts_with("9792")
}

/// Do they also have the length of the network they start like?
fn network(d: &str) -> bool {
    let n = d.len();
    match d.get(..2).and_then(|x| x.parse::<u32>().ok()).unwrap_or(0) {
        40..=49 => matches!(n, 13 | 16 | 19),
        22..=27 => n >= 16,
        51..=55 => n == 16,
        34 | 37 => n == 15,
        35 => n >= 16,
        30 | 36 | 38 | 39 => n >= 14,
        50 | 56..=69 => true,
        97 => payment(d) && n == 16,
        _ => false,
    }
}

/// Are these groups one card number? `whole`: they are a chain from end to end
fn card(c: &[char], g: &[Group], whole: bool) -> bool {
    let n: usize = g.iter().map(|x| x.len()).sum();
    if !(13..=19).contains(&n) {
        return false;
    }
    // dates and amounts mix dots with blanks; a card is written one way
    let gaps: Vec<Option<char>> = g.windows(2).map(|w| c[w[0].b..w[1].a].iter().find_map(|x| sign(*x))).collect();
    let signed = gaps.iter().any(|x| x.is_some());
    if signed && gaps.iter().any(|x| *x != gaps[0]) {
        return false;
    }
    let sizes: Vec<usize> = g.iter().map(|x| x.len()).collect();
    let d = digits(c, g);
    if !luhn(&d) {
        return false;
    }
    let printed = matches!(sizes[..], [_] | [4, 4, 4, 4] | [4, 4, 4, 1..=3] | [4, 4, 4, 4, 1..=3] | [4, 6, 4] | [4, 6, 5] | [6, 13]);
    // five groups are a long card only where the network has long ones (a mistyped IBAN is grouped like this too)
    if printed {
        return payment(&d) && (sizes.len() != 5 || network(&d));
    }
    let fours = sizes[..sizes.len() - 1].iter().all(|x| *x >= 4);
    !signed && network(&d) && (fours || whole && sizes.len() <= 4 && sizes.iter().all(|x| *x >= 2))
}

/// The places of the IBANs and links of a text. Letters and digits that only look like an IBAN (the check sum says no)
/// are none: nothing else would mask the card number in them.
fn foreign(r: &Rules, c: &[char]) -> Vec<(usize, usize)> {
    let checks = |a: usize, b: usize| {
        iban_checks(&c[a..b].iter().filter(|x| x.is_alphanumeric()).copied().collect::<Vec<char>>())
    };
    let mut out: Vec<(usize, usize)> = r.iban.find_iter(c).iter().map(|m| (m.start(), m.end())).filter(|&(a, b)| checks(a, b)).collect();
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
        // a phone starts with a plus sign and has at most 15 digits
        let plus = chain[0].a > 0 && c[chain[0].a - 1] == '+';
        for s in 0..chain.len() {
            // every window that is a card counts: a chance match that starts early must not leave the tail of a real one
            for e in s + 1..=chain.len().min(s + MOST) {
                let (a, b) = (chain[s].a, chain[e - 1].b);
                if plus && s == 0 && chain[s..e].iter().map(|g| g.len()).sum::<usize>() <= 15 {
                    continue;
                }
                if !inside(&not, a, b) && card(c, &chain[s..e], s == 0 && e == chain.len()) {
                    out.push((a, b));
                }
            }
        }
    }
    // windows that overlap are one place
    super::location::merged(out)
}

/// One line of a chat as a piece of a number sees it
struct Line {
    msg: usize,
    sender: Option<String>,
    c: Vec<char>,
    /// the groups a piece can be made of at the start of the line and at its end, and whether the first are all of it
    lead: Vec<Group>,
    trail: Vec<Group>,
    whole: bool,
    digits: bool,
}

impl Line {
    fn new(r: &Rules, msg: usize, sender: Option<&str>, text: &[char]) -> Line {
        let c = text.to_vec();
        let edge = |x: &char| x.is_whitespace() || ".,;:!?*_~()".contains(*x);
        let (a, b) = (c.iter().position(|x| !edge(x)).unwrap_or(c.len()), c.iter().rposition(|x| !edge(x)).map_or(0, |i| i + 1));
        let not = foreign(r, &c);
        // amounts and dates have dots, commas and slashes: a piece goes over one only between two groups of four
        let across = |x: &Group, y: &Group| {
            x.len() == 4 && y.len() == 4 || !c[x.b..y.a].iter().any(|s| sign(*s).is_some())
        };
        let piece = |g: &[Group]| {
            !g.is_empty() && !inside(&not, g[0].a, g[g.len() - 1].b) && !(g[0].a > 0 && c[g[0].a - 1] == '+')
        };
        let all = chains(&c);
        let mut lead: Vec<Group> = Vec::new();
        if let Some(chain) = all.first().filter(|g| g[0].a == a) {
            for g in chain.iter().take(MOST) {
                if lead.last().map_or(false, |p| !across(p, g)) {
                    break;
                }
                lead.push(*g);
            }
        }
        let mut trail: Vec<Group> = Vec::new();
        if let Some(chain) = all.last().filter(|g| g[g.len() - 1].b == b) {
            for g in chain.iter().rev().take(MOST) {
                if trail.last().map_or(false, |n| !across(g, n)) {
                    break;
                }
                trail.push(*g);
            }
            trail.reverse();
        }
        if !piece(&lead) {
            lead.clear();
        }
        if !piece(&trail) {
            trail.clear();
        }
        let whole = lead.last().map_or(false, |g| g.b == b);
        let digits = c.iter().any(|x| x.is_ascii_digit());
        Line { msg, sender: sender.map(str::to_string), c, lead, trail, whole, digits }
    }

    fn piece(&self, groups: &[Group]) -> (usize, Vec<char>) {
        (self.msg, self.c[groups[0].a..groups[groups.len() - 1].b].to_vec())
    }
}

/// Digits that are a whole card number by themselves
fn complete(d: &str) -> bool {
    (13..=MOST).contains(&d.len()) && network(d) && luhn(d)
}

/// The numbers split over lines: per piece (message, its characters). The first piece ends its line, the last starts
/// one, those between are whole lines. A number that is whole already takes no further piece (the amount under it).
fn split(r: &Rules, lines: &[Line]) -> Vec<(usize, Vec<char>)> {
    let mut out = Vec::new();
    for (k, first) in lines.iter().enumerate() {
        if (0..first.trail.len()).any(|s| complete(&digits(&first.c, &first.trail[s..]))) {
            continue;
        }
        for s in 0..first.trail.len() {
            let mut number = digits(&first.c, &first.trail[s..]);
            if number.len() < 4 || number.len() >= MOST {
                continue;
            }
            let mut pieces = vec![first.piece(&first.trail[s..])];
            let (mut i, mut skipped) = (k + 1, 0);
            while pieces.len() < MAX_PIECES && i < lines.len() {
                let next = &lines[i];
                i += 1;
                if !next.digits {
                    skipped += 1;
                    if skipped > SKIP {
                        break;
                    }
                    continue;
                }
                if next.sender != first.sender || next.lead.is_empty() {
                    break;
                }
                let mut part = String::new();
                for e in 1..=next.lead.len() {
                    part.push_str(&digits(&next.c, &next.lead[e - 1..e]));
                    let all = format!("{number}{part}");
                    if all.len() > MOST {
                        break;
                    }
                    if part.len() >= 3 && complete(&all) && r.unit.match_at(&next.c, next.lead[e - 1].b).is_none() {
                        out.extend(pieces.iter().cloned());
                        out.push(next.piece(&next.lead[..e]));
                    }
                }
                if !next.whole || part.len() < 4 {
                    break;
                }
                number.push_str(&part);
                if complete(&number) {
                    break;
                }
                pieces.push(next.piece(&next.lead));
            }
        }
    }
    out
}

/// Blank the places and the signs that join something to them, so that what stands behind a sign is seen on its own
fn hide(c: &mut [char], places: &[(usize, usize)]) {
    let joiner = |x: char| x != '\n' && (blank(x) || DASH_CH.contains(x) || sign(x).is_some() || matches!(x, ';' | ':' | '|'));
    for &(a, b) in places {
        c[a..b].fill(' ');
        let mut i = b;
        while i < c.len() && joiner(c[i]) {
            c[i] = ' ';
            i += 1;
        }
        let mut i = a;
        while i > 0 && joiner(c[i - 1]) {
            c[i - 1] = ' ';
            i -= 1;
        }
    }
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
            for (i, piece) in split(r, &lines) {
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
            // a piece of a split number starts and ends with a run of digits
            if !self.pieces.is_empty() {
                for chain in chains(c) {
                    for s in 0..chain.len() {
                        for e in s..chain.len().min(s + MOST) {
                            if self.pieces.contains(&c[chain[s].a..chain[e].b]) {
                                sure.push((chain[s].a, chain[e].b));
                            }
                        }
                    }
                }
            }
            if !(near || !sure.is_empty()) {
                return;
            }
            // what is found must not hide what is joined to it
            let mut rest: Vec<char> = c.iter().map(|x| if matches!(x, '*' | '~' | '_' | '#') { ' ' } else { *x }).collect();
            hide(&mut rest, &sure);
            let found = sure.len();
            sure.extend(r.expiry.find_iter(&rest).iter().map(|m| (m.start(), m.end())));
            sure.extend(r.word.find_iter(c).iter().filter_map(|m| r.word.named(m, "v")));
            let mut from = 0;
            for line in rest.split(|x| *x == '\n') {
                if let Some((a, b)) = r.expiry_line.match_at(line, 0).and_then(|m| r.expiry_line.named(&m, "v")) {
                    sure.push((from + a, from + b));
                }
                from += line.len() + 1;
            }
            hide(&mut rest, &sure[found..]);
            let not = foreign(r, c);
            bare = r.bare.find_iter(&rest).iter().map(|m| (m.start(), m.end()))
                .filter(|&(a, b)| !inside(&not, a, b) && r.unit.match_at(c, b).is_none()).collect();
        });
        (sure, bare)
    }
}
