//! The tab round (issue #26): everything the reader does today in Python on the raw rows of ONE chat, done inside the
//! page so that only masked data leaves it. rows -> `build_messages` -> boundary hashes and cut -> the selection of
//! `wa_web import --from <day of first new> --max-messages <n_new>` -> `mark_system_lines` / `select_packs` /
//! Anonymizer (`api::mask_chat`) -> the masked payload -> leak check on every string of that payload (`leak_text`).
//! No Markdown is written here: the one writer is wa2md_masked.py, on the Python side.
//! Python reference: tools/reader_ref.py; parity: tests/tab_parity.rs (tests/data/tab.jsonl.gz).

use crate::api;
use crate::engine::rx::Rx;
use crate::engine::system::Msg;
use crate::engine::tracking::{self, Before};
use crate::packs::Pack;
use crate::plain::{self, Form};
use crate::pystr::*;
use crate::suffix;
use crate::uni;
use crate::web::{self, filter_messages, truthy, Date, Dt, WMsg, WebLabels};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap, HashSet};

/// What a round answers when a pattern ran out of steps (pyre step budget): no state, no chat, no count.
pub use crate::api::STEP_ERROR;

type R = Result<Value, String>;

/// The reader's `msg_hash`: sha256 over id, minute time stamp and the INVISIBLE-stripped non-empty text parts
pub fn msg_hash(w: &web::Web, m: &WMsg) -> String {
    let mut lines = vec![m.id.clone(), m.dt.iso()];
    for (k, t) in &m.parts {
        if k == "text" {
            if let Some(t) = t.as_deref().filter(|t| !t.is_empty()) {
                let v = w.visible(t);
                let v = strip(&v);
                if !v.is_empty() {
                    lines.push(v.to_string());
                }
            }
        }
    }
    Sha256::digest(lines.join("\n").as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// A short digest of the row id for a `last5` entry: the same row after an edit (`msg_hash` changes then). Like `msg_hash` it
/// is a boundary value, the id itself never leaves the core.
fn row_hash(id: &str) -> String {
    Sha256::digest(format!("wa2md row\n{id}").as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// `datetime.fromisoformat` for 'YYYY-MM-DDTHH:MM[:SS]' -> (time, seconds)
fn parse_iso(s: &str) -> Option<(Dt, i64)> {
    let b = s.as_bytes();
    if !(b.len() == 16 || b.len() == 19) || !(b[10] == b'T' || b[10] == b' ') || b[13] != b':' {
        return None;
    }
    let date = Date::parse(&s[0..10])?;
    let n = |a: usize| s.get(a..a + 2).filter(|x| x.bytes().all(|c| c.is_ascii_digit())).and_then(|x| x.parse::<i64>().ok());
    let (h, mi) = (n(11)?, n(14)?);
    let sec = if b.len() == 19 {
        if b[16] != b':' {
            return None;
        }
        n(17)?
    } else {
        0
    };
    if h > 23 || mi > 59 || sec > 59 {
        return None;
    }
    Some((Dt { date, h, mi }, sec))
}

// ---------------------------------------------------------------- leak check (the reader's sizinti_girdisi / sizinti_say)
/// A digit run, as the leak check reads it: across blanks and line breaks. crate::engine::location covers a run it takes a
/// part of inside a text; what runs on from its label in another text of the message is found by `LeakRx::beside`.
pub(crate) const DIGIT_RUN: &str = r"(?<![\d])(?:\+?\d[\d\s().\-/]{6,}\d)";

struct LeakRx {
    split: Rx,
    email: Rx,
    user: Rx,
    digits: Rx,
}

impl LeakRx {
    fn new() -> Result<LeakRx, String> {
        Ok(LeakRx { split: Rx::new("[\\s,.'\u{2019}_@-]+")?, email: Rx::new(r"[\w.+-]+@[\w-]+(?:\.[\w-]+)+")?,
                    user: Rx::new(r"@[\w.]{3,}")?, digits: Rx::new(DIGIT_RUN)? })
    }

    /// The places (start, end) of the digit runs of a text: every match of `digits` that is not a column of amounts.
    /// The ONE reading of a digit run: the raw rows, the count and the clearing step all take their runs from here.
    fn finds(&self, c: &[char]) -> Vec<(usize, usize)> {
        self.digits.find_iter(c).iter().map(|m| (m.start(), m.end())).filter(|&(a, b)| !amounts(c, a, b)).collect()
    }

    /// digit runs of a text: `re.sub(r'\D', '', m.group(0))` of every match
    fn runs(&self, c: &[char]) -> BTreeSet<String> {
        self.finds(c).into_iter().map(|(a, b)| c[a..b].iter().filter(|x| uni::is_decimal(**x)).collect()).collect()
    }

    /// The digits of a text that run on into a label that stands where digits stood (`labels`: `digit_labels`), as
    /// places (start, end) from the first to the last digit of each piece outside the labels. Issue #56: the location
    /// label stands where digits stood (coordinates, the number of a link, the rest of the run: `location::widened`);
    /// issue #62: so do the labels of a phone, an identity number, an IBAN, a plate and a code, each of which can take
    /// a part of a raw run (`07700 900123 0532`: the UK mobile of issue #6). Without those rules the digits
    /// and the ones next to them, also on the line above or below (a line is a part of its own for the engine), in the
    /// quote above the text or behind a hidden character, were one run that the check cleared as a whole. The label
    /// does not say how many digits it replaced nor where, so it reads as `LABEL_DIGITS` digits and every run of
    /// `finds` that holds one counts, whatever its length: this can clear more than the check cleared without the rule
    /// (the minutes of `18:30` before a link, a typed number behind the word of a person label, a column of amounts under it,
    /// a short amount that only blanks part from a phone: `0532 111 22 33 150`), never less.
    /// The text is read as written and in its plain forms (crate::plain), the label already as digits: a hidden
    /// character between the label and a number goes.
    ///
    /// The number of a person label that the ENGINE wrote is no digit of a run here (`Kişi 2 [telefon]` stays: a list
    /// of contacts keeps who owns which number). It is the label number of `unnumbered` (`label_number`: the digits
    /// directly behind the label word of `LeakInput::person`), and of those only a number the engine gave in this
    /// round and nobody typed (`engine_number`): 1 to `LeakInput::label_count`, written without a leading zero (the
    /// engine numbers its labels from 1 without a gap), and in no raw row behind the label word (`LeakInput::typed`).
    /// Any other number behind the label word is a number of the chat (`Person 5550147`, `Kişi 07`, `Kişi 99` in a
    /// chat of five, `Kişi 3` when a row holds `Kişi 3`): it is cleared as before.
    fn beside(&self, c: &[char], labels: &[Vec<char>], input: &LeakInput) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        // the length of the label that starts at character i (0: none does)
        let label_at = |i: usize| labels.iter().filter(|l| c[i..].starts_with(l.as_slice())).map(|l| l.len()).max().unwrap_or(0);
        if !(0..c.len()).any(|i| label_at(i) > 0) {
            return out;
        }
        // `at[i]`: the character of `c` that gave character i of the reading; `label[i]`: it stands for a label
        let (mut read, mut at, mut label) = (Vec::with_capacity(c.len()), Vec::with_capacity(c.len()), Vec::with_capacity(c.len()));
        let mut i = 0;
        while i < c.len() {
            // a person label of the engine: its word as it is, its number as a letter, which no run crosses and no
            // plain form takes out
            let (word, digits) = label_number(c, i, &input.person);
            if digits > 0 && engine_number(&c[i + word..i + word + digits], input) {
                for k in i..i + word + digits {
                    read.push(if k < i + word { c[k] } else { 'x' });
                    at.push(k);
                    label.push(false);
                }
                i += word + digits;
                continue;
            }
            let n = label_at(i);
            let times = if n > 0 { LABEL_DIGITS } else { 1 };
            for _ in 0..times {
                read.push(if n > 0 { '0' } else { c[i] });
                at.push(i);
                label.push(n > 0);
            }
            i += n.max(1);
        }
        let whole: Vec<usize> = (0..read.len()).collect();
        let forms: Vec<plain::Plain> = plain::FORMS.iter().filter_map(|f| plain::plain(&read, *f)).collect();
        let readings = std::iter::once((&read, &whole)).chain(forms.iter().map(|p| (&p.c, &p.at)));
        for (r, to) in readings {
            for (a, b) in self.finds(r) {
                if !(a..b).any(|k| label[to[k]]) {
                    continue;
                }
                let mut x = a;
                while x < b {
                    let mut y = x;
                    while y < b && !label[to[y]] {
                        y += 1;
                    }
                    // one piece of the run beside the labels, from its first digit to its last
                    let (mut first, mut last) = (x, y);
                    while first < last && !(uni::is_decimal(r[first]) || r[first] == '+') {
                        first += 1;
                    }
                    while last > first && !uni::is_decimal(r[last - 1]) {
                        last -= 1;
                    }
                    if first < last {
                        out.push((at[to[first]], at[to[last - 1]] + 1));
                    }
                    x = y + 1;
                }
            }
        }
        out
    }
}

/// How many digits a label of `digit_labels` is read as (`LeakRx::beside`): enough to be a run of `DIGIT_RUN` with one
/// digit more.
const LABEL_DIGITS: usize = 8;

/// Issue #54 (deliberate difference from the reader): is the digit run `c[a..b]` a column of amounts, that is short
/// numbers under each other and not one number split over lines? The pattern lets a run cross line breaks, so `120`,
/// `150`, `180` on three lines were one number of nine digits. A column is read as amounts only when nothing speaks for
/// one number: every line the run covers holds one number of at most four ASCII digits without a leading zero and
/// nothing else (no sign, no dot, no second group; empty lines do not count), and
/// - under ten digits in all: no pieces next to each other anywhere in the column are those of a short number
///   (`SPLIT_SHAPES`: 3-2-2, 3-4, 3-1-3, 3-2-4);
/// - ten digits or more (a phone, identity or card number has that many): every piece has three digits, there are at
///   least three of them, and no piece starts with the country code 90. Pieces of different length with ten digits or
///   more stay one number.
/// Cost, accepted for the amounts: a number of seven to nine digits in other pieces (4-4, 3-3-3) and a number of
/// twelve digits or more written in threes only without a plus sign (another country code than 90) read as amounts.
/// The time of a message stands directly above its text in what the check reads (`leak_text`, `clear_texts`): the
/// minutes of a line that is only `HH:MM` are no piece of the column. Whatever is not such a column is one run as before.
fn amounts(c: &[char], a: usize, b: usize) -> bool {
    if !c[a..b].contains(&'\n') {
        return false;
    }
    let (mut s, mut e) = (a, b);
    while s > 0 && c[s - 1] != '\n' {
        s -= 1;
    }
    while e < c.len() && c[e] != '\n' {
        e += 1;
    }
    let trim = |l: &[char]| -> Vec<char> { l.iter().collect::<String>().trim().chars().collect() };
    let mut lines: Vec<Vec<char>> = c[s..e].split(|x| *x == '\n').map(trim).collect();
    let time = |l: &[char]| {
        let p: Vec<&[char]> = l.split(|x| *x == ':').collect();
        p.len() == 2 && (1..=2).contains(&p[0].len()) && p[1].len() == 2 && p.iter().all(|x| x.iter().all(|d| d.is_ascii_digit()))
    };
    if a > s && c[a - 1] == ':' && time(&lines[0]) {
        lines.remove(0);
    }
    let (mut widths, mut code) = (Vec::new(), false);
    for l in lines.iter().filter(|l| !l.is_empty()) {
        if l.len() > 4 || l[0] == '0' || !l.iter().all(|x| x.is_ascii_digit()) {
            return false;
        }
        code |= l.starts_with(&['9', '0']);
        widths.push(l.len());
    }
    if widths.iter().sum::<usize>() < 10 {
        // a short number in its usual pieces anywhere in the column (a line above or below it changes nothing)
        return !SPLIT_SHAPES.iter().any(|s| widths.windows(s.len()).any(|w| w == *s));
    }
    widths.len() >= 3 && widths.iter().all(|w| *w == 3) && !code
}

/// Pieces a short number is written in: a local phone number (3-2-2, 3-4, 3-1-3) and the nine digits of 3-2-4.
const SPLIT_SHAPES: [&[usize]; 4] = [&[3, 2, 2], &[3, 4], &[3, 1, 3], &[3, 2, 4]];

/// What must not appear in the output: names, e-mails, handles (tokens) and digit runs taken from the RAW rows
#[derive(Default)]
pub struct LeakInput {
    tokens: BTreeSet<String>,
    digits: BTreeSet<String>,
    /// those of `tokens` that only the chat title gave (they are masked with a label of their own)
    title: BTreeSet<String>,
    /// the names of `tokens` by their letters alone, for a text read in `Form::Bare`
    bare: BTreeSet<String>,
    /// the label of a person up to its number (`Kişi `, `Kişi-`), set by the round when the labels of the output are
    /// known: digit runs are read a second time without those numbers (`unnumbered`)
    person: Vec<Vec<char>>,
    /// how many person labels the engine gave in this round, set with `person`: its label numbers are 1 to this
    /// (`engine_number`)
    label_count: usize,
    /// the raw text of the rows, as written and in its plain forms: what `typed` is read from
    raw: Vec<Vec<char>>,
    /// the numbers that stand behind the label word of a person in the RAW rows (`Kişi 3` typed by somebody), set with
    /// `person`: such a number is a number of the chat wherever it stands (`engine_number`)
    typed: BTreeSet<String>,
}

/// THE definition of the number of a person label in a text: (length of the label word with its separator that starts at
/// character `i`, number of digits directly behind it); (0, 0) when no label word of `person` (`LeakInput::person`)
/// starts there. Read by `unnumbered` (the second reading of the digit runs) and by `LeakRx::beside`.
fn label_number(c: &[char], i: usize, person: &[Vec<char>]) -> (usize, usize) {
    let n = person.iter().filter(|p| !p.is_empty() && c[i..].starts_with(p.as_slice())).map(|p| p.len()).max().unwrap_or(0);
    let d = if n > 0 { c[i + n..].iter().take_while(|x| uni::is_decimal(**x)).count() } else { 0 };
    (n, d)
}

/// Is a label number (the digits of `label_number`) one that only the engine can have written in this round? The engine
/// numbers its person labels from 1 without a gap (`Anonymizer::label_count` of them), in ASCII digits without a leading
/// zero; and no raw row has this number behind the label word (`LeakInput::typed`: then somebody typed it, and the
/// output does not say which of the two a place holds).
fn engine_number(digits: &[char], input: &LeakInput) -> bool {
    let d: String = digits.iter().collect();
    digits.len() <= 9 && digits[0] != '0' && digits.iter().all(|x| x.is_ascii_digit())
        && d.parse::<usize>().map_or(false, |n| (1..=input.label_count).contains(&n)) && !input.typed.contains(&d)
}

impl LeakInput {
    /// The labels of this round are known: `person` (the label word of a person with each separator), `label_count`
    /// (how many the engine gave) and, read from the raw rows with them, `typed`.
    fn labelled(&mut self, person: Vec<Vec<char>>, label_count: usize) {
        self.typed.clear();
        for c in &self.raw {
            let mut i = 0;
            while i < c.len() {
                let (n, d) = label_number(c, i, &person);
                if d > 0 {
                    self.typed.insert(c[i + n..i + n + d].iter().collect());
                }
                i += (n + d).max(1);
            }
        }
        (self.person, self.label_count) = (person, label_count);
    }

    fn tokens(&self, form: Option<Form>) -> impl Iterator<Item = &String> {
        self.tokens.iter().chain(self.bare.iter().filter(move |_| form == Some(Form::Bare)))
    }
}

/// A text for the second reading of its digit runs (issue #58, review round 2): every digit of the number of a person
/// label (`person`: `LeakInput::person`) and every line that is only a time (`10:02`) is U+0000, which no run crosses.
/// None when the text has neither.
/// The number of a label is no digit of the chat, but `DIGIT_RUN` reads it as the start of the number behind it
/// (`Kişi 3 12345678`, also over a line break), and such a run is a find only by the digits of the rows: when another
/// mask took the rest of the number (`Kişi 3 12345678 [telefon]`), `312345678` is no part of the raw run and the raw run
/// no part of it, so eight raw digits stayed readable. The runs of this reading are counted as well (`leak_count_in`: where
/// the first reading shows no number) and cleared as well (`leak_spans`); nothing is taken from the first reading, so
/// the check finds what it found before and a label that somebody typed with a number as its number
/// (`Kişi 5550147000`) is still one run of the first reading.
fn unnumbered(c: &[char], person: &[Vec<char>]) -> Option<Vec<char>> {
    let mut out: Option<Vec<char>> = None;
    let mut i = 0;
    while i < c.len() {
        let (n, d) = label_number(c, i, person);
        if d > 0 {
            out.get_or_insert_with(|| c.to_vec())[i + n..i + n + d].fill('\u{0}');
        }
        i += (n + d).max(1);
    }
    // The same holds for the time of a message, the line above its text in what the check reads (`payload_text`,
    // `clear_texts`): `10:02` above `123 45 67 [telefon]` read as the run `021234567`. A line that is only `H:MM` or
    // `HH:MM` is cut out as a whole.
    let mut a = 0;
    while a <= c.len() {
        let b = a + c[a..].iter().position(|x| *x == '\n').unwrap_or(c.len() - a);
        let l = &c[a..b];
        let k = l.iter().position(|x| *x == ':').unwrap_or(0);
        if (1..=2).contains(&k) && l.len() == k + 3 && l.iter().enumerate().all(|(i, x)| i == k || x.is_ascii_digit()) {
            out.get_or_insert_with(|| c.to_vec())[a..b].fill('\u{0}');
        }
        a = b + 1;
    }
    out
}

/// `sizinti_girdisi(rows, title)`
pub fn leak_input(w: &web::Web, rows: &[Value], title: Option<&str>) -> Result<LeakInput, String> {
    let rx = LeakRx::new()?;
    let field = |r: &Value, k: &str| r.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let mut names: BTreeSet<String> = BTreeSet::new();
    for r in rows {
        let (author, stamp) = (field(r, "author"), field(r, "stamp"));
        if !author.is_empty() {
            names.insert(author);
        }
        if !stamp.is_empty() {
            if let Some((_, name)) = w.parse_pre_plain(&stamp).filter(|g| !g.1.is_empty()) {
                names.insert(name);
            }
        }
    }
    let words = |names: &BTreeSet<String>| {
        let mut tokens = BTreeSet::new();
        // a name as it is written and as it is read (crate::plain)
        let read = names.iter().flat_map(|n| plain::FORMS.iter().filter_map(|f| plain::plain_str(n, *f)));
        for n in names.iter().cloned().chain(read) {
            let v = w.visible(&n);
            let n = strip(&v);
            if n.chars().count() >= 3 {
                tokens.insert(n.to_string());
            }
            for x in rx.split.split_s(n) {
                if x.chars().count() >= 3 {
                    tokens.insert(x);
                }
            }
        }
        tokens
    };
    let members = words(&names);
    if let Some(t) = title.filter(|t| !t.is_empty()) {
        names.insert(t.to_string());
    }
    let mut tokens = words(&names);
    let title = tokens.difference(&members).cloned().collect();
    let all: Vec<String> = rows.iter().map(|r| format!("{}\n{}\n{}", field(r, "text"), field(r, "quote"), field(r, "stamp"))).collect();
    let all = cv(&all.join("\n"));
    let mut digits = BTreeSet::new();
    let read = plain::FORMS.iter().filter_map(|f| plain::plain(&all, *f)).map(|p| p.c).collect::<Vec<_>>();
    for all in std::iter::once(&all).chain(&read) {
        for m in rx.email.find_iter(all).iter().chain(rx.user.find_iter(all).iter()) {
            tokens.insert(st(&all[m.start()..m.end()]));
        }
        digits.extend(rx.runs(all).into_iter().filter(|d| d.chars().count() >= 7));
    }
    let bare = tokens.iter().map(|t| plain::bare_name(t)).filter(|t| !tokens.contains(t)).collect();
    let raw = std::iter::once(all).chain(read).collect();
    Ok(LeakInput { tokens, digits, title, bare, person: Vec::new(), label_count: 0, raw, typed: BTreeSet::new() })
}

/// the reader's `norm`: how the leak check compares a name. The engine's rule for a name glued to `_` or digits reads a
/// participant's name the same way (crate::engine::anonymizer, issue #66).
pub(crate) fn norm(s: &str) -> String {
    let c: Vec<char> = s.chars().map(|c| if matches!(c, '\u{130}' | 'I' | '\u{131}') { 'i' } else { c }).collect();
    uni::py_casefold(&c).into_iter().collect()
}

/// `sizinti_say`: how many raw names / e-mails / handles / numbers a text shows (a count only). The reader ran it over
/// the Markdown file; the round runs it over `leak_text` of the payload.
pub fn leak_count(md: &str, input: &LeakInput) -> Result<u64, String> {
    Ok(leak_count_with(&LeakRx::new()?, md, input))
}

/// The text is counted as it is written and as it is read (crate::plain); the higher count holds.
fn leak_count_with(rx: &LeakRx, md: &str, input: &LeakInput) -> u64 {
    leak_count_read(rx, md, input, false)
}

/// THE count of a text in its readings. `among_marks` false: `leak_count_with`, the count of every round, in which the
/// text itself decides whether it has a `Bare` reading (`plain::plain`: only when a word with letters holds a mark
/// written as a character of its own). `among_marks` true (`leave_out_more` only): the `Bare` reading is always taken,
/// as for a text read together with such a word (`plain::bare_among_marks`): the names count by their bare letters as
/// well (`LeakInput::tokens`) and every word with a mark of its own, also one on a digit, is read without its marks.
/// That count is never lower than `leak_count_with` of the same text (the same readings, and where the text has no
/// `Bare` form of its own one more), and it does not depend on which other messages the text holds.
fn leak_count_read(rx: &LeakRx, md: &str, input: &LeakInput, among_marks: bool) -> u64 {
    let form = |f: Form| match (among_marks, f) {
        (true, Form::Bare) => Some(plain::bare_among_marks_str(md).unwrap_or_else(|| md.to_string())),
        _ => plain::plain_str(md, f),
    };
    let read = plain::FORMS.iter().filter_map(|f| form(*f).map(|t| leak_count_in(rx, &t, input, Some(*f)))).max();
    leak_count_in(rx, md, input, None).max(read.unwrap_or(0))
}

fn leak_count_in(rx: &LeakRx, md: &str, input: &LeakInput, form: Option<Form>) -> u64 {
    // the reader reads the file in text mode: universal newlines
    let text = md.replace("\r\n", "\n").replace('\r', "\n");
    let nt = norm(&text);
    let hit_tok: usize = input.tokens(form).map(|t| count_sub(&nt, &norm(t))).sum();
    let c = cv(&text);
    // the numbers of the rows that a reading of the digit runs shows, and its runs of ten digits or more
    let numbers = |seqs: BTreeSet<String>| -> usize {
        let long: Vec<&String> = seqs.iter().filter(|s| s.chars().count() >= 7).collect();
        let hit_dig = input.digits.iter().filter(|d| long.iter().any(|s| s.contains(d.as_str()) || d.contains(s.as_str()))).count();
        hit_dig + seqs.iter().filter(|s| s.chars().count() >= 10).count()
    };
    // the number of a person label and the time of a message are no digits of the number behind them: where the runs of
    // the text as it is show nothing, the runs without those digits count (`unnumbered`). A text in which the first
    // reading finds a number has the count it had; what only the second one sees is cleared with it (`leak_spans`) and
    // counted by the check that follows the clearing.
    let mut digits = numbers(rx.runs(&c));
    if digits == 0 {
        digits = unnumbered(&c, &input.person).map_or(0, |u| numbers(rx.runs(&u)));
    }
    let email = rx.email.find_iter(&c).len();
    (hit_tok + digits + email) as u64
}

// ---------------------------------------------------------------- the text the leak check reads
/// Every string the Markdown file of this payload will contain, one per line: the header labels of the writer, the
/// chat code, the people, and per message its day, sender label, time, parts and media keys. This is not the Markdown
/// (the ONE writer is wa2md_masked.py, outside the page): it is the payload itself, laid out so that the check sees at
/// least what a check over the file would see. A line with U+0000 stands where the file has text between two strings
/// that a number cannot run across (a heading, `**`, `_`); where the file has only white space between two strings
/// (time and first part, part and part) they follow each other directly, so a number split over two parts is one run
/// here as it is there. NOTES-port.md ("Leak check") lists the differences from a check over the file.
pub fn leak_text(labels: &Value, chat: &Value) -> String {
    payload_text(labels, chat, true)
}

/// `leak_text`; with `fixed` false without the strings that are the same whatever the chat contains or that the round
/// makes itself: the header labels, the placeholder of left-out media, the day lines and the code `<chat label>-<n>`. A
/// participant "Ali" (`Tarih aralığı`) or a file name with the date of a message would otherwise refuse every round. All
/// text, senders, people and media keys stay in.
fn payload_text(labels: &Value, chat: &Value, fixed: bool) -> String {
    const CUT: &str = "\u{0}";
    let empty = Vec::new();
    let mut out: Vec<&str> = Vec::new();
    let omitted = if fixed { labels.get("media_omitted").and_then(|x| x.as_str()).unwrap_or("") } else { CUT };
    for k in ["participants", "message_count", "date_range"].iter().filter(|_| fixed) {
        out.push(labels.get(*k).and_then(|x| x.as_str()).unwrap_or(""));
        out.push(CUT);
    }
    let code = chat["code"].as_str().unwrap_or("");
    let own = labels.get("chat").and_then(|x| x.as_str()).and_then(|l| l.split_once("{n}")).map_or(false, |(a, b)| {
        code.strip_prefix(a).and_then(|c| c.strip_suffix(b)).map_or(false, |n| !n.is_empty() && n.len() < 7 && n.bytes().all(|c| c.is_ascii_digit()))
    });
    if fixed || !own {
        out.push(code);
    }
    out.push(CUT);
    out.extend(chat["people"].as_array().unwrap_or(&empty).iter().filter_map(|p| p.as_str()));
    for m in chat["msgs"].as_array().unwrap_or(&empty) {
        let (day, hm) = m["dt"].as_str().unwrap_or("").split_once('T').unwrap_or_default();
        out.extend([CUT, if fixed { day } else { CUT }, CUT]);
        match m["s"].as_str() {
            Some(s) => out.extend([s, hm]),          // `**label** HH:MM`, then the parts on the next line
            None => out.extend([hm, CUT]),           // `_HH:MM – text_`
        }
        for p in m["parts"].as_array().unwrap_or(&empty) {
            match p[1].as_str() {
                Some(v) => out.push(v),
                None => out.push(omitted),           // the writer's placeholder of left-out media stands here
            }
        }
        out.push(CUT);
        out.extend(m["mf"].as_array().unwrap_or(&empty).iter().filter_map(|k| k.as_str()));
    }
    out.join("\n")
}

// ---------------------------------------------------------------- masking what the leak check counted (issue #35)
/// The labels of this step: those of the language pack.
struct ClearLabels<'a> {
    name: &'a str,
    group: &'a str,
    number: &'a str,
    email: &'a str,
    message: &'a str,
    /// the labels that stand where digits stood (`digit_labels`): digits that run on into one are a find (`LeakRx::beside`)
    digits: Vec<Vec<char>>,
}

// combining marks and invisible characters belong to the word they stand in: the one definition, shared with the engine
use crate::plain::word;

/// The finds of the leak check in a text: (start, end, label)
fn leak_spans<'a>(rx: &LeakRx, c: &[char], input: &LeakInput, form: Option<Form>, l: &ClearLabels<'a>) -> Vec<(usize, usize, &'a str)> {
    let mut spans: Vec<(usize, usize, &'a str)> = rx.email.find_iter(c).iter().map(|m| (m.start(), m.end(), l.email)).collect();
    // also the runs that begin behind the number of a person label (`unnumbered`): the same places, the label's digits apart
    let behind = unnumbered(c, &input.person).map_or(Vec::new(), |u| rx.finds(&u));
    for (a, b) in rx.finds(c).into_iter().chain(behind) {
        let d: String = c[a..b].iter().filter(|x| uni::is_decimal(**x)).collect();
        let n = d.chars().count();
        if n >= 10 || (n >= 7 && input.digits.iter().any(|x| d.contains(x.as_str()) || x.contains(d.as_str()))) {
            spans.push((a, b, l.number));
        }
    }
    // `norm` can make several characters of one: `at[i]` = the character of the text that gave character i of its norm
    let (mut folded, mut at) = (Vec::new(), Vec::new());
    for (i, x) in c.iter().enumerate() {
        for y in norm(&x.to_string()).chars() {
            folded.push(y);
            at.push(i);
        }
    }
    for t in input.tokens(form) {
        let want: Vec<char> = norm(t).chars().collect();
        if want.is_empty() || want.len() > folded.len() {
            continue;
        }
        let mut i = 0;
        while i + want.len() <= folded.len() {
            if folded[i..i + want.len()] != want[..] {
                i += 1;
                continue;
            }
            let (mut a, mut b) = (at[i], at[i + want.len() - 1] + 1);
            while a > 0 && word(c[a - 1]) {
                a -= 1;
            }
            while b < c.len() && word(c[b]) {
                b += 1;
            }
            if a > 0 && b < c.len() && c[a - 1] == '[' && c[b] == ']' {    // inside a label: the label as a whole
                a -= 1;
                b += 1;
            }
            let label = if t.chars().any(uni::is_decimal) && !t.chars().any(uni::is_alpha) { l.number } else if input.title.contains(t) { l.group } else { l.name };
            spans.push((a, b, label));
            i += want.len();
        }
    }
    spans
}

/// The texts of one message with everything the leak check counts in them replaced: e-mail addresses, digit runs, and the
/// whole word (or label) around a name, handle or title word. The texts are searched as the check reads them, one under
/// the other after `head` (the time, or a cut): a number split over two lines is one find, and each piece is replaced.
/// -> (number of finds, per text the pieces that were replaced, at their places in the text as it came in)
fn clear_texts<'a>(rx: &LeakRx, head: &str, texts: &mut [Option<String>], input: &LeakInput, l: &ClearLabels<'a>) -> (u64, Vec<Vec<Piece<'a>>>) {
    let mut c = cv(head);
    let mut lines = Vec::new();     // (start, end) of each text in `c`
    for t in texts.iter() {
        c.push('\n');
        let a = c.len();
        match t {
            Some(t) => c.extend(t.chars()),
            None => c.push('\u{0}'),
        }
        lines.push((a, c.len()));
    }
    let mut spans = leak_spans(rx, &c, input, None, l);
    // a piece in the time line alone is no find: nothing of it is in a text
    let texts_from = head.chars().count();
    spans.extend(rx.beside(&c, &l.digits, input).into_iter().filter(|x| x.1 > texts_from).map(|(a, b)| (a, b, l.number)));
    for f in plain::FORMS {
        if let Some(p) = plain::plain(&c, f) {
            spans.extend(leak_spans(rx, &p.c, input, Some(f), l).into_iter().map(|(a, b, label)| {
                let (a, b) = plain::origin(&c, &p, a, b);
                (a, b, label)
            }));
        }
    }
    // overlapping finds are one; its label is that of the longest
    spans.sort_by_key(|s| (s.0, std::cmp::Reverse(s.1)));
    let mut joined: Vec<(usize, usize, usize, &str)> = Vec::new();
    for (a, b, label) in spans {
        match joined.last_mut() {
            Some(x) if a < x.1 => {
                x.1 = x.1.max(b);
                if b - a > x.2 {
                    (x.2, x.3) = (b - a, label);
                }
            }
            _ => joined.push((a, b, b - a, label)),
        }
    }
    let mut pieces = Vec::with_capacity(texts.len());
    for (t, (start, end)) in texts.iter_mut().zip(lines) {
        let mut own = Vec::new();
        if let Some(t) = t {
            for (find, (from, to, _, label)) in joined.iter().enumerate() {
                let (a, b) = ((*from).max(start), (*to).min(end));
                // a piece of a find that goes on in another text needs a label only when something readable is in it
                if a < b && ((a, b) == (*from, *to) || c[a..b].iter().any(|x| word(*x))) {
                    own.push(Piece { a: a - start, b: b - start, label: *label, find, added: false });
                }
            }
            *t = written(&c[start..end], &own);
        }
        pieces.push(own);
    }
    (joined.len() as u64, pieces)
}

/// One piece of a find in one text of a message: characters `a..b` of the text go and `label` stands there. A find that
/// goes over several texts has a piece in each (`find`: its number in the message). `added`: `united` put it there, it
/// is no piece of main's step.
#[derive(Clone, Copy)]
struct Piece<'a> {
    a: usize,
    b: usize,
    label: &'a str,
    find: usize,
    added: bool,
}

