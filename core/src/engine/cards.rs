//! Payment cards (issue #57): card data never stays readable.
//! - A card number: 13 to 19 digits with a right check digit (Luhn) that start like a payment card (`payment`),
//!   written as one block or in the groups cards are printed in; separators are blanks, dashes, dots, commas, slashes.
//!   Grouped any other way, or split over lines or messages of one sender, it also has to have the length of the network
//!   it starts like (`network`). Groups that all end in 00 or 50 are a list of prices, and
//!   short ones that only rise or only fall a list of sizes (`list`).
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
use std::collections::{HashMap, HashSet};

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

/// What makes a number an amount or a measure. A word ends behind the unit or behind one of its endings (`%S%`): a name or
/// a word that only starts like a unit is none ("Yaşar", "Günsu", "kişisel"). A sign belongs to the number it is written
/// to, and "saat" before a digit or a question says a time ("saat 5te").
const UNIT: &str = concat!(r"(?:(?:TRY|(?i:tl|kg|gr|km|cm|mm|lt|ml|mg|m2|m²|dk|euros|grams|metres|litres|lira[mn]",
                           r"|(?:lira|usd|dolar|eur|euro|avro|gbp|sterlin|tane|kişi|gram|metre|litre|dakika|gün)(?:['’]?%S%)?",
                           r"|saat(?:['’]?%S%)?(?![ \t]{0,3}(?:\d|kaç))|adet(?:lik|ten|te|tir|ti)?|yaş(?:lık|ta|ında)?))(?![^\W\d_])",
                           r"|(?<=\d)[₺$€£%](?!\d)|(?<!\d)[₺$€£%](?![ \t]?\d))");

/// the Turkish endings of a unit: -lık, -ı, -sı, -sını, -a, -da, -dan, -nın, -dır, -dı, -mış, -la
const UNIT_ENDING: &str = concat!(r"(?i:l[ıiuü]k|y?[ıiuü]|s[ıi]|s[ıi]n[ıiae]|y?[ae]|[dt][ae]n?|n[ıi]n|[dt][ıiuü]r|y?[dt][ıiuü]",
                                  r"|y?m[ıiuü]ş|y?l[ae])");

/// Words that say a number goes on behind them; whole words, so that no name is one ("Soner", "Songül")
const GOES_ON: &str = concat!(r"(?<![^\W\d_])(?i:devam(?:[ıi](?:nda|d[ıi]r)?)?|geri(?:si)?|kalan(?:[ıi]|lar[ıi]?)?",
                              r"|son(?:u|unda|ra|ras[ıi]|raki|dan)?|hane(?:si|ler[ıi]?)?|rakam(?:[ıi]|lar[ıi]?)?|diğer(?:i|leri)?|ikinci(?:si)?",
                              r"|rest|last|remaining|ending|ends|next|then|digits?)(?![^\W\d_])");

/// a Turkish ending that is written to a number
const ENDING: &str = r"(?i:t[uü]r|d[ıi]r|d[uü]r|t[ıi]r|den|dan|de|da|te|ta|ye|ya)(?![^\W\d_])";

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
    /// a link that says it holds a card
    card_link: Rx,
    /// `MM/YY`, `MM/YYYY`, `MM|YY` anywhere
    expiry: Rx,
    /// `MM.YY`, `MM-YY`, `MM YY`: only when the line holds nothing else, or a code behind it
    expiry_line: Rx,
    /// `MM.YY`, `MM-YY` anywhere: only beside a card number or a code
    expiry_beside: Rx,
    /// a word of a card with its value `v`
    word: Rx,
    /// three or four digits on their own
    bare: Rx,
    /// what makes a number before it an amount, over round thousands written with blanks ("150 000 TL"; "123 500 TL" may
    /// be a code and an amount)
    unit: Rx,
    /// the same right behind the last piece of a split number, where "saat" is no measure
    unit_here: Rx,
    /// `GOES_ON`
    goes_on: Rx,
}

