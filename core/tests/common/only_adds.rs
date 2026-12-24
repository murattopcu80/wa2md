//! A new rule only adds masks (issue #61): ONE comparison of "rule off" against "rule on" for every rule, with one
//! generator. A rule adds its line to tests/only_adds.rs: its test hook and the shapes it acts on. The neighbours (what the
//! other rules mask) and the contexts (positions, line breaks, quotes, hidden characters, later messages) come from here,
//! so that a gap a review finds is closed for every rule at once. See NOTES-port.md, "A new rule only adds masks".
//!
//! The comparison is this file's own: it reads which characters of the INPUT are still readable in an output (`read`) and
//! uses nothing of the engine (no leak function, no `plain::subs`, no pattern of a rule). Invented names and numbers only.

use super::call;
use serde_json::{json, Value};
use std::sync::OnceLock;
use std::time::Instant;

// ---------------------------------------------------------------- what a text holds (tags)
/// A map link or a pair of coordinates
pub const MAP: u32 = 1;
/// A link with a query (`?`, the full-width `？`, `&`): where the tracking removal can act
pub const TRACK: u32 = 2;
/// A title beside a name (`Bey`, `Hanım`, `Sayın`, `Sn.`, `Mr`, `Mrs`, `Dr`)
pub const TITLE: u32 = 4;
/// A Turkish suffix glued to a name or number, or any apostrophe
pub const SUFFIX: u32 = 8;
/// A character that shows nothing, a combining mark, a no-break space or another non-ASCII sign
pub const HIDDEN: u32 = 16;
/// The digits of the text hold `07` (where a UK mobile can start)
pub const PHONE07: u32 = 32;
/// A person's name
pub const NAME: u32 = 64;
/// A number of another rule (phone, id, IBAN, card, plate) or a part of one
pub const NUMBER: u32 = 128;
/// An e-mail address, a profile link or a handle
pub const LINK: u32 = 256;
/// A typed label (`Kişi 3`, `Person 5550147`, `Chat-12`)
pub const TYPED: u32 = 512;

// ---------------------------------------------------------------- the chats
#[derive(Clone, Debug)]
pub struct Msg {
    /// index into `Case::people`
    pub who: usize,
    /// the quoted message above the text (a part of its own on both paths)
    pub quote: Option<String>,
    pub text: String,
}

impl Msg {
    /// The message as one text: the quote above the text
    pub fn input(&self) -> String {
        match &self.quote {
            Some(q) => format!("{q}\n{}", self.text),
            None => self.text.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Case {
    pub people: Vec<String>,
    pub msgs: Vec<Msg>,
    /// a shape of the rule stands in the chat (else: a control chat, whose replies must be identical)
    pub shape: bool,
    pub tags: u32,
    /// name tokens, e-mail addresses / handles and digit strings (7+) that the chat holds: what must not be readable in a
    /// round that goes out only with the rule
    pub names: Vec<String>,
    pub marks: Vec<String>,
    pub numbers: Vec<String>,
    /// how the chat was built (also the key that spreads the printed cases over different kinds)
    pub what: String,
}

/// What one path gave for a chat
#[derive(Clone, Debug, PartialEq)]
pub struct Out {
    /// "file path" (`mask_chat`) or "web round" (`tab_round`)
    pub path: &'static str,
    /// `new` (sent), `leak` / `mismatch` / `none` (refused) or `error`
    pub state: String,
    /// per message its quote and text parts, joined by line breaks; empty unless sent
    pub msgs: Vec<String>,
    /// the whole reply
    pub reply: String,
}

impl Out {
    pub fn sent(&self) -> bool {
        self.state == "new"
    }
}

/// An exclusion with a name: a known finding on main that has an issue of its own. It leaves out findings, not chats:
/// every other finding of the same chat still counts.
pub struct Except {
    pub issue: u32,
    pub why: &'static str,
    pub is: fn(&Case, &Finding) -> bool,
}

/// The exclusion of issue #63: a participant's surname in ASCII letters glued by `_` goes out readable on main in any
/// chat; the comparison sees it where a round goes out only with the rule (`sent`)
pub fn bare_surname_glued_by_underscore(case: &Case, f: &Finding) -> bool {
    f.kind == "sent" && f.path == "web round" && case.what.contains("bare surname glued by _")
}

/// The exclusion of issue #64: the tracking removal takes the ASCII head of a name in capitals that is glued to a
/// parameter value; the rest of the name stays, and the leak check of the web round does not know it (`opened`,
/// letters only)
pub fn tail_of_a_name_behind_a_removed_parameter(case: &Case, f: &Finding) -> bool {
    f.kind == "opened" && f.path == "web round" && !f.opened.is_empty() && f.opened.chars().all(|c| c.is_alphabetic())
        && case.what.contains("name upper case")
}

/// The exclusion of issue #62: in the web round, digits that the leak check cleared as one run with the rule off are
/// readable with it on, because a label or a removal of the rule ends or shortens the run (`opened`, digits only)
pub fn digits_of_a_run_in_the_web_round(_: &Case, f: &Finding) -> bool {
    f.kind == "opened" && f.path == "web round" && !f.opened.is_empty() && f.opened.chars().all(|c| c.is_ascii_digit())
}

/// What a rule gives: its shapes and where else it acts
pub struct Seeds {
    /// texts the rule acts on; `{}` is a slot that a neighbour fills
    pub shapes: Vec<String>,
    /// tags of the neighbours and contexts the rule ALSO acts on: a control chat holds none of them
    pub own: u32,
    /// how many chats are built (each runs with three pack selections, on both paths, off and on)
    pub chats: usize,
    pub seed: u64,
    pub except: Vec<Except>,
    /// `extra` of the request, given only with the rule on (for a rule that an entry switches, not a hook)
    pub extra_on: Option<Value>,
}

impl Seeds {
    pub fn new(shapes: &[&str], own: u32) -> Seeds {
        assert!(!shapes.is_empty(), "a rule gives at least one shape");
        Seeds { shapes: shapes.iter().map(|s| s.to_string()).collect(), own, chats: 900, seed: 61, except: Vec::new(), extra_on: None }
    }

    pub fn chats(mut self, n: usize) -> Seeds {
        self.chats = n;
        self
    }

    /// Leave out the findings of a known defect on main; `issue` is the issue that holds its smallest input
    pub fn except(mut self, issue: u32, why: &'static str, is: fn(&Case, &Finding) -> bool) -> Seeds {
        self.except.push(Except { issue, why, is });
        self
    }

    pub fn extra_on(mut self, extra: Value) -> Seeds {
        self.extra_on = Some(extra);
        self
    }
}

// ---------------------------------------------------------------- labels and separators, read from the packs
struct Vocab {
    /// `[telefon]`, `[no]`, ...
    marks: Vec<Vec<char>>,
    /// `Kişi `, `Person `, `Sohbet-`, `Chat-`: a number follows
    words: Vec<Vec<char>>,
    /// every character a phone pattern of a pack allows between two groups of digits
    seps: Vec<char>,
}

fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}

fn vocab() -> &'static Vocab {
    static V: OnceLock<Vocab> = OnceLock::new();
    V.get_or_init(|| {
        let data: Value = serde_json::from_str(include_str!("../../data/packs.json")).expect("packs.json");
        let (mut marks, mut words, mut seps) = (Vec::new(), Vec::new(), Vec::new());
        for (_, pack) in data["packs"].as_object().expect("packs") {
            let l = &pack["labels"];
            for (_, m) in l["masks"].as_object().expect("labels.masks") {
                marks.push(chars(m.as_str().expect("mask")));
            }
            for k in ["cleared_group", "cleared_message", "cleared_name", "cleared_number"] {
                marks.push(chars(l[k].as_str().expect(k)));
            }
            words.push(chars(&format!("{}{}", l["person_word"].as_str().expect("person_word"), l["person_sep"].as_str().expect("person_sep"))));
            // inside an address or a handle the engine writes the label without a blank: `Kişi-2`
            words.push(chars(&format!("{}-", l["person_word"].as_str().expect("person_word"))));
            words.push(chars(l["chat"].as_str().expect("chat").split("{n}").next().unwrap_or("")));
            for field in ["phone_mobile", "phone_national", "phone_rest"] {
                let rxs: Vec<String> = match &pack[field] {
                    Value::Array(a) => a.iter().filter_map(|x| x.as_str()).map(|x| x.to_string()).collect(),
                    Value::String(s) => vec![s.clone()],
                    _ => Vec::new(),
                };
                for rx in rxs {
                    for c in separators(&rx) {
                        if !seps.contains(&c) {
                            seps.push(c);
                        }
                    }
                }
            }
        }
        marks.sort();
        marks.dedup();
        words.retain(|w| !w.is_empty());
        words.sort();
        words.dedup();
        assert!(seps.contains(&' ') && seps.contains(&'-') && seps.contains(&'\u{2013}') && seps.contains(&'\u{a0}'),
                "the phone patterns of core/data/packs.json are read for their separators: none of blank, hyphen, en dash and \
                 no-break space may be missing ({seps:?}); the patterns changed their form, adapt `separators`");
        Vocab { marks, words, seps }
    })
}

/// The separators of a phone pattern: the characters of every character class that holds a blank or a hyphen and no
/// letter, digit or class escape (the classes between the groups of digits)
fn separators(rx: &str) -> Vec<char> {
    let c = chars(rx);
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '\\' {
            i += 2;
            continue;
        }
        if c[i] != '[' {
            i += 1;
            continue;
        }
        i += 1;
        let mut wide = false;
        if i < c.len() && c[i] == '^' {
            wide = true;
            i += 1;
        }
        let mut items: Vec<char> = Vec::new();
        let mut range = false;
        while i < c.len() && c[i] != ']' {
            let mut item = c[i];
            if c[i] == '\\' && i + 1 < c.len() {
                i += 1;
                item = c[i];
                if item == 'u' && i + 4 < c.len() {
                    let hex: String = c[i + 1..i + 5].iter().collect();
                    item = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32).unwrap_or('\u{fffd}');
                    i += 4;
                } else if "dwsDWSb".contains(item) {
                    wide = true;
                    range = false;
                    i += 1;
                    continue;
                } else if item == 't' {
                    item = '\t';
                } else if item == 'n' {
                    item = '\n';
                }
            } else if c[i] == '-' && !items.is_empty() && !range && i + 1 < c.len() && c[i + 1] != ']' {
                range = true;
                i += 1;
                continue;
            }
            i += 1;
            if range {
                range = false;
                let from = *items.last().unwrap() as u32;
                let to = item as u32;
                if to < from || to - from > 64 {
                    wide = true;
                } else {
                    items.extend((from + 1..=to).filter_map(char::from_u32));
                }
            } else {
                items.push(item);
            }
        }
        i += 1;
        if !wide && items.len() <= 48 && (items.contains(&' ') || items.contains(&'-'))
            && !items.iter().any(|x| x.is_alphanumeric() || x.is_control()) {
            out.extend(items);
        }
    }
    out
}