/// A text with its pieces (in rising order, apart from each other) replaced by their labels
fn written(c: &[char], pieces: &[Piece]) -> String {
    let (mut out, mut pos) = (String::new(), 0);
    for p in pieces {
        out.extend(&c[pos..p.a]);
        out.push_str(p.label);
        pos = p.b;
    }
    out.extend(&c[pos..]);
    out
}

/// The pieces of a text before the removal of tracking parameters (`pieces`, of the step on that text), at their places
/// in the text as it goes out (`c`): of each piece what the removal left. `before` None: nothing went, the places are
/// the same. A piece of which nothing is left is none.
/// The places are carried only when `before.at` names every character of `c`, in rising order, as the character it is
/// in the text before the removal. That always holds (the removal only takes characters out); if it ever did not, the
/// places would say nothing, so a piece anywhere in the text takes the whole text (a test forces this:
/// `tracking::before_places_off_for_test`).
fn carried<'a>(c: &[char], before: Option<&Before>, pieces: &[Piece<'a>]) -> Vec<Piece<'a>> {
    let b = match before {
        Some(b) => b,
        None => return pieces.to_vec(),
    };
    let fits = b.at.len() == c.len() && b.at.windows(2).all(|w| w[0] < w[1]) && b.at.iter().zip(c).all(|(k, x)| b.text.get(*k) == Some(x));
    if !fits {
        return pieces.first().filter(|_| !c.is_empty()).map(|p| Piece { a: 0, b: c.len(), ..*p }).into_iter().collect();
    }
    pieces.iter().map(|p| Piece { a: b.at.partition_point(|k| *k < p.a), b: b.at.partition_point(|k| *k < p.b), ..*p }).filter(|p| p.a < p.b).collect()
}

