//! Payment cards, IBANs and the numbers that a keyword names (issue #57). When in doubt a number is masked: no check digit
//! is computed here, so a mistyped digit never makes a number readable.
//! - `iban_num`: country code and length of an IBAN, in any case, with single spaces, dots or hyphens. The older rule
//!   (`patterns::IBAN_ANY` with `iban_valid`) stays for countries that are not in `LENGTHS`.
//! - `card_num`: 13 to 19 digits in the groups of a card, or one run of digits with the start and length of a card brand.
//! - `Active::number_finds`: the number after a card, IBAN, identity, tax or bank account word (pack fields
//!   `card_words`, `id_words`, `account_words`).
//!
//! None of them replaces text: `Active::number_finds` gives places. The engine masks the text as without these rules
//! (the chat pattern, the phone shapes read after it, the names of the context, the paths of links), and
//! `Anonymizer::with_numbers` unites the places of that result with these (`plain::united`: places that overlap are
//! one, the longest names it). Nothing decides about the text after the union, so a number never ends inside a phone, a
//! plate or a link and leaves the rest readable, and no rule sees a number label where it saw digits before; with these
//! rules everything is masked that is masked without them (tests/numbers.rs, `nothing_is_masked_less`).
//!
//! A number takes the whole digit run it stands in, as the leak check of the web path reads a run (`LeakRx::digits` in
//! crate::tab: digits with spaces, dots, hyphens, slashes, brackets and line breaks between them), also on into the
//! next line of the message (`carry`). What this engine cannot see of such a run (the quote above a text, the line
//! behind a hidden character) is the leak check's: it reads the labels of these rules (`labels`) as digits
//! (`LeakRx::beside` in crate::tab), so the rest of a run beside a label is masked there as it was without the label.
//!
//! Three rules know an IBAN, and the union decides between them: `iban` of the pack (its own country, check sum not
//! computed), `IBAN_ANY` with `iban_valid` (any country, the check sum must fit), `iban_num` here (the length of the
//! country, any writing, no check sum). All three give the same label.

use super::anonymizer::iban_valid;
use super::patterns::{Active, IBAN_ANY};
use super::rx::{Rx, M};
use crate::packs::{Pack, PackData};
use crate::pystr::*;
use crate::uni;

/// Length of an IBAN and the countries that have it
const LENGTHS: [(usize, &str); 18] = [
    (15, "NO"), (16, "BE"), (18, "DK|FI|FK|FO|GL|NL|SD"), (19, "MK|SI"), (20, "AT|BA|EE|KZ|LT|LU|MN|XK"), (21, "CH|HR|LI|LV"),
    (22, "BG|BH|CR|DE|GB|GE|IE|ME|RS|VA"), (23, "AE|GI|IL|IQ|OM|SO|TL"), (24, "AD|CZ|ES|MD|PK|RO|SA|SE|SK|TN|VG"),
    (25, "LY|PT|ST"), (26, "IS|TR"), (27, "BI|DJ|FR|GR|IT|MC|MR|SM"), (28, "AL|AZ|BY|CY|DO|GT|HN|HU|LB|NI|PL|SV"),
    (29, "BR|EG|PS|QA|UA"), (30, "JO|KW|MU|YE"), (31, "MT|SC"), (32, "LC"), (33, "RU"),
];

/// between two characters of an IBAN; between two groups of a card
const ONE: &str = r"[ \u00a0.\-\u2010-\u2015\u2212]?";
const CARD_SEP: &str = r"[ \u00a0.\-\u2010-\u2015\u2212]{1,2}";
/// the end of a number that may hold letters; the end of digits. Neither ends inside an e-mail address.
const END: &str = r"(?![\w@])(?![.+\-][\w.+\-]*@)";
const DIGITS_END: &str = r"(?!\d)(?![\w.+\-]*@)";
/// between two groups of a number after its keyword; what follows is no date and no plate
const SEP: &str = concat!(r"(?:[ \u00a0]?[./\-\u2010-\u2015\u2212][ \u00a0]?|[ \u00a0]{1,2})",
                          r"(?!(?:0?[1-9]|[12]\d|3[01])[./](?:0?[1-9]|1[0-2])[./](?:19|20)?\d{2}(?!\d))",
                          r"(?!\d{2} ?[A-Z]{1,3} ?\d{2,4}(?!\d))");
/// punctuation after a keyword, or between the words that follow it
const GAP: &str = r"[ \t\u00a0]*(?:[:=#>*_.()\-\u2010-\u2015\u2212\u2192]{1,3}|/(?!/))?[ \t\u00a0]*";

/// The names of the keyword groups: the keys of the labels
const KINDS: [&str; 4] = ["iban", "card", "number", "national_id"];