// ---------------------------------------------------------------- the comparison: what of the input is readable
/// Which characters of `input` stand readable in `out`
pub struct Read {
    pub readable: Vec<bool>,
    /// labels with a number that a digit follows directly (`Kişi 334` where the label is `Kişi 3`)
    pub glued: usize,
}

const APOSTROPHES: &str = "'\u{2019}\u{2bc}\u{2018}\u{b4}\u{2032}`";

/// A character that shows nothing or is no ASCII sign: the web round and the plain forms may drop it
fn shows_nothing(c: char) -> bool {
    !c.is_ascii() && !c.is_alphanumeric()
}

/// The labels that can start at each place of an output: (length, has a number). `suffix`: a suffix behind a label may
/// be a part of it.
fn labels_at(b: &[char], suffix: bool) -> Vec<Vec<(usize, bool)>> {
    let v = vocab();
    let mut all = vec![Vec::new(); b.len() + 1];
    for j in 0..b.len() {
        if b[j] == '[' {
            for m in &v.marks {
                if b[j..].starts_with(m) {
                    all[j].push((m.len(), false));
                }
            }
        }
        for w in &v.words {
            if b[j..].starts_with(w) {
                let digits = b[j + w.len()..].iter().take_while(|c| c.is_ascii_digit()).count();
                // the number of a label may be any start of the digits: a digit glued to a label is not its number (the
                // chats are small: a label number has one or two digits)
                for k in 1..=digits.min(2) {
                    all[j].push((w.len() + k, true));
                }
                // the web round's clearing step puts a mask where the number stood: `Kişi [no]` is one label
                for m in &v.marks {
                    if b[j + w.len()..].starts_with(m) {
                        all[j].push((w.len() + m.len(), false));
                    }
                }
            }
        }
        // a suffix behind a label is written by the engine in the form of the label (issue #38): the apostrophe and up
        // to six letters behind a label may be a part of the label
        let before: Vec<(usize, bool)> = if suffix { all[j].clone() } else { Vec::new() };
        for (len, _) in before {
            let e = j + len;
            if e < b.len() && APOSTROPHES.contains(b[e]) {
                let letters = b[e + 1..].iter().take_while(|c| c.is_alphabetic()).count();
                for t in 1..=letters.min(6) {
                    all[j].push((len + 1 + t, false));
                }
            }
        }
    }
    all
}

