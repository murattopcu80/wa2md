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
/// The text of one message goes into the web round as the transcript of a voice message (`transcript_at`)
pub const TRANSCRIPT: u32 = 1024;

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
/// every other finding of the same chat still counts. A filter matches the SHAPE of its issue and nothing else, and the
/// SET of findings it leaves out is asserted per call, finding by finding (`EXCLUDED_<issue>` in the block of the issue,
/// `asserted`, `set_error`): one finding gained and one lost do not cancel.
pub struct Except {
    pub issue: u32,
    pub why: &'static str,
    pub is: fn(&Case, &Finding) -> bool,
}

/// What the leak check of the web round reads as one run of digits: digits (also those outside ASCII, `０`) and what may
/// stand between them
fn in_run(c: char) -> bool {
    c.is_numeric() || " -.()/+\n\t".contains(c) || (!c.is_ascii() && !c.is_alphanumeric())
}

/// The raw run of digits around place `i` of a text: from its first to behind its last digit
fn run_of(a: &[char], i: usize) -> (usize, usize) {
    let (mut lo, mut hi) = (i, i + 1);
    while lo > 0 && in_run(a[lo - 1]) {
        lo -= 1;
    }
    while hi < a.len() && in_run(a[hi]) {
        hi += 1;
    }
    while lo < i && !a[lo].is_numeric() {
        lo += 1;
    }
    while hi > i + 1 && !a[hi - 1].is_numeric() {
        hi -= 1;
    }
    (lo, hi)
}

/// The finding is of kind `opened` in the web round and every opened character passes `each`
fn opened_in_the_web_round(f: &Finding, each: impl Fn(usize) -> bool) -> bool {
    f.kind == "opened" && f.path == "web round" && !f.at.is_empty() && f.at.iter().all(|&i| each(i))
}

/// Character `k` of the message is not there with the rule on: not readable and under no label
fn absent(f: &Finding, k: usize) -> bool {
    !f.on_readable[k] && f.on_label[k].is_none()
}

/// Character `k` of the message was TAKEN OUT by the rule: there with the rule off (readable or under a label), not
/// there with it on (`absent`)
fn taken(f: &Finding, k: usize) -> bool {
    absent(f, k) && (f.off_readable[k] || f.off_label[k].is_some())
}

/// Character `k` of the message stands in the value of a query parameter that the rule took out with everything from its
/// sign: before `k` nothing but characters of a value (ASCII letters, digits, `_-.%`; a hidden character or mark does
/// not end it), then `=`, a name (ASCII letters, digits, `_`), then `?`, `&` or the full-width `？`; and every character
/// from that sign to `k` is taken out (`taken`; a hidden character or mark only has to be absent). Returns the place of
/// the sign.
fn in_a_removed_value(f: &Finding, k: usize) -> Option<usize> {
    let a = &f.input;
    let value = |c: char| c.is_ascii_alphanumeric() || "_-.%".contains(c) || is_hidden(c) || is_mark(c);
    let mut q = k;
    while q > 0 && value(a[q - 1]) {
        q -= 1;
    }
    if q == 0 || a[q - 1] != '=' {
        return None;
    }
    let eq = q - 1;
    let mut p = eq;
    while p > 0 && (a[p - 1].is_ascii_alphanumeric() || a[p - 1] == '_') {
        p -= 1;
    }
    if p == eq || p == 0 || !"?&\u{ff1f}".contains(a[p - 1]) {
        return None;
    }
    let all_out = (p - 1..=k).all(|x| taken(f, x) || ((is_hidden(a[x]) || is_mark(a[x])) && absent(f, x)));
    if all_out { Some(p - 1) } else { None }
}

// ==================== issue #63: ONE block (its filter and its asserted findings) ====================
/// The findings that the filter of #63 leaves out, per call (`Finding::mark` of each; `set_error` compares). An empty
/// list: the issue is open, but the chats of the generator do not hit it now (the first hit fails as NEW: look at it).
pub const EXCLUDED_63: &[(&str, &[&str])] = &[("plain forms (#37)", &[])];

/// The parts of the participants' names that have a letter outside ASCII, by their bare letters (`demiroglu`)
fn spelled_parts(case: &Case) -> Vec<Vec<char>> {
    case.people.iter().flat_map(|p| p.split(' ')).filter(|w| !w.is_ascii()).map(|w| chars(&bare(w))).filter(|w| w.len() >= 3).collect()
}

/// The shape of #63 at place `j` of a lower-cased text: the `len` characters there are glued by `_` or an ASCII digit on at
/// least one side, and no letter stands directly beside them (`demiroglu_a`, `demiroglu34`, `x_demiroglu`; not
/// `demiroglunun`, not `xdemiroglu_a`, not the part standing alone)
fn glued_by_underscore_or_digit(a: &[char], j: usize, len: usize) -> bool {
    let before = if j > 0 { Some(a[j - 1]) } else { None };
    let after = a.get(j + len).copied();
    let letter = |c: Option<char>| c.map_or(false, |c| c.is_alphabetic());
    let glue = |c: Option<char>| c.map_or(false, |c| c == '_' || c.is_ascii_digit());
    !letter(before) && !letter(after) && (glue(before) || glue(after))
}

/// The exclusion of issue #63: a part of a PARTICIPANT's name, typed in ASCII letters (`demiroglu` for `Demiroğlu`) and
/// glued inside a word by `_` or a digit (`glued_by_underscore_or_digit`), goes out readable on main in any chat; the
/// comparison sees it where a round goes out only with the rule (`sent`). Nothing else of a sent round is left out: a
/// number, an address, the name as it is written, the ASCII spelling standing alone or glued by letters
/// (`demiroglunun`), and a name of somebody who is no participant stay findings.
pub fn bare_surname_glued_by_underscore(case: &Case, f: &Finding) -> bool {
    if f.kind != "sent" || f.path != "web round" {
        return false;
    }
    let parts = spelled_parts(case);
    if f.class == "file" {
        // read against the file path: every opened character stands inside ONE such glued spelling of the message
        if f.at.is_empty() {
            return false;
        }
        let a: Vec<char> = f.input.iter().map(|c| c.to_ascii_lowercase()).collect();
        return parts.iter().any(|p| (0..a.len()).any(|j| j + p.len() <= a.len() && a[j..j + p.len()] == p[..]
                                                     && glued_by_underscore_or_digit(&a, j, p.len())
                                                     && f.at.iter().all(|&i| i >= j && i < j + p.len())));
    }
    if f.class != "name" {
        return false;
    }
    let part = chars(&bare(&f.token));
    if f.token.is_ascii() || !parts.contains(&part) {
        return false;
    }
    // read by the list of names: EVERY place where the name is readable is its ASCII spelling in the shape of the issue
    let out = chars(&f.out);
    let low: Vec<char> = out.iter().map(|c| c.to_ascii_lowercase()).collect();
    let mut rest = out.clone();
    let mut hits = 0;
    let mut j = 0;
    while j + part.len() <= low.len() {
        if low[j..j + part.len()] != part[..] {
            j += 1;
            continue;
        }
        let e = j + part.len();
        if !glued_by_underscore_or_digit(&low, j, part.len()) {
            return false;
        }
        for x in rest[j..e].iter_mut() {
            *x = '|';
        }
        hits += 1;
        j = e;
    }
    let rest: String = rest.into_iter().collect();
    hits > 0 && !rest.contains(f.token.as_str()) && !bare(&rest).contains(&bare(&f.token))
}
// ==================== end of issue #63 ====================

// ==================== issue #64: ONE block (its filter and its asserted findings) ====================
/// The findings that the filter of #64 leaves out, per call (see `EXCLUDED_63`)
pub const EXCLUDED_64: &[(&str, &[&str])] = &[("tracking (#10, #47)", &[
    "tr / web round / chat 475 / message 2 / opened şe",
    "en / web round / chat 475 / message 2 / opened şe",
    "tr+en / web round / chat 475 / message 2 / opened şe",
    "en / web round / chat 506 / message 2 / opened İZ",
])];

/// The exclusion of issue #64, in the shape the issue gives ("What happens"): a PARTICIPANT's name with a letter outside
/// ASCII is glued to the value of a tracking parameter; the removal takes the parameter and, with its value, the ASCII
/// HEAD of the name, and stops at the first letter outside ASCII (`?igsh=AYŞE`: `?igsh=AY` goes, `ŞE` stays); the leak
/// check of the web round does not know the rest. Required, all of it:
/// - every opened character is a letter of ONE word, and the first of them is no ASCII letter (where the removal stopped);
/// - the word has a head before it: at least one letter, ASCII letters only, each TAKEN OUT by the rule (`taken`: gone,
///   not put under a label);
/// - the word is, by its bare letters, a part of a participant's name (the rows of the issue are in capitals; main also
///   has it as typed, `?gclid=12_Ayşe`, so the case is not asked);
/// - the head stands in the value of a query parameter that the rule took out from its `?` / `&` on
///   (`in_a_removed_value`).
/// A whole name that stays behind a removed parameter (`?igsh=Zorvan` -> `Zorvan`: no head is gone), a name that is no
/// participant's and a head that a label took are no findings of this issue.
pub fn tail_of_a_name_behind_a_removed_parameter(case: &Case, f: &Finding) -> bool {
    let a = &f.input;
    if !opened_in_the_web_round(f, |i| a[i].is_alphabetic()) {
        return false;
    }
    let first = f.at[0];
    let in_word = |c: char| c.is_alphabetic() || is_hidden(c) || is_mark(c);
    let (mut s, mut e) = (first, first + 1);
    while s > 0 && in_word(a[s - 1]) {
        s -= 1;
    }
    while e < a.len() && in_word(a[e]) {
        e += 1;
    }
    if a[first].is_ascii() || !f.at.iter().all(|&i| i >= s && i < e) {
        return false;
    }
    let head: Vec<usize> = (s..first).filter(|&k| a[k].is_alphabetic()).collect();
    if head.is_empty() || !head.iter().all(|&k| a[k].is_ascii() && taken(f, k)) {
        return false;
    }
    let word: String = a[s..e].iter().collect();
    let of_a_participant = case.people.iter().flat_map(|p| p.split(' ')).any(|part| bare(part).chars().count() >= 3 && bare(part) == bare(&word));
    of_a_participant && in_a_removed_value(f, first - 1).is_some()
}
// ==================== end of issue #64 ====================