thread_local! {
    static OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test hook (not reachable through `api::call` or the C ABI): the engine without these rules, as the frozen corpus of
/// tests/parity.rs recorded it.
pub fn off_for_test(off: bool) {
    OFF.with(|x| x.set(off));
}

pub fn on() -> bool {
    !OFF.with(|x| x.get())
}

/// `%NAME%` in a pattern replaced by its part
fn fill(src: &str, parts: &[(&str, &str)]) -> String {
    parts.iter().fold(src.to_string(), |s, (k, v)| s.replace(&format!("%{k}%"), v))
}

fn iban_num() -> String {
    // 'TR 33 0006 ...': the country code in capitals can stand apart. Not that of Norway: 'NO 8691234567890' is a barcode
    // after the Turkish word for number, and 'no 12 ...' in small letters is a sentence.
    let countries: Vec<String> = LENGTHS.iter().map(|(n, c)| {
        let apart = if *c == "NO" { String::new() } else { format!(r"|(?:{c}){ONE}\d{ONE}\d") };
        format!(r"(?:(?i:{c})\d{{2}}{apart})(?:{ONE}[A-Za-z0-9]){{{}}}{END}", n - 4)
    }).collect();
    // at least eight digits, and never five letters in a row before them: 'no12 araç geldi' is a sentence
    let digits = fill(r"(?=[A-Za-z]{2}%ONE%\d%ONE%\d(?:(?:%ONE%[A-Za-z]){0,4}%ONE%\d){8})", &[("ONE", ONE)]);
    format!(r"(?<!\w){digits}(?:{})", countries.join("|"))
}

fn card_num() -> String {
    fill(concat!(
        r"(?<!\d)(?=[1-9])(?:",
        // 4-4-4-4 and longer; four years or four round amounts in a row are no card
        r"(?!(?:(?:19|20)\d{2}%S%){3}(?:19|20)\d{2}(?!\d))(?!(?:[1-9]\d[05]0%S%){3}[1-9]\d[05]0(?!\d))",
        r"\d{4}(?:%S%\d{4}){3,}(?:%S%\d{3}(?![\w]|[/:.,]\d))?(?!\d)",
        // 4-6-5 and 4-6-4
        r"|\d{4}%S%\d{6}%S%\d{4,5}(?!\d)",
        // 13 to 15 digits: with hyphens, as four amounts can stand next to each other with spaces; 4-4-5 of a debit card
        r"|\d{4}(?:-\d{4}){2}-\d{1,3}(?!\d)",
        r"|[56]\d{3}%S%\d{4}%S%\d{5}(?!\d)",
        // one run of digits, not in a link: 16 digits with the start of a brand, 15 with that of American Express
        r"|(?<![\w/=])(?<!\d[.,\-])",
        r"(?:(?:4\d{3}|5[1-5]\d{2}|2[2-7]\d{2}|35\d{2}|6(?:011|2\d{2}|4[4-9]\d|5\d{2})|9792)\d{12}|3[47]\d{13})(?!\w|[.,\-]\d))",
    ), &[("S", CARD_SEP)])
}

pub struct Numbers {
    iban_rx: Rx,
    card_rx: Rx,
    iban_any: Rx,
    /// a currency or unit after a number: the number is an amount
    unit: Rx,
    /// the keywords; the group that matched is one of `KINDS`
    word: Rx,
    /// per kind: what stands between keyword and number, and the number (group `v`)
    value: Vec<Rx>,
}

impl Numbers {
    /// the keyword group that matched, an index of `KINDS`
    fn kind(&self, m: &M) -> Option<usize> {
        KINDS.iter().position(|k| self.word.named(m, k).is_some())
    }

    /// The keywords are those of every shipped pack and of the pack in use: a chat in one language can name a number in
    /// another one (as `phone_mobile`).
    pub fn build(p: &Pack, data: &PackData) -> Result<Numbers, String> {
        let mut shipped = Vec::new();
        for c in &data.order {
            shipped.push(data.pack(c)?);
        }
        let words = |field: &str| {
            let mut all: Vec<&str> = Vec::new();
            for x in std::iter::once(p.s(field)).chain(shipped.iter().map(|q| q.s(field))) {
                if !x.is_empty() && x != data.never && !all.contains(&x) {
                    all.push(x);
                }
            }
            if all.is_empty() { data.never.clone() } else { all.join("|") }
        };
        let word = format!(r"(?<!\w)(?:(?P<iban>(?i:iban)(?:['’]?[^\W\d_]{{1,6}})?)|(?P<card>{})|(?P<number>{})|(?P<national_id>{}))(?:['’][^\W\d_]{{1,6}})?(?!\w)",
                           words("card_words"), words("account_words"), words("id_words"));
        // an amount after a number that is complete is no part of it
        let amount = format!(r"(?=[ \u00a0]\d[\d.,]*[ \t]?(?i:{}|[\u20ba$€£])(?!\w))", p.s("units"));
        let parts = [("GAP", GAP), ("SEP", SEP), ("S", CARD_SEP), ("ONE", ONE), ("AMOUNT", amount.as_str()), ("DEND", DIGITS_END), ("END", END)];
        // up to four words between keyword and number ('is', 'for the rent is'), and one line break
        let gap = r"%GAP%(?:[^\W\d_]{1,14}(?!\w)%GAP%){0,4}?\n?[ \t]*";
        let iban = concat!(r"(?=(?:[^\d\n]{0,8}\d){8})(?:[A-Za-z]{2}[ \-]?)?\d{2}[A-Za-z0-9]*",
                           r"(?:%SEP%(?:[A-Za-z]{4}(?=%SEP%\d)|[A-Za-z]{0,4}\d[A-Za-z0-9]*))*%END%");
        let card = r"(?:\d{4}(?:%S%\d{4}){3}%AMOUNT%|\d{16}%AMOUNT%|\d(?:(?:%SEP%)?\d){12,40}%DEND%)";
        // 'AB 12 34 56 C'; a run of eight digits or more before an amount; five digits or more in any groups, with the
        // letters that a VAT or passport number has
        let id = concat!(r"(?:[A-Za-z]{2}(?:%ONE%\d{2}){3}%ONE%[A-Da-d]%END%",
                         r"|(?:[A-Z]{1,4} ?|[A-Za-z]{1,4})?\d{8,}%AMOUNT%",
                         r"|(?:[A-Z]{1,4}[ \-]?|[A-Za-z]{1,4})?\d(?:%SEP%\d|[A-Za-z]{0,2}\d){4,40}(?:[A-Za-z]{1,2}(?!\w)|[ \-][A-Z](?![\w.]))?%DEND%)");
        let mut value = Vec::new();
        for v in [iban, card, id, id] {
            value.push(Rx::new(&fill(&format!("{gap}(?P<v>{v})"), &parts))?);
        }
        let unit = format!(r"[ \t\u00a0]?(?:(?i:{})|[\u20ba$€£])(?!\w)", words("units"));
        Ok(Numbers { iban_rx: Rx::new(&iban_num())?, card_rx: Rx::new(&card_num())?, iban_any: Rx::new(IBAN_ANY)?, unit: Rx::new(&unit)?,
                     word: Rx::new(&word)?, value })
    }
}

/// A number that these rules found: start, end and the key of its label (one of `KINDS`)
pub type Find = (usize, usize, &'static str);

/// Does the leak check of the web path read this character as part of a digit run (`LeakRx::digits` in crate::tab)?
pub fn joins(c: char) -> bool {
    uni::is_space(c) || matches!(c, '(' | ')' | '.' | '-' | '/')
}

/// The labels of these rules in a pack (none with the rules off). Where one stands, digits stood: the leak check of the
/// web path reads it as digits (`LeakRx::beside` in crate::tab), so the rest of a digit run beside it is masked as it
/// was without the label.
pub fn labels(p: &Pack) -> Vec<&str> {
    if !on() {
        return Vec::new();
    }
    KINDS.iter().map(|k| p.labels.mask(k)).filter(|l| !l.is_empty()).collect()
}

/// Is `v` an amount in thousands grouping and nothing else: one to three digits, then groups of exactly three, all with
/// the same separator (a dot, a comma or a space), then at most one or two decimals after a dot or a comma?
fn thousands(v: &[char]) -> bool {
    let digits = |x: &[char]| !x.is_empty() && x.iter().all(|c| c.is_ascii_digit());
    let sep = match v.iter().find(|c| !c.is_ascii_digit()) {
        Some(c) if matches!(*c, '.' | ',' | ' ' | '\u{a0}') => *c,
        _ => return false,
    };
    let mut groups: Vec<&[char]> = v.split(|c| *c == sep).collect();
    let last = groups.pop().unwrap_or(&[]);
    let whole = match last.iter().position(|c| matches!(*c, '.' | ',')) {
        Some(i) if (1..=2).contains(&(last.len() - i - 1)) && digits(&last[i + 1..]) => &last[..i],
        Some(_) => return false,
        None => last,
    };
    !groups.is_empty() && groups[0].len() <= 3 && digits(groups[0]) && groups[1..].iter().chain([&whole]).all(|g| g.len() == 3 && digits(*g))
}

impl Active {
    /// The numbers of a text: the IBANs, the cards and the numbers after a keyword, each with the whole digit run it
    /// stands in. Nothing is replaced here. `above` is the text above it in the same message (a keyword at its end
    /// names the number at the start of this one), `carry` the kind of the number that reached the end of that text (it
    /// goes on at the start of this one). `taken[i]`: character i is masked by another rule or stands in a label; a
    /// run ends there.
    /// -> (the finds, the kind of the number that reaches the end of this text)
    pub fn number_finds(&self, s: &[char], above: &[char], carry: Option<&'static str>, taken: &[bool])
        -> (Vec<Find>, Option<&'static str>)
    {
        let n = &self.numbers;
        let mut finds: Vec<Find> = Vec::new();
        if !on() {
            return (finds, None);
        }
        let digit = |i: usize| !taken[i] && uni::is_decimal(s[i]);
        let join = |i: usize| !taken[i] && joins(s[i]);
        if let (Some(k), Some(i)) = (carry, s.iter().position(|c| !joins(*c))) {
            if digit(i) {
                finds.push((i, i + 1, k));
            }
        }
        if s.iter().filter(|c| uni::is_decimal(**c)).take(5).count() == 5 {
            // the order decides between two finds of the same place (`plain::united` keeps the first): the number a
            // keyword names, then an IBAN, then a card ('iban 33 0006 ... 26' is no card)
            let blank = |c: &[char]| !c.iter().any(|x| uni::is_alnum(*x));
            if let Some(k) = n.word.find_iter(above).iter().filter(|m| blank(&above[m.end()..])).find_map(|m| n.kind(m)) {
                finds.extend(self.value_after(k, s, 0).filter(|v| blank(&s[..v.0])).map(|v| (v.0, v.1, KINDS[k])));
            }
            for m in n.word.find_iter(s) {
                if let Some(k) = n.kind(&m) {
                    finds.extend(self.value_after(k, s, m.end()).map(|v| (v.0, v.1, KINDS[k])));
                }
            }
            finds.extend(n.iban_rx.find_iter(s).iter().map(|m| (m.start(), m.end(), KINDS[0])));
            finds.extend(n.card_rx.find_iter(s).iter().map(|m| (m.start(), m.end(), KINDS[1])));
        }
        finds.retain(|f| f.0 < f.1 && f.1 <= s.len());
        for f in finds.iter_mut() {
            // to the right: separators and the digits after them, as often as there are any
            if uni::is_decimal(s[f.1 - 1]) {
                let mut end = f.1;
                loop {
                    let mut k = end;
                    while k < s.len() && join(k) {
                        k += 1;
                    }
                    if k == s.len() || !digit(k) {
                        break;
                    }
                    while k < s.len() && digit(k) {
                        k += 1;
                    }
                    end = k;
                }
                f.1 = end;
            }
            // to the left, with the plus sign of a country code
            if uni::is_decimal(s[f.0]) {
                let mut start = f.0;
                loop {
                    let mut k = start;
                    while k > 0 && join(k - 1) {
                        k -= 1;
                    }
                    if k == 0 || !digit(k - 1) {
                        break;
                    }
                    while k > 0 && digit(k - 1) {
                        k -= 1;
                    }
                    start = k;
                }
                if start > 0 && s[start - 1] == '+' && !taken[start - 1] {
                    start -= 1;
                }
                f.0 = start;
            }
        }
        let open = finds.iter().find(|f| uni::is_decimal(s[f.1 - 1]) && s[f.1..].iter().all(|c| joins(*c))).map(|f| f.2);
        (finds, open)
    }

    /// The number of this kind that follows at `from`. What the chat pattern masks as a whole IBAN or phone is left to it.
    fn value_after(&self, k: usize, s: &[char], from: usize) -> Option<(usize, usize)> {
        let n = &self.numbers;
        let (a, b) = n.value[k].match_at(s, from).and_then(|v| n.value[k].named(&v, "v"))?;
        // an IBAN without its country code has 13 characters or more: a plate or a short number after the word is none
        if k == 0 && s[a..b].iter().filter(|c| uni::is_alnum(**c)).count() < 13 {
            return None;
        }
        // an amount ('hesap numarasına 25.000 TL attım'): thousands grouping and nothing else, with the decimals that
        // follow it, and a currency or unit after it. Any other writing before a unit is a number ('hesap no 1234 5678 TL').
        let mut end = b;
        if end < s.len() && matches!(s[end], '.' | ',') {
            let decimals = s[end + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
            if (1..=2).contains(&decimals) {
                end += 1 + decimals;
            }
        }
        if thousands(&s[a..end]) && n.unit.match_at(s, end).is_some() {
            return None;
        }
        let whole = n.iban_rx.match_at(s, a).is_some() || self.iban_rx.match_at(s, a).is_some()
            || n.iban_any.match_at(s, a).map_or(false, |x| iban_valid(self, &st(&s[x.start()..x.end()])))
            || self.phone_rx.match_at(s, a).map_or(false, |x| x.end() >= b);
        if whole { None } else { Some((a, b)) }
    }
}