/// Reads `out` against the input `a`: a label stands for any stretch of the input (free); every other character of the
/// output is a character of the input in the same order (readable) or was put in (one step); a stretch of the input that
/// is neither is gone (one step for the stretch, none for characters that show nothing). Of the readings with the fewest
/// steps, the one with the fewest labels that a digit is glued to counts, and of those the one with the smallest sum of
/// `weight` over the readable characters. `suffix`: see `labels_at`.
fn reading(a: &[char], b: &[char], weight: &[i64], suffix: bool) -> Read {
    let (n, m) = (a.len(), b.len());
    let labels = labels_at(b, suffix);
    const INF: i64 = i64::MAX / 4;
    const STEP: i64 = 1 << 40;
    const GLUE: i64 = 1 << 20;
    let w = n + 1;
    let size = (m + 1) * w;
    // `plain`: not inside a stretch that is gone; `gone`: inside one
    let mut plain = vec![INF; size];
    let mut gone = vec![INF; size];
    // how `plain` got its value: 1 the same character, 2 put in, 3 the end of a stretch that is gone, 4 a label
    let mut how = vec![0u8; size];
    // `gone` got its value from `plain` (the stretch starts here), else from `gone`
    let mut starts = vec![false; size];
    let mut label = vec![(0u32, 0u32, false); size];
    plain[0] = 0;
    for j in 0..=m {
        for i in 0..n {
            let (here, next) = (j * w + i, j * w + i + 1);
            let start = plain[here] + if shows_nothing(a[i]) { 0 } else { STEP };
            let (g, from_plain) = if gone[here] <= start { (gone[here], false) } else { (start, true) };
            if g < gone[next] {
                gone[next] = g;
                starts[next] = from_plain;
            }
            if gone[next] < plain[next] {
                plain[next] = gone[next];
                how[next] = 3;
            }
        }
        if j == m {
            break;
        }
        for i in 0..=n {
            let v = plain[j * w + i];
            if v >= INF {
                continue;
            }
            let t = (j + 1) * w + i;
            if v + STEP < plain[t] {
                plain[t] = v + STEP;
                how[t] = 2;
            }
            if i < n && a[i] == b[j] && v + weight[i] < plain[t + 1] {
                plain[t + 1] = v + weight[i];
                how[t + 1] = 1;
            }
        }
        for &(len, numbered) in &labels[j] {
            let glued = numbered && j + len < m && b[j + len].is_ascii_digit();
            let (mut best, mut from) = (INF, 0);
            for i in 0..=n {
                if plain[j * w + i] < best {
                    best = plain[j * w + i];
                    from = i;
                }
                let t = (j + len) * w + i;
                let v = best + if glued { GLUE } else { 0 };
                if best < INF && v < plain[t] {
                    plain[t] = v;
                    how[t] = 4;
                    label[t] = (j as u32, from as u32, glued);
                }
            }
        }
    }
    // the way back
    let mut readable = vec![false; n];
    let mut glued = 0;
    let (mut j, mut i, mut in_gone) = (m, n, false);
    while j > 0 || i > 0 {
        let at = j * w + i;
        if in_gone {
            in_gone = !starts[at];
            i -= 1;
            continue;
        }
        match how[at] {
            1 => {
                readable[i - 1] = true;
                j -= 1;
                i -= 1;
            }
            2 => j -= 1,
            3 => in_gone = true,
            4 => {
                let (start, from, glue) = label[at];
                glued += glue as usize;
                j = start as usize;
                i = from as usize;
            }
            _ => panic!("no way back at {j}/{i}"),
        }
    }
    Read { readable, glued }
}

/// What of `input` is readable in `out`, read as generously as the output allows: of the cheapest readings the one with
/// the MOST readable letters and digits (a typed `Person 5550147` that is still there is text, not a label)
pub fn read(input: &str, out: &str) -> Read {
    let a = chars(input);
    let weight: Vec<i64> = a.iter().map(|c| -(c.is_alphanumeric() as i64)).collect();
    reading(&a, &chars(out), &weight, false)
}

/// The letters and digits of `input` that are masked in `off` and readable in `on`, and whether `on` has more labels
/// with a glued digit than `off`. `off` is read as generously as it allows (`read`); `on` is read so that as FEW
/// characters as possible are opened: what is reported is readable in every cheapest reading of `on`. Only there a
/// suffix behind a label may be a part of the label: with the rule off it is read as the text it is, so its letters count
/// as readable before.
pub fn opened(input: &str, off: &str, on: &str) -> (String, bool) {
    let a = chars(input);
    let before = read(input, off);
    let weight: Vec<i64> = a.iter().enumerate().map(|(i, c)| (c.is_alphanumeric() && !before.readable[i]) as i64).collect();
    let after = reading(&a, &chars(on), &weight, true);
    let open: String = a.iter().enumerate().filter(|(i, _)| weight[*i] == 1 && after.readable[*i]).map(|(_, c)| *c).collect();
    (open, after.glued > before.glued)
}

/// Lower case without marks, hidden characters and Turkish letters: how a name is compared "by its bare letters"
fn bare(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        for l in c.to_lowercase() {
            let l = match l {
                'ç' => 'c', 'ğ' => 'g', 'ı' => 'i', 'ö' => 'o', 'ş' => 's', 'ü' => 'u', 'â' => 'a', 'î' => 'i', 'û' => 'u',
                'é' => 'e', x => x,
            };
            if l.is_alphanumeric() || l.is_ascii() {
                o.push(l);
            }
        }
    }
    o
}

/// An output without its labels (a label number of up to two digits goes with its word; longer digits are data)
fn unlabelled(out: &str) -> String {
    let (v, b) = (vocab(), chars(out));
    let mut o = String::new();
    let mut j = 0;
    'outer: while j < b.len() {
        for m in &v.marks {
            if b[j..].starts_with(m) {
                o.push('|');        // no blank: a label ends a run of digits
                j += m.len();
                continue 'outer;
            }
        }
        for w in &v.words {
            if b[j..].starts_with(w) {
                let digits = b[j + w.len()..].iter().take_while(|c| c.is_ascii_digit()).count();
                o.push('|');
                j += w.len() + if digits <= 2 { digits } else { 0 };
                continue 'outer;
            }
        }
        o.push(b[j]);
        j += 1;
    }
    o
}

/// What of the chat's raw data is readable in an output that went out only with the rule: a name token (as written and
/// by its bare letters, also through hidden characters), an e-mail address or handle, seven digits in a row of a number
pub fn shown(case: &Case, out: &str) -> Option<String> {
    let text = unlabelled(out);
    let plain = bare(&text);
    for n in case.names.iter().filter(|n| n.chars().count() >= 3) {
        if text.contains(n.as_str()) || plain.contains(&bare(n)) {
            return Some(format!("the name {n:?}"));
        }
    }
    for m in &case.marks {
        if text.contains(m.as_str()) || plain.contains(&bare(m)) {
            return Some(format!("{m:?}"));
        }
    }
    let mut runs = vec![String::new()];
    for c in text.chars() {
        if c.is_ascii_digit() {
            runs.last_mut().unwrap().push(c);
        } else if !(" -.()/\n\t".contains(c) || (!c.is_ascii() && !c.is_alphanumeric())) {
            runs.push(String::new());
        }
    }
    for run in runs.iter().filter(|r| r.len() >= 7) {
        for d in case.numbers.iter().filter(|d| d.len() >= 7) {
            if (0..=d.len() - 7).any(|k| run.contains(&d[k..k + 7])) {
                return Some(format!("seven digits of {d:?}"));
            }
        }
    }
    None
}

