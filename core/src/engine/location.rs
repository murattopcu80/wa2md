//! Shared locations (issue #56): a link to a place on a map and a pair of coordinates are one label each. A place that a
//! person shares is often a home or a workplace, so when in doubt it is masked.
//! - A link to a map service with a path or a query is masked as a whole: the id of a short link leads to the place. The
//!   bare host of the service stays.
//! - A link of any other host that holds a pair of coordinates, and a `geo:` URI, as a whole.
//! - Two numbers with four decimals or more (about 11 m; prices and measures have fewer), one within -90..90 and the other
//!   within -180..180, in either order.
//! - Two positions in degrees with a hemisphere letter, with any number of decimals or with minutes and seconds.
//!
//! The rule only finds places. `Anonymizer::masked` adds them to what the other rules mask in the text as written, so it
//! can add a mask and never take one away. A place covers the digit run it takes a part of (`widened`).
//!
//! Known cost: two other numbers with that many decimals side by side ('3.14159, 2.71828') are taken for a place.

use super::rx::{Rx, M};
use crate::plain::Sub;
use crate::tab::DIGIT_RUN;
use crate::uni;

/// The characters of a link: up to a blank, an angle bracket or a double quote
const CH: &str = r#"[^\s<>"\u201c\u201d]"#;
/// Map services: the host, with the part of the path that makes it a map where the host has other pages too
const HOSTS: &str = concat!(
    r"maps\.google(?:\.[a-z]{2,3}){1,2}|maps\.googleapis\.com|google(?:\.[a-z]{2,3}){1,2}/maps|maps\.app\.goo\.gl|goo\.gl/maps",
    r"|maps\.apple(?:\.com)?|maps\.yandex(?:\.[a-z]{2,3}){1,2}|yandex(?:\.[a-z]{2,3}){1,2}/(?:maps|harita)",
    r"|openstreetmap\.org|osm\.org|ul\.waze\.com|waze\.com(?:/[a-z\-]{2,7})?/(?:ul|live-map)|bing\.com/maps",
    r"|(?:wego|share)\.here\.com|what3words\.com|w3w\.co|plus\.codes|foursquare\.com/v");