// ==================== issue #67 (the part of #62 that its fix left open): ONE block ====================
/// The findings that the filter of #67 leaves out, per call (see `EXCLUDED_63`): seven chats, each with the three pack
/// selections
pub const EXCLUDED_67: &[(&str, &[&str])] = &[("tracking (#10, #47)", &[
    "tr / web round / chat 17 / message 3 / opened 000",
    "en / web round / chat 17 / message 3 / opened 000",
    "tr+en / web round / chat 17 / message 3 / opened 000",
    "tr / web round / chat 22 / message 1 / opened 25000",
    "en / web round / chat 22 / message 1 / opened 25000",
    "tr+en / web round / chat 22 / message 1 / opened 25000",
    "tr / web round / chat 161 / message 2 / opened 900123",
    "en / web round / chat 161 / message 2 / opened 900123",
    "tr+en / web round / chat 161 / message 2 / opened 900123",
    "tr / web round / chat 195 / message 1 / opened 07700",
    "en / web round / chat 195 / message 1 / opened 07700",
    "tr+en / web round / chat 195 / message 1 / opened 07700",
    "tr / web round / chat 256 / message 2 / opened 112233",
    "en / web round / chat 256 / message 2 / opened 112233",
    "tr+en / web round / chat 256 / message 2 / opened 112233",
    "tr / web round / chat 611 / message 1 / opened 900123",
    "en / web round / chat 611 / message 1 / opened 900123",
    "tr+en / web round / chat 611 / message 1 / opened 900123",
    "tr / web round / chat 873 / message 3 / opened 07700",
    "en / web round / chat 873 / message 3 / opened 07700",
    "tr+en / web round / chat 873 / message 3 / opened 07700",
])];

/// The exclusion of issue #67, what is left of #62 after its fix on main (the leak check now reads the labels that stand
/// for digits as digits, `LeakRx::beside`): the TRACKING REMOVAL takes the head of a digit run that the leak check of the
/// web round cleared as one number, and the rest of the run, shorter than a number now, is readable
/// (`?igsh=12 34567` -> ` 34567`; `&fbclid=abc34 07700·900` -> ` 07700·900`). No label is involved. Required, all of it:
/// - every opened character is an ASCII digit whose own cover with the rule off was the cleared-number label of the leak
///   check (`[no]`, `[number]`): `Opened::off_cleared`, which is false as soon as a mask of another rule (`[telefon]`,
///   `[iban]`, ...) stands in the same stretch of labels, because the output does not say which of two neighbouring
///   labels stood for a digit;
/// - in the same raw run of digits, BEFORE the opened digit, stands a digit under that label that the rule took out
///   (`taken`: gone, not put under a label) as a part of the value of a query parameter that it removed from its `?` /
///   `&` on (`in_a_removed_value`).
/// The tail of a phone beside another rule's label, digits beside a label that a rule put where a part of the run stood
/// (the fixed part of #62) and digits whose head is gone without a removed parameter are no findings of this issue.
pub fn digits_of_a_run_in_the_web_round(_: &Case, f: &Finding) -> bool {
    let a = &f.input;
    opened_in_the_web_round(f, |i| {
        if !a[i].is_ascii_digit() || !f.off_cleared[i] {
            return false;
        }
        let (lo, _) = run_of(a, i);
        (lo..i).any(|k| a[k].is_ascii_digit() && f.off_cleared[k] && in_a_removed_value(f, k).is_some())
    })
}
// ==================== end of issue #67 ====================

// ==================== issue #68: ONE block (its filter and its asserted findings) ====================
/// The findings that the filter of #68 leaves out, per call (see `EXCLUDED_63`): two chats in the call for the plain
/// forms and one in the call for the tracking removal, each with the three pack selections
pub const EXCLUDED_68: &[(&str, &[&str])] = &[
    ("plain forms (#37)", &[
        "tr / web round / chat 400 / message 1 / opened 202555",
        "en / web round / chat 400 / message 1 / opened 202555",
        "tr+en / web round / chat 400 / message 1 / opened 202555",
        "tr / web round / chat 417 / message 3 / opened 2233",
        "en / web round / chat 417 / message 3 / opened 2233",
        "tr+en / web round / chat 417 / message 3 / opened 2233",
    ]),
    ("tracking (#10, #47)", &[
        "tr / web round / chat 813 / message 1 / opened 07700",
        "en / web round / chat 813 / message 1 / opened 07700",
        "tr+en / web round / chat 813 / message 1 / opened 07700",
    ]),
];

/// The exclusion of issue #68, the class of #62 beside the one label its fix left out: an E-MAIL address takes digits at
/// its edge that belong to a longer run; the leak check of the web round does not read the e-mail label as digits
/// (`DIGIT_RUN_MASKS` in src/tab.rs), so the rest of the run, shorter than a number, is readable beside the label
/// (`0532<U+200B>111 22 33` behind an address -> `[e-posta] 22 33`). Required, all of it:
/// - every opened character is an ASCII digit that stood under a label with the rule off, in a stretch of labels
///   (`Finding::off_stretch`) that holds the cleared-number label and no other mask than the e-mail label (with the mask
///   of any other rule in the stretch, or without the cleared-number label, it is no finding of this issue);
/// - with the rule ON, the e-mail label stands for a digit of the same raw run of digits.
/// Where the e-mail label and the cleared-number label stand next to each other with the rule off, the output does not
/// say which of them stood for a digit; both are what this issue is about, so both are accepted here and nowhere else.
pub fn digits_of_a_run_beside_an_email_label(_: &Case, f: &Finding) -> bool {
    let a = &f.input;
    let v = vocab_of(&f.pack);
    let is_email = |t: &Vec<char>| v.email.contains(t);
    let is_cleared = |t: &Vec<char>| v.cleared.iter().any(|m| t.ends_with(m));
    opened_in_the_web_round(f, |i| {
        if !a[i].is_ascii_digit() {
            return false;
        }
        let stretch = f.off_stretch(i);
        if !stretch.iter().any(|t| is_cleared(t)) || !stretch.iter().all(|t| is_cleared(t) || is_email(t)) {
            return false;
        }
        let (lo, hi) = run_of(a, i);
        (lo..hi).any(|k| a[k].is_ascii_digit() && f.on_label[k].map_or(false, |l| is_email(&label_text(&f.out, l))))
    })
}
// ==================== end of issue #68 ====================

// ==================== issue #65: ONE block (its filter and its asserted findings) ====================
/// The findings that the filter of #65 leaves out, per call (see `EXCLUDED_63`)
pub const EXCLUDED_65: &[(&str, &[&str])] = &[("typed surnames (#58)", &[])];

/// The surname forms that the rule of #58 masks, by their bare letters
const SURNAME_FORMS_58: &[&str] = &["ogullari", "oglu", "yilmaz", "ozturk"];

/// The exclusion of issue #65: the surname rule takes the digits glued to a surname into the person label
/// (`zorvanoğulları12 34567` -> `Kişi 3 34567`); in the web round the rest of the run that the leak check cleared stays
/// readable. Required, all of it:
/// - every opened character is an ASCII digit whose own cover with the rule off was the cleared-number label
///   (`Opened::off_cleared`, see the block of #67);
/// - the first digit of its raw run of digits is glued (no blank) to a word that holds a surname form of #58;
/// - with the rule on, ONE person label stands for that word and for the first digit of the run, and no other label
///   stands anywhere in the word or the run: the engine wrote no phone label (or any other mask) there.
/// The tail of a phone behind a surname form (`zorvanoğulları0532 111 22 33` -> `Kişi 3[telefon] 22 33`) is no finding
/// of this issue.
pub fn digits_behind_a_surname_with_glued_digits(_: &Case, f: &Finding) -> bool {
    let a = &f.input;
    opened_in_the_web_round(f, |i| {
        if !a[i].is_ascii_digit() || !f.off_cleared[i] {
            return false;
        }
        let (lo, hi) = run_of(a, i);
        let mut s = lo;
        while s > 0 && (a[s - 1].is_alphabetic() || a[s - 1] == '_') {
            s -= 1;
        }
        let word = bare(&a[s..lo].iter().collect::<String>());
        if s == lo || !SURNAME_FORMS_58.iter().any(|x| word.contains(x)) {
            return false;
        }
        let own = f.on_label[lo - 1];
        own.map_or(false, |l| f.is_numbered_label(l)) && f.on_label[lo] == own && (s..hi).all(|k| f.on_label[k].is_none() || f.on_label[k] == own)
    })
}
// ==================== end of issue #65 ====================