pub struct Finding {
    /// `opened` (masked without the rule, readable with it), `glued` (a label number with a digit glued on), `differs`
    /// (a chat without a place of the rule is not identical), `sent` (refused without the rule, sent with raw data)
    pub kind: &'static str,
    /// "file path" or "web round"
    pub path: &'static str,
    pub pack: String,
    /// for `opened`: the letters and digits
    pub opened: String,
    pub key: String,
    pub text: String,
}

fn show(case: &Case, pack: &str, off: &Out, on: &Out, what: String) -> String {
    let msgs: Vec<String> = case.msgs.iter().enumerate().map(|(k, m)| match &m.quote {
        Some(q) => format!("    {}. {}: quote {q:?} text {:?}", k + 1, case.people[m.who], m.text),
        None => format!("    {}. {}: {:?}", k + 1, case.people[m.who], m.text),
    }).collect();
    let side = |o: &Out| if o.sent() { format!("{:?}", o.msgs) } else { format!("refused ({})", o.state) };
    format!("[packs {pack}, {}] {what}\n  chat ({}):\n{}\n  rule off: {}\n  rule on:  {}", on.path, case.what, msgs.join("\n"), side(off), side(on))
}

/// One chat on one path, rule off against rule on
pub fn judge(case: &Case, pack: &str, off: &Out, on: &Out) -> Vec<Finding> {
    let mut found = Vec::new();
    let mut add = |kind: &'static str, open: &str, what: String| {
        found.push(Finding { kind, path: on.path, pack: pack.to_string(), opened: open.to_string(),
                             key: format!("{kind} {} {}", on.path, case.what), text: show(case, pack, off, on, what) });
    };
    if !case.shape && off.reply != on.reply {
        add("differs", "", "no shape of the rule stands in this chat, but the replies differ".to_string());
    }
    if !on.sent() {
        return found;       // nothing goes out
    }
    if !off.sent() {
        if let Some(what) = shown(case, &on.msgs.join("\n")) {
            add("sent", "", format!("refused without the rule ({}), sent with it, and {what} is readable", off.state));
        }
        return found;
    }
    if off.msgs.len() != case.msgs.len() || on.msgs.len() != case.msgs.len() {
        return found;       // counted by `check` (`unaligned`)
    }
    for (k, m) in case.msgs.iter().enumerate() {
        if off.msgs[k] == on.msgs[k] {
            continue;
        }
        let (open, glue) = opened(&m.input(), &off.msgs[k], &on.msgs[k]);
        let later = if k > 0 { " (a later message)" } else { "" };
        if !open.is_empty() {
            add("opened", &open, format!("message {}{later}: masked with the rule off, readable with it on: {open:?}", k + 1));
        }
        if glue {
            add("glued", "", format!("message {}{later}: a digit is glued to the number of a label", k + 1));
        }
    }
    found
}

// ---------------------------------------------------------------- the engine, on a thread of its own per side
static PACKS: [&[&str]; 3] = [&["tr"], &["en"], &["tr", "en"]];

fn texts_of(parts: &Value) -> String {
    parts.as_array().map(|a| a.iter().filter(|p| p[0] == "text" || p[0] == "quote").filter_map(|p| p[1].as_str()).collect::<Vec<_>>().join("\n"))
        .unwrap_or_default()
}

fn file_path(c: &Case, extra: &Value) -> Out {
    let msgs: Vec<Value> = c.msgs.iter().map(|m| {
        let mut parts = Vec::new();
        if let Some(q) = &m.quote {
            parts.push(json!(["quote", q]));
        }
        parts.push(json!(["text", m.text]));
        json!({"s": c.people[m.who], "p": parts})
    }).collect();
    let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "code": null, "extra": extra,
                        "group": true, "no_media": true}));
    let sent = r["error"].is_null();
    let out = if sent { r["msgs"].as_array().map(|a| a.iter().map(|m| texts_of(&m["parts"])).collect()).unwrap_or_default() } else { Vec::new() };
    let state = if sent { "new" } else { "error" };
    Out { path: "file path", state: state.to_string(), msgs: out, reply: r.to_string() }
}

fn web_round(c: &Case, lang: &str, packs: &[&str], extra: &Value) -> Out {
    let rows: Vec<Value> = c.msgs.iter().enumerate().map(|(i, m)| {
        let who = &c.people[m.who];
        json!({"id": format!("3EB0{i:012}"), "system": null, "out": false, "stamp": format!("[10:{i:02}, 20.12.2026] {who}: "),
               "meta": format!("10:{i:02}"), "author": who, "text": m.text, "quote": m.quote, "deleted": false, "forwarded": false,
               "media": [], "divider": null})
    }).collect();
    let r = call(json!({"op": "tab_round", "rows": rows, "chat": "Deneme Grubu", "today": "2026-12-21", "lang": lang,
                        "packs": packs, "opts": {}, "select": {}, "extra": extra}));
    let state = if r["error"].is_null() { r["state"].as_str().unwrap_or("error").to_string() } else { "error".to_string() };
    let out = if state == "new" { r["chat"]["msgs"].as_array().map(|a| a.iter().map(|m| texts_of(&m["parts"])).collect()).unwrap_or_default() } else { Vec::new() };
    Out { path: "web round", state, msgs: out, reply: r.to_string() }
}

/// Every chat on both paths with the rule off or on. The engine and its test hooks live per thread, so the two sides
/// cannot reach each other.
fn side<H: Fn(bool)>(packs: &[&str], cases: &[Case], hook: H, off: bool, extra_on: &Option<Value>) -> Vec<[Out; 2]> {
    hook(off);
    let lang = packs[0];
    let conf = call(json!({"op": "config", "lang": lang, "packs": packs, "pinned": null, "missing": []}));
    assert!(conf["error"].is_null(), "{conf}");
    let extra = if off { Value::Null } else { extra_on.clone().unwrap_or(Value::Null) };
    let out = cases.iter().map(|c| [file_path(c, &extra), web_round(c, lang, packs, &extra)]).collect();
    hook(false);
    out
}