/// The pieces of main's step in a text (`main`) together with those of the step on the text before the removal, carried
/// to it (`other`): the union of what both replace. A piece of `main` stays as it is, place and label; of a piece of
/// `other` the parts outside the pieces of `main` are added under its own label, so it never takes the place of a label
/// of `main`. An added part that touches a piece with the same label is one piece with it (`[ad]` and not `[ad][ad]`).
/// Both lists are in rising order with their pieces apart. `more` gets the finds of `other` that added something.
fn united<'a>(main: &[Piece<'a>], other: &[Piece<'a>], more: &mut BTreeSet<usize>) -> Vec<Piece<'a>> {
    let mut all = main.to_vec();
    let mut j = 0;
    for q in other {
        while j < main.len() && main[j].b <= q.a {
            j += 1;
        }
        let (mut k, mut pos) = (j, q.a);
        while k < main.len() && main[k].a < q.b {
            if main[k].a > pos {
                all.push(Piece { a: pos, b: main[k].a, added: true, ..*q });
                more.insert(q.find);
            }
            pos = pos.max(main[k].b);
            k += 1;
        }
        if pos < q.b {
            all.push(Piece { a: pos, b: q.b, added: true, ..*q });
            more.insert(q.find);
        }
    }
    all.sort_by_key(|p| p.a);
    let mut out: Vec<Piece> = Vec::with_capacity(all.len());
    for p in all {
        match out.last_mut() {
            Some(x) if x.b == p.a && x.label == p.label && (x.added || p.added) => (x.b, x.added) = (p.b, true),
            _ => out.push(p),
        }
    }
    out
}

/// THE ONE LIST of the labels that the leak check reads as digits (`LeakRx::beside`), because each stands where digits
/// stood: the location label of the pack (issue #56) and, issue #62, every other label of its `masks` that a rule
/// writes over digits and so over a PART of a raw run (`DIGIT_RUN_MASKS`). A rule whose label takes the place of digits
/// adds its label here and nowhere else.
fn digit_labels(pack: &Pack) -> Vec<&str> {
    let mut all = digit_run_labels(pack);
    all.extend(Some(pack.labels.mask("location")).filter(|l| !l.is_empty()));
    all
}

/// The labels of `DIGIT_RUN_MASKS`: `digit_labels` without the location label. The removal of tracking parameters reads
/// these (crate::engine::tracking: a digit is not brought next to such a label).
pub(crate) fn digit_run_labels(pack: &Pack) -> Vec<&str> {
    DIGIT_RUN_MASKS.iter().map(|k| pack.labels.mask(k)).filter(|l| !l.is_empty()).collect()
}

/// The keys of a pack's `masks` (next to `location`) whose label stands where digits of a raw run stood:
/// - `phone`: a number; the shapes of issue #6 (`phone_rest`) take the part of a run that is a number and leave the rest;
/// - `national_id`: eleven digits out of a longer run;
/// - `iban`: its digits, in groups like any run, with more digits behind or under them;
/// - `plate`: it begins and ends in digits (`34 ABC 123`), each end can be the end of a run;
/// - `code`: the digits after a code word;
/// - `password`: a token between blanks, which can be digits alone and then the first piece of a run
///   (`şifre: 4821 123456` gave `[parola] 123456`, review round 1).
/// Not in the list: `email`, `user`, `company`, `path`. Their labels stand for an address, a handle, a name or a path;
/// no case is known in which one takes a piece of a digit run (not proven for digits at the edge of an address).
const DIGIT_RUN_MASKS: [&str; 6] = ["phone", "national_id", "iban", "plate", "code", "password"];

/// Does a text of this message hold one of these labels? Then digits can run on into it (`LeakRx::beside`).
fn has_digit_label(m: &Value, labels: &[&str]) -> bool {
    m["parts"].as_array().into_iter().flatten().any(|p| p[1].as_str().map_or(false, |t| labels.iter().any(|l| t.contains(*l))))
}

/// The lines of a transcript as one text before the removal of tracking parameters: `lines` (the masked parts, one per
/// line) and what `before` has for each, joined as the round joins the lines. None when no line lost anything.
fn joined_before(lines: &[Value], before: &[Option<Before>]) -> Option<Before> {
    if before.iter().all(|b| b.is_none()) {
        return None;
    }
    let mut all = Before { text: Vec::new(), at: Vec::new() };
    for (n, (line, b)) in lines.iter().zip(before).enumerate() {
        if n > 0 {
            all.at.push(all.text.len());
            all.text.push('\n');
        }
        let from = all.text.len();
        match b {
            Some(b) => {
                all.at.extend(b.at.iter().map(|x| from + x));
                all.text.extend(&b.text);
            }
            None => {
                all.text.extend(line[1].as_str().unwrap_or("").chars());
                all.at.extend(from..all.text.len());
            }
        }
    }
    Some(all)
}

/// A message as the round without the removal of tracking parameters has it: each text as it was before the removal
/// (`before`: per part; None: nothing went).
fn text_before(m: &mut Value, before: &[Option<Before>]) {
    for (p, b) in m["parts"].as_array_mut().into_iter().flatten().zip(before) {
        if let Some(b) = b.as_ref().filter(|_| p[1].is_string()) {
            p[1] = json!(st(&b.text));
        }
    }
}

/// What the clearing step did with one message
struct Step<'a> {
    /// finds replaced in its texts
    n: u64,
    /// it still has a hit of its own: the message is left out as a whole
    hit: bool,
    /// per text the pieces replaced (none when the step left the message as it was)
    pieces: Vec<Vec<Piece<'a>>>,
}