impl Rules {
    fn new() -> Rules {
        let rx = |s: &str| {
            Rx::new(&s.replace("%M%", MONTH).replace("%N%", MONTHS).replace("%U%", UNIT).replace("%S%", UNIT_ENDING)
                .replace("%E%", ENDING)).expect("card pattern")
        };
        // every run of blanks is bounded: a long one must cost no more than its length
        Rules {
            iban: rx(concat!(r"(?<![^\W_])(?:[A-Z]{2}\d{2}|(?i:tr)[ ]?\d{2})(?:[ \u00a0\-]?\d{4}){2,7}",
                             r"(?:[ \u00a0\-]?\d{1,3}(?!\d))?")),
            link: rx(r"(?i:https?://|www\.)\S*"),
            card_link: rx(r"[?&#](?:[^=&?#]{0,12}(?i:card|kart)|(?i:cc|pan|number))[^=&?#]{0,12}="),
            // behind it, a code may be joined by a sign
            expiry: rx(concat!(r"(?<![\d./\-])%M%(?:[ \t]?/[ \t]?|\|)(?:20)?\d{2}",
                               r"(?!\d|(?!%E%|(?i:[aeıiuü])(?![^\W\d_]))[^\W\d]|/(?!(?!20[2-4]\d(?!\d))\d{3,4}(?![\d/]))|[.,\-](?!\d{3,4}(?!\d))\d)")),
            expiry_line: rx(concat!(r"^[ \t]*(?P<v>%M%(?:[ \t]?[.\-][ \t]?|[ \t]{1,2})(?:20)?[2-4]\d)",
                                    r"(?:[ \t]{0,3}[,;/\-]?[ \t]{0,3}\d{3,4})?[ \t]{0,3}[.!]?$")),
            expiry_beside: rx(concat!(r"(?<!\d)(?<!\d[.\-])(?<!(?<!\d\d)\d[,:/])%M%[ \t]?[.\-][ \t]?(?:20)?[2-4]\d",
                                      r"(?!\d|[.,:/\-]\d|(?!%E%)[^\W\d])")),
            word: rx(concat!(
                r"(?<![^\W\d_])(?i:s\.?k\.?t\.?|son[ \t]{1,8}kul(?:lan(?:ma|ım))?\.?|g[üu]venlik[ \t]{1,8}(?:kodu|numaras[ıi]|no)",
                r"|cvv2?|cvc2?|cv2|security[ \t]{1,8}code|expir(?:y|es|ation)|exp\.?|valid[ \t]{1,8}thru)",
                r"(?:['’]?[^\W\d_]{1,6})?",
                r"(?:[ \t]{1,8}(?i:tarih[^\W\d_]{0,4}|tar\.?|date|kodu|numaras[ıi]|is|da|de|si|ise|no)){0,4}",
                r"[ \t]{0,8}(?:[:=\-\u2013][ \t]{0,8})?",
                r"(?P<v>\d{1,2}[/.\-]\d{1,2}[/.\-](?:20)?\d{2}(?!\d)|(?i:%N%)[ \t]{0,4}['’]?(?:20)?\d{2}(?!\d)",
                r"|%M%[ \t]?[/.\- ][ \t]?(?:20)?\d{2}(?!\d)|(?:0[1-9]|1[0-2])20[2-4]\d(?!\d)",
                r"|\d(?:[ \t]\d){2,3}(?!\d)|\d{3,4}(?!\d))")),
            bare: rx(concat!(r"(?<![\w+$€£₺])(?<!\d[.,:/\-])(?<![$€£₺] )(?<!^(?i:tl) )(?<![^\d] (?i:tl) )",
                             r"\d{3,4}(?!\d|(?!%E%)[^\W\d])(?![.,:/\-]\d)")),
            unit: rx(r"(?:[ \t\u00a0]{1,2}000){0,3}(?:[.,]\d{1,2})?[ \t]?%U%"),
            unit_here: rx(r"[ \t\u00a0]{0,2}(?!(?i:saat))%U%"),
            goes_on: rx(GOES_ON),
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

/// Do the digits start like a payment card? 3 to 6, the ranges of Mir and Mastercard in the 2000s, RuPay (81, 82),
/// Uzcard (8600), Humo (9860), Napas (9704) and Troy (9792). Not 1 (airlines), 7 (fuel), the rest of 8 and 9.
fn payment(d: &str) -> bool {
    let first = |n: usize| d.get(..n).and_then(|x| x.parse::<u32>().ok()).unwrap_or(0);
    match first(2) {
        30..=69 | 23..=26 | 81 | 82 => true,
        22 => matches!(first(4), 2200..=2204 | 2221..=2299),
        27 => first(4) <= 2720,
        86 | 97 | 98 => matches!(first(4), 8600 | 9704 | 9792 | 9860),
        _ => false,
    }
}

/// Do they also have the length of the network they start like?
fn network(d: &str) -> bool {
    let n = d.len();
    payment(d) && match d[..2].parse::<u32>().unwrap_or(0) {
        40..=49 => matches!(n, 13 | 16 | 19),
        51..=55 => n == 16,
        34 | 37 => n == 15,
        30 | 36 | 38 | 39 => n >= 14,
        _ => n >= 16,
    }
}

/// The groups are a list. Prices: every group ends in 00 or 50 (years are no such list, no card starts 20). Sizes: groups of
/// one size below four that only rise or only fall, seven or more of them or five or more in even steps; the last group
/// may be something else (a price behind the sizes).
fn list(groups: &[&[char]]) -> bool {
    let value = |g: &[char]| g.iter().fold(0i64, |n, x| 10 * n + x.to_digit(10).unwrap_or(0) as i64);
    let sizes = |g: &[&[char]]| {
        let steps: Vec<i64> = g.windows(2).map(|w| value(w[1]) - value(w[0])).collect();
        g.len() >= 5 && g.iter().all(|x| x.len() < 4 && x.len() == g[0].len())
            && (steps.iter().all(|x| *x == steps[0] && *x != 0)
                || g.len() >= 7 && (steps.iter().all(|x| *x > 0) || steps.iter().all(|x| *x < 0)))
    };
    groups.len() > 1 && groups.iter().all(|g| g.len() >= 3 && matches!(g[g.len() - 2..], ['0', '0'] | ['5', '0']))
        || sizes(groups) || groups.split_last().map_or(false, |(_, front)| sizes(front))
}

fn texts<'a>(c: &'a [char], groups: &[Group]) -> Vec<&'a [char]> {
    groups.iter().map(|g| &c[g.a..g.b]).collect()
}

/// Are these groups one card number? `starts`: they stand at the start of their chain
fn card(c: &[char], g: &[Group], starts: bool) -> bool {
    let n: usize = g.iter().map(|x| x.len()).sum();
    if !(13..=19).contains(&n) {
        return false;
    }
    let sizes: Vec<usize> = g.iter().map(|x| x.len()).collect();
    // dates and amounts mix dots with blanks; a card is written one way, but for fours that nothing else is
    let gaps: Vec<Option<char>> = g.windows(2).map(|w| c[w[0].b..w[1].a].iter().find_map(|x| sign(*x))).collect();
    let signed = gaps.iter().any(|x| x.is_some());
    if signed && sizes.iter().any(|x| *x != 4) && gaps.iter().any(|x| *x != gaps[0]) {
        return false;
    }
    let d = digits(c, g);
    if !luhn(&d) || list(&texts(c, g)) {
        return false;
    }
    let printed = matches!(sizes[..], [_] | [4, 4, 4, 4] | [4, 4, 4, 1..=3] | [4, 4, 4, 4, 1..=3] | [4, 6, 4] | [4, 6, 5] | [6, 13]);
    // five groups are a long card only where the network has long ones (a mistyped IBAN is grouped like this too)
    if printed {
        return payment(&d) && (sizes.len() != 5 || network(&d));
    }
    let front = &sizes[..sizes.len() - 1];
    // any other way: groups of four or more, or, from the start of a run, a few groups or groups of one size
    let fours = front.iter().all(|x| *x >= 4) && (!signed || sizes[sizes.len() - 1] >= 4);
    let even = starts && !signed && sizes.iter().all(|x| *x >= 2) && (sizes.len() <= 4 || front.iter().all(|x| *x == front[0]));
    (fours || even) && network(&d)
}

/// The places of the IBANs and links of a text. Letters and digits that only look like an IBAN (the check sum says no)
/// are none: nothing else would mask the card number in them.
fn foreign(r: &Rules, c: &[char]) -> Vec<(usize, usize)> {
    let checks = |a: usize, b: usize| {
        iban_checks(&c[a..b].iter().filter(|x| x.is_alphanumeric()).copied().collect::<Vec<char>>())
    };
    let mut out: Vec<(usize, usize)> = r.iban.find_iter(c).iter().map(|m| (m.start(), m.end())).filter(|&(a, b)| checks(a, b)).collect();
    for m in r.link.find_iter(c).iter() {
        if r.card_link.find_iter(&c[m.start()..m.end()]).is_empty() {
            out.push((m.start(), m.end()));
        }
    }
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
                if !inside(&not, a, b) && card(c, &chain[s..e], s == 0) {
                    out.push((a, b));
                }
            }
        }
    }
    // windows that overlap are one place
    super::location::merged(out)
}