pub struct Report {
    pub name: String,
    pub chats: usize,
    /// chats x pack selections x paths
    pub compared: usize,
    /// of them: the two sides differ
    pub changed: usize,
    /// control chats (no shape of the rule): compared for identical replies
    pub controls: usize,
    /// web rounds refused without the rule and sent with it (checked for raw data)
    pub sent_after_refusal: usize,
    /// web rounds sent without the rule and refused with it (nothing goes out: a cost, no leak)
    pub refused_with: usize,
    /// rounds whose message count is not the chat's (not compared message by message)
    pub unaligned: usize,
    pub excluded: Vec<String>,
    /// one finding of each exclusion, so that the log shows what is left out
    pub left_out: Vec<String>,
    pub findings: Vec<Finding>,
    pub secs: f64,
}

impl Report {
    pub fn kinds(&self) -> Vec<&'static str> {
        let mut k: Vec<&'static str> = self.findings.iter().map(|f| f.kind).collect();
        k.sort();
        k.dedup();
        k
    }

    pub fn summary(&self) -> String {
        format!("only_adds {}: {} chats, {} comparisons (3 pack selections, file path and web round), {} changed by the rule, \
                 {} control chats, {} rounds sent only with the rule, {} refused only with it, {} not aligned, excluded {:?}, \
                 {} findings, {:.1} s", self.name, self.chats, self.compared, self.changed, self.controls,
                self.sent_after_refusal, self.refused_with, self.unaligned, self.excluded, self.findings.len(), self.secs)
    }

    /// How many findings of each kind on each path with each pack selection
    pub fn counts(&self) -> String {
        let mut groups: Vec<(String, usize)> = Vec::new();
        for f in &self.findings {
            let g = format!("{} / {} / {}", f.kind, f.path, f.pack);
            if let Some(k) = groups.iter().position(|x| x.0 == g) {
                groups[k].1 += 1;
            } else {
                groups.push((g, 1));
            }
        }
        groups.sort();
        groups.iter().map(|(g, n)| format!("{n} x {g}")).collect::<Vec<_>>().join(", ")
    }

    /// At most ten cases: one of each kind on each path first, then chats built in different ways
    pub fn text(&self) -> String {
        let mut order: Vec<&Finding> = Vec::new();
        for by in 0..3 {
            let mut seen: Vec<String> = Vec::new();
            for f in &self.findings {
                let key = match by {
                    0 => format!("{} {}", f.kind, f.path),
                    1 => f.key.clone(),
                    _ => String::new(),
                };
                if (by == 2 || !seen.contains(&key)) && !order.iter().any(|o| std::ptr::eq(*o, f)) {
                    seen.push(key);
                    order.push(f);
                }
            }
        }
        let shown: Vec<&str> = order.iter().take(10).map(|f| f.text.as_str()).collect();
        format!("{}\n{} findings: {}; the first {}:\n{}", self.summary(), self.findings.len(), self.counts(), shown.len(),
                shown.join("\n"))
    }

    /// Ok when the rule only adds masks on the generated chats and the comparison was a comparison at all
    pub fn verdict(&self) -> Result<(), String> {
        if self.changed == 0 {
            return Err(format!("{}\nno output differs between rule off and rule on: the hook does not switch the rule, or no \
                                shape of the seeds reaches it", self.summary()));
        }
        if self.unaligned * 10 > self.compared {
            return Err(format!("{}\ntoo many rounds whose messages could not be put beside the chat's", self.summary()));
        }
        if !self.findings.is_empty() {
            return Err(self.text());
        }
        Ok(())
    }
}

/// The comparison for one rule. `hook(true)` switches the rule off (the `*_off_for_test` function of the rule).
/// `tamper` (the harness's own tests only) changes an output of the "on" side before it is compared.
pub fn check<H>(name: &str, hook: H, seeds: &Seeds, tamper: Option<fn(&Case, &mut Out)>) -> Report
where H: Fn(bool) + Copy + Send + 'static {
    let start = Instant::now();
    let all = cases(seeds);
    let mut threads = Vec::new();
    for packs in PACKS.iter() {
        let packs: &'static [&'static str] = packs;
        for off in [true, false] {
            let (mine, extra) = (all.clone(), seeds.extra_on.clone());
            threads.push(std::thread::spawn(move || side(packs, &mine, hook, off, &extra)));
        }
    }
    let results: Vec<Vec<[Out; 2]>> = threads.into_iter().map(|t| t.join().expect("masking thread")).collect();
    let mut r = Report { name: name.to_string(), chats: all.len(), compared: 0, changed: 0, controls: 0, sent_after_refusal: 0,
                         refused_with: 0, unaligned: 0, excluded: Vec::new(), left_out: Vec::new(), findings: Vec::new(),
                         secs: 0.0 };
    let mut left_out = vec![0usize; seeds.except.len()];
    for (ci, case) in all.iter().enumerate() {
        r.controls += !case.shape as usize;
        for (p, packs) in PACKS.iter().enumerate() {
            for path in 0..2 {
                let off = &results[2 * p][ci][path];
                let mut on = results[2 * p + 1][ci][path].clone();
                if let Some(t) = tamper {
                    t(case, &mut on);
                }
                r.compared += 1;
                r.changed += (*off != on) as usize;
                r.sent_after_refusal += (!off.sent() && on.sent()) as usize;
                r.refused_with += (off.sent() && !on.sent()) as usize;
                r.unaligned += (on.sent() && off.sent() && (off.msgs.len() != case.msgs.len() || on.msgs.len() != case.msgs.len())) as usize;
                for f in judge(case, &packs.join("+"), off, &on) {
                    match seeds.except.iter().position(|e| (e.is)(case, &f)) {
                        Some(e) => {
                            left_out[e] += 1;
                            r.left_out.push(format!("left out for #{}: {}", seeds.except[e].issue, f.text));
                        }
                        None => r.findings.push(f),
                    }
                }
            }
        }
    }
    r.excluded = seeds.except.iter().zip(&left_out).map(|(e, n)| format!("#{}: {n} findings ({})", e.issue, e.why)).collect();
    r.secs = start.elapsed().as_secs_f64();
    r
}

/// For reducing a finding: the given messages (quote, text) as one chat with the rule off and on, on both paths and with
/// every pack selection, printed. Returns what was printed.
pub fn show_both<H>(name: &str, hook: H, msgs: &[(Option<&str>, &str)]) -> String
where H: Fn(bool) + Copy + Send + 'static {
    let case = Case { people: vec!["Naime Xandor".to_string()], shape: true, tags: 0, names: Vec::new(), marks: Vec::new(),
                      numbers: Vec::new(), what: "given".to_string(),
                      msgs: msgs.iter().map(|(q, t)| Msg { who: 0, quote: q.map(|x| x.to_string()), text: t.to_string() }).collect() };
    let mut lines = vec![format!("show_both {name}: {msgs:?}")];
    for packs in PACKS.iter() {
        let packs: &'static [&'static str] = packs;
        let sides: Vec<Vec<[Out; 2]>> = [true, false].into_iter().map(|off| {
            let mine = vec![case.clone()];
            std::thread::spawn(move || side(packs, &mine, hook, off, &None)).join().expect("masking thread")
        }).collect();
        for path in 0..2 {
            let (off, on) = (&sides[0][0][path], &sides[1][0][path]);
            let found: Vec<String> = judge(&case, &packs.join("+"), off, on).iter().map(|f| format!("{} {:?}", f.kind, f.opened)).collect();
            lines.push(format!("  [{} / {}] off {} {:?} | on {} {:?} | {:?}", packs.join("+"), off.path, off.state, off.msgs, on.state,
                               on.msgs, found));
        }
    }
    let text = lines.join("\n");
    println!("{text}");
    text
}