/// One of the two rounds that a round with a removal is the stricter of (`clear_leaks`): what its step replaced and left
/// out, and its messages that are not those of this round (number, message)
#[derive(Default)]
struct Other {
    cleared: u64,
    hidden: u64,
    msgs: Vec<(usize, Value)>,
}

/// Mask what `leak_count` counted in the messages of a payload (`found`: it counted something), and the digits that run on
/// into a label of `digit_labels`; the text of a message that still has a hit of its own is left out as a whole. The caller runs
/// the unchanged check again: only a payload without a hit leaves the page.
///
/// `was` (issues #64 and #67; only in a round from which the removal of tracking parameters took something): per message
/// and part the text before the removal, and whether the count of the payload with those texts saw a hit. The removal is
/// the last step of the engine, so the check reads its result; and a find is a whole word or a whole digit run, of which
/// a removal can take a part (`igsh=abc125DENİZ`: the value is `abc125DEN`; `igsh=12 34567`), so that the rest is no find
/// any more. Such a round is therefore the STRICTER of two rounds, by construction: main's round (the texts as they go
/// out) and the round without the removal (the texts before it). The ONE step (`step`: the step of every round) runs on
/// each message of both, and
/// - a character of a text goes out only when both steps leave it: the pieces that main's step replaces stay as they
///   are, and what the removal left of every piece of the other step is replaced as well (`carried`, `united`);
/// - a message is left out as a whole when either step leaves it out (or the united text has a hit);
/// - the round is refused when either round is: the third number returned is the higher count of the payloads that
///   main's round and the round without the removal would send, and the caller refuses on it as on its own count.
/// A message in which the other step adds nothing is main's message, byte for byte.
/// -> (replacements in the text that stays, messages left out, the count of the stricter of the two rounds: 0 without
/// `was`, what `leave_out_more` needs of all this when the round would be refused)
fn clear_leaks(pack: &Pack, labels: &Value, chat: &mut Value, input: &LeakInput, found: bool,
               was: Option<(&[Vec<Option<Before>>], bool)>) -> Result<(u64, u64, u64, Stepped), String> {
    let get = |k: &str| labels.get(k).and_then(|x| x.as_str());
    let marks = digit_labels(pack);
    let l = ClearLabels { name: get("cleared_name").unwrap_or("[-]"), group: get("cleared_group").unwrap_or("[-]"),
                          number: get("cleared_number").unwrap_or("[-]"), message: get("cleared_message").unwrap_or("[-]"),
                          email: labels["masks"]["email"].as_str().unwrap_or("[-]"), digits: marks.iter().map(|x| cv(x)).collect() };
    let rx = LeakRx::new()?;
    // a label that takes the place of a find can stand before the suffix of the word it replaced (issue #38)
    let shapes = pack.code().split('+').any(|x| x == "tr")
        .then(|| suffix::Shapes::new(&pack.labels, &[l.name, l.group, l.number, l.message]));
    let msgs = match chat["msgs"].take() {
        Value::Array(a) => a,
        _ => Vec::new(),
    };
    // the hits of one message: its text, its sender and its media keys (the people line is checked with the whole payload)
    let hits = |m: &Value| leak_count_with(&rx, &payload_text(labels, &json!({"code": "", "people": [], "msgs": [m]}), false), input);
    let fit = |t: String| match &shapes {
        Some(x) => suffix::fit(t, x),
        None => t,
    };
    // THE step, on one message. `counted`: the count of the payload saw a hit, so the message can have one (a payload
    // without a hit has no message with one: its text is part of what was counted).
    let step = |m: &mut Value, counted: bool| -> Step {
        let hit = counted && hits(m) > 0;
        if !(hit || has_digit_label(m, &marks)) {
            return Step { n: 0, hit: false, pieces: Vec::new() };
        }
        let head = match m["s"].as_str() {
            Some(_) => m["dt"].as_str().and_then(|d| d.split_once('T')).map_or("", |x| x.1).to_string(),
            None => "\u{0}".to_string(),
        };
        let mut texts: Vec<Option<String>> = m["parts"].as_array().into_iter().flatten().map(|p| p[1].as_str().map(|t| t.to_string())).collect();
        let (n, pieces) = clear_texts(&rx, &head, &mut texts, input, &l);
        if !hit && n == 0 {
            // a label with nothing beside it: the message stays as it is
            return Step { n: 0, hit: false, pieces: Vec::new() };
        }
        for (p, t) in m["parts"].as_array_mut().into_iter().flatten().zip(texts) {
            p[1] = json!(t.map(&fit));
        }
        Step { n, hit: hits(m) > 0, pieces }
    };
    let leave_out = |m: &mut Value| left_out(m, l.message);
    let (mut cleared, mut hidden, mut out) = (0, 0, Vec::with_capacity(msgs.len()));
    let mut stepped = Stepped { n: Vec::with_capacity(msgs.len()), out: Vec::with_capacity(msgs.len()), others: Vec::new(),
                                message: l.message.to_string() };
    // main's round and the round without the removal (`was`)
    let (mut main, mut off) = (Other::default(), Other::default());
    for (i, mut m) in msgs.into_iter().enumerate() {
        let before = was.and_then(|w| w.0.get(i)).map_or(&[][..], |b| b.as_slice());
        let (n, hit) = match was {
            // the two rounds can differ in this message: its text does, or what their counts allow the step to see
            Some((_, found_off)) if found_off != found || before.iter().any(|b| b.is_some()) => {
                let (mut a, mut b) = (m.clone(), m.clone());
                text_before(&mut b, before);
                let (sa, sb) = (step(&mut a, found), step(&mut b, found_off));
                let (mut n, mut hit) = (sa.n, sa.hit || sb.hit);
                if !hit {
                    // the union of what both steps replace, in the texts as they go out
                    let mut more = BTreeSet::new();
                    let texts: Vec<Option<(Vec<char>, Vec<Piece>)>> = m["parts"].as_array().into_iter().flatten().enumerate().map(|(k, p)| {
                        let c = cv(p[1].as_str()?);
                        let own = sa.pieces.get(k).map_or(&[][..], |x| x.as_slice());
                        let other = carried(&c, before.get(k).and_then(|x| x.as_ref()), sb.pieces.get(k).map_or(&[][..], |x| x.as_slice()));
                        let all = united(own, &other, &mut more);
                        Some((c, all))
                    }).collect();
                    if more.is_empty() {
                        // the other step replaces nothing that main's step leaves: the message is main's
                        m = a.clone();
                    } else {
                        for (p, t) in m["parts"].as_array_mut().into_iter().flatten().zip(texts) {
                            if let Some((c, all)) = t {
                                p[1] = json!(fit(written(&c, &all)));
                            }
                        }
                        (n, hit) = (n + more.len() as u64, hits(&m) > 0);
                    }
                }
                for (round, s, mut x) in [(&mut main, &sa, a), (&mut off, &sb, b)] {
                    if s.hit {
                        round.hidden += 1;
                        leave_out(&mut x);
                    } else {
                        round.cleared += s.n;
                    }
                    if hit {
                        // left out here: equal to this round's message only when that round leaves it out too
                        if !s.hit {
                            round.msgs.push((i, x));
                        }
                    } else if x != m {
                        round.msgs.push((i, x));
                    }
                }
                (n, hit)
            }
            _ => {
                let s = step(&mut m, found);
                for round in [&mut main, &mut off] {
                    (round.cleared, round.hidden) = (round.cleared + if s.hit { 0 } else { s.n }, round.hidden + s.hit as u64);
                }
                (s.n, s.hit)
            }
        };
        if hit {
            hidden += 1;
            leave_out(&mut m);
        } else {
            cleared += n;
        }
        stepped.n.push(if hit { 0 } else { n });
        stepped.out.push(hit);
        out.push(m);
    }
    chat["msgs"] = Value::Array(out);
    // The count of the payloads of the two rounds, as `round` counts its own: a round counts again when its first count
    // saw a hit or its step changed something. A payload that is this round's is counted by the caller, if it counts.
    let mut stricter = 0;
    if let Some((_, found_off)) = was {
        let counts_itself = found || cleared + hidden > 0;
        for (round, counted) in [(main, found), (off, found_off)] {
            let mut theirs = round.msgs;
            if (counted || round.cleared + round.hidden > 0) && (!theirs.is_empty() || !counts_itself) {
                let msgs = chat["msgs"].as_array_mut().ok_or("msgs")?;
                for (i, x) in theirs.iter_mut() {
                    std::mem::swap(&mut msgs[*i], x);
                }
                stricter = stricter.max(leak_count_with(&rx, &payload_text(labels, chat, false), input));
                let msgs = chat["msgs"].as_array_mut().ok_or("msgs")?;
                for (i, x) in theirs.iter_mut() {
                    std::mem::swap(&mut msgs[*i], x);
                }
            }
            stepped.others.push(theirs);
        }
    }
    Ok((cleared, hidden, stricter, stepped))
}

/// A message left out as a whole: its place, its sender and its media stay, its text (caption, quote and transcript
/// with it) is `marker` (`cleared_message` of the labels: `[gizlendi]` / `[hidden]`). THE ONE form of a left-out
/// message: `clear_leaks` writes it for a message with a hit of its own, `leave_out_more` for the others.
fn left_out(m: &mut Value, marker: &str) {
    if let Some(parts) = m["parts"].as_array_mut() {
        parts.retain(|p| p[1].is_null());        // a media placeholder stays
        parts.push(json!(["text", marker]));
    }
}

// ---------------------------------------------------------------- leaving more messages out (issue #35, the follow-up)
/// What `clear_leaks` did, for `leave_out_more`
struct Stepped {
    /// per message the finds replaced in its text (0 for a message that is left out)
    n: Vec<u64>,
    /// per message: it is left out as a whole
    out: Vec<bool>,
    /// the messages of main's round and of the round without the removal that are not those of this round
    /// (`clear_leaks`, `Other::msgs`); empty without a removal
    others: Vec<Vec<(usize, Value)>>,
    /// the marker of a left-out message
    message: String,
}