/// What stands in its line before a piece of a split number
#[derive(Clone, Copy, PartialEq)]
enum Before {
    /// no letter
    Nothing,
    /// a word that says the number goes on (`GOES_ON`)
    GoesOn,
    /// any other word: a name and its number look the same
    Word,
}

/// One line of a chat as a piece of a number sees it
struct Line {
    msg: usize,
    sender: Option<String>,
    c: Vec<char>,
    /// the groups a piece can be made of at the start of the line and at its end, and whether the first are all of it
    lead: Vec<Group>,
    trail: Vec<Group>,
    before_lead: Before,
    before_trail: Before,
    whole: bool,
    /// the runs behind a word that says the number goes on, in the middle of the line ("son 4 hane 1111 olacak")
    middle: Vec<Vec<Group>>,
    digits: bool,
    /// one of three or more lines in a row with a word and a number of the same length: a list of names and numbers
    listed: bool,
}

impl Line {
    fn new(r: &Rules, msg: usize, sender: Option<&str>, text: &[char]) -> Line {
        let c = text.to_vec();
        let edge = |x: &char| x.is_whitespace() || DASH_CH.contains(*x) || ".,;:!?*_~()/|\u{2026}".contains(*x);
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
        let letter = c.iter().position(|x| x.is_alphabetic()).unwrap_or(c.len());
        let before = |at: usize| {
            if at <= letter {
                Before::Nothing
            } else if !r.goes_on.find_iter(&c[at.saturating_sub(30)..at]).is_empty() {
                Before::GoesOn
            } else {
                Before::Word
            }
        };
        // a word or two may stand before a piece that goes on ("devam\u{131} 1111 1111")
        let opens = |at: usize| {
            let before = &c[a.min(at)..at];
            before.len() <= 20 && !before.iter().any(|x| x.is_ascii_digit())
                && before.split(|x| x.is_whitespace()).filter(|w| !w.is_empty()).count() <= 2
        };
        let start = |chain: &[Group]| {
            let mut out: Vec<Group> = Vec::new();
            for g in chain.iter().take(MOST) {
                if out.last().map_or(false, |p| !across(p, g)) {
                    break;
                }
                out.push(*g);
            }
            out
        };
        let mut lead = all.first().filter(|g| opens(g[0].a)).map_or(Vec::new(), |g| start(g));
        let middle = all.iter().skip(1).filter(|g| before(g[0].a) == Before::GoesOn).map(|g| start(g)).filter(|g| piece(g)).collect();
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
        // a line with no run of three digits says nothing about a number ("2 dk"), but for a run of pairs ("11 11 11 11")
        let pairs = |g: &Vec<Group>| {
            g.iter().map(|x| x.len()).sum::<usize>() >= 6 && !c[g[0].a..g[g.len() - 1].b].iter().any(|x| sign(*x).is_some())
        };
        let digits = all.iter().any(|g| g.iter().any(|x| x.len() >= 3) || pairs(g));
        let at = |groups: &[Group]| groups.first().map_or(Before::Nothing, |g| before(g.a));
        let (before_lead, before_trail) = (at(&lead), at(&trail));
        Line { msg, sender: sender.map(str::to_string), c, lead, trail, before_lead, before_trail, whole, middle, digits, listed: false }
    }