/// THE line of a rule: with the rule on, nothing is readable that is masked with it off, in any message of a generated
/// chat, on the file path and in the web round, with the packs tr, en and tr+en.
pub fn only_adds<H>(name: &str, off: H, seeds: Seeds)
where H: Fn(bool) + Copy + Send + 'static {
    let r = check(name, off, &seeds, None);
    println!("{}", r.summary());
    for l in &r.left_out {
        println!("{l}");
    }
    if let Err(e) = r.verdict() {
        panic!("{e}");
    }
    assert!(r.left_out.is_empty(), "FILTER CHECK {}: {:?}", r.name, r.excluded);
}

/// The rows of the issues: one message of a stranger, with the other participant given
pub fn row<H>(issue: u32, hook: H, other: &str, says: &str, text: &str)
where H: Fn(bool) + Copy + Send + 'static {
    let case = Case { people: vec!["Naime Xandor".to_string(), other.to_string()], shape: true, tags: 0, names: Vec::new(),
                      marks: Vec::new(), numbers: Vec::new(), what: "row".to_string(),
                      msgs: vec![Msg { who: 1, quote: None, text: says.to_string() }, Msg { who: 0, quote: None, text: text.to_string() }] };
    for packs in PACKS.iter() {
        let packs: &'static [&'static str] = packs;
        let s: Vec<Vec<[Out; 2]>> = [true, false].into_iter().map(|off| {
            let mine = vec![case.clone()];
            std::thread::spawn(move || side(packs, &mine, hook, off, &None)).join().expect("masking thread")
        }).collect();
        let (off, on) = (&s[0][0][1], &s[1][0][1]);
        let found: Vec<String> = judge(&case, "", off, on).iter().map(|f| format!("{} {:?}", f.kind, f.opened)).collect();
        println!("ROW #{issue} [{}] {text:?} | off {} {:?} | on {} {:?} | {found:?}", packs.join("+"), off.state, off.msgs.last(),
                 on.state, on.msgs.last());
    }
}

// ---------------------------------------------------------------- the generator
pub struct Dice(pub u64);

impl Dice {
    pub fn roll(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n
    }
}

#[derive(Clone, Debug)]
struct Piece {
    text: String,
    kind: &'static str,
    tags: u32,
    person: Option<usize>,
    marks: Vec<String>,
}

fn piece(text: &str, kind: &'static str, tags: u32) -> Piece {
    Piece { text: text.to_string(), kind, tags, person: None, marks: Vec::new() }
}

/// (given name, surname): invented; a name with Turkish letters, a dictionary name, a word-name, a listed name that is
/// given name and surname, and a long one
const PEOPLE: &[(&str, &str)] = &[
    ("Zorvan", "Quell"), ("Tavro", "Kaplo"), ("Brin", "Tamsel"), ("Şölen", "Demiroğlu"), ("Ayşe", "Yılmaz"), ("Deniz", "Çelik"),
    ("Kelly", "Harrison"), ("Selin", "Velmor"), ("John", "Kowalczyk"), ("Zelvo Rasim", "Karakoç"),
];

fn lower(s: &str) -> String {
    s.chars().map(|c| match c { 'I' => "ı".to_string(), 'İ' => "i".to_string(), x => x.to_lowercase().collect() }).collect()
}

fn upper(s: &str) -> String {
    s.chars().map(|c| match c { 'i' => "İ".to_string(), 'ı' => "I".to_string(), x => x.to_uppercase().collect() }).collect()
}

/// Letter and mark apart; a name without such a letter gets an accent after its second letter
fn decomposed(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            'ö' => o.push_str("o\u{308}"), 'ü' => o.push_str("u\u{308}"), 'ş' => o.push_str("s\u{327}"), 'ç' => o.push_str("c\u{327}"),
            'ğ' => o.push_str("g\u{306}"), 'Ö' => o.push_str("O\u{308}"), 'Ü' => o.push_str("U\u{308}"), 'Ş' => o.push_str("S\u{327}"),
            'Ç' => o.push_str("C\u{327}"), 'Ğ' => o.push_str("G\u{306}"), 'İ' => o.push_str("I\u{307}"), x => o.push(x),
        }
    }
    if o == s {
        let c = chars(s);
        let cut = c.len().min(2);
        o = c[..cut].iter().collect::<String>() + "\u{301}" + &c[cut..].iter().collect::<String>();
    }
    o
}

/// Every form in which person `p` stands in a text
fn name_forms(p: usize) -> Vec<Piece> {
    let (g, s) = PEOPLE[p];
    let full = format!("{g} {s}");
    let handle = bare(&format!("{g}.{s}")).replace(' ', "");
    let mut all = Vec::new();
    let mut add = |text: String, kind: &'static str, tags: u32| {
        all.push(Piece { text, kind, tags: tags | NAME, person: Some(p), marks: Vec::new() });
    };
    add(full.clone(), "name", 0);
    add(format!("{s} {g}"), "name surname first", 0);
    add(s.to_string(), "surname", 0);
    add(g.to_string(), "given name", 0);
    add(lower(&full), "name lower case", 0);
    add(upper(&full), "name upper case", 0);
    add(format!("{g} {}", lower(s)), "name with lower-case surname", 0);
    add(decomposed(&full), "name with letter and mark apart", HIDDEN);
    add(decomposed(s), "surname with letter and mark apart", HIDDEN);
    for (t, kind) in [("{s} Bey", "title Bey"), ("{g} Hanım", "title Hanım"), ("Sayın {s}", "title Sayın"), ("Sn. {s}", "title Sn."),
                      ("Mr {s}", "title Mr"), ("Mrs {s}", "title Mrs"), ("Mrs. {s}", "title Mrs."), ("Dr {s}", "title Dr"),
                      ("Sayın {s} {g}", "title Sayın, surname first"), ("{g} {s} müdür", "title müdür")] {
        add(t.replace("{s}", s).replace("{g}", g), kind, TITLE);
    }
    add(format!("{g}'nin"), "name with suffix", SUFFIX);
    add(format!("{s}'e"), "surname with suffix", SUFFIX);
    add(format!("{}nin", lower(s)), "lower-case surname with glued suffix", SUFFIX);
    add(format!("{s}a"), "surname with glued suffix", SUFFIX);
    add(format!("{}'IN", upper(s)), "upper-case surname with suffix", SUFFIX);
    add(format!("İrtibat: {full} 0532 111 22 33"), "contact line", NUMBER);
    add(format!("Contact: {full} 07700 900123"), "contact line", NUMBER);
    add(format!("tamam görüşürüz\n{full}"), "signature", 0);
    add(format!("TC kimlik no: {g} {} 100 000", upper(s)), "long name between keyword and number", NUMBER);
    add(format!("vergi no {full} 123 45"), "long name between keyword and number", NUMBER);
    add(format!("IBAN: TR33 0006 1005 1978 6457 8413 26 {full}"), "name after an IBAN", NUMBER);
    add(format!("{} 12345678 0532 000 00 00", full), "name before two numbers", NUMBER);
    add(format!("{g} {}_velmor", lower(s)), "surname glued by _", 0);
    add(format!("{g} {}34", lower(s)), "surname glued to digits", 0);
    add(format!("{}_a burada", bare(s)), "bare surname glued by _", 0);
    all.push(Piece { text: format!("@{handle}"), kind: "handle", tags: LINK | NAME, person: Some(p), marks: vec![handle.clone()] });
    all.push(Piece { text: format!("https://instagram.com/{handle}"), kind: "profile link", tags: LINK | NAME, person: Some(p), marks: vec![handle.clone()] });
    all.push(Piece { text: format!("{handle}@example.com"), kind: "e-mail", tags: LINK | NAME, person: Some(p), marks: vec![format!("{handle}@example.com")] });
    all
}