thread_local! {
    static LEAVE_OUT_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static LEAVE_OUT_COUNTS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Test hook (not reachable through `api::call` or the C ABI): a round whose last count is not 0 is refused at once, as
/// before the follow-up of issue #35 (exactly that round), so that a test can compare with it.
pub fn leave_out_off_for_test(off: bool) {
    LEAVE_OUT_OFF.with(|x| x.set(off));
}

/// Test hook (as above): how many counting steps `leave_out_more` took in the last round of this thread (0: it did not
/// run). One counting step is one count of the whole round in all its readings (`leave_out_more`).
pub fn leave_out_counts_for_test() -> u64 {
    LEAVE_OUT_COUNTS.with(|x| x.get())
}

thread_local! {
    static SHOW_REFUSED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test hook (not reachable through `api::call` or the C ABI): the round as it was before the follow-up of issue #35
/// (`leave_out_off_for_test`), and when it is refused its reply also has `refused_chat`: the chat as `clear_leaks` left
/// it, which never leaves the page. A test compares the round that goes out now with it, message by message.
pub fn round_refused_for_test(q: &Value) -> R {
    let off = LEAVE_OUT_OFF.with(|x| x.replace(true));
    SHOW_REFUSED.with(|x| x.set(true));
    let r = budgeted(q, false, true);
    SHOW_REFUSED.with(|x| x.set(false));
    LEAVE_OUT_OFF.with(|x| x.set(off));
    r
}

/// How many messages a round can afford to look for one by one (`count_limit`).
const LEAVE_OUT_SEARCHES: u64 = 16;

/// The most counting steps of `to_leave_out` between its first and its last one, for a round with `n` messages that
/// can be left out: `LEAVE_OUT_SEARCHES` times what the search for one message takes at most (two counts per halving
/// of n). 16 * 2 * 9 = 288 for 500 messages.
fn count_limit(n: usize) -> u64 {
    let halvings = (n.max(1) as u64).next_power_of_two().trailing_zeros() as u64;
    LEAVE_OUT_SEARCHES * 2 * halvings
}

/// The search of `to_leave_out`: it asks only whether the count of the whole round is 0 with a set of messages left out.
struct Halving<'a> {
    zero: &'a mut dyn FnMut(&BTreeSet<usize>) -> bool,
    /// what was asked already
    seen: HashMap<BTreeSet<usize>, bool>,
    counts: u64,
    limit: u64,
}

impl Halving<'_> {
    /// Is the count 0 with `set` left out? None: the limit of counting steps is reached (`always`: asked all the same).
    fn ask(&mut self, set: &BTreeSet<usize>, always: bool) -> Option<bool> {
        if let Some(z) = self.seen.get(set) {
            return Some(*z);
        }
        if !always && self.counts >= self.limit {
            return None;
        }
        self.counts += 1;
        let z = (self.zero)(set);
        self.seen.insert(set.clone(), z);
        Some(z)
    }

    /// The messages of `s` that must be left out next to `fixed`, by halving. The count is 0 with `fixed` and all of `s`
    /// left out and it is not 0 with `fixed` alone. A half that is enough alone is searched alone; when neither is, the
    /// part of the second half that is needed with the whole first half out is found first, then the part of the first
    /// half that is needed with it. When leaving more out never raises the count, no message of the result can come
    /// back: the result is a smallest set in the sense that none of its parts is enough. At the limit of counting steps
    /// a range that is not searched yet is left out as a whole.
    fn least(&mut self, fixed: &BTreeSet<usize>, s: &[usize]) -> Vec<usize> {
        if s.len() <= 1 {
            return s.to_vec();
        }
        let (a, b) = s.split_at(s.len() / 2);
        let with = |x: &[usize]| -> BTreeSet<usize> { fixed.iter().chain(x).copied().collect() };
        for half in [a, b] {
            match self.ask(&with(half), false) {
                Some(true) => return self.least(fixed, half),
                Some(false) => {}
                None => return s.to_vec(),
            }
        }
        let in_b = self.least(&with(a), b);
        let in_a = self.least(&with(&in_b), a);
        [in_a, in_b].concat()
    }
}

/// Which messages of `cand` (the messages of a round that still have text, in their order) to leave out so that the
/// count of the whole round is 0. `zero(set)` is that count with `set` left out: is it 0? `limit`: `count_limit`.
/// `own`: the messages of `cand` that the caller knows must go (each has a find of its own, `leave_out_more`).
/// -> (the messages; None when the count is not 0 even with all of them left out, counting steps taken)
///
/// 1. All of them left out: when the count is not 0 then, no choice of messages helps (the find is in a sender label, in
///    the people line, in a media key, or the marker itself is one) and nothing is left out.
/// 2. `own` left out: when the count is 0 then, `own` is the set, and nothing is searched. With the count of
///    `leave_out_more` this is every round known: a find stands in one message (`payload_text` cuts between two
///    messages) and the count reads a message the same way whichever other messages are left out
///    (`leak_count_read`), so the messages that hold a find are those with a find of their own.
/// 3. Otherwise `Halving::least` finds a smallest set of the other messages that is enough with `own` left out (a find
///    that no message has alone; none is known).
/// 4. The count with that set left out: only 0 keeps it. `least` returns only a set that was counted as 0 (one it asked
///    for, or the range it was given), so this is a guard against a mistake in the search: anything else leaves out all
///    of them, which step 1 counted.
/// Counting steps: at most `limit` + 3 (steps 1, 2 and 4 are always taken).
fn to_leave_out(cand: &[usize], own: &BTreeSet<usize>, limit: u64, zero: &mut dyn FnMut(&BTreeSet<usize>) -> bool) -> (Option<BTreeSet<usize>>, u64) {
    let all: BTreeSet<usize> = cand.iter().copied().collect();
    let mut h = Halving { zero, seen: HashMap::new(), counts: 0, limit };
    if all.is_empty() || h.ask(&all, true) != Some(true) {
        return (None, h.counts);
    }
    let own: BTreeSet<usize> = own.intersection(&all).copied().collect();
    if !own.is_empty() && h.ask(&own, true) == Some(true) {
        return (Some(own), h.counts);
    }
    let rest: Vec<usize> = cand.iter().copied().filter(|i| !own.contains(i)).collect();
    let mut out: BTreeSet<usize> = h.least(&own, &rest).into_iter().chain(own).collect();
    if out != all && h.ask(&out, true) != Some(true) {
        out = all;
    }
    (Some(out), h.counts)
}

/// Test hook (not reachable through `api::call` or the C ABI): `to_leave_out` for `n` messages with the limit of a
/// round of that size, on a count that the test makes up (`zero`: is it 0 with this set left out), without `own`.
pub fn to_leave_out_for_test(n: usize, zero: &mut dyn FnMut(&BTreeSet<usize>) -> bool) -> (Option<BTreeSet<usize>>, u64) {
    to_leave_out_from_for_test(n, &[], zero)
}

/// Test hook (as above): the same with `own`, the messages that the caller says have a find of their own.
pub fn to_leave_out_from_for_test(n: usize, own: &[usize], zero: &mut dyn FnMut(&BTreeSet<usize>) -> bool) -> (Option<BTreeSet<usize>>, u64) {
    to_leave_out(&(0..n).collect::<Vec<_>>(), &own.iter().copied().collect(), count_limit(n), zero)
}

/// The follow-up of issue #35: the last count of a round is not 0 after `clear_leaks`, so the round would be refused, and
/// the reader would read the same round again and have it refused again. Instead more messages are left out, in the one
/// form of a left-out message (`left_out`), until the SAME count is 0: of this round's payload and, in a round with a
/// removal of tracking parameters, of the payloads of main's round and of the round without the removal (`Stepped::others`),
/// each with the same messages left out. Which messages: `to_leave_out`. The check is not changed and nothing else of
/// the round is: the text of every other message is what `clear_leaks` wrote, and a left-out message is one of
/// `clear_leaks` in everything the round returns (its place, sender, media, `k`; the statistics, the review count, the
/// people and `last5` are those of the masking, which ran before).
///
/// The count of this step is the count of every round in its strictest reading (`leak_count_read` with `among_marks`):
/// every payload is read the way the count reads a round that holds a mark written as a character of its own on a
/// letter, with the names by their bare letters as well and every word with a mark of its own without its marks. The
/// reading is a fixed argument: it is not decided from the round, neither from the refused one nor from what is left
/// of it, so no message that is left out can change how another one is read (review round 1: `Özvex` behind a keycap
/// went out when the message with the accent was left out). It finds whatever the count of the refused round found,
/// in any of that count's readings, in the text that is sent. So a message with a find has a find of its own (`own`),
/// and a find that is no message's (the marker itself) refuses the round. The messages with a mark on a letter are
/// left out as well (`marked`): both messages of a find that a mark in one and a word in the other make go. A round
/// goes out only when that count is 0 over `chat` as it goes out.
/// -> (messages left out, the replacements `clear_leaks` counted in them), with `chat` as it goes out; None, with `chat`
/// as it came: the round is refused as before
fn leave_out_more(labels: &Value, chat: &mut Value, input: &LeakInput, mut s: Stepped) -> Result<Option<(u64, u64)>, String> {
    let rx = LeakRx::new()?;
    let swap = |chat: &mut Value, i: usize, x: &mut Value| {
        if let Some(m) = chat["msgs"].get_mut(i) {
            std::mem::swap(m, x);
        }
    };
    // the count of a payload in the reading of this step
    let strict = |chat: &Value| leak_count_read(&rx, &payload_text(labels, chat, false), input, true);
    // THE count of the round, as `round` takes it after `clear_leaks`: this round's payload and the payloads of the two
    // other rounds where they are not this one, each with the messages of `set` left out (`chat` has them left out)
    let count = |chat: &mut Value, others: &mut [Vec<(usize, Value)>], set: &BTreeSet<usize>| -> u64 {
        let mut n = strict(&*chat);
        for theirs in others.iter_mut() {
            if n > 0 || theirs.iter().all(|(i, _)| set.contains(i)) {
                continue;
            }
            for (i, x) in theirs.iter_mut().filter(|(i, _)| !set.contains(i)) {
                swap(chat, *i, x);
            }
            n = strict(&*chat);
            for (i, x) in theirs.iter_mut().filter(|(i, _)| !set.contains(i)) {
                swap(chat, *i, x);
            }
        }
        n
    };
    let has_text = |m: &Value| m["parts"].as_array().into_iter().flatten().any(|p| p[1].is_string());
    // What can be left out: a message with text that is not left out yet; and a message that this round leaves out
    // already while one of the two other rounds does not (a message is left out when either round leaves it out,
    // `clear_leaks`): that round would leave it out with this step, and in what goes out nothing changes by it.
    let is_out = |i: usize| s.out.get(i).copied().unwrap_or(true);
    let shown_elsewhere = |i: usize| s.others.iter().flatten().any(|(k, _)| *k == i);
    let cand: Vec<usize> = chat["msgs"].as_array().into_iter().flatten().enumerate()
        .filter(|(i, m)| if is_out(*i) { shown_elsewhere(*i) } else { has_text(m) }).map(|(i, _)| i).collect();
    let more = |set: &BTreeSet<usize>| set.iter().filter(|i| !s.out.get(**i).copied().unwrap_or(true)).count() as u64;
    // The messages whose own text makes the count read a payload with the names by their bare letters (`plain_str` of
    // `Form::Bare`, the question the count asks of the payload, asked of one message as `clear_leaks` asks for its hits),
    // as this round shows them or as one of the two other rounds does. They are left out with the messages that hold a
    // find: the find of another message was a find because of their mark (when in doubt mask: the mark and the word).
    let reads_bare = |m: &Value| plain::plain_str(&payload_text(labels, &json!({"code": "", "people": [], "msgs": [m]}), false), Form::Bare).is_some();
    let marked: BTreeSet<usize> = cand.iter().copied()
        .filter(|i| reads_bare(&chat["msgs"][*i]) || s.others.iter().flatten().any(|(k, m)| k == i && reads_bare(m))).collect();
    // The messages that have a find of their own in the reading of this step, as this round shows them or as one of
    // the two other rounds does: the count of the payload of that one message (the question `clear_leaks` asks of a
    // message, `hits`). Each of them must go: as long as one is shown, its text is part of what is counted. They are
    // counted once here, so the search does not count the whole round to find them (`to_leave_out`, step 2).
    let hit = |m: &Value| strict(&json!({"code": "", "people": [], "msgs": [m]})) > 0;
    let own: BTreeSet<usize> = cand.iter().copied()
        .filter(|i| hit(&chat["msgs"][*i]) || s.others.iter().flatten().any(|(k, m)| k == i && hit(m))).collect();
    // each of them as it is when left out
    let mut gone: HashMap<usize, Value> = cand.iter().map(|i| {
        let mut m = chat["msgs"][*i].clone();
        left_out(&mut m, &s.message);
        (*i, m)
    }).collect();
    let mut zero = |set: &BTreeSet<usize>| -> bool {
        if !own.is_subset(set) {
            return false;       // a message with a find of its own is shown: the count of the round counts it
        }
        for (i, x) in gone.iter_mut().filter(|(i, _)| set.contains(*i)) {
            swap(chat, *i, x);
        }
        let n = count(chat, &mut s.others, set);
        for (i, x) in gone.iter_mut().filter(|(i, _)| set.contains(*i)) {
            swap(chat, *i, x);
        }
        n == 0
    };
    let (set, counts) = to_leave_out(&cand, &own, count_limit(cand.len()), &mut zero);
    LEAVE_OUT_COUNTS.with(|x| x.set(counts));
    let Some(mut set) = set else {
        return Ok(None);
    };
    set.extend(&marked);
    // The round as it goes out, counted as it is: only 0 hands it over (the answers of the search are not taken for it)
    for (i, x) in gone.iter_mut().filter(|(i, _)| set.contains(*i)) {
        swap(chat, *i, x);
    }
    LEAVE_OUT_COUNTS.with(|x| x.set(counts + 1));
    if count(chat, &mut s.others, &set) > 0 {
        for (i, x) in gone.iter_mut().filter(|(i, _)| set.contains(*i)) {
            swap(chat, *i, x);
        }
        return Ok(None);
    }
    Ok(Some((more(&set), set.iter().filter_map(|i| s.n.get(*i)).sum())))
}