/// The asserted findings that the filter of `issue` leaves out in the call `name` (a new issue: its block above and its
/// line here)
pub fn asserted(issue: u32, name: &str) -> Option<&'static [&'static str]> {
    let table: &[(&str, &[&str])] = match issue {
        63 => EXCLUDED_63,
        64 => EXCLUDED_64,
        65 => EXCLUDED_65,
        67 => EXCLUDED_67,
        68 => EXCLUDED_68,
        _ => &[],
    };
    table.iter().find(|(call, _)| *call == name).map(|(_, list)| *list)
}

/// The set of findings a filter left out (`got`: the mark and the full text of each) against the asserted list `want`:
/// None when they are the same set. Else a text with EVERY finding the filter left out, each marked `new` (not asserted:
/// a new finding hides behind the filter) or `asserted`, the asserted ones that are `missing`, the full text of each new
/// one, and the list as it stands now. The count alone would let one gained and one lost finding cancel.
pub fn compare_sets(want: &[&str], got: &[(String, String)]) -> Option<String> {
    let mut have: Vec<&str> = got.iter().map(|g| g.0.as_str()).collect();
    have.sort();
    let mut wanted: Vec<&str> = want.to_vec();
    wanted.sort();
    if have == wanted {
        return None;
    }
    let new: Vec<&(String, String)> = got.iter().filter(|g| !wanted.contains(&g.0.as_str())).collect();
    let missing: Vec<&str> = wanted.iter().filter(|w| !have.contains(*w)).copied().collect();
    let mut lines = vec![format!("left out {} findings, asserted are {}: {} NEW (not asserted: a new finding hides behind this filter, look at \
                                  each before adding it), {} MISSING (asserted and not found: the issue may be fixed or the generator \
                                  changed; take them out, and remove the filter when the issue is closed). Every finding the filter left out:",
                                 got.len(), want.len(), new.len(), missing.len())];
    for g in got {
        lines.push(format!("  {} {}", if wanted.contains(&g.0.as_str()) { "asserted" } else { "new     " }, g.0));
    }
    for m in &missing {
        lines.push(format!("  missing  {m}"));
    }
    for g in &new {
        lines.push(format!("new: {}\n{}", g.0, g.1));
    }
    lines.push("the list as it stands now:".to_string());
    for h in &have {
        lines.push(format!("    {h:?},"));
    }
    Some(lines.join("\n"))
}

/// What is wrong with the set of findings that the filter of `issue` left out in the call `name`, if anything
pub fn set_error(issue: u32, name: &str, got: &[(String, String)]) -> Option<String> {
    match asserted(issue, name) {
        None => Some(format!("the filter of #{issue} has no asserted list for the call {name:?}: add (\"{name}\", &[...]) to \
                              EXCLUDED_{issue} in tests/common/only_adds.rs after looking at what it leaves out\n{}",
                             compare_sets(&[], got).unwrap_or_default())),
        Some(want) => compare_sets(want, got).map(|e| format!("the filter of #{issue} in {name:?} (EXCLUDED_{issue} in tests/common/only_adds.rs): {e}")),
    }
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
    /// labels that the rule under test writes and no pack has yet (`label`): see THE DEFINITION of a label
    pub labels: Vec<String>,
}

impl Seeds {
    pub fn new(shapes: &[&str], own: u32) -> Seeds {
        assert!(!shapes.is_empty(), "a rule gives at least one shape");
        Seeds { shapes: shapes.iter().map(|s| s.to_string()).collect(), own, chats: 900, seed: 61, except: Vec::new(), extra_on: None,
                labels: Vec::new() }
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

    /// Declare a label that the rule under test writes and no pack of core/data/packs.json has yet: letters, blanks and
    /// hyphens in square brackets (`[kart]`). Without this the comparison does not read it as a label: it fails with the
    /// finding `unknown label`.
    pub fn label(mut self, label: &str) -> Seeds {
        let c = chars(label);
        assert!(c.len() >= 3 && c[0] == '[' && c[c.len() - 1] == ']' && c[1..c.len() - 1].iter().all(|x| x.is_alphabetic() || *x == ' ' || *x == '-'),
                "a declared label is letters, blanks and hyphens in square brackets: {label:?}");
        self.labels.push(label.to_string());
        self
    }
}

// ---------------------------------------------------------------- labels and separators, read from the packs
struct Vocab {
    /// the masks and the cleared labels of the ACTIVE packs: `[telefon]`, `[no]`, ...
    marks: Vec<Vec<char>>,
    /// of the active packs: `Kişi `, `Kişi-`, `Sohbet-` (`Person `, `Person-`, `Chat-`): a number follows
    words: Vec<Vec<char>>,
    /// every character a phone pattern of ANY pack allows between two groups of digits (the generator writes them all)
    seps: Vec<char>,
    /// of the active packs: `[no]`, `[number]`: what the leak check of the web round puts where it cleared a number
    cleared: Vec<Vec<char>>,
    /// of the active packs: the label of an e-mail address (`[e-posta]`, `[email]`): the filter of #68 asks for it
    email: Vec<Vec<char>>,
}

fn chars(s: &str) -> Vec<char> {
    s.chars().collect()
}

/// The pack selections of the comparison, as `Finding::pack` names them
const SELECTIONS: [&str; 3] = ["tr", "en", "tr+en"];

/// The labels of a pack selection (`tr`, `en`, `tr+en`), read from core/data/packs.json
fn vocab_of(selection: &str) -> &'static Vocab {
    static V: OnceLock<Vec<Vocab>> = OnceLock::new();
    let all = V.get_or_init(|| SELECTIONS.iter().map(|s| read_vocab(s)).collect());
    let k = SELECTIONS.iter().position(|s| *s == selection).unwrap_or_else(|| panic!("no pack selection {selection:?} (tr, en, tr+en)"));
    &all[k]
}

/// With every pack active: for the generator (the separators) and for the texts that are read without a pack selection
fn vocab() -> &'static Vocab {
    vocab_of("tr+en")
}

fn read_vocab(selection: &str) -> Vocab {
    let data: Value = serde_json::from_str(include_str!("../../data/packs.json")).expect("packs.json");
    let active: Vec<&str> = selection.split('+').collect();
    let (mut marks, mut words, mut seps, mut cleared, mut email) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut found = 0;
    for (name, pack) in data["packs"].as_object().expect("packs") {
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
        if !active.contains(&name.as_str()) {
            continue;
        }
        found += 1;
        let l = &pack["labels"];
        for (_, m) in l["masks"].as_object().expect("labels.masks") {
            marks.push(chars(m.as_str().expect("mask")));
        }
        for k in ["cleared_group", "cleared_message", "cleared_name", "cleared_number"] {
            marks.push(chars(l[k].as_str().expect(k)));
        }
        cleared.push(chars(l["cleared_number"].as_str().expect("cleared_number")));
        email.push(chars(l["masks"]["email"].as_str().expect("masks.email")));
        words.push(chars(&format!("{}{}", l["person_word"].as_str().expect("person_word"), l["person_sep"].as_str().expect("person_sep"))));
        // inside an address or a handle the engine writes the label without a blank: `Kişi-2`
        words.push(chars(&format!("{}-", l["person_word"].as_str().expect("person_word"))));
        words.push(chars(l["chat"].as_str().expect("chat").split("{n}").next().unwrap_or("")));
    }
    assert_eq!(found, active.len(), "core/data/packs.json has not every pack of the selection {selection:?}");
    marks.sort();
    marks.dedup();
    words.retain(|w| !w.is_empty());
    words.sort();
    words.dedup();
    assert!(seps.contains(&' ') && seps.contains(&'-') && seps.contains(&'\u{2013}') && seps.contains(&'\u{a0}'),
            "the phone patterns of core/data/packs.json are read for their separators: none of blank, hyphen, en dash and \
             no-break space may be missing ({seps:?}); the patterns changed their form, adapt `separators`");
    Vocab { marks, words, seps, cleared, email }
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
    /// per character of the input: the label of the output that stands for it (start and end in the output)
    pub label: Vec<Option<(usize, usize)>>,
}

const APOSTROPHES: &str = "'\u{2019}\u{2bc}\u{2018}\u{b4}\u{2032}`";

/// A character that shows nothing or is no ASCII sign: the web round and the plain forms may drop it
fn shows_nothing(c: char) -> bool {
    !c.is_ascii() && !c.is_alphanumeric()
}

/// A hidden character: it has no width (soft hyphen, zero-width space and joiners, direction marks, word joiner, byte
/// order mark, variation selectors). The harness's own list; nothing of the engine is called.
fn is_hidden(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{206f}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}')
}

/// A combining mark (the blocks of combining marks; a letter with its mark apart is the letter and this)
fn is_mark(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{483}'..='\u{489}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}'
                | '\u{fe20}'..='\u{fe2f}')
}