/// The groups of digits of the phone shapes of the packs (tr: mobile, +90, 0090, land line, without the 0, area code in
/// brackets; en: UK mobile in its groupings, UK land lines, +44, US). Each is written with EVERY separator of the packs.
const PHONES: &[&[&str]] = &[
    &["0532", "111", "22", "33"], &["+90", "532", "111", "22", "33"], &["0090", "532", "111", "22", "33"],
    &["0212", "345", "67", "89"], &["532", "111", "22", "33"], &["(0532)", "111", "22", "33"], &["07700", "900123"],
    &["07700", "900", "123"], &["0770", "090", "0123"], &["(07700)", "900123"], &["020", "7946", "0123"],
    &["0161", "496", "0123"], &["+44", "7700", "900123"], &["202", "555", "0147"], &["(202)", "555", "0147"],
    &["+1", "202", "555", "0147"],
];

const NUMBERS: &[&str] = &[
    "10000000078", "100 000 000 78", "TR33 0006 1005 1978 6457 8413 26", "GB82 WEST 1234 5698 7654 32", "4111 1111 1111 1111",
    "7340 1234 5678 9012", "4111-1111-1111-1111", "34 ABC 123", "06AB1234", "123 45", "12345678", "100 000", "5550147",
    "saat 18:30", "25.000 TL", "120\n150\n180", "536-22-8145", "wa.me/905321112233", "0532 11", "11 22 33", "3",
];

const LINKS: &[(&str, u32)] = &[
    ("65.4321@example.com", LINK), ("https://instagram.com/kart.4111.velmor", LINK),
    ("https://www.example.com/a?igsh=abc12&x=1", TRACK), ("https://www.example.com/a\u{ff1f}fbclid=abc12", TRACK),
    ("https://example.com/r?u=https://example.org/p?utm_source=x&igsh=abc12", TRACK), ("https://youtu.be/x?si=abc12", TRACK),
    ("https://example.com/s?a=12&igsh=abc12,0532 000 00 00", TRACK | NUMBER), ("https://maps.app.goo.gl/AbCdEf123", MAP),
    ("https://maps.google.com/?q=41.0123,28.9765", MAP), ("41.0123, 28.9765", MAP), ("41.0123 28.9765", MAP),
    ("geo:41.0123,28.9765", MAP), ("www.ornekfirma-nakliyat.com.tr", LINK), ("https://www.example.com/urun/123", LINK),
];

const TYPED_LABELS: &[&str] = &["Kişi 3", "Person 5550147", "Kişi 234", "Chat-12", "Sohbet-5550147", "Person 3", "Kişi 5550147"];

/// Everything that can stand beside a shape
fn neighbours() -> Vec<Piece> {
    let mut all = Vec::new();
    let mut seps: Vec<String> = vocab().seps.iter().map(|c| c.to_string()).collect();
    seps.push(String::new());
    for groups in PHONES {
        for sep in &seps {
            all.push(piece(&groups.join(sep), "phone", NUMBER));
        }
    }
    all.extend(NUMBERS.iter().map(|n| piece(n, "number", NUMBER)));
    all.extend(LINKS.iter().map(|(l, t)| piece(l, "link", *t)));
    all.extend(TYPED_LABELS.iter().map(|l| piece(l, "typed label", TYPED)));
    for p in 0..PEOPLE.len() {
        all.extend(name_forms(p));
    }
    all
}

/// Where the shape `{S}` and the neighbour `{N}` stand; `Q:a|b` is a quote above the text
const PLACES: &[&str] = &[
    "{S} {N}", "{N} {S}", "({S}) {N}", "{N} ({S})", "[{S}] {N}", "{S}_{N}", "{N}_{S}", "{S}5{N}", "{N}5{S}", "{S}.{N}", "{N}.{S}",
    "{S}&{N}", "{N}&{S}", "{S}-{N}", "{N}-{S}", "{S}{N}", "{N}{S}", "{S}\n{N}", "{N}\n{S}", "{N}\n{S}\n{N}", "{N}, {S}, {N}",
    "Q:{S}|{N}", "Q:{N}|{S}", "Q:{N} {S}|{N}", "bak {N} ve {S} tamam", "{S}: {N}", "{N}: {S}",
];

const HIDDEN_CHARS: &[char] = &['\u{200b}', '\u{200c}', '\u{200e}', '\u{ad}', '\u{a0}', '\u{301}'];

/// A later message with a name in it
const FRAMES: &[&str] = &["{} yarın gelecek", "{} is here", "{} aradı", "tell {} called", "{}", "i saw {} yesterday", "{} nerede",
                          "ask {} about it"];

fn digits(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_digit()).collect()
}

/// A text over `lines` lines: a blank at a cut becomes the line break
fn over_lines(text: &str, lines: usize) -> String {
    let c = chars(text);
    let cuts: Vec<usize> = (1..lines).map(|k| k * c.len() / lines).filter(|k| *k > 0 && *k < c.len()).collect();
    let mut o = String::new();
    for (i, x) in c.iter().enumerate() {
        if cuts.contains(&i) {
            o.push('\n');
            if *x == ' ' {
                continue;
            }
        }
        o.push(*x);
    }
    o
}

fn hide(text: &str, h: char, dice: &mut Dice) -> String {
    let mut c = chars(text);
    if c.len() < 2 {
        c.push(h);
    } else {
        let at = 1 + dice.roll(c.len() - 1);
        c.insert(at, h);
    }
    c.into_iter().collect()
}