// ---------------------------------------------------------------- the check of the running round, for the engine (issue #66)
thread_local! {
    /// The leak check of the round whose messages the engine is masking: `round` puts it here around its call of
    /// `mask_chat_with` and takes it back. None outside a round: on the file path nothing reads the text after the engine.
    /// The bool: a text of the round makes the count read the whole round by bare letters (`round_reads_bare`).
    static CHECK: std::cell::RefCell<Option<(LeakRx, LeakInput, bool)>> = const { std::cell::RefCell::new(None) };
}

/// While this lives the engine can ask for the finds of the round's check (`finds_of_round`); dropped, also by an error
/// or a panic of the engine, no check is left behind for a later call of the file path.
struct Checked;

impl Checked {
    fn new(input: &mut LeakInput, bare: bool) -> Result<Checked, String> {
        let rx = LeakRx::new()?;
        CHECK.with(|x| *x.borrow_mut() = Some((rx, std::mem::take(input), bare)));
        Ok(Checked)
    }

    /// The input of the check, back for the round
    fn back(self) -> Result<LeakInput, String> {
        CHECK.with(|x| x.borrow_mut().take()).map(|x| x.1).ok_or_else(|| "the check of the round is gone".to_string())
    }
}

impl Drop for Checked {
    fn drop(&mut self) {
        CHECK.with(|x| x.borrow_mut().take());
    }
}

/// Issue #66 (review round 1; class 12 of the reviews): what the leak check of the RUNNING round finds in one text of a
/// message, as places (start, end) in `c`; None when no round is running (the file path: no check reads the text).
/// The engine's rule for a name glued to `_` or digits asks this before it writes a label over a word: a find that is
/// LONGER than the word (a full name or a chat title that the check knows as one phrase, with a part of one or two
/// letters or of digits that it never searches alone; a handle of a raw row with the word on both sides of its `@`; an
/// e-mail address; a digit run) is cleared as a whole by the check, and a label over one word of it would leave the rest
/// readable. The finds are THE finds of the clearing step (`leak_spans`, each already the whole word around a name, as
/// `clear_texts` asks for them: in the text as written and in each of its plain forms), with one difference that only
/// adds finds: the names by their letters alone (`LeakInput::bare`) are searched in every reading. The check reads them
/// when a word of the MESSAGE holds a mark, and the engine sees one text of the message at a time.
/// Not in here, because they need the other texts of the message or the labels of the finished round: a digit run over
/// two texts and the digits beside a label (`LeakRx::beside`, `unnumbered`). The engine's own reading covers those
/// (`anonymizer::runs_on` with `Anonymizer::set_beside`: any digit that runs on, whatever the length of the run).
pub(crate) fn finds_of_round(c: &[char]) -> Option<Vec<(usize, usize)>> {
    CHECK.with(|x| {
        let x = x.borrow();
        let (rx, input, _) = x.as_ref()?;
        let l = ClearLabels { name: "", group: "", number: "", email: "", message: "", digits: Vec::new() };
        let mut out: Vec<(usize, usize)> = leak_spans(rx, c, input, Some(Form::Bare), &l).into_iter().map(|s| (s.0, s.1)).collect();
        for f in plain::FORMS {
            if let Some(p) = plain::plain(c, f) {
                out.extend(leak_spans(rx, &p.c, input, Some(Form::Bare), &l).into_iter().map(|(a, b, _)| plain::origin(c, &p, a, b)));
            }
        }
        Some(out)
    })
}

/// Issue #66 (review round 2): is a round running in which a text holds a mark written as a character of its own on a
/// letter (`Form::Bare`, the question the count asks of the payload)? The count reads EVERY message of such a round by
/// bare letters, and a message with a participant's name typed without its marks is left out whole (issue #35). A label
/// over the glued name alone would take that find away and show the rest of the message and the message with the mark
/// (`solen_1 ve öz geldi` beside `Şölen Öz`). The rule for glued names is off in such a round. False on the file path.
pub(crate) fn round_reads_bare() -> bool {
    CHECK.with(|x| x.borrow().as_ref().map_or(false, |x| x.2))
}

// ---------------------------------------------------------------- the round
/// How many messages above the five the first `last5` entry names (`above`: their row hashes, the oldest first).
const ABOVE: usize = 10;

/// An entry of `boundary.last5`: a hash, `{iso, sha256}`, or with the row hash `rid` (the first one also with `above`)
struct Known<'a> {
    iso: Option<&'a str>,
    sha: &'a str,
    rid: Option<&'a str>,
}

struct Prep {
    title: String,
    collected: usize,
    undated: bool,
    steps_back: usize,
    n_dated: usize,
    most_back: i64,
    kind: &'static str,
    last5: Vec<Value>,
    last_iso: Option<String>,
    n_new: usize,
    first_iso: String,
    new_last_iso: String,
    group: bool,
    msgs: Vec<WMsg>,
    senders: Vec<Option<String>>,
    own: Vec<bool>,
    kinds: Vec<Vec<String>>,
    keys: Vec<Vec<Value>>,
    /// the request's `transcripts` without invisible characters (as in every message text)
    transcripts: Value,
    /// join keys carry the hash of the row id
    bound: bool,
    exts: Vec<Vec<Value>>,
    reasons: Vec<Vec<Value>>,
    leak: LeakInput,
}

/// A media key the collector made up in mask mode: `media-<n>` (the order of saving). Anything else (a key built
/// from a row id, as outside mask mode) is not passed on.
fn neutral_key(k: &str) -> bool {
    k.strip_prefix("media-").map_or(false, |n| !n.is_empty() && n.len() <= 9 && n.bytes().all(|c| c.is_ascii_digit()))
}

/// File name extensions that may leave the page (issue #34). Only known ones: a free ending of a file name can itself be a
/// name ("teklif.naime").
const EXTENSIONS: &str = " pdf doc docx xls xlsx xlsm ppt pptx csv txt rtf odt ods odp zip rar 7z tar gz jpg jpeg png gif webp \
    heic tif tiff bmp svg mp4 mov avi mkv webm 3gp mp3 ogg opus m4a aac wav amr flac dwg dxf step stp stl psd eps cdr xml \
    json html vcf ics eml msg apk kml kmz ";
/// Why an attachment was not saved: larger than the limit, not offered for download any more, tried without success,
/// kind not asked for.
const SKIP_REASONS: [&str; 4] = ["too_large", "not_on_server", "failed", "off"];
const TRANSCRIPT_ERROR: &str = "transcripts: no such message or attachment in this round";

/// The extension of a media item: that of its file name (`ext`, given by the collector) when known, else that of its
/// media type, else `bin`; None for an item nothing is known of.
fn extension(item: &Value) -> Option<String> {
    let field = |k: &str| item.get(k).and_then(|x| x.as_str()).unwrap_or("").to_lowercase();
    let known = |e: &str| !e.is_empty() && e.bytes().all(|c| c.is_ascii_alphanumeric()) && EXTENSIONS.contains(&format!(" {e} "));
    let (ext, mime) = (field("ext"), field("mime"));
    if known(&ext) {
        return Some(ext);
    }
    let mime = mime.split(';').next().unwrap_or("").trim();
    let sub = mime.rsplit('/').next().unwrap_or("");
    let by_type = match mime {
        "image/jpeg" => "jpg",
        "audio/mpeg" => "mp3",
        "audio/mp4" | "audio/x-m4a" => "m4a",
        "video/quicktime" => "mov",
        "video/3gpp" => "3gp",
        "text/plain" => "txt",
        "application/msword" => "doc",
        "application/vnd.ms-excel" => "xls",
        "application/vnd.ms-powerpoint" => "ppt",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => "pptx",
        "application/x-zip-compressed" => "zip",
        _ if known(sub) => sub,
        _ => "bin",
    };
    let saved = item.get("key").map_or(false, |k| !k.is_null());
    (by_type != "bin" || saved || !ext.is_empty()).then(|| by_type.to_string())
}

/// `k`: the neutral join key of a message (position in the round, minute, media kinds): two rounds over the same boundary
/// give the same key to the same message; nothing of the row id or the text is in it. With attachments (issue #34) also a
/// hash of the row id: a transcript comes back in another round, where the positions can be others.
fn join_key(p: &Prep, i: usize) -> String {
    let mark = if p.bound { format!("-{}", id_mark(&p.msgs[i].id)) } else { String::new() };
    format!("{}-{}-{}{mark}", i + 1, p.msgs[i].dt.iso().replace(['-', 'T', ':'], ""),
            if p.kinds[i].is_empty() { "0".to_string() } else { p.kinds[i].join("+") })
}