/// The plain reading of a text, the harness's own: without hidden characters and combining marks, a no-break space
/// (U+00A0, the figure space U+2007, the narrow one U+202F) read as a blank. Both sides of a comparison "does this text
/// stand in the message" are read this way (`stands_in`), so that a character the web round drops or a mark the plain
/// forms take away does not make a text of the message look like something the engine wrote.
pub fn plain_reading(c: &[char]) -> Vec<char> {
    c.iter().filter(|x| !is_hidden(**x) && !is_mark(**x)).map(|x| if matches!(*x, '\u{a0}' | '\u{2007}' | '\u{202f}') { ' ' } else { *x }).collect()
}

/// Does `piece` stand in `text`, both in the plain reading?
fn stands_in(text: &[char], piece: &[char]) -> bool {
    let (t, p) = (plain_reading(text), plain_reading(piece));
    !p.is_empty() && t.windows(p.len()).any(|w| w == &p[..])
}

// ================================================================ THE DEFINITION of a label
// The reading (`reading`) lets a label stand for any stretch of the message, so what is read as a label is never
// compared with the message. A label is EXACTLY one of these, and nothing else:
//   1. a mask of an ACTIVE pack: a value of `labels.masks` in core/data/packs.json of a pack of the round's pack
//      selection (`[telefon]`, `[konum]`, ... with tr; `[phone]`, `[location]`, ... with en; both with tr+en);
//   2. a cleared label of an active pack: its `labels.cleared_name`, `cleared_number`, `cleared_group`,
//      `cleared_message` (`[ad]`, `[no]`, `[başlık]`, `[gizlendi]`);
//   3. a person label of an active pack: `labels.person_word` with `person_sep` or `-` (inside an address), then one or
//      two ASCII digits (`Kişi 3`, `Kişi-12`), or `?` (`Kişi ?`, a name two people share), or a label of 1 or 2 where
//      the number stood (`Kişi [no]`);
//   4. a chat label of an active pack: `labels.chat` up to its `{n}`, then one or two ASCII digits (`Sohbet-12`);
//   5. a label that the CALLER declared (`Seeds::label`, `Labels::declared`: a rule under test that writes a label no
//      pack has yet), unless its text stands in the message (`stands_in`: then it is text there);
//   6. in the output with the rule ON only: one of 1 to 5 with an apostrophe and up to six letters behind it (the suffix
//      that issue #38 refits to the label).
// ANYTHING ELSE IN BRACKETS IS TEXT and is compared as text. There is no guess: letters in square brackets that no line
// above names are never a label. When such a text is no text of the message either (`stands_in`), the engine wrote
// something the comparison does not know; it does not judge that message, it reports the finding `unknown label`
// (`unknown_brackets`), and the rule under test declares its label.
// ================================================================

/// The pack selection of a round and the labels the caller declared: what THE DEFINITION of a label needs
#[derive(Clone, Copy)]
pub struct Labels<'a> {
    /// `tr`, `en` or `tr+en`
    pub pack: &'a str,
    pub declared: &'a [String],
}

/// Every pack active, nothing declared: for a text that is read without a round (the cases built by hand)
pub const EVERY_PACK: Labels<'static> = Labels { pack: "tr+en", declared: &[] };

/// The declared labels that are labels in a message with the input `a` (line 5 of the definition)
fn declared_in(by: &Labels, a: &[char]) -> Vec<Vec<char>> {
    by.declared.iter().map(|l| chars(l)).filter(|l| !stands_in(a, l)).collect()
}

/// The texts in square brackets of an output that the comparison cannot judge: letters, blanks and hyphens (at most 24)
/// between `[` and `]` where no label of the definition starts, and which are no text of the message (`stands_in`)
pub fn unknown_brackets(by: &Labels, input: &str, out: &str) -> Vec<String> {
    let (a, b) = (chars(input), chars(out));
    let v = vocab_of(by.pack);
    let declared = declared_in(by, &a);
    let mut all = Vec::new();
    for j in 0..b.len() {
        if b[j] != '[' || v.marks.iter().chain(&declared).any(|m| b[j..].starts_with(m)) {
            continue;
        }
        let inner = b[j + 1..].iter().take(24).take_while(|c| c.is_alphabetic() || **c == ' ' || **c == '-').count();
        let end = j + inner + 2;
        if inner > 0 && end <= b.len() && b[end - 1] == ']' && !stands_in(&a, &b[j..end]) {
            all.push(b[j..end].iter().collect());
        }
    }
    all
}

/// The labels (THE DEFINITION above) that can start at each place of an output: (length, has a number). `suffix`: line 6
/// of the definition.
fn labels_at(a: &[char], b: &[char], suffix: bool, by: &Labels) -> Vec<Vec<(usize, bool)>> {
    let v = vocab_of(by.pack);
    let declared = declared_in(by, a);
    let mut all = vec![Vec::new(); b.len() + 1];
    for j in 0..b.len() {
        if b[j] == '[' {
            for m in v.marks.iter().chain(&declared) {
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
                // `Kişi ?` / `Person ?`: the label of a name that two people share
                if b.get(j + w.len()) == Some(&'?') {
                    all[j].push((w.len() + 1, false));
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
/// is neither is gone (one step for the stretch, none for characters that show nothing). A label stands where something
/// of the input stood: a label that stands for nothing is one step (so a readable stretch keeps its PLACE between the
/// labels: `[x] 22 33 [y]` does not show the `22 33` that stood before everything). Of the readings with the fewest
/// steps, the one with the fewest labels that a digit is glued to counts, and of those the one with the smallest sum of
/// `weight` over the readable characters. `suffix`: see `labels_at`.
fn reading(a: &[char], b: &[char], weight: &[i64], suffix: bool, by: &Labels) -> Read {
    let (n, m) = (a.len(), b.len());
    let labels = labels_at(a, b, suffix, by);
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
            // `best`: the cheapest start of a stretch of at least one character that ends here
            let (mut best, mut from) = (INF, 0);
            for i in 0..=n {
                let empty = plain[j * w + i];
                let (mut v, mut f) = (best, from);
                if empty < INF && empty + STEP < v {
                    v = empty + STEP;
                    f = i;
                }
                let t = (j + len) * w + i;
                if v < INF && v + (if glued { GLUE } else { 0 }) < plain[t] {
                    plain[t] = v + if glued { GLUE } else { 0 };
                    how[t] = 4;
                    label[t] = (j as u32, f as u32, glued);
                }
                if empty < best {
                    best = empty;
                    from = i;
                }
            }
        }
    }
    // the way back
    let mut readable = vec![false; n];
    let mut covered = vec![None; n];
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
                for x in covered[from as usize..i].iter_mut() {
                    *x = Some((start as usize, j));
                }
                j = start as usize;
                i = from as usize;
            }
            _ => panic!("no way back at {j}/{i}"),
        }
    }
    Read { readable, glued, label: covered }
}

/// What of `input` is readable in `out`, read as generously as the output allows: of the cheapest readings the one with
/// the MOST readable letters and digits (a typed `Person 5550147` that is still there is text, not a label)
pub fn read_with(by: &Labels, input: &str, out: &str) -> Read {
    let a = chars(input);
    let weight: Vec<i64> = a.iter().map(|c| -(c.is_alphanumeric() as i64)).collect();
    reading(&a, &chars(out), &weight, false, by)
}

/// `read_with` for a text without a round: every pack active, no declared label
pub fn read(input: &str, out: &str) -> Read {
    read_with(&EVERY_PACK, input, out)
}

/// What `opened_with` gives
pub struct Opened {
    /// the opened letters and digits and their places in the input
    pub text: String,
    pub at: Vec<usize>,
    /// `on` has more labels with a glued digit than `off`
    pub glued: bool,
    /// per character of the input: readable in `off` / in `on`
    pub off_readable: Vec<bool>,
    pub on_readable: Vec<bool>,
    /// per character of the input: the label that stands for it in `off` / in `on` (start and end in that output)
    pub off_label: Vec<Option<(usize, usize)>>,
    pub on_label: Vec<Option<(usize, usize)>>,
    /// per character of the input: its own cover in `off` was the cleared-number label of the leak check (`[no]`,
    /// `[number]`, also behind a label word: `Kişi [no]`). The output does not say which of two neighbouring labels
    /// stood for a character, so this is decided per STRETCH of labels (labels with nothing but characters of a digit
    /// run between them): true under a label of a stretch that holds a cleared-number label and NO mask of a rule
    /// (`[telefon]`, `[iban]`, `[konum]`, `[ad]`, ...: then the cover may have been that rule's label, and the answer
    /// is no). A person or chat label in the stretch does not change the answer (`[no] Kişi 3`: it stands for a name).
    pub off_cleared: Vec<bool>,
}