/// The tags a text shows by itself
fn tags_of(text: &str) -> u32 {
    let mut t = 0;
    if text.chars().any(|c| !c.is_ascii() && !c.is_alphanumeric()) {
        t |= HIDDEN;
    }
    if text.chars().any(|c| "'\u{2019}\u{2bc}\u{2018}\u{b4}\u{2032}`".contains(c)) {
        t |= SUFFIX;
    }
    if text.chars().any(|c| "?&=\u{ff1f}".contains(c)) {
        t |= TRACK;
    }
    if digits(text).contains("07") {
        t |= PHONE07;
    }
    t
}

fn build(dice: &mut Dice, all: &[Piece], n: &Piece, shape: Option<&str>) -> Case {
    let other = &all[dice.roll(all.len())];
    let mut used: Vec<&Piece> = vec![n];
    let mut s_text = match shape {
        Some(s) if !s.contains("{}") => s.to_string(),
        Some(s) => {
            used.push(other);
            s.replace("{}", &other.text)
        }
        None => {
            used.push(other);
            other.text.clone()
        }
    };
    let mut what = vec![n.kind.to_string()];
    if used.len() > 1 {
        what.push(format!("with {}", other.kind));
    }
    let mut n_text = n.text.clone();
    if n.tags & NUMBER != 0 && !n_text.contains('\n') && dice.roll(4) == 0 {
        let lines = 2 + dice.roll(2);
        n_text = over_lines(&n_text, lines);
        what.push(format!("over {lines} lines"));
    }
    let hidden = if dice.roll(3) == 0 { Some((HIDDEN_CHARS[dice.roll(HIDDEN_CHARS.len())], dice.roll(3))) } else { None };
    match hidden {
        Some((h, 0)) => n_text = hide(&n_text, h, dice),
        Some((h, 1)) => s_text = hide(&s_text, h, dice),
        _ => {}
    }
    let place = PLACES[dice.roll(PLACES.len())];
    what.push(format!("place {:?}", place));
    let fill = |t: &str| t.replace("{S}", &s_text).replace("{N}", &n_text);
    let (quote, mut text) = match place.strip_prefix("Q:").and_then(|r| r.split_once('|')) {
        Some((q, t)) => (Some(fill(q)), fill(t)),
        None => (None, fill(place)),
    };
    if let Some((h, at)) = hidden {
        what.push(format!("hidden U+{:04X} {}", h as u32, ["in the neighbour", "in the shape", "at a line break"][at]));
        if at == 2 {
            text = if !text.contains('\n') {
                hide(&text, h, dice)
            } else if dice.roll(2) == 0 {
                text.replacen('\n', &format!("{h}\n"), 1)
            } else {
                text.replacen('\n', &format!("\n{h}"), 1)
            };
        }
    }
    let mut msgs = vec![Msg { who: 0, quote, text }];
    // later messages: the same person and the same number in other forms (what the engine learned must still hold)
    let person = n.person.or(other.person).unwrap_or_else(|| dice.roll(PEOPLE.len()));
    let forms = name_forms(person);
    let later = dice.roll(3);
    let mut tags = 0;
    let mut names: Vec<String> = Vec::new();
    let mut marks: Vec<String> = Vec::new();
    if later >= 1 {
        let f = &forms[dice.roll(forms.len())];
        tags |= f.tags;
        marks.extend(f.marks.iter().cloned());
        names.extend(PEOPLE[person].0.split(' ').chain(PEOPLE[person].1.split(' ')).map(|x| x.to_string()));
        msgs.push(Msg { who: 0, quote: None, text: FRAMES[dice.roll(FRAMES.len())].replace("{}", &f.text) });
        what.push(format!("then {}", f.kind));
    }
    if later >= 2 {
        let d = digits(&n.text);
        let text = if d.len() >= 7 {
            match dice.roll(3) {
                0 => d.clone(),
                1 => chars(&d).chunks(3).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join(" "),
                _ => over_lines(&d, 2),
            }
        } else {
            tags |= SUFFIX;
            names.extend(PEOPLE[person].1.split(' ').map(|x| x.to_string()));
            format!("{}nin aracı geldi", lower(PEOPLE[person].1))
        };
        msgs.push(Msg { who: 0, quote: None, text });
        what.push("then the number or the surname again".to_string());
    }
    if msgs.len() > 1 && dice.roll(2) == 0 {
        msgs.reverse();
        what.push("the other forms first".to_string());
    }
    // the person as a participant, or a stranger
    let mut people = vec!["Naime Xandor".to_string()];
    if dice.roll(2) == 0 {
        people.push(format!("{} {}", PEOPLE[person].0, PEOPLE[person].1));
        what.push("the person is a participant".to_string());
    } else {
        people.push("Orhan Plimm".to_string());
    }
    if dice.roll(2) == 0 {
        msgs.insert(0, Msg { who: 1, quote: None, text: "selam".to_string() });
    } else {
        msgs.push(Msg { who: 1, quote: None, text: "tamam".to_string() });
    }
    let mut numbers = Vec::new();
    for p in &used {
        tags |= p.tags;
        marks.extend(p.marks.iter().cloned());
        if let Some(i) = p.person {
            names.extend(PEOPLE[i].0.split(' ').chain(PEOPLE[i].1.split(' ')).map(|x| x.to_string()));
        }
        numbers.push(digits(&p.text));
    }
    for m in &msgs {
        tags |= tags_of(&m.input());
    }
    names.sort();
    names.dedup();
    marks.sort();
    marks.dedup();
    numbers.retain(|d| d.len() >= 7);
    Case { people, msgs, shape: shape.is_some(), tags, names, marks, numbers, what: what.join(", ") }
}

/// The chats of a rule: every neighbour in turn beside a shape of the rule, and every fifth chat without a shape (a
/// control chat: nothing of it holds a tag of `own`). The same seeds give the same chats.
pub fn cases(seeds: &Seeds) -> Vec<Case> {
    let all = neighbours();
    let mut dice = Dice(seeds.seed);
    let mut out = Vec::new();
    let mut turn = 0;
    for i in 0..seeds.chats {
        if i % 5 == 4 {
            for _ in 0..60 {
                let n = &all[dice.roll(all.len())];
                let c = build(&mut dice, &all, n, None);
                if c.tags & seeds.own == 0 {
                    out.push(c);
                    break;
                }
            }
            continue;
        }
        let shape = seeds.shapes[dice.roll(seeds.shapes.len())].clone();
        let n = &all[turn % all.len()];
        turn += 1;
        out.push(build(&mut dice, &all, n, Some(shape.as_str())));
    }
    out
}

/// How many neighbours the generator has (a rule that wants every one beside its shapes asks for 5/4 of it)
pub fn neighbour_count() -> usize {
    neighbours().len()
}