    /// How many digits stand behind a word at the end of the line, for `mark_lists`
    fn named(&self) -> Option<usize> {
        (self.before_trail == Before::Word).then(|| self.trail.iter().map(|g| g.len()).sum())
    }

    fn piece(&self, groups: &[Group]) -> (usize, Vec<char>) {
        (self.msg, self.c[groups[0].a..groups[groups.len() - 1].b].to_vec())
    }
}

/// Mark the lines of every list of names and numbers (`Line::listed`)
fn mark_lists(lines: &mut [Line]) {
    let mut a = 0;
    while a < lines.len() {
        let mut b = a + 1;
        while b < lines.len() && lines[a].named().is_some() && lines[b].named() == lines[a].named() && lines[b].sender == lines[a].sender {
            b += 1;
        }
        if b - a >= 3 {
            lines[a..b].iter_mut().for_each(|x| x.listed = true);
        }
        a = b;
    }
}

/// Digits that are a whole card number by themselves
fn complete(d: &str) -> bool {
    (13..=MOST).contains(&d.len()) && network(d) && luhn(d)
}

/// The numbers split over lines: per piece (message, its characters). The first piece ends its line, the last starts or
/// ends one, those between are whole lines. A number that is whole already takes no further piece (the amount under it).
/// A piece behind a word that does not say that the number goes on may be a name and its number: it counts once, where
/// it or what is found of the number already has eight digits, and never in a list.
fn split<'a>(r: &Rules, lines: &'a [Line]) -> Vec<(usize, Vec<char>)> {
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
            let mut run = texts(&first.c, &first.trail[s..]);
            let (mut i, mut skipped, mut word) = (k + 1, 0, false);
            while pieces.len() < MAX_PIECES && i < lines.len() {
                let next = &lines[i];
                i += 1;
                let same = next.sender == first.sender;
                if next.digits && !same {
                    break;
                }
                let allowed = |before: Before, groups: &[Group], found: usize| {
                    let n = groups.iter().map(|g| g.len()).sum::<usize>();
                    before != Before::Word || !word && !next.listed && (found >= 8 || groups.len() > 1 && n >= 8)
                };
                // the last piece: the first groups of the line or of a run in it, or the run at its end ("son 4 hane 1111")
                let starts = |g: &'a [Group], before: Before| (1..=g.len()).map(move |e| (&g[..e], before));
                let ends = starts(&next.lead, next.before_lead).chain(next.middle.iter().flat_map(|g| starts(g, Before::GoesOn)))
                    .chain(Some((&next.trail[..], next.before_trail)).filter(|g| !g.0.is_empty()));
                for (groups, before) in ends.filter(|_| same) {
                    let part = digits(&next.c, groups);
                    if part.len() >= 3 && allowed(before, groups, number.len()) && complete(&format!("{number}{part}"))
                        && !list(&[&run[..], &texts(&next.c, groups)[..]].concat())
                        && r.unit_here.match_at(&next.c, groups[groups.len() - 1].b).is_none()
                    {
                        out.extend(pieces.iter().cloned());
                        out.push(next.piece(groups));
                    }
                }
                if !next.digits {
                    skipped += 1;
                    if skipped > SKIP {
                        break;
                    }
                    continue;
                }
                let part = digits(&next.c, &next.lead);
                if !next.whole || part.len() < 4 || !allowed(next.before_lead, &next.lead, number.len()) {
                    break;
                }
                word |= next.before_lead == Before::Word;
                number.push_str(&part);
                run.extend(texts(&next.c, &next.lead));
                if complete(&number) {
                    break;
                }
                pieces.push(next.piece(&next.lead));
            }
        }
    }
    out
}