/// The letters and digits of `input` that are masked in `off` and readable in `on`, and whether `on` has more labels
/// with a glued digit than `off`. `off` is read as generously as it allows (`read_with`); `on` is read so that as FEW
/// characters as possible are opened: what is reported is readable in every cheapest reading of `on`. Only there a
/// suffix behind a label may be a part of the label: with the rule off it is read as the text it is, so its letters count
/// as readable before. `by`: what counts as a label (THE DEFINITION of a label).
pub fn opened_with(by: &Labels, input: &str, off: &str, on: &str) -> Opened {
    let a = chars(input);
    let b = chars(off);
    let v = vocab_of(by.pack);
    let before = read_with(by, input, off);
    let weight: Vec<i64> = a.iter().enumerate().map(|(i, c)| (c.is_alphanumeric() && !before.readable[i]) as i64).collect();
    let after = reading(&a, &chars(on), &weight, true, by);
    let at: Vec<usize> = (0..a.len()).filter(|i| weight[*i] == 1 && after.readable[*i]).collect();
    // 2: a cleared-number label; 1: a person or chat label; 0: the mask of a rule
    let class = |l: &(usize, usize)| {
        if v.cleared.iter().any(|m| b[l.0..l.1].ends_with(m)) {
            2
        } else if v.words.iter().any(|w| b[l.0..l.1].starts_with(w)) {
            1
        } else {
            0
        }
    };
    let mut off_cleared = vec![false; a.len()];
    let mut i = 0;
    while i < a.len() {
        if before.label[i].is_none() {
            i += 1;
            continue;
        }
        let (start, mut end, mut cleared, mut other, mut k) = (i, i, false, false, i);
        while k < a.len() && (before.label[k].is_some() || in_run(a[k])) {
            if let Some(l) = &before.label[k] {
                cleared |= class(l) == 2;
                other |= class(l) == 0;
                end = k + 1;
            }
            k += 1;
        }
        if cleared && !other {
            for x in start..end {
                off_cleared[x] = before.label[x].is_some();
            }
        }
        i = k.max(i + 1);
    }
    let glued = after.glued > before.glued;
    Opened { text: at.iter().map(|i| a[*i]).collect(), at, glued, off_readable: before.readable, on_readable: after.readable,
             off_label: before.label, on_label: after.label, off_cleared }
}

/// `opened_with` for a text without a round: every pack active, no declared label
pub fn opened_at(input: &str, off: &str, on: &str) -> Opened {
    opened_with(&EVERY_PACK, input, off, on)
}

pub fn opened(input: &str, off: &str, on: &str) -> (String, bool) {
    let o = opened_at(input, off, on);
    (o.text, o.glued)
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
                j += w.len() + if b.get(j + w.len()) == Some(&'?') { 1 } else if digits <= 2 { digits } else { 0 };
                continue 'outer;
            }
        }
        o.push(b[j]);
        j += 1;
    }
    o
}

/// The runs of digits of a text as the leak check reads them (`in_run`), without what stands between the digits
fn digit_runs(text: &str) -> Vec<String> {
    let mut runs = vec![String::new()];
    for c in text.chars() {
        if c.is_ascii_digit() {
            runs.last_mut().unwrap().push(c);
        } else if !in_run(c) {
            runs.push(String::new());
        }
    }
    runs.retain(|r| !r.is_empty());
    runs
}

/// Something of the chat's raw data that is readable in an output
pub struct Seen {
    /// "name", "mark" (an e-mail address or handle) or "number"
    pub class: &'static str,
    pub token: String,
    pub text: String,
}

/// What of the chat's raw data is readable in an output that went out only with the rule: a name token (as written and
/// by its bare letters, also through hidden characters), an e-mail address or handle, seven digits in a row of a number
/// (the numbers of a chat are the digit runs of ALL its texts: the neighbours, the shapes of the rule, the later forms)
pub fn shown_all(case: &Case, out: &str) -> Vec<Seen> {
    let text = unlabelled(out);
    let plain = bare(&text);
    let mut all = Vec::new();
    for n in case.names.iter().filter(|n| n.chars().count() >= 3) {
        if text.contains(n.as_str()) || plain.contains(&bare(n)) {
            all.push(Seen { class: "name", token: n.clone(), text: format!("the name {n:?}") });
        }
    }
    for m in &case.marks {
        if text.contains(m.as_str()) || plain.contains(&bare(m)) {
            all.push(Seen { class: "mark", token: m.clone(), text: format!("{m:?}") });
        }
    }
    let runs = digit_runs(&text);
    for d in case.numbers.iter().filter(|d| d.len() >= 7) {
        if runs.iter().any(|run| (0..=d.len() - 7).any(|k| run.contains(&d[k..k + 7]))) {
            all.push(Seen { class: "number", token: d.clone(), text: format!("seven digits of {d:?}") });
        }
    }
    all
}

/// The first of `shown_all`
pub fn shown(case: &Case, out: &str) -> Option<String> {
    shown_all(case, out).into_iter().next().map(|s| s.text)
}

pub struct Finding {
    /// `opened` (masked without the rule, readable with it), `glued` (a label number with a digit glued on), `differs`
    /// (a chat without a place of the rule is not identical), `sent` (refused without the rule, sent with raw data),
    /// `unknown label` (an output holds a text in square brackets that is no label of THE DEFINITION and no text of the
    /// message: the message cannot be judged)
    pub kind: &'static str,
    /// "file path" or "web round"
    pub path: &'static str,
    pub pack: String,
    /// the place of the chat in the generated list (`cases`); set by `check`
    pub chat: usize,
    /// for `opened`: the letters and digits
    pub opened: String,
    pub key: String,
    pub text: String,
    /// for `sent`: "name", "mark", "number" (read by the lists of the chat, `shown_all`) or "file" (masked on the file
    /// path, readable in the round); else empty
    pub class: &'static str,
    /// for `sent` by a list: the name, the address or the number
    pub token: String,
    /// for `opened` and `sent` of class "file": the message, its input and the places of the opened characters in it
    pub msg: usize,
    pub input: Vec<char>,
    pub at: Vec<usize>,
    /// per character of `input`, as `Opened` gives them: readable with the rule off / on; the label that stood for it
    /// with the rule off (in `before`) / on (in `out`); its own cover with the rule off was the cleared-number label
    pub off_readable: Vec<bool>,
    pub on_readable: Vec<bool>,
    pub off_label: Vec<Option<(usize, usize)>>,
    pub on_label: Vec<Option<(usize, usize)>>,
    pub off_cleared: Vec<bool>,
    /// the output with the rule on: of the message, for `sent` by a list of every message
    pub out: String,
    /// the output of the message that `out` is compared with (the rule off, or the file path)
    pub before: String,
}

impl Finding {
    /// The mark of a finding in the asserted list of a filter (`EXCLUDED_<issue>`): the pack selection, the path, the
    /// place of the chat in the generated list, the message, the kind and what is readable
    pub fn mark(&self) -> String {
        let what = if self.class.is_empty() || self.class == "file" { self.opened.clone() } else { format!("{} {}", self.class, self.token) };
        format!("{} / {} / chat {} / message {} / {} {}", self.pack, self.path, self.chat, self.msg + 1, self.kind, what)
    }

    /// Is the label `l` of the output with the rule on (`out`) a label with a number: a person or chat label?
    fn is_numbered_label(&self, l: (usize, usize)) -> bool {
        let text = label_text(&self.out, l);
        vocab_of(&self.pack).words.iter().any(|w| text.starts_with(w))
    }

    /// The labels (their texts) of the stretch of labels that character `i` of the message stands under with the rule
    /// off: the labels with nothing but characters of a digit run between them (the stretch of `Opened::off_cleared`).
    /// Empty when the character stands under no label.
    fn off_stretch(&self, i: usize) -> Vec<Vec<char>> {
        let a = &self.input;
        if self.off_label[i].is_none() {
            return Vec::new();
        }
        let (mut lo, mut hi) = (i, i + 1);
        while lo > 0 && (self.off_label[lo - 1].is_some() || in_run(a[lo - 1])) {
            lo -= 1;
        }
        while hi < a.len() && (self.off_label[hi].is_some() || in_run(a[hi])) {
            hi += 1;
        }
        let mut all: Vec<(usize, usize)> = (lo..hi).filter_map(|k| self.off_label[k]).collect();
        all.dedup();
        all.into_iter().map(|l| label_text(&self.before, l)).collect()
    }
}

/// The text of the label at `l` (start and end, in characters) of an output
fn label_text(out: &str, l: (usize, usize)) -> Vec<char> {
    out.chars().skip(l.0).take(l.1 - l.0).collect()
}

fn show(case: &Case, pack: &str, off: &Out, on: &Out, what: String) -> String {
    let msgs: Vec<String> = case.msgs.iter().enumerate().map(|(k, m)| match &m.quote {
        Some(q) => format!("    {}. {}: quote {q:?} text {:?}", k + 1, case.people[m.who], m.text),
        None => format!("    {}. {}: {:?}", k + 1, case.people[m.who], m.text),
    }).collect();
    let side = |o: &Out| if o.sent() { format!("{} {:?}", o.path, o.msgs) } else { format!("{} refused ({})", o.path, o.state) };
    format!("[packs {pack}, {}] {what}\n  chat ({}):\n{}\n  rule off: {}\n  rule on:  {}", on.path, case.what, msgs.join("\n"), side(off), side(on))
}

fn finding(case: &Case, pack: &str, off: &Out, on: &Out, kind: &'static str, open: &str, what: String) -> Finding {
    Finding { kind, path: on.path, pack: pack.to_string(), chat: 0, opened: open.to_string(), key: format!("{kind} {} {}", on.path, case.what),
              text: show(case, pack, off, on, what), class: "", token: String::new(), msg: 0, input: Vec::new(), at: Vec::new(),
              off_readable: Vec::new(), on_readable: Vec::new(), off_label: Vec::new(), on_label: Vec::new(), off_cleared: Vec::new(),
              out: String::new(), before: String::new() }
}