fn id_mark(id: &str) -> String {
    Sha256::digest(format!("wa2md-k\0{id}").as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// `transcripts {k: {item number from 0: text}}` -> per message [(item number, text)] in item order. Every key must be a
/// message and an attachment of this round: the hash and the media kinds count, the position does not.
fn transcripts(p: &Prep) -> Result<Vec<Vec<(usize, String)>>, String> {
    let mut out = vec![Vec::new(); p.msgs.len()];
    let given = match &p.transcripts {
        Value::Null => return Ok(out),
        _ if !p.bound => return Err("transcripts: only with opts.attachments (the keys of both rounds need it)".to_string()),
        v => v.as_object().ok_or(TRANSCRIPT_ERROR)?,
    };
    // minute-kinds-hash
    let at: HashMap<String, usize> = (0..p.msgs.len()).filter_map(|i| join_key(p, i).split_once('-').map(|x| (x.1.to_string(), i))).collect();
    for (k, items) in given {
        let i = *k.split_once('-').and_then(|x| at.get(x.1)).ok_or(TRANSCRIPT_ERROR)?;
        for (n, text) in items.as_object().ok_or(TRANSCRIPT_ERROR)? {
            let n = n.parse::<usize>().ok().filter(|n| *n < p.kinds[i].len()).ok_or(TRANSCRIPT_ERROR)?;
            out[i].push((n, text.as_str().ok_or(TRANSCRIPT_ERROR)?.to_string()));
        }
        out[i].sort();
    }
    Ok(out)
}

// A step back of MAX_STEP_BACK minutes or more is no late arrival: runs of rows were joined in the wrong order, and the date
// of a row without its own stamp (taken from its neighbours) cannot be trusted either.

/// (number of steps back, the largest distance in minutes behind the newest message so far) of the rows in their order.
/// Only messages with a stamp of their own count: the date of the others is borrowed from a neighbour or a day heading.
fn disorder(all: &[WMsg], stamped: &HashSet<&str>) -> (usize, i64) {
    let minute = |m: &WMsg| m.dt.date.ordinal() * 1440 + m.dt.h * 60 + m.dt.mi;
    let (mut steps, mut most, mut newest, mut before) = (0, 0, i64::MIN, i64::MIN);
    for t in all.iter().filter(|m| m.who().is_some() && stamped.contains(m.id.as_str())).map(minute) {
        steps += (t < before) as usize;
        newest = newest.max(t);
        most = most.max(newest - t);
        before = t;
    }
    (steps, most)
}

/// The one time of each message by which a round sorts and cuts. A message with a stamp of its own has that minute. The day of
/// the others is borrowed, so theirs is held between the messages above and below it: never before the one above, not after
/// the next stamped one.
fn order_times(all: &[WMsg], stamped: &HashSet<&str>) -> Vec<Dt> {
    let own = |m: &WMsg| stamped.contains(m.id.as_str());
    let mut next = None;
    let mut below: Vec<Option<Dt>> = all.iter().rev().map(|m| {
        let n = next;
        if own(m) {
            next = Some(m.dt);
        }
        n
    }).collect();
    below.reverse();
    let mut above: Option<Dt> = None;
    all.iter().zip(below).map(|(m, below)| {
        let t = if own(m) { m.dt } else {
            let t = below.map_or(m.dt, |b| m.dt.min(b));
            above.map_or(t, |a| t.max(a))
        };
        above = Some(t);
        t
    }).collect()
}

fn prepare(q: &Value) -> Result<Prep, String> {
    api::with_engine(|e| {
        // the reader's init_lang(['--lang', lang]) (+ --packs): language and pack option, no pin
        let packs = q["packs"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect());
        e.config(q["lang"].as_str().unwrap_or("en"), packs, None, None, Vec::new())?;
        let w = web::web_of(e)?;
        let labels = web::output_labels(e)?;
        let l = WebLabels::from_json(&labels);
        let empty = Vec::new();
        let rows = q["rows"].as_array().unwrap_or(&empty);
        let chat = q["chat"].as_str().filter(|s| !s.is_empty());
        let title = chat.or(q["sid"].as_str().filter(|s| !s.is_empty())).ok_or("chat name missing")?.to_string();
        let today = Date::parse(q["today"].as_str().unwrap_or("")).ok_or("today missing (YYYY-MM-DD)")?;
        let mut all = w.build_messages(&l, rows, &title, today, &Map::new(), true, None)?;
        let stamped: HashSet<&str> = rows.iter().filter(|r| {
            r.get("stamp").and_then(|x| x.as_str()).map_or(false, |s| w.parse_pre_plain(s).is_some())
        }).filter_map(|r| r.get("id").and_then(|x| x.as_str())).collect();
        let (steps_back, most_back) = disorder(&all, &stamped);
        // no row has a date (only photos, no day heading on the page): `build_messages` leaves all of them out
        let undated = all.is_empty() && {
            let dated: Vec<Value> = rows.iter().filter(|r| r.is_object() && r["system"].is_null()).map(|r| {
                let mut r = r.clone();
                (r["stamp"], r["divider"]) = (Value::Null, json!("1.1.2000"));
                r
            }).collect();
            !w.build_messages(&l, &dated, &title, today, &Map::new(), true, None)?.is_empty()
        };
        let real: Vec<&WMsg> = all.iter().filter(|m| m.who().is_some()).collect();
        let hashes: Vec<String> = real.iter().map(|m| msg_hash(&w, m)).collect();
        let rids: Vec<String> = real.iter().map(|m| row_hash(&m.id)).collect();
        let b = &q["boundary"];
        let known: Vec<Known> = b["last5"].as_array().unwrap_or(&empty).iter().filter_map(|x| {
            let sha = x.as_str().or_else(|| x["sha256"].as_str())?;
            Some(Known { iso: x["iso"].as_str(), sha, rid: x["rid"].as_str() })
        }).collect();
        // a boundary of an earlier version has no row hashes: then an edited message cannot be told from a new one
        let by_row = !known.is_empty() && known.iter().all(|k| k.rid.is_some());
        let above: Vec<&str> = b["last5"][0]["above"].as_array().filter(|_| by_row).into_iter().flatten().filter_map(|x| x.as_str()).collect();
        let same = |i: usize| known.iter().any(|k| k.sha == hashes[i]);
        let row_of = |i: usize| by_row && known.iter().any(|k| k.rid == Some(rids[i].as_str()));
        let above_of = |i: usize| above.contains(&rids[i].as_str());
        let at = |rid: Option<&str>| rid.and_then(|r| rids.iter().position(|x| x == r));
        // the oldest time of the five from the first one on, as long as they are gone
        let oldest_gone = || known.iter().take_while(|k| at(k.rid).is_none()).filter_map(|k| parse_iso(k.iso?)).min();
        // `select {from, to, max}`: no boundary, the selection of `wa_web import --from --to --max-messages` (an export)
        let select = q["select"].as_object();
        let day = |v: Option<&Value>, what: &'static str| -> Result<Option<Date>, String> {
            match v {
                None | Some(Value::Null) => Ok(None),
                Some(v) => Date::parse(v.as_str().unwrap_or("")).map(Some).ok_or_else(|| what.to_string()),
            }
        };
        let mut order = order_times(&all, &stamped);
        // the round starts after the last known message that is unchanged (one without a stamp has only a borrowed date and
        // no text to edit, its row is enough); when all are changed after the last of them, when all are gone after the last
        // one of those above them
        let last_known = if select.is_some() { None } else {
            (0..real.len()).rev().find(|i| same(*i) || row_of(*i) && !stamped.contains(real[*i].id.as_str()))
                .or_else(|| (0..real.len()).rev().find(|i| row_of(*i)))
                .or_else(|| (0..real.len()).rev().find(|i| above_of(*i)))
        };
        let mut gone: Option<(Dt, i64)> = None;      // the oldest time of the five when all known messages are gone
        let (cut, kind) = match last_known {
            _ if select.is_some() => (0, "select"),
            Some(i) => (i + 1, "hash"),
            None => {
                let lim = parse_iso(b["last_iso"].as_str().unwrap_or("")).ok_or("boundary.last_iso missing (YYYY-MM-DDTHH:MM)")?;
                gone = if by_row { oldest_gone().filter(|o| *o <= lim) } else { None };
                (if gone.is_some() { real.len() } else {
                    all.iter().zip(&order).filter(|(m, t)| m.who().is_some() && (**t, 0) <= lim).count()
                }, "time")
            }
        };
        let k = real.len().saturating_sub(5);
        let mut last5: Vec<Value> = (k..real.len()).map(|i| json!({"iso": real[i].dt.iso(), "sha256": hashes[i], "rid": rids[i]})).collect();
        if k > 0 {
            last5[0]["above"] = json!(rids[k.saturating_sub(ABOVE)..k]);
        }
        // `boundary.until_iso`: the new messages end before this minute (a window of the past; the reader's request hook)
        let until = match &b["until_iso"] {
            Value::Null => None,
            v => Some(parse_iso(v.as_str().unwrap_or("")).ok_or("boundary.until_iso malformed (YYYY-MM-DDTHH:MM)")?),
        };
        // The five and those above them stood next to each other, so an unknown message between them is a late one: new.
        let mut late: HashSet<String> = HashSet::new();
        if kind == "hash" && by_row {
            // the place of the oldest one that is still there; when those above the five and the oldest of the five are gone,
            // below the last message that is older than the gone ones of the five (rather twice than never)
            let top = above.iter().find_map(|r| at(Some(*r))).or_else(|| at(known[0].rid)).or_else(|| {
                let o = oldest_gone();
                (0..cut).take_while(|i| !row_of(*i)).filter(|i| stamped.contains(real[*i].id.as_str()))
                    .filter(|i| o.map_or(false, |o| (real[*i].dt, 0) < o)).last()
            });
            late = (top.map_or(0, |i| i + 1)..cut).filter(|i| !same(*i) && !row_of(*i) && !above_of(*i)).map(|i| real[i].id.clone()).collect();
        } else if let Some(o) = gone {
            // what is not older than the five is new; the borrowed time of a photo counts in both its readings
            late = all.iter().zip(&order).filter(|(m, t)| m.who().is_some() && ((**t, 0) >= o || (m.dt, 0) >= o)).map(|(m, _)| m.id.clone()).collect();
        } else if kind == "hash" {
            // without row hashes it may also be a known one that was edited: that has the minute of an entry that is missing
            // now. With more unknown messages of a minute than missing ones, or without the minutes, all of them are new.
            let seen: HashSet<&str> = hashes.iter().map(|h| h.as_str()).collect();
            let missing: Vec<&str> = known.iter().filter(|x| !seen.contains(x.sha)).filter_map(|x| x.iso).collect();
            let first = (0..cut).find(|i| same(*i)).unwrap_or(0);
            // the oldest known one is missing: what stands above the next one and is newer than it was between them too
            let oldest = known.first().filter(|x| !seen.contains(x.sha)).and_then(|x| x.iso);
            let unknown: Vec<(usize, String)> = (0..cut).filter(|i| !same(*i))
                .map(|i| (i, real[i].dt.iso())).filter(|(i, t)| *i > first || oldest.map_or(false, |o| t.as_str() > o)).collect();
            late = unknown.iter().filter(|(_, t)| {
                unknown.iter().filter(|x| x.1 == *t).count() > missing.iter().filter(|x| **x == t.as_str()).count()
            }).map(|(i, _)| real[*i].id.clone()).collect();
        }
        let collected = real.len();
        let last_iso = real.last().map(|m| m.dt.iso());
        let cut = cut - late.len();
        if steps_back > 0 || !late.is_empty() {
            // everything below is cut by position, so the messages are put in time order first; those after a known boundary
            // message stay after it, whatever their minute (a late one is new)
            let known = if kind != "hash" && gone.is_none() { 0 } else {
                all.iter().position(|m| std::ptr::eq(m, real[cut + late.len() - 1])).map_or(0, |i| i + 1)
            };
            let mut after: Vec<(Dt, WMsg)> = order.drain(..).zip(all.drain(..)).collect();
            let mut before: Vec<(Dt, WMsg)> = after.drain(..known).collect();
            let (moved, kept): (Vec<_>, Vec<_>) = before.drain(..).partition(|x| late.contains(&x.1.id));
            before = kept;
            after.splice(0..0, moved);
            before.sort_by_key(|x| x.0);
            after.sort_by_key(|x| x.0);
            before.append(&mut after);
            for (t, m) in before {
                order.push(t);
                all.push(m);
            }
        }
        let real: Vec<&WMsg> = all.iter().filter(|m| m.who().is_some()).collect();
        let mut new = &real[cut.min(real.len())..];
        if let Some(u) = until {
            let times = all.iter().zip(&order).filter(|(m, _)| m.who().is_some()).map(|(_, t)| *t).skip(cut.min(real.len()));
            new = &new[..times.take_while(|t| (*t, 0) < u).count()];
        }
        let (sel_from, sel_to) = (day(select.and_then(|s| s.get("from")), "select.from malformed (YYYY-MM-DD)")?,
                                  day(select.and_then(|s| s.get("to")), "select.to malformed (YYYY-MM-DD)")?);
        let sel_max = select.and_then(|s| s.get("max")).and_then(|x| x.as_u64()).map(|x| x as usize);
        let mut seen = q["transcripts"].clone();
        for t in seen.as_object_mut().into_iter().flat_map(|o| o.values_mut()).filter_map(|v| v.as_object_mut()).flat_map(|o| o.values_mut()) {
            if let Some(v) = t.as_str().map(|x| w.visible(x)) {
                *t = json!(v);
            }
        }
        let mut p = Prep { title: title.clone(), collected, undated, kind, last5, last_iso, steps_back, most_back, n_dated: 0,
                           n_new: new.len(), first_iso: String::new(), new_last_iso: String::new(), group: false, msgs: Vec::new(),
                           senders: Vec::new(), own: Vec::new(), kinds: Vec::new(), keys: Vec::new(),
                           transcripts: seen, bound: truthy(&q["opts"]["attachments"]), exts: Vec::new(), reasons: Vec::new(),
                           leak: LeakInput { tokens: BTreeSet::new(), digits: BTreeSet::new(), title: BTreeSet::new(), bare: BTreeSet::new(),
                                             person: Vec::new(), label_count: 0, raw: Vec::new(), typed: BTreeSet::new() } };
        if new.is_empty() {
            return Ok(p);
        }
        p.first_iso = new[0].dt.iso();
        p.new_last_iso = new[new.len() - 1].dt.iso();
        // the first one need not have the earliest day (a photo after midnight above a late text of the day before)
        let from = new.iter().map(|m| m.dt.date).min().unwrap_or(new[0].dt.date);
        let n_new = new.len();
        // with `until_iso` nothing after the last new message belongs to the round
        let keep = if until.is_some() { all.iter().position(|m| std::ptr::eq(m, new[n_new - 1])).map(|i| i + 1) } else { None };
        // wa_web import: the group decision on the whole bundle, then --from / --max-messages, then write_chat
        let to_engine = |ms: &[WMsg]| -> Vec<Msg> {
            ms.iter().map(|m| Msg { sender: m.sender.clone(), parts: Some(m.parts.clone()), lines: None, system: false }).collect()
        };
        p.group = e.active.is_group(&to_engine(&all), &title);
        if let Some(n) = keep {
            all.truncate(n);
        }
        p.msgs = if select.is_some() { filter_messages(all, sel_from, sel_to, sel_max) } else { filter_messages(all, Some(from), None, Some(n_new)) };
        if select.is_some() {
            let sel: Vec<&WMsg> = p.msgs.iter().filter(|m| m.who().is_some()).collect();
            p.n_new = sel.len();
            if sel.is_empty() {
                p.msgs.clear();
                return Ok(p);
            }
            p.first_iso = sel[0].dt.iso();
            p.new_last_iso = sel[sel.len() - 1].dt.iso();
        }
        // a number or address that only a transcript names is raw text too
        let spoken = p.transcripts.as_object().into_iter().flat_map(|o| o.values()).filter_map(|v| v.as_object())
            .flat_map(|o| o.values()).filter(|t| t.is_string()).map(|t| json!({"text": t}));
        p.leak = leak_input(&w, &rows.iter().cloned().chain(spoken).collect::<Vec<_>>(), chat)?;
        p.n_dated = p.msgs.iter().filter(|m| m.who().is_some() && stamped.contains(m.id.as_str())).count();
        p.senders = e.active.mark_system_lines(&title, &to_engine(&p.msgs), Some(p.group));
        // direction and media kinds of every message, from its row (the reader keeps both next to the Markdown for its
        // media pass); a kind that is not one of the collector's five ids is reported as "other", never as its raw text
        let by_id: HashMap<&str, &Value> = rows.iter().filter_map(|r| r.get("id").and_then(|x| x.as_str()).map(|i| (i, r))).collect();
        for m in &p.msgs {
            let r = by_id.get(m.id.as_str());
            p.own.push(r.map_or(false, |r| truthy(r.get("out").unwrap_or(&Value::Null))));
            p.kinds.push(r.and_then(|r| r.get("media")).and_then(|x| x.as_array()).map(|a| {
                a.iter().map(|x| x.get("kind").and_then(|k| k.as_str()).filter(|k| l.web_kinds.contains_key(*k)).unwrap_or("other").to_string())
                    .collect()
            }).unwrap_or_default());
            p.keys.push(r.and_then(|r| r.get("media")).and_then(|x| x.as_array()).map(|a| {
                a.iter().map(|x| x.get("key").and_then(|k| k.as_str()).filter(|k| neutral_key(k)).map_or(Value::Null, |k| json!(k))).collect()
            }).unwrap_or_default());
            let items = r.and_then(|r| r.get("media")).and_then(|x| x.as_array()).unwrap_or(&empty);
            p.exts.push(items.iter().map(|x| json!(extension(x))).collect());
            p.reasons.push(items.iter().zip(p.keys.last().unwrap()).map(|(x, key)| {
                if !key.is_null() {
                    return Value::Null;
                }
                json!(x.get("skip").and_then(|s| s.as_str()).filter(|s| SKIP_REASONS.contains(s)).unwrap_or("failed"))
            }).collect());
        }
        Ok(p)
    })
}

fn round(q: &Value, raw: bool, clear: bool) -> R {
    LEAVE_OUT_COUNTS.with(|x| x.set(0));
    let mut p = prepare(q)?;
    let mut out = json!({"state": "none", "n_new": p.n_new, "boundary_kind": p.kind, "collected": p.collected, "last_iso": p.last_iso});
    // completeness first (issue #36), also when nothing looks new: a round whose rows may miss messages gives no chat
    let gaps = q["gaps"].as_u64().unwrap_or(0);
    if gaps > 0 || p.most_back >= web::MAX_STEP_BACK || p.undated {
        out["state"] = json!("mismatch");
        out["reason"] = json!(if gaps > 0 { "gap" } else if p.undated { "undated" } else { "order" });
        out["gaps"] = json!(gaps);
        out["order_back"] = json!(p.steps_back);
        return Ok(out);
    }
    let spoken = transcripts(&p)?;       // also when nothing is new: text for a message that is not here is an error
    if p.n_new == 0 {
        if !q["gaps"].is_null() {
            out["n_dated"] = json!(0);
        }
        return Ok(out);
    }
    if !q["gaps"].is_null() {
        // for the collector: the new messages whose date is their own (a borrowed date can move when more rows are known)
        out["n_dated"] = json!(p.n_dated);
    }
    // a transcript is masked as further text lines of its message: the engine learns names from it and applies the same rules
    let msgs: Vec<Value> = p.msgs.iter().zip(&p.senders).zip(&spoken).map(|((m, s), tr)| {
        let mut parts: Vec<Value> = m.parts.iter().map(|(k, v)| json!([k, v])).collect();
        parts.extend(tr.iter().flat_map(|(_, t)| t.lines()).map(|line| json!(["text", line])));
        json!({"s": s, "p": parts})
    }).collect();
    let chat_no = if q["chat_no"].is_null() { json!(1) } else { q["chat_no"].clone() };
    // while the engine masks, its rule for a glued name can ask what the check of this round finds (`finds_of_round`)
    let bare = msgs.iter().flat_map(|m| m["p"].as_array().into_iter().flatten()).filter_map(|x| x[1].as_str())
        .any(|t| plain::plain_str(t, Form::Bare).is_some());
    let check = Checked::new(&mut p.leak, bare)?;
    let masked = api::mask_chat_with(&json!({"chat": p.title, "msgs": msgs, "chat_no": chat_no, "code": null, "extra": q["extra"],
                                             "group": p.group, "no_media": true}), raw);
    p.leak = check.back()?;
    let masked = masked?;
    let empty = Vec::new();
    let with_media = truthy(&q["opts"]["media"]);
    let mut n_real = 0;
    let rows: Vec<Value> = masked["msgs"].as_array().unwrap_or(&empty).iter().enumerate().map(|(i, m)| {
        n_real += !m["s"].is_null() as usize;
        let mut parts = m["parts"].as_array().cloned().unwrap_or_default();
        let mut lines = parts.split_off(p.msgs[i].parts.len().min(parts.len())).into_iter();
        for (n, t) in &spoken[i] {      // the masked lines of a transcript, one part again
            let text: Vec<String> = lines.by_ref().take(t.lines().count()).map(|x| x[1].as_str().unwrap_or("").to_string()).collect();
            parts.push(json!(["transcript", text.join("\n"), n]));
        }
        let mut v = json!({"dt": p.msgs[i].dt.iso(), "s": m["s"], "own": !m["s"].is_null() && p.own[i], "mk": p.kinds[i],
                           "k": join_key(&p, i), "parts": parts});
        if truthy(&q["opts"]["attachments"]) {
            v["mx"] = json!(p.exts[i]);
            v["mr"] = json!(p.reasons[i]);
        }
        if with_media {
            v["mf"] = json!(p.keys[i]);
        }
        v
    }).collect();
    let mut chat = json!({"code": masked["code"], "people": masked["people"], "msgs": rows});
    // Per message and part of `chat`: the text as it was before the removal of tracking parameters took something out of
    // it (issues #64 and #67; `clear_leaks`). A transcript is one part of its lines.
    let mut before = api::with_engine(|e| Ok(std::mem::take(&mut e.last_before)))?;
    if tracking::before_off() {
        before.clear();
    }
    for (i, b) in before.iter_mut().enumerate() {
        let lines = masked["msgs"][i]["parts"].as_array().unwrap_or(&empty);
        let own = p.msgs.get(i).map_or(0, |m| m.parts.len()).min(b.len());
        // the lines of the transcripts: line k of them is part `own + k` of the masked message
        let (rest, mut k) = (b.split_off(own), 0);
        for (_, t) in spoken.get(i).into_iter().flatten() {
            let to = (k + t.lines().count()).min(rest.len());
            b.push(joined_before(&lines[(own + k).min(lines.len())..(own + to).min(lines.len())], &rest[k..to]));
            k = to;
        }
    }
    // `_L` after select_packs: the labels the writer will use
    let (labels, pack, shipped, label_count) = api::with_engine(|e| {
        Ok((e.active.p.v.get("labels").cloned().unwrap_or(Value::Null), e.active.set_key.clone(), e.active.p.clone(), e.last_label_count))
    })?;
    // the person labels of this output, as `suffix::Shapes` reads them: the leak check reads digit runs without their numbers
    // too; and the label numbers the engine gave in this round (`mask_chat_with` above): beside a label that stands for
    // digits they are no digits of the chat (`LeakRx::beside`)
    p.leak.labelled([shipped.labels.person_sep.as_str(), "-"].iter().map(|sep| cv(&format!("{}{sep}", shipped.labels.person_word))).collect(),
                    label_count);
    let o = out.as_object_mut().unwrap();
    o.insert("first_iso".into(), json!(p.first_iso));
    o.insert("last_iso".into(), json!(p.new_last_iso));
    o.insert("last5".into(), json!(p.last5));
    o.insert("n_real".into(), json!(n_real));
    o.insert("review_count".into(), masked["review_count"].clone());
    o.insert("stats".into(), masked["stats"].clone());
    o.insert("pack".into(), json!(pack));
    if n_real != p.n_new {
        // the reader's count check (message headers in the Markdown == new messages) comes before its leak check
        o.insert("state".into(), json!("mismatch"));
        o.insert("reason".into(), json!("count"));
        return Ok(out);
    }
    let mut leak = leak_count(&leak_text(&labels, &chat), &p.leak)?;
    let found = leak > 0;
    // digits that run on into a label of `digit_labels` are no hit of the count (it does not know what the label
    // replaced); the clearing step finds them with the same reading (`LeakRx::beside`)
    let marks = digit_labels(&shipped);
    // A round from which the removal of tracking parameters took something is the stricter of main's round (this
    // payload) and the round without the removal (`clear_leaks`); the first count of that round, as `found` is of this
    let mut was = None;
    if clear && before.iter().flatten().any(|b| b.is_some()) {
        let mut off = chat.clone();
        for (m, b) in off["msgs"].as_array_mut().into_iter().flatten().zip(&before) {
            text_before(m, b);
        }
        was = Some((before.as_slice(), leak_count(&leak_text(&labels, &off), &p.leak)? > 0));
    }
    if clear && (found || was.is_some() || chat["msgs"].as_array().into_iter().flatten().any(|m| has_digit_label(m, &marks))) {
        let (cleared, hidden, stricter, stepped) = clear_leaks(&shipped, &labels, &mut chat, &p.leak, found, was)?;
        if found || cleared + hidden > 0 {
            leak = leak_count(&payload_text(&labels, &chat, false), &p.leak)?;
            o.insert("cleared".into(), json!(cleared));
            o.insert("hidden".into(), json!(hidden));
        }
        leak = leak.max(stricter);
        // The round would be refused: more messages are left out until the same count is 0 (`leave_out_more`). When
        // that cannot be, the reply is the one above. A pattern that runs out of steps in this step alone ends the
        // step, not the round: nothing of it is kept and the round is refused as it was before the step (the flag of
        // the round up to here is put back, `api::guarded` reads it).
        if leak > 0 && !LEAVE_OUT_OFF.with(|x| x.get()) {
            let dead = crate::pyre::take_exhausted();
            let more = leave_out_more(&labels, &mut chat, &p.leak, stepped)?;
            let ran_out = crate::pyre::take_exhausted();
            if dead {
                crate::pyre::set_exhausted();
            }
            if let Some((more, taken)) = more.filter(|_| !ran_out) {
                leak = 0;
                o.insert("cleared".into(), json!(cleared - taken));
                o.insert("hidden".into(), json!(hidden + more));
            }
        }
    }
    o.insert("state".into(), json!(if leak > 0 { "leak" } else { "new" }));
    o.insert("leak".into(), json!(leak));
    if leak == 0 {
        o.insert("chat".into(), chat);
    } else if SHOW_REFUSED.with(|x| x.get()) {
        o.insert("refused_chat".into(), chat);
    }
    Ok(out)
}

/// `tab_round {rows, chat, today, lang, packs, boundary: {last5, last_iso, until_iso?} | select: {from, to, max}, extra?,
/// chat_no?, transcripts?, opts: {media, attachments, regex_steps}}` -> see the module text and NOTES-port.md ("Tab round"). Raw names, raw text, the review words and the name -> label map are never returned;
/// with `leak > 0` (state "leak") or a message count that differs from `n_new` (state "mismatch") neither is the
/// masked chat.
pub fn op(q: &Value) -> R {
    budgeted(q, false, true)
}

/// Step budget of ONE MATCH ATTEMPT inside a tab round: `opts.regex_steps`, default `TAB_STEP_LIMIT`. Smaller than the host default (`pyre::DEFAULT_STEP_LIMIT`) because the round runs in the
/// owner's live tab: a text that makes a pattern rescan must fail closed in seconds, not in a minute. About 20 times
/// the largest attempt of the recorded data (NOTES-port.md, "Regex step budget"). The round as a whole may take
/// `pyre::REQUEST_ATTEMPTS` times as much, whatever its length: the tab is frozen while it runs.
pub const TAB_STEP_LIMIT: u64 = 1_000_000_000;

fn budgeted(q: &Value, raw: bool, clear: bool) -> R {
    let host = crate::pyre::step_limit();
    let attempt = q["opts"]["regex_steps"].as_u64().filter(|n| *n > 0).unwrap_or(TAB_STEP_LIMIT);
    crate::pyre::set_step_limit(attempt);
    let r = api::guarded(attempt.saturating_mul(crate::pyre::REQUEST_ATTEMPTS), || round(q, raw, clear));
    crate::pyre::set_step_limit(host);
    r
}

/// Test hook (not reachable through `api::call` or the C ABI): the same round with message text left unmasked, the
/// planted leak that the leak check must catch (tests/tab_parity.rs).
pub fn round_unmasked_for_test(q: &Value) -> R {
    budgeted(q, true, false)
}

/// Test hook (as above): the masked round without the step that masks what the leak check counted, that is the check alone
/// (the recorded rounds of tests/tab_parity.rs, and the proof that a round needed the step).
pub fn round_uncleared_for_test(q: &Value) -> R {
    budgeted(q, false, false)
}