/// A blank or a sign that joins two things of a line
fn joiner(x: char) -> bool {
    x != '\n' && (blank(x) || DASH_CH.contains(x) || sign(x).is_some() || matches!(x, ';' | ':' | '|' | '+'))
}

/// Blank the places and the signs that join something to them, so that what stands behind a sign is seen on its own
fn hide(c: &mut [char], places: &[(usize, usize)]) {
    // the signs are found before anything is blanked: no place walks over what another one left
    let wide: Vec<(usize, usize)> = places.iter().map(|&(a, b)| {
        (a - c[..a].iter().rev().take_while(|x| joiner(**x)).count(), b + c[b..].iter().take_while(|x| joiner(**x)).count())
    }).collect();
    for (a, b) in wide {
        c[a..b].fill(' ');
    }
}

/// What a chat says about its texts: which are near a card number, and which hold a piece of one
#[derive(Default)]
pub struct Context {
    /// the messages near a card number, by their number in the anonymizer
    near: HashSet<usize>,
    /// their texts, for a text that comes without its message (a quote)
    texts: HashSet<String>,
    /// the pieces of split numbers, per message and per text: a piece is one only where its number stands
    pieces: HashMap<usize, HashSet<Vec<char>>>,
    quoted: HashMap<String, HashSet<Vec<char>>>,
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
            let mut lines: Vec<Line> = msgs.iter().enumerate().flat_map(|(i, m)| {
                m.1.iter().flat_map(move |t| t.1.split(|x| *x == '\n').map(move |l| (i, m.0, l)))
            }).filter(|x| x.2.iter().any(|c| !c.is_whitespace())).map(|(i, s, l)| Line::new(r, i, s, l)).collect();
            mark_lists(&mut lines);
            for (i, piece) in split(r, &lines) {
                holds[i] = true;
                for t in &msgs[i].1 {
                    out.quoted.entry(t.0.clone()).or_default().insert(piece.clone());
                }
                if i >= before {
                    out.pieces.entry(i - before).or_default().insert(piece);
                }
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

    /// The pieces of split numbers that the text `s` of message `m` holds
    pub fn pieces(&self, s: &str, m: Option<usize>) -> Option<&HashSet<Vec<char>>> {
        match m {
            Some(m) => self.pieces.get(&m),
            None => self.quoted.get(s),
        }
    }

    /// The places of one reading of a text: (those that are card data whatever else masks them, the bare groups of
    /// digits, which are card data only where nothing else is masked). `near`: the chat says so (`Context::near`);
    /// `pieces`: `Context::pieces`.
    pub fn spans(&self, c: &[char], near: bool, pieces: Option<&HashSet<Vec<char>>>) -> (Vec<(usize, usize)>, Vec<(usize, usize)>) {
        let (mut sure, mut bare) = (Vec::new(), Vec::new());
        if OFF.with(|x| x.get()) || !c.iter().any(|x| x.is_ascii_digit()) {
            return (sure, bare);
        }
        RULES.with(|r| {
            sure = numbers(r, c);
            // a piece of a split number starts and ends with a run of digits
            if let Some(pieces) = pieces {
                for chain in chains(c) {
                    for s in 0..chain.len() {
                        for e in s..chain.len().min(s + MOST) {
                            if pieces.contains(&c[chain[s].a..chain[e].b]) {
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
            // the word stays readable, and what stands beside the whole of it is seen on its own
            let words = r.word.find_iter(c);
            sure.extend(words.iter().filter_map(|m| r.word.named(m, "v")));
            let mut bared = rest.clone();
            for m in &words {
                bared[m.start()..m.end()].fill(' ');
            }
            let mut from = 0;
            for line in bared.split(|x| *x == '\n') {
                let end = line.iter().rposition(|x| !x.is_whitespace()).map_or(0, |i| i + 1);
                if let Some((a, b)) = r.expiry_line.match_at(&line[..end], 0).and_then(|m| r.expiry_line.named(&m, "v")) {
                    sure.push((from + a, from + b));
                }
                from += line.len() + 1;
            }
            let seen = rest.clone();
            hide(&mut rest, &sure[found..]);
            let not = foreign(r, c);
            let codes = |rest: &[char]| -> Vec<(usize, usize)> {
                r.bare.find_iter(rest).iter().map(|m| (m.start(), m.end()))
                    .filter(|&(a, b)| !inside(&not, a, b) && r.unit.match_at(c, b).is_none()).collect()
            };
            // `MM.YY` in a line with more in it: only where a card number, a code or a word with its value stands beside it
            let dotted: Vec<(usize, usize)> = r.expiry_beside.find_iter(&rest).iter().map(|m| (m.start(), m.end()))
                .filter(|&(a, b)| !inside(&not, a, b) && r.unit.match_at(c, b).is_none()).collect();
            if !dotted.is_empty() {
                let mut alone = rest.clone();
                hide(&mut alone, &dotted);
                let data: Vec<(usize, usize)> = codes(&alone).into_iter().chain(sure.iter().copied())
                    .chain(words.iter().map(|m| (m.start(), m.end()))).collect();
                let (starts, ends): (HashSet<usize>, HashSet<usize>) = data.into_iter().unzip();
                let gap = |x: &&char| joiner(**x) || "()[]".contains(**x);
                let beside = |&(a, b): &(usize, usize)| {
                    let right = b + seen[b..].iter().take(5).take_while(gap).count();
                    let left = a - seen[..a].iter().rev().take(5).take_while(gap).count();
                    (b..=right).any(|i| starts.contains(&i)) || (left..=a).any(|i| ends.contains(&i))
                };
                let dotted: Vec<(usize, usize)> = dotted.into_iter().filter(beside).collect();
                hide(&mut rest, &dotted);
                sure.extend(dotted);
            }
            bare = codes(&rest);
        });
        (sure, bare)
    }
}