/// Message by message: what `on` shows that `before` masks. `kind` is `opened` (the same path, rule off against on) or
/// `sent` (the file path against a round that went out only with the rule; `said` names the side of the file path).
/// A message whose output on either side holds an unknown text in square brackets is not judged: it is the finding
/// `unknown label` (THE DEFINITION of a label).
fn beside(case: &Case, by: &Labels, before: &Out, on: &Out, kind: &'static str, said: &str) -> Vec<Finding> {
    let mut found = Vec::new();
    if before.msgs.len() != case.msgs.len() || on.msgs.len() != case.msgs.len() {
        return found;       // counted by `check` (`unaligned`)
    }
    for (k, m) in case.msgs.iter().enumerate() {
        if before.msgs[k] == on.msgs[k] {
            continue;
        }
        let later = if k > 0 { " (a later message)" } else { "" };
        let mut unknown = unknown_brackets(by, &m.input(), &before.msgs[k]);
        unknown.extend(unknown_brackets(by, &m.input(), &on.msgs[k]));
        if !unknown.is_empty() {
            unknown.sort();
            unknown.dedup();
            let what = format!("message {}{later}: {unknown:?} in square brackets is no label of the packs {} and no text of the message, so the \
                                message cannot be judged. A rule that writes a new label declares it: `Seeds::label`", k + 1, by.pack);
            let mut f = finding(case, by.pack, before, on, "unknown label", "", what);
            f.msg = k;
            f.token = unknown.join(" ");
            found.push(f);
            continue;
        }
        let o = opened_with(by, &m.input(), &before.msgs[k], &on.msgs[k]);
        if !o.text.is_empty() {
            let what = if kind == "opened" {
                format!("message {}{later}: masked with the rule off, readable with it on: {:?}", k + 1, o.text)
            } else {
                format!("{said}; message {}{later}: masked on the file path, readable in the round: {:?}", k + 1, o.text)
            };
            let mut f = finding(case, by.pack, before, on, kind, &o.text, what);
            f.class = if kind == "sent" { "file" } else { "" };
            f.msg = k;
            f.input = chars(&m.input());
            f.at = o.at.clone();
            f.off_readable = o.off_readable.clone();
            f.on_readable = o.on_readable.clone();
            f.off_label = o.off_label.clone();
            f.on_label = o.on_label.clone();
            f.off_cleared = o.off_cleared.clone();
            f.out = on.msgs[k].clone();
            f.before = before.msgs[k].clone();
            found.push(f);
        }
        if o.glued && kind == "opened" {
            let mut f = finding(case, by.pack, before, on, "glued", "", format!("message {}{later}: a digit is glued to the number of a label", k + 1));
            f.msg = k;
            found.push(f);
        }
    }
    found
}

/// One chat on one path, rule off against rule on. `by`: the pack selection of the round and the declared labels.
pub fn judge_with(case: &Case, by: &Labels, off: &Out, on: &Out) -> Vec<Finding> {
    let mut found = Vec::new();
    if !case.shape && off.reply != on.reply {
        found.push(finding(case, by.pack, off, on, "differs", "", "no shape of the rule stands in this chat, but the replies differ".to_string()));
    }
    if !on.sent() {
        return found;       // nothing goes out
    }
    if !off.sent() {
        // no "before" on this path: the round is read for the raw data of the chat (and by `check` against the file path)
        let all = on.msgs.join("\n");
        for s in shown_all(case, &all) {
            let mut f = finding(case, by.pack, off, on, "sent", "", format!("refused without the rule ({}), sent with it, and {} is readable", off.state, s.text));
            f.class = s.class;
            f.token = s.token;
            f.out = all.clone();
            found.push(f);
        }
        return found;
    }
    found.extend(beside(case, by, off, on, "opened", ""));
    found
}

/// `judge_with` without a declared label; `pack` is `tr`, `en` or `tr+en`
pub fn judge(case: &Case, pack: &str, off: &Out, on: &Out) -> Vec<Finding> {
    judge_with(case, &Labels { pack, declared: &[] }, off, on)
}

/// A web round that goes out only with the rule (`web_off` is refused, `web_on` is sent) has no "before" of its own. Its
/// "before" is the file path, which refuses nothing: what the file path masks, with the rule off or on, must not be
/// readable in the round. This sees a name or a number in the rule's own shapes without a list of them.
pub fn sent_against_the_file_path_with(case: &Case, by: &Labels, web_off: &Out, web_on: &Out, file_off: &Out, file_on: &Out) -> Vec<Finding> {
    let mut found: Vec<Finding> = Vec::new();
    if web_off.sent() || !web_on.sent() {
        return found;
    }
    for (file, side) in [(file_off, "off"), (file_on, "on")] {
        if !file.sent() {
            continue;
        }
        let said = format!("refused without the rule ({}), sent with it, read against the file path with the rule {side}", web_off.state);
        for f in beside(case, by, file, web_on, "sent", &said) {
            if !found.iter().any(|x| x.kind == f.kind && x.msg == f.msg && x.at == f.at) {
                found.push(f);
            }
        }
    }
    found
}

/// `sent_against_the_file_path_with` without a declared label
pub fn sent_against_the_file_path(case: &Case, pack: &str, web_off: &Out, web_on: &Out, file_off: &Out, file_on: &Out) -> Vec<Finding> {
    sent_against_the_file_path_with(case, &Labels { pack, declared: &[] }, web_off, web_on, file_off, file_on)
}

// ---------------------------------------------------------------- the engine, on a thread of its own per side
static PACKS: [&[&str]; 3] = [&["tr"], &["en"], &["tr", "en"]];