/// a hemisphere letter before and after a number; K, G, D and B are the Turkish ones
const BEFORE: &str = r"(?:(?<![^\W\d_])[NSEWKGDB][ \t\u00a0]?)";
const AFTER: &str = r"(?:[ \t\u00a0]?[\u00b0\u00ba])?(?:[ \t\u00a0]?[NSEWKGDB](?![^\W\d_]))?";
const SIGN: &str = r"[+\-\u2212]?";
/// the word before the second number: 'lat: 12.3456, lon: 65.4321'
const WORD: &str = r"(?:(?i:latitude|lat|longitude|long|lon|lng|enlem|boylam)[ \t]*[:=]?[ \t]*)";
/// degrees, with minutes and seconds or without
const DEGREES: &str = concat!(
    r"\d{1,3}(?:[.,]\d+)?[ \t\u00a0]?[\u00b0\u00ba](?:[ \t\u00a0]?\d{1,2}(?:[.,]\d+)?[ \t\u00a0]?['\u2032\u2019]",
    r#"(?:[ \t\u00a0]?\d{1,2}(?:[.,]\d+)?[ \t\u00a0]?(?:["\u2033\u201d]|''))?)?"#);

thread_local! {
    static OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static RULES: Rules = Rules::new();
}

/// Test hook (not reachable through `api::call` or the C ABI): the engine without this rule, as the frozen corpus of
/// tests/parity.rs recorded it.
pub fn off_for_test(off: bool) {
    OFF.with(|x| x.set(off));
}

struct Rules {
    map: Rx,
    link: Rx,
    /// a pair of coordinates inside a link, as links write it
    in_link: Rx,
    geo: Rx,
    /// with a decimal point, with a decimal comma
    pairs: [Rx; 2],
    /// a further pair directly behind one, after a sign: a list of positions is one place
    more: [Rx; 2],
    degrees: Rx,
    digit_run: Rx,
}

fn rx(src: &str) -> Rx {
    let parts = [("CH", CH), ("HOSTS", HOSTS), ("BEFORE", BEFORE), ("AFTER", AFTER), ("SIGN", SIGN), ("WORD", WORD),
                 ("DEG", DEGREES)];
    let src = parts.iter().fold(src.to_string(), |s, (k, v)| s.replace(&format!("%{k}%"), v));
    Rx::new(&src).expect("location pattern")
}

impl Rules {
    fn new() -> Rules {
        let pair = |first: &str, number: &str, sep: &str, end: &str| {
            rx(&format!("{first}%BEFORE%?%SIGN%(?P<a>{number})%AFTER%{sep}%BEFORE%?%SIGN%(?P<b>{number})%AFTER%{end}"))
        };
        // one way to read a run of blanks: more of them only after a sign or a line break
        let labelled = r"[ \t\u00a0]*(?:(?:[,;/|~]|\r?\n)\s*)?%WORD%";
        let point = format!(r"(?:{labelled}|[ \t\u00a0]*[,;/|~][ \t\u00a0]*(?:\r?\n[ \t]*)?|[ \t\u00a0]+)");
        // a decimal comma: a comma alone does not separate the two numbers
        let comma = format!(r"(?:{labelled}|[ \t\u00a0]*[;/|~][ \t\u00a0]*(?:\r?\n[ \t]*)?|,?[ \t\u00a0]+|,[ \t]*\r?\n[ \t]*)");
        Rules {
            // also a link that stands percent-encoded inside another one
            map: rx(concat!(r"(?:(?<![\w\-.@])|(?<=%2[Ff])|(?<=%3[Dd]))(?:(?i:https?)://)?(?:[A-Za-z0-9\-]{1,10}\.){0,2}",
                            r"(?i:%HOSTS%)(?::\d{1,5})?(?:[/?#]|%2[Ff]|%3[Ff])(?=%CH%*?[\w=@%])%CH%*")),
            link: rx(r"(?<![\w\-.@])(?:(?i:https?)://|(?:[\w\-]+\.)+[A-Za-z]{2,}(?::\d{1,5})?[/?#])%CH%*"),
            in_link: rx(concat!(r"(?<![\d.])(?P<a>\d{1,3}\.\d{4,})",
                                r"(?:%[0-9A-Fa-f]{2}|![0-9][a-z]|&(?:amp;)?\w*=|[,;/~|+:_ \-])+(?P<b>\d{1,3}\.\d{4,})")),
            geo: rx(r"(?<!\w)(?i:geo):[+\-]?\d{1,3}(?:\.\d+)?,[+\-]?\d{1,3}(?:\.\d+)?%CH%*"),
            pairs: [
                pair(r"(?<![\d.])(?<!\d,)", r"\d{1,3}\.\d{4,}", &point, r"(?!\d)(?!\.\d)"),
                pair(r"(?<![\d.,])", r"\d{1,3},\d{4,}", &comma, r"(?!\d)(?!,\d)"),
            ],
            more: [
                pair(r"[ \t\u00a0]*[,;/|~][ \t\u00a0]*", r"\d{1,3}\.\d{4,}", &point, r"(?!\d)(?!\.\d)"),
                pair(r"[ \t\u00a0]*[;/|~][ \t\u00a0]*", r"\d{1,3},\d{4,}", &comma, r"(?!\d)(?!,\d)"),
            ],
            degrees: rx(concat!(r"(?<![\d.,])(?:",
                                r"%DEG%[ \t\u00a0]?[NSEWKGDB](?![^\W\d_])[ \t\u00a0]*(?:(?:[,;/|]|\r?\n)\s*)?%DEG%[ \t\u00a0]?[NSEWKGDB](?![^\W\d_])",
                                r"|%BEFORE%%DEG%[ \t\u00a0]*(?:(?:[,;/|]|\r?\n)\s*)?%BEFORE%%DEG%(?!\d))")),
            digit_run: rx(DIGIT_RUN),
        }
    }
}

/// Both numbers can be a latitude and a longitude, in either order
fn in_range(rx: &Rx, m: &M, c: &[char]) -> bool {
    let value = |g: &str| rx.text(m, c, g).replace(',', ".").parse::<f64>().unwrap_or(0.0);
    let (a, b) = (value("a"), value("b"));
    a.min(b) <= 90.0 && a.max(b) <= 180.0
}

/// The places of `c` where `rx` finds two numbers in range; pairs that `more` finds directly behind one are one place with
/// it ('41.0123,28.9765,41.0124,28.9766': the first number of the second pair stands behind a comma and starts none)
fn pairs(rx: &Rx, more: Option<&Rx>, c: &[char], out: &mut Vec<(usize, usize)>) {
    let mut pos = 0;
    while let Some(m) = rx.search_in(c, pos, c.len()) {
        if in_range(rx, &m, c) {
            let mut end = m.end();
            while let Some(n) = more.and_then(|x| x.match_at(c, end).filter(|n| in_range(x, n, c))) {
                end = n.end();
            }
            out.push((m.start(), end));
            pos = end;
        } else {
            // the second number can be the first one of the next pair
            pos = rx.named(&m, "a").map_or(m.end(), |x| x.1);
        }
    }
}

/// The end of a link without the punctuation of the sentence around it, and without a bracket that the link does not open
fn link_end(c: &[char], start: usize, mut end: usize) -> usize {
    let count = |x: char| c[start..end].iter().filter(|z| **z == x).count() as isize;
    let mut over = [count(')') - count('('), count(']') - count('['), count('}') - count('{')];
    while end > start {
        let x = c[end - 1];
        match ")]}".find(x) {
            Some(i) if over[i] > 0 => over[i] -= 1,
            _ if ".,;:!?'\u{2019}\u{2026}*~_".contains(x) => {}
            _ => break,
        }
        end -= 1;
    }
    end
}

fn places(r: &Rules, c: &[char]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    // a map link has a host with a dot and a path or a query behind it
    if c.contains(&'.') && c.iter().any(|x| matches!(x, '/' | '?' | '#' | '%')) {
        out.extend(r.map.find_iter(c).iter().map(|m| (m.start(), link_end(c, m.start(), m.end()))));
        for m in r.link.find_iter(c) {
            let mut inside = Vec::new();
            pairs(&r.in_link, None, &c[m.start()..m.end()], &mut inside);
            if !inside.is_empty() {
                out.push((m.start(), link_end(c, m.start(), m.end())));
            }
        }
    }
    if c.windows(4).any(|w| w[3] == ':' && w[..3].iter().zip("geo".chars()).all(|(a, b)| a.to_ascii_lowercase() == b)) {
        out.extend(r.geo.find_iter(c).iter().map(|m| (m.start(), link_end(c, m.start(), m.end()))));
    }
    if c.iter().filter(|x| uni::is_decimal(**x)).take(10).count() == 10 {
        for (rx, more) in r.pairs.iter().zip(&r.more) {
            pairs(rx, Some(more), c, &mut out);
        }
    }
    if c.iter().any(|x| matches!(x, '\u{b0}' | '\u{ba}')) {
        out.extend(r.degrees.find_iter(c).iter().map(|m| (m.start(), m.end())));
    }
    out
}

/// The places in the order of the text; those that overlap are one (a link and the coordinates that go on behind its end)
pub fn merged(mut all: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    all.sort();
    let mut one: Vec<(usize, usize)> = Vec::new();
    for (a, b) in all {
        match one.last_mut() {
            Some(x) if a < x.1 => x.1 = x.1.max(b),
            _ => one.push((a, b)),
        }
    }
    one
}

/// The shared locations of `c`, in the order of the text
pub fn spans(c: &[char]) -> Vec<(usize, usize)> {
    if OFF.with(|x| x.get()) {
        return Vec::new();
    }
    merged(RULES.with(|r| places(r, c)))
}

/// The places of `c`, each with the rest of the digit run it stands in: the leak check of a tab round reads a number across
/// blanks and line breaks and clears it as a whole, so a location that takes a part of such a run would leave the other
/// part readable. `masked`: what the other rules replace; the run ends there, as it does in the text they leave.
///
/// One pass (the round runs in the owner's browser tab): `places` and the runs are in the order of the text, a place inside
/// the one before it as widened is left out, and no place walks back over text that the one before it walked.
pub fn widened(c: &[char], places: Vec<(usize, usize)>, masked: &[Sub]) -> Vec<(usize, usize)> {
    let runs: Vec<(usize, usize)> = RULES.with(|r| r.digit_run.find_iter(c).iter().map(|m| (m.start(), m.end())).collect());
    let mut taken = vec![false; c.len()];
    for x in masked {
        taken[x.st.min(c.len())..x.en.min(c.len())].fill(true);
    }
    let mut wide: Vec<(usize, usize)> = Vec::with_capacity(places.len());
    let mut first = 0;      // the first run that does not end before the place
    for (a, b) in places {
        // where the place before it ends: up to there the text is walked
        let floor = wide.last().map_or(0, |w| w.1);
        if b <= floor {
            continue;
        }
        while first < runs.len() && runs[first].1 <= a {
            first += 1;
        }
        let (mut s, mut e, mut touches) = (a, b, false);
        for &(x, y) in runs[first..].iter().take_while(|r| r.0 < b) {
            while s > x.max(floor) && !taken[s - 1] {
                s -= 1;
            }
            // the run goes on into the place before it: both are one
            touches |= s == floor && floor > x && !taken[s - 1];
            while e < y && !taken[e] {
                e += 1;
            }
        }
        // the label takes no blank or sign at an end that the run adds
        while s < a && !(uni::is_decimal(c[s]) || c[s] == '+') {
            s += 1;
        }
        while e > b && !uni::is_decimal(c[e - 1]) {
            e -= 1;
        }
        if touches {
            if let Some(w) = wide.pop() {
                (s, e) = (w.0, e.max(w.1));
            }
        }
        wide.push((s, e));
    }
    merged(wide)
}

/// A mask of another rule that overlaps a place is one with it: (the places, the masks that stay, those inside a place).
/// The label of the place names the whole, whichever is longer: the leak check of a tab round reads that label as digits
/// (`tab::LeakRx::beside`), and under the label of the other mask it would not know that digits went. `places` and `masks`
/// are in the order of the text and the masks do not overlap each other (`plain::subs`); one pass.
pub fn joined(places: Vec<(usize, usize)>, mut masks: Vec<Sub>) -> (Vec<(usize, usize)>, Vec<Sub>, Vec<Sub>) {
    let (mut out, mut stay, mut inside): (Vec<(usize, usize)>, Vec<Sub>, Vec<Sub>) = (Vec::new(), Vec::new(), Vec::new());
    masks.sort_by_key(|x| (x.st, x.en));
    let mut masks = masks.into_iter().peekable();
    for (mut a, mut b) in places {
        // the place before it grew over the start of this one
        if out.last().map_or(false, |x| a < x.1) {
            let x = out.pop().unwrap();
            (a, b) = (x.0, b.max(x.1));
        }
        // before the place; something added at its first character belongs to it, as in `plain::unite`
        while let Some(x) = masks.next_if(|x| if x.st < x.en { x.en <= a } else { x.st < a }) {
            stay.push(x);
        }
        while let Some(x) = masks.next_if(|x| x.st < b) {
            (a, b) = (a.min(x.st), b.max(x.en));
            inside.push(x);
        }
        out.push((a, b));
    }
    stay.extend(masks);
    (out, stay, inside)
}