/// The texts of a message: its quote and text parts; for a message that went as a transcript, the transcript
fn texts_of(parts: &Value) -> String {
    let of = |kinds: &[&str]| parts.as_array().map(|a| a.iter().filter(|p| kinds.iter().any(|k| p[0] == *k)).filter_map(|p| p[1].as_str())
                                                   .collect::<Vec<_>>().join("\n")).unwrap_or_default();
    let spoken = of(&["transcript"]);
    if spoken.is_empty() { of(&["quote", "text"]) } else { spoken }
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

/// The message of a chat with the tag `TRANSCRIPT` whose text goes into the web round as the transcript of a voice
/// message (the row has no text and one attachment): the first message of the first person without a quote
pub fn transcript_at(c: &Case) -> Option<usize> {
    if c.tags & TRANSCRIPT == 0 {
        return None;
    }
    c.msgs.iter().position(|m| m.who == 0 && m.quote.is_none() && !m.text.is_empty())
}

fn web_round(c: &Case, lang: &str, packs: &[&str], extra: &Value) -> Out {
    let voice = transcript_at(c);
    let rows: Vec<Value> = c.msgs.iter().enumerate().map(|(i, m)| {
        let who = &c.people[m.who];
        let spoken = voice == Some(i);
        let media = if spoken { json!([{"kind": "audio", "key": null, "mime": null, "label": ""}]) } else { json!([]) };
        let text = if spoken { "" } else { m.text.as_str() };
        json!({"id": format!("3EB0{i:012}"), "system": null, "out": false, "stamp": format!("[10:{i:02}, 20.12.2026] {who}: "),
               "meta": format!("10:{i:02}"), "author": who, "text": text, "quote": m.quote,
               "deleted": false, "forwarded": false, "media": media, "divider": null})
    }).collect();
    let opts = if voice.is_some() { json!({"attachments": true}) } else { json!({}) };
    let mut q = json!({"op": "tab_round", "rows": rows, "chat": "Deneme Grubu", "today": "2026-12-21", "lang": lang,
                       "packs": packs, "opts": opts, "select": {}, "extra": extra});
    let mut r = call(q.clone());
    if let Some(i) = voice {
        // the key of the message comes from a round without the transcript (as the page does it); a round that is
        // refused without the transcript stays refused
        let key = r["chat"]["msgs"][i]["k"].as_str().map(|k| k.to_string());
        if let Some(key) = key {
            let mut texts = serde_json::Map::new();
            texts.insert(key, json!({"0": c.msgs[i].text}));
            q["transcripts"] = Value::Object(texts);
            r = call(q);
        }
    }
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
    /// per path (file path, web round) and pack selection (tr, en, tr+en): the chats whose two sides both went out and
    /// were compared message by message. A path on which nothing goes out compares nothing: `verdict` asks a minimum.
    pub pairs: [[usize; 3]; 2],
    /// per path: the comparisons in which NEITHER side went out (refused or failed with the rule off and on): nothing
    /// of them is compared, and `least_pairs` lets up to a tenth of the chats pass like this
    pub refused_both: [usize; 2],
    /// web rounds (rule on) that went out with a transcript part, and the chats that have one
    pub transcripts: usize,
    pub spoken: usize,
    pub excluded: Vec<String>,
    /// per exclusion of the seeds: its issue and how many findings it left out
    pub left: Vec<(u32, usize)>,
    /// per exclusion of the seeds: every finding it left out, as its mark (`Finding::mark`) and its full text
    pub left_sets: Vec<Vec<(String, String)>>,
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

    /// The fewest compared pairs a path must have with each pack selection: nine of ten chats on each path (on main
    /// every generated chat goes out on both paths with the rule off and on)
    pub fn least_pairs(&self) -> [usize; 2] {
        [self.chats * 9 / 10, self.chats * 9 / 10]
    }

    /// The share of the comparisons in which neither side went out, in percent (of all paths and pack selections)
    pub fn refused_both_share(&self) -> f64 {
        100.0 * (self.refused_both[0] + self.refused_both[1]) as f64 / self.compared.max(1) as f64
    }

    pub fn summary(&self) -> String {
        format!("only_adds {}: {} chats, {} comparisons (3 pack selections, file path and web round), compared message by \
                 message with tr/en/tr+en: file path {:?} web round {:?} (at least {:?}), refused or failed on both sides (nothing \
                 compared): file path {} web round {} = {:.1} % of the comparisons (up to 10 % of the chats of a path pass), \
                 {} of {} x 3 with a transcript, {} changed by the rule, \
                 {} control chats, {} rounds sent only with the rule, {} refused only with it, {} not aligned, excluded {:?}, \
                 {} findings, {:.1} s", self.name, self.chats, self.compared, self.pairs[0], self.pairs[1], self.least_pairs(),
                self.refused_both[0], self.refused_both[1], self.refused_both_share(),
                self.transcripts, self.spoken, self.changed, self.controls,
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

    /// One short line per finding (at most a hundred and twenty): for seeing the classes of many findings at once
    pub fn lines(&self) -> String {
        self.findings.iter().take(120).map(short).collect::<Vec<_>>().join("\n")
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
        format!("{}\n{} findings: {}; the first {}:\n{}\nin short:\n{}", self.summary(), self.findings.len(), self.counts(), shown.len(),
                shown.join("\n"), self.lines())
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
        let least = self.least_pairs();
        for path in 0..2 {
            if self.pairs[path].iter().any(|n| *n < least[path]) {
                return Err(format!("{}\ntoo few chats were compared on the {}: {:?} with tr/en/tr+en, at least {} each. A path on \
                                    which both sides are refused or fail compares nothing and proves nothing", self.summary(),
                                   ["file path", "web round"][path], self.pairs[path], least[path]));
            }
        }
        if self.spoken > 0 && self.transcripts == 0 {
            return Err(format!("{}\n{} chats have a text that goes as a transcript, but no web round went out with a transcript part",
                               self.summary(), self.spoken));
        }
        if !self.findings.is_empty() {
            return Err(self.text());
        }
        Ok(())
    }
}

/// One short line for a finding: its mark, the message and both outputs, and per character of the message what the
/// filters read (`c`: its own cover with the rule off was the cleared-number label; `r`: readable with the rule on; `l`:
/// under a label with the rule on; `.`: gone)
fn short(f: &Finding) -> String {
    let n = f.input.len();
    let off: String = (0..n).map(|i| if f.off_cleared[i] { 'c' } else if f.off_readable[i] { 'r' } else if f.off_label[i].is_some() { 'l' } else { '.' }).collect();
    let on: String = (0..n).map(|i| if f.on_readable[i] { 'r' } else if f.on_label[i].is_some() { 'l' } else { '.' }).collect();
    format!("  - {} {:?} in {:?}: {:?} -> {:?} (rule off {off}, rule on {on})", f.mark(), f.token, f.input.iter().collect::<String>(), f.before, f.out)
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
                         refused_with: 0, unaligned: 0, pairs: [[0; 3]; 2], refused_both: [0; 2], transcripts: 0, spoken: 0, excluded: Vec::new(),
                         left: Vec::new(), left_sets: vec![Vec::new(); seeds.except.len()], left_out: Vec::new(), findings: Vec::new(), secs: 0.0 };
    for (ci, case) in all.iter().enumerate() {
        r.controls += !case.shape as usize;
        r.spoken += transcript_at(case).is_some() as usize;
        for (p, packs) in PACKS.iter().enumerate() {
            let pack = packs.join("+");
            let by = Labels { pack: &pack, declared: &seeds.labels };
            let mut ons: Vec<Out> = Vec::new();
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
                r.refused_both[path] += (!off.sent() && !on.sent()) as usize;
                let aligned = off.msgs.len() == case.msgs.len() && on.msgs.len() == case.msgs.len();
                r.unaligned += (on.sent() && off.sent() && !aligned) as usize;
                r.pairs[path][p] += (on.sent() && off.sent() && aligned) as usize;
                r.transcripts += (path == 1 && on.sent() && transcript_at(case).is_some() && on.reply.contains("\"transcript\"")) as usize;
                let mut found = judge_with(case, &by, off, &on);
                if path == 1 {
                    found.extend(sent_against_the_file_path_with(case, &by, off, &on, &results[2 * p][ci][0], &ons[0]));
                }
                for mut f in found {
                    f.chat = ci;
                    match seeds.except.iter().position(|e| (e.is)(case, &f)) {
                        Some(e) => {
                            if r.left_sets[e].is_empty() {
                                r.left_out.push(format!("left out for #{}: {}", seeds.except[e].issue, f.text));
                            }
                            r.left_sets[e].push((f.mark(), format!("{}\n{}", f.text, short(&f))));
                        }
                        None => r.findings.push(f),
                    }
                }
                ons.push(on);
            }
        }
    }
    r.excluded = seeds.except.iter().zip(&r.left_sets).map(|(e, set)| format!("#{}: {} findings ({})", e.issue, set.len(), e.why)).collect();
    r.left = seeds.except.iter().zip(&r.left_sets).map(|(e, set)| (e.issue, set.len())).collect();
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
/// chat, on the file path and in the web round, with the packs tr, en and tr+en. The findings that a named filter leaves
/// out must be exactly the asserted ones of its issue, finding by finding (`set_error`).
pub fn only_adds<H>(name: &str, off: H, seeds: Seeds)
where H: Fn(bool) + Copy + Send + 'static {
    assert!(every_class_has_a_turn(&seeds), "only_adds {name}: {} chats give not every class of neighbour a turn beside a shape", seeds.chats);
    let r = check(name, off, &seeds, None);
    println!("{}", r.summary());
    for l in &r.left_out {
        println!("{l}");
    }
    let mut wrong: Vec<String> = seeds.except.iter().zip(&r.left_sets).filter_map(|(e, set)| set_error(e.issue, name, set)).collect();
    if let Err(e) = r.verdict() {
        wrong.push(e);
    }
    if !wrong.is_empty() {
        panic!("only_adds {name}:\n{}", wrong.join("\n"));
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
    /// a phone: its grouping (index into `PHONES`) and its separator (index into the separators of the packs, then none)
    phone: Option<(usize, usize)>,
}

fn piece(text: &str, kind: &'static str, tags: u32) -> Piece {
    Piece { text: text.to_string(), kind, tags, person: None, marks: Vec::new(), phone: None }
}

/// The legal forms behind a company name
const LEGAL: &[&str] = &["Ltd", "A.Ş.", "Ltd. Şti.", "Inc", "GmbH"];

/// The words that stand beside a number that is no phone (an order, a code)
const ORDER_WORDS: &[&str] = &["Sipariş", "Kod", "Order", "Ref"];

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
        all.push(Piece { text, kind, tags: tags | NAME, person: Some(p), marks: Vec::new(), phone: None });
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
                      ("Sayın {s} {g}", "title Sayın, surname first"), ("{g} {s} müdür", "title müdür"), ("Rev {s}", "title Rev"),
                      ("Prof {s}", "title Prof"), ("Prof. {g} {s}", "title Prof.")] {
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
    // what the reviews of #49, #5 and #11 asked for: two people who share a word of their names, the short forms of a
    // name of three words, a company with its legal form, an initial before the surname, dotted initials
    let (g2, s2) = PEOPLE[(p + 1) % PEOPLE.len()];
    add(format!("{full} ve {g} {s2}"), "with a namesake (the same given name)", 0);
    add(format!("{full}, {g2} {s}"), "with a namesake (the same surname)", 0);
    if let Some((first, second)) = g.split_once(' ') {
        add(format!("{first} {s}"), "short form of a three-word name", 0);
        add(format!("{second} {s}"), "short form of a three-word name", 0);
        add(format!("{first} {second}"), "short form of a three-word name", 0);
    }
    add(format!("{s} {}", LEGAL[p % LEGAL.len()]), "company with a legal form", 0);
    add(format!("{full} {}", LEGAL[(p + 2) % LEGAL.len()]), "company with a legal form", 0);
    add(format!("{s} Lojistik {}", LEGAL[(p + 3) % LEGAL.len()]), "company with a legal form", 0);
    let (gi, si) = (g.chars().next().unwrap_or('x'), s.chars().next().unwrap_or('x'));
    add(format!("{}. {s}", lower(&gi.to_string())), "initial before a surname", 0);
    add(format!("{gi}. {s}"), "initial before a surname", 0);
    add(format!("{gi}.{si}."), "dotted initials", 0);
    all.push(Piece { text: format!("@{handle}"), kind: "handle", tags: LINK | NAME, person: Some(p), marks: vec![handle.clone()], phone: None });
    all.push(Piece { text: format!("https://instagram.com/{handle}"), kind: "profile link", tags: LINK | NAME, person: Some(p), marks: vec![handle.clone()], phone: None });
    all.push(Piece { text: format!("{handle}@example.com"), kind: "e-mail", tags: LINK | NAME, person: Some(p), marks: vec![format!("{handle}@example.com")], phone: None });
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

const TYPED_LABELS: &[&str] = &["Kişi 3", "Person 5550147", "Kişi 234", "Chat-12", "Sohbet-5550147", "Person 3", "Kişi 5550147", "Person ?",
                                "Kişi ?"];

/// Company and brand names of the review of #11: a brand that begins with a filler word, a place name in a company
/// name, a company name joined by a dot
const COMPANIES: &[&str] = &["Phonexa Ltd", "Phonexa called", "Gebze Nakliyat Ltd. Şti.", "Gebze Nakliyat aradı", "Kargo Lojistik A.Ş.",
                             "kargo.lojistik yazdı"];

/// How many kinds of related messages `related` has
const RELATED: usize = 9;

/// Messages that belong together (the reviews of #49, #5, #57 and #11): a first message teaches a name, a later one uses
/// it in another form; a number that goes on behind the quote. (kind, tags, the messages as quote and text)
fn related(p: usize, k: usize) -> (&'static str, u32, Vec<(Option<String>, String)>) {
    let (g, s) = PEOPLE[p];
    let (g2, s2) = PEOPLE[(p + 3) % PEOPLE.len()];
    let g2 = g2.split(' ').next().unwrap_or(g2);
    let two = |a: String, b: String| vec![(None, a), (None, b)];
    match k % RELATED {
        0 => ("related: a title teaches a name, then a new title word and a word behind", TITLE | NAME,
              two(format!("{g} {s} müdür nerede"), format!("Sayın {s} {g2}"))),
        1 => ("related: a name before müdür, then the surname first", TITLE | NAME, two(format!("{g} {s} müdür"), format!("Sayın {s} {g} aradı"))),
        2 => ("related: a title before a name after an asking word, then the name", TITLE | NAME,
              two(format!("tell {g2} Mrs {s} called"), format!("{s} is here"))),
        3 => ("related: a dotted title before a name after an asking word and a surname", TITLE | NAME,
              two(format!("tell {s2} Mrs. {s} called"), format!("ask {g2} Rev {s} about it"))),
        4 => ("related: a name between keyword and number, the number goes on behind the quote", NAME | NUMBER,
              vec![(Some(format!("TC kimlik no: {g} {} 100 000", upper(s))), "000 78".to_string())]),
        5 => ("related: a name between keyword and number, the number goes on behind the quote", NAME | NUMBER,
              vec![(Some(format!("vergi no {g} {s} 123 45")), "678 90".to_string())]),
        6 => ("related: a brand that begins with a filler word", NAME, two("Phonexa Ltd ile anlaştık".to_string(), "Phonexa called".to_string())),
        7 => ("related: a place name in a company name", NAME, two("Gebze Nakliyat Ltd. Şti.".to_string(), "Gebze Nakliyat aradı".to_string())),
        _ => ("related: a company name joined by a dot", NAME, two("Kargo Lojistik A.Ş.".to_string(), "kargo.lojistik yazdı".to_string())),
    }
}

/// Everything that can stand beside a shape
fn neighbours() -> Vec<Piece> {
    let mut all = Vec::new();
    let mut seps: Vec<String> = vocab().seps.iter().map(|c| c.to_string()).collect();
    seps.push(String::new());
    for (g, groups) in PHONES.iter().enumerate() {
        for (k, sep) in seps.iter().enumerate() {
            let mut p = piece(&groups.join(sep), "phone", NUMBER);
            p.phone = Some((g, k));
            all.push(p);
        }
    }
    all.extend(NUMBERS.iter().map(|n| piece(n, "number", NUMBER)));
    for w in ORDER_WORDS {
        all.push(piece(&format!("{w} 0532 111 22 33"), "order word beside a phone", NUMBER));
        all.push(piece(&format!("{w}: 07700 900123"), "order word beside a phone", NUMBER));
        all.push(piece(&format!("{w} 12345678 0212 345 67 89"), "order word beside a phone", NUMBER));
    }
    all.extend(LINKS.iter().map(|(l, t)| piece(l, "link", *t)));
    all.extend(TYPED_LABELS.iter().map(|l| piece(l, "typed label", TYPED)));
    all.extend(COMPANIES.iter().map(|l| piece(l, "company or brand name", NAME)));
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
    // the text of the first message as the transcript of a voice message (web round only)
    let spoken = quote.is_none() && dice.roll(8) == 0;
    if spoken {
        what.push("the text as a transcript in the web round".to_string());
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
    // every fourth chat: messages that belong together, in their order
    if dice.roll(4) == 0 {
        let (kind, t, pair) = related(person, dice.roll(RELATED));
        tags |= t;
        names.extend(PEOPLE[person].0.split(' ').chain(PEOPLE[person].1.split(' ')).map(|x| x.to_string()));
        msgs.extend(pair.into_iter().map(|(quote, text)| Msg { who: 0, quote, text }));
        what.push(kind.to_string());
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
        // every run of digits of the chat: also those of the shape of the rule and of the later forms
        numbers.extend(digit_runs(&m.input()));
    }
    if spoken {
        tags |= TRANSCRIPT;
    }
    numbers.sort();
    numbers.dedup();
    names.sort();
    names.dedup();
    marks.sort();
    marks.dedup();
    numbers.retain(|d| d.len() >= 7);
    Case { people, msgs, shape: shape.is_some(), tags, names, marks, numbers, what: what.join(", ") }
}

/// The phones in the order in which they get a turn: grouping `g` with separator `(g + d) % separators`, one diagonal
/// `d` after the other; the first diagonals are chosen so that together they hold every separator. Returns the order and
/// how many phones give every grouping and every separator a turn.
fn phone_turns(all: &[Piece]) -> (Vec<usize>, usize) {
    let ng = PHONES.len();
    let ns = all.iter().filter(|p| p.phone.is_some()).count() / ng;
    let at = |g: usize, k: usize| all.iter().position(|p| p.phone == Some((g, k))).expect("a phone of every grouping and separator");
    let mut diagonals: Vec<usize> = Vec::new();
    let mut d = 0;
    while !diagonals.contains(&d) {
        diagonals.push(d);
        d = (d + ng) % ns;
    }
    let cover = diagonals.len() * ng;
    let others: Vec<usize> = (0..ns).filter(|d| !diagonals.contains(d)).collect();
    diagonals.extend(others);
    (diagonals.iter().flat_map(|d| (0..ng).map(move |g| (g, (g + d) % ns))).map(|(g, k)| at(g, k)).collect(), cover)
}

/// Which neighbour stands beside the shape in each of `turns` chats. Every neighbour that is no phone gets a turn; of
/// the phones (every grouping with every separator: the largest part of the neighbours) as many as the turns allow, in
/// the order of `phone_turns`, so that every grouping and every separator has a turn; phones and the others are spread
/// evenly. With fewer turns than that (the harness's own small runs) a quarter are phones and the others are sampled
/// evenly; with more turns than neighbours the order starts again.
fn turn_plan(all: &[Piece], turns: usize) -> (Vec<usize>, bool) {
    let rest: Vec<usize> = (0..all.len()).filter(|i| all[*i].phone.is_none()).collect();
    let (phones, cover) = phone_turns(all);
    let (np, nr) = (phones.len(), rest.len());
    let every_class = turns >= nr + cover;
    let take_p = if turns >= nr + np { np } else if every_class { turns - nr } else { (turns / 4).min(np) };
    let take_r = (turns - take_p).min(nr);
    let others: Vec<usize> = (0..take_r).map(|k| rest[k * nr / take_r]).collect();
    let total = take_p + take_r;
    let mut plan = Vec::with_capacity(turns);
    let (mut a, mut b) = (0, 0);
    for t in 0..total {
        if a < take_p && ((t + 1) * take_p / total > a || b >= take_r) {
            plan.push(phones[a]);
            a += 1;
        } else {
            plan.push(others[b]);
            b += 1;
        }
    }
    while total > 0 && plan.len() < turns {
        plan.push(plan[plan.len() - total]);
    }
    (plan, every_class)
}

/// How many chats of `chats` hold a shape (every fifth is a control chat)
fn turns_of(chats: usize) -> usize {
    (0..chats).filter(|i| i % 5 != 4).count()
}

/// With the chats of these seeds, every neighbour that is no phone, every phone grouping and every phone separator
/// stands beside a shape at least once
pub fn every_class_has_a_turn(seeds: &Seeds) -> bool {
    turn_plan(&neighbours(), turns_of(seeds.chats)).1
}

/// The chats of a rule: beside a shape of the rule stands a neighbour by the plan of `turn_plan` (every neighbour that is
/// no phone; every phone grouping and every separator, not every pair of them), and every fifth chat has no shape (a
/// control chat: nothing of it holds a tag of `own`). The same seeds give the same chats.
pub fn cases(seeds: &Seeds) -> Vec<Case> {
    let all = neighbours();
    let (plan, _) = turn_plan(&all, turns_of(seeds.chats));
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
        let n = &all[plan[turn]];
        turn += 1;
        out.push(build(&mut dice, &all, n, Some(shape.as_str())));
    }
    out
}

/// How many neighbours the generator has
pub fn neighbour_count() -> usize {
    neighbours().len()
}
