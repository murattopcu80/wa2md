//! The suffix after a label (issue #38). Turkish suffixes follow the last sound of the word before them, so the suffix
//! typed after a name tells something about the name that a label replaced (`Kişi 1'ye`: it ends in a front vowel). In
//! text masked with the Turkish pack every suffix after a label is rewritten to the form that fits the label as it is
//! read aloud: after a number its last word, after a mask its own word. A string that is no suffix stays as it is.
//!
//! What counts as a suffix (a word must not be changed): letters right after an apostrophe that stands right after a
//! label, with no blank and no hidden character before them, that are a chain of the grammar and no word of `WORDS`.
//! Without an apostrophe only after a label that stood for a name and was written inside a token (`Kişi-1in`, also
//! `Kişi 1-de`), and only case, plural, possessive, `-ki` and diminutive.
//!
//! One grammar in both directions: a suffix is a chain of the templates below. A template matches every form that any
//! stem can give it, and `realize` writes the form that the label gives it. Template letters: `A` a/e, `I` ı/i/u/ü,
//! `D` d/t, `C` c/ç, `K` k/ğ, `Y`, `N` the buffer y, n after a vowel, `J` the buffer vowel after a consonant.

use crate::packs::Labels;
use crate::plain::{self, Form, Plain};
use crate::uni;

thread_local! {
    static OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test hook (not reachable through `api::call` or the C ABI): suffixes stay as typed, as the frozen corpus of
/// tests/parity.rs recorded them.
pub fn off_for_test(off: bool) {
    OFF.with(|x| x.set(off));
}

const VOWELS: &str = "aeıioöuüâîû";
const APOSTROPHES: &str = "'\u{2019}\u{2bc}\u{2018}\u{b4}\u{2032}`\u{201b}";
/// What can stand between a label and the apostrophe: quotes, brackets and the marks of bold, italic and struck text
const CLOSERS: &str = "*_~\"\u{201d}\u{bb})]`";
const MAX_CLOSERS: usize = 3;
/// A longer run of letters is no suffix
const MAX_SUFFIX: usize = 30;

/// What a suffix follows: the last vowel, whether a vowel ends the word, whether a voiceless consonant ends it
#[derive(Clone, Copy)]
struct Sound {
    vowel: char,
    open: bool,
    hard: bool,
}

impl Sound {
    fn add(&mut self, c: char) {
        self.open = VOWELS.contains(c);
        self.hard = "çfhkpsşt".contains(c);
        if self.open {
            self.vowel = match c {
                'â' => 'a',
                'î' => 'i',
                'û' => 'u',
                _ => c,
            };
        }
    }

    /// The sound of a word; one without a vowel is spelled out, and its last letter name ends in `e`
    fn of(word: &str) -> Sound {
        let mut s = Sound { vowel: 'e', open: true, hard: false };
        if word.chars().any(|c| VOWELS.contains(c)) {
            word.chars().for_each(|c| s.add(c));
        }
        s
    }

    fn a(self) -> char {
        if "aıou".contains(self.vowel) { 'a' } else { 'e' }
    }

    fn i(self) -> char {
        match self.vowel {
            'a' | 'ı' => 'ı',
            'e' | 'i' => 'i',
            'o' | 'u' => 'u',
            _ => 'ü',
        }
    }
}

/// The last word of a number (`21`: bir, `40`: kırk, `300`: yüz)
fn number_word(digits: &[char]) -> &'static str {
    const ONES: [&str; 10] = ["sıfır", "bir", "iki", "üç", "dört", "beş", "altı", "yedi", "sekiz", "dokuz"];
    const TENS: [&str; 10] = ["sıfır", "on", "yirmi", "otuz", "kırk", "elli", "altmış", "yetmiş", "seksen", "doksan"];
    let zeros = digits.iter().rev().take_while(|c| **c == '0').count();
    if zeros == digits.len() {
        return ONES[0];
    }
    let d = digits[digits.len() - 1 - zeros].to_digit(10).unwrap_or(0) as usize;
    match zeros {
        0 => ONES[d],
        1 => TENS[d],
        2 => "yüz",
        3..=5 => "bin",
        6..=8 => "milyon",
        _ => "milyar",
    }
}

/// The word of a mask in brackets as a Turkish speaker says it (the English masks of a chat with the output in English)
fn mask_word(word: &str) -> &str {
    match word {
        "phone" => "fon",
        "company" => "kampani",
        "email" => "imeyl",
        "code" => "kod",
        "password" => "pasvörd",
        "path" => "pat",
        "national-id" => "aydi",
        "plate" => "pleyt",
        "location" => "lokeyşın",
        "user" => "yuzır",
        "name" => "neym",
        "title" => "taytıl",
        "number" => "nambır",
        "hidden" => "hidın",
        _ => word,
    }
}

/// The labels of an output language as they stand in a text
pub struct Shapes {
    /// what stands before the number of a person or chat label, and after it
    numbered: Vec<(Vec<char>, Vec<char>)>,
    /// labels that are one fixed text, with their sound and whether they stand for a name
    fixed: Vec<(Vec<char>, Sound, bool)>,
}

impl Shapes {
    /// `more`: further labels in brackets (those of the tab round's leak check)
    pub fn new(l: &Labels, more: &[&str]) -> Shapes {
        let cv = |s: &str| s.chars().collect::<Vec<char>>();
        let mut numbered = vec![(cv(&format!("{}{}", l.person_word, l.person_sep)), Vec::new()),
                                (cv(&format!("{}-", l.person_word)), Vec::new())];
        if let Some((a, b)) = l.chat.split_once("{n}") {
            numbered.push((cv(a), cv(b)));
        }
        let mut fixed: Vec<_> = l.masks.values().map(|x| x.as_str()).chain(more.iter().copied()).filter(|x| !x.is_empty())
            .map(|x| (cv(x), Sound::of(mask_word(x.trim_matches(|c| c == '[' || c == ']'))), false)).collect();
        // an unknown person: `?` has no reading of its own, it takes the forms of `bir`
        for unknown in [format!("{}{}{}", l.person_word, l.person_sep, l.unknown_mark), format!("{}-{}", l.person_word, l.unknown_mark)] {
            fixed.push((cv(&unknown), Sound::of("bir"), true));
        }
        Shapes { numbered, fixed }
    }

    /// The label that starts at `i`: (its end, its sound, it stands for a name)
    fn label(&self, c: &[char], i: usize) -> Option<(usize, Sound, bool)> {
        for (before, after) in &self.numbered {
            if c[i..].starts_with(before) {
                let a = i + before.len();
                let b = a + c[a..].iter().take_while(|x| x.is_ascii_digit()).count();
                if b > a && c[b..].starts_with(after) {
                    return Some((b + after.len(), Sound::of(number_word(&c[a..b])), true));
                }
            }
        }
        self.fixed.iter().find(|(t, ..)| c[i..].starts_with(t)).map(|(t, s, name)| (i + t.len(), *s, *name))
    }
}

// ---------------------------------------------------------------- grammar

#[derive(Clone, Copy, PartialEq)]
enum At {
    /// right after the label
    Stem,
    Der,
    Plural,
    Possessive,
    /// after a possessive of the third person that the case after it takes in
    Third,
    /// after a case; `CaseKi` after one that `ki` can follow
    Case,
    CaseKi,
    Ki,
    /// after the question particle written onto a case
    Question,
    /// after `-di` or `-se`, after `-miş`, after `-dir`
    Past,
    Told,
    Definite,
    End,
}

/// (what is matched, what is written, where the chain is then)
type Move = (&'static str, &'static str, At);

const DIMINUTIVE: &[Move] = &[("CIm", "CIm", At::Possessive), ("CIK", "CIK", At::Der)];
const DERIVATION: &[Move] = &[("CI", "CI", At::Der), ("lI", "lI", At::Der), ("lIK", "lIK", At::Der), ("sIz", "sIz", At::Der),
                              ("CAKIz", "CAKIz", At::Der), ("gil", "gil", At::Der)];
const PLURAL: &[Move] = &[("lAr", "lAr", At::Plural)];
/// `'yim` (I am) is written as the possessive of the first person, so that both kinds of stem read the same
const POSSESSIVE: &[Move] = &[("Jm", "Jm", At::Possessive), ("YIm", "Jm", At::Possessive), ("JmIz", "JmIz", At::Possessive),
                              ("JnIz", "JnIz", At::Possessive)];
/// dative, accusative, genitive, locative, ablative, instrumental, equative; then the same after a possessive (`n…`), where a
/// bare third person possessive is read as the accusative and a bare `n` (your) as the genitive: both look like them
const CASES: &[Move] = &[
    ("YA", "YA", At::Case), ("YI", "YI", At::Case), ("NIn", "NIn", At::CaseKi), ("DA", "DA", At::CaseKi), ("DAn", "DAn", At::Case),
    ("YlA", "YlA", At::Case), ("CA", "CA", At::Case), ("nA", "YA", At::Case), ("nI", "YI", At::Case), ("ndA", "DA", At::CaseKi),
    ("ndAn", "DAn", At::Case), ("nCA", "CA", At::Case), ("n", "NIn", At::CaseKi), ("sI", "YI", At::Case),
];
const THIRD: &[Move] = &[("sI", "", At::Third), ("I", "", At::Third)];
const AFTER_THIRD: &[Move] = &[("nA", "YA", At::Case), ("nI", "YI", At::Case), ("nIn", "NIn", At::CaseKi), ("ndA", "DA", At::CaseKi),
                               ("ndAn", "DAn", At::Case), ("nCA", "CA", At::Case), ("ylA", "YlA", At::Case)];
const KI: &[Move] = &[("ki", "ki", At::Ki)];
/// after `ki` the cases take an `n`
const AFTER_KI: &[Move] = &[
    ("lAr", "lAr", At::Plural), ("nA", "nA", At::Case), ("nI", "nI", At::Case), ("nIn", "nIn", At::CaseKi), ("ndA", "ndA", At::CaseKi),
    ("ndAn", "ndAn", At::Case), ("nCA", "nCA", At::Case), ("YlA", "YlA", At::Case), ("YA", "nA", At::Case), ("YI", "nI", At::Case),
    ("DA", "ndA", At::CaseKi), ("DAn", "ndAn", At::Case), ("sI", "sI", At::Third), ("m", "m", At::Possessive),
];
const COPULA: &[Move] = &[("YDI", "YDI", At::Past), ("YmIŞ", "YmIş", At::Told), ("YsA", "YsA", At::Past),
                          ("Yken", "Yken", At::End), ("DIr", "DIr", At::Definite), ("YIm", "YIm", At::End), ("sIn", "sIn", At::End),
                          ("sInIz", "sInIz", At::End), ("YIz", "YIz", At::End)];
const QUESTION: &[Move] = &[("mI", "mI", At::Question)];
/// written onto a case: `'deler` (they are at …), and after a dative, accusative, ablative or instrumental `de` (too): `'yede`.
/// After the genitive that particle would read as the locative of a possessive (`'ında`). `de mi` (`'yedemi`, `'adamı`: to …
/// too?) ends the chain: `'adamım` and `'adamlar` are words. Its `d` is literal: the particle is never `te` or `ta`, so
/// `'sitemi` is a word.
const PLURAL_COPULA: &[Move] = &[("lAr", "lAr", At::End)];
const TOO: &[Move] = &[("DA", "DA", At::End), ("dAmI", "DAmI", At::End)];
const AFTER_PAST: &[Move] = &[("m", "m", At::End), ("n", "n", At::End), ("k", "k", At::End), ("nIz", "nIz", At::End),
                              ("lAr", "lAr", At::End), ("YsA", "YsA", At::Past)];
const AFTER_TOLD: &[Move] = &[("YIm", "YIm", At::End), ("sIn", "sIn", At::End), ("YIz", "YIz", At::End),
                              ("sInIz", "sInIz", At::End), ("lAr", "lAr", At::End), ("DIr", "DIr", At::Definite),
                              ("YDI", "YDI", At::Past), ("YsA", "YsA", At::Past)];
const AFTER_DEFINITE: &[Move] = &[("lAr", "lAr", At::End)];

/// What can follow, the preferred reading first. `glued` (no apostrophe): only what a name takes inside a token.
fn moves(at: At, glued: bool) -> &'static [&'static [Move]] {
    match (at, glued) {
        // `'mi` right after the label is the question word (see `settle`)
        (At::Stem, false) => &[QUESTION, DIMINUTIVE, DERIVATION, PLURAL, POSSESSIVE, CASES, THIRD, COPULA],
        (At::Der, false) => &[DIMINUTIVE, DERIVATION, PLURAL, POSSESSIVE, CASES, THIRD, COPULA],
        (At::Stem | At::Der, true) => &[DIMINUTIVE, PLURAL, POSSESSIVE, CASES, THIRD],
        (At::Plural, false) => &[POSSESSIVE, CASES, THIRD, COPULA],
        (At::Plural, true) => &[POSSESSIVE, CASES, THIRD],
        (At::Possessive, false) => &[CASES, COPULA],
        (At::Possessive, true) => &[CASES],
        (At::Third, _) => &[AFTER_THIRD],
        (At::Case, false) => &[COPULA, QUESTION, PLURAL_COPULA, TOO],
        (At::CaseKi, false) => &[KI, COPULA, QUESTION, PLURAL_COPULA],
        (At::CaseKi, true) => &[KI],
        (At::Ki, false) => &[AFTER_KI, COPULA, QUESTION],
        (At::Ki, true) => &[AFTER_KI],
        (At::Question, false) => &[COPULA],
        (At::Past, false) => &[AFTER_PAST],
        (At::Told, false) => &[AFTER_TOLD],
        (At::Definite, false) => &[AFTER_DEFINITE],
        _ => &[],
    }
}

/// Common words that the grammar reads as a chain that next to no name takes (`din`: you were; `ne`: to your). A word of
/// this list stays as it is. Words that are also an ordinary suffix of a name (`de`, `den`, `in`, `ya`) are not on it, nor
/// are `nede` and `nemi` with their chains: they also read as "to your X too", "to your X?" (`Ayşe'ne`, `Belediyesi'ne`).
/// `ata` (issue #60) is listed and the `D` of `TOO` stays d/t: with a literal `d` a misspelled `'yete` would stay as typed
/// and show that the hidden name ends in a front vowel.
const WORDS: &[&str] = &[
    "ata", "aydın", "ayduk", "aysan", "aytun", "cami", "cici", "cide", "cin", "cindi", "cuda", "cuma", "çami", "deniz", "dik", "diler", "din",
    "dün", "esin", "ince", "insan", "lice", "müdür", "nadir", "ne", "nedir", "nedirler", "neler", "nesin", "nesiniz", "neydi", "neyim",
    "neyiz", "neyken", "neymiş", "neyse", "neydin", "neydiler", "neymişler", "neysek", "neymis", "sak", "sam", "san", "sen", "sina",
    "sizin", "takım", "tim", "tin", "tüm", "tün", "yasin", "yüz", "ünaydın",
];

/// The places of `s` where a match of the template `t` from `i` can end. A buffer letter stands exactly where the letter
/// before it asks for one (`'deydi`, never `'dedi`); right after the apostrophe the stem is unknown and it may be there.
fn ends(t: &[char], s: &[char], i: usize, out: &mut Vec<usize>) {
    let Some((first, rest)) = t.split_first() else {
        out.push(i);
        return;
    };
    let after_vowel = i.checked_sub(1).map(|k| VOWELS.contains(s[k]));
    let (set, needed) = match first {
        'A' => ("ae", Some(true)),
        'I' => ("ıiuü", Some(true)),
        'D' => ("dt", Some(true)),
        'C' => ("cç", Some(true)),
        'K' => ("kğg", Some(true)),
        'Ş' => ("şs", Some(true)),
        'Y' => ("y", after_vowel),
        'N' => ("n", after_vowel),
        'J' => ("ıiuü", after_vowel.map(|v| !v)),
        // `ki` and `gil` in capitals typed with a plain `I`
        'i' => ("iı", Some(true)),
        _ => ("", Some(true)),
    };
    let fits = |c: char| if set.is_empty() { c == *first } else { set.contains(c) };
    // a soft `ğ` only before a vowel (`'ciğim`, never `'çığ`)
    let soft = |k: usize| *first == 'K' && s[k] != 'k' && !s.get(k + 1).map_or(false, |c| VOWELS.contains(*c));
    if needed != Some(false) && s.get(i).map_or(false, |c| fits(*c)) && !soft(i) {
        ends(rest, s, i + 1, out);
    }
    if needed != Some(true) {
        ends(rest, s, i, out);
    }
}

/// The templates to write for the whole of `s` (lower case), or None when it is no suffix. `dead`: per place the states
/// from which the rest was already found to be no suffix, so that no text makes this search long.
fn parse(s: &[char], i: usize, at: At, glued: bool, dead: &mut [u16; MAX_SUFFIX + 1], out: &mut Vec<&'static str>) -> bool {
    if i == s.len() {
        return !matches!(at, At::Stem | At::Third);
    }
    if dead[i] & (1 << at as u16) != 0 {
        return false;
    }
    let mut to = Vec::new();
    for (input, output, next) in moves(at, glued).iter().flat_map(|x| x.iter()) {
        to.clear();
        ends(&input.chars().collect::<Vec<_>>(), s, i, &mut to);
        for j in to.clone() {
            if j > i {
                out.push(output);
                if parse(s, j, *next, glued, dead, out) {
                    return true;
                }
                out.pop();
            }
        }
    }
    dead[i] |= 1 << at as u16;
    false
}

/// The chain of templates as it is written after a word that ends in `sound`
fn realize(chain: &[&str], mut sound: Sound) -> Vec<char> {
    let mut out = Vec::new();
    for t in chain {
        for x in t.chars() {
            let c = match x {
                'A' => Some(sound.a()),
                'I' => Some(sound.i()),
                'D' => Some(if sound.hard { 't' } else { 'd' }),
                'C' => Some(if sound.hard { 'ç' } else { 'c' }),
                'Y' => sound.open.then_some('y'),
                'N' => sound.open.then_some('n'),
                'J' => (!sound.open).then(|| sound.i()),
                c => Some(c),
            };
            if let Some(c) = c {
                sound.add(if c == 'K' { 'k' } else { c });
                out.push(c);
            }
        }
    }
    // the k of a suffix softens before a vowel (`'ciğim`)
    for i in 0..out.len() {
        if out[i] == 'K' {
            out[i] = if out.get(i + 1).map_or(false, |c| VOWELS.contains(*c)) { 'ğ' } else { 'k' };
        }
    }
    out
}

pub(crate) fn lower(c: char) -> char {
    match c {
        'I' => 'ı',
        'İ' => 'i',
        _ => c.to_lowercase().next().unwrap_or(c),
    }
}

fn upper(c: char) -> char {
    match c {
        'i' => 'İ',
        'ı' => 'I',
        _ => c.to_uppercase().next().unwrap_or(c),
    }
}

/// Chains that different stems write alike get one form. `'mı` is the question word, or `my …` as an object after a vowel;
/// `'ımı` is the latter after a consonant, or an accusative with the question word: right after the label all are written as
/// the question word. Further on `'yımı` is written as the possessive (`'ımı`). A third person possessive that the case
/// after it takes in is written as nothing (an empty template) and goes first: what follows it is read as its neighbour.
fn settle(chain: &mut Vec<&'static str>) {
    chain.retain(|t| !t.is_empty());
    if chain.len() > 1 && matches!((chain[0], chain[1]), ("Jm", "YI") | ("YI", "mI")) {
        chain.splice(..2, ["mI"]);
    }
    for i in 1..chain.len() {
        if chain[i - 1] == "YI" && chain[i] == "mI" {
            (chain[i - 1], chain[i]) = ("Jm", "YI");
        }
    }
}

/// Are these letters a suffix that a name can take (without its apostrophe)?
pub fn is_suffix(typed: &[char]) -> bool {
    let low: Vec<char> = typed.iter().map(|c| lower(*c)).collect();
    !low.is_empty() && low.len() <= MAX_SUFFIX && parse(&low, 0, At::Stem, false, &mut [0; MAX_SUFFIX + 1], &mut Vec::new())
}

/// The suffix `typed` as it stands after a label with `sound`, in the case of the typed letters; None when it is no suffix
/// (also a word of `WORDS`, or one in mixed case as a glued `Aradı`)
fn refit(typed: &[char], sound: Sound, glued: bool) -> Option<Vec<char>> {
    let low: Vec<char> = typed.iter().map(|c| lower(*c)).collect();
    let capitals = typed.iter().zip(&low).all(|(a, b)| a != b);
    if typed.is_empty() || typed.len() > MAX_SUFFIX || !(capitals || low == typed)
        || WORDS.iter().any(|w| w.chars().eq(low.iter().copied())) {
        return None;
    }
    let mut chain = Vec::new();
    if !parse(&low, 0, At::Stem, glued, &mut [0; MAX_SUFFIX + 1], &mut chain) {
        return None;
    }
    settle(&mut chain);
    let out = realize(&chain, sound);
    Some(if capitals { out.into_iter().map(upper).collect() } else { out })
}

/// The suffix of the label that ends at `i` (`name`: it stands for a name; `inside`: it is written as inside a token):
/// (its place, what stands there instead)
fn suffix_at(c: &[char], i: usize, sound: Sound, name: bool, inside: bool) -> Option<(usize, usize, Vec<char>)> {
    let apostrophe = |k: usize| c.get(k).map_or(false, |x| APOSTROPHES.contains(*x));
    let letter = |x: char| uni::is_alpha(x) && !APOSTROPHES.contains(x);
    // a backtick before a letter is an apostrophe, not the end of a code span
    let closer = |k: &usize| CLOSERS.contains(c[*k]) && !(c[*k] == '`' && c.get(k + 1).map_or(false, |x| letter(*x)));
    let closers = (i..c.len()).take(MAX_CLOSERS).take_while(closer).count();
    let (a, glued) = if apostrophe(i + closers) {
        (i + closers + 1, false)
    } else if name && c.get(i) == Some(&'-') {
        (i + 1, true)
    } else if name && inside {
        (i, true)
    } else {
        return None;
    };
    let b = a + c[a.min(c.len())..].iter().take(MAX_SUFFIX + 1).take_while(|x| letter(**x)).count();
    let goes_on = c.get(b).map_or(false, |x| uni::is_alnum(*x) || plain::is_mark(*x));
    if b == a || goes_on {
        return None;
    }
    refit(&c[a..b], sound, glued).map(|to| (a, b, to))
}

/// `text` with every suffix after a label rewritten; all other characters are kept. Running it again changes nothing.
pub fn fit(text: String, shapes: &Shapes) -> String {
    if OFF.with(|x| x.get()) {
        return text;
    }
    let s: Vec<char> = text.chars().collect();
    // the suffix is read as a person reads it (issue #37): without hidden characters, with its marks composed
    let p = plain::plain(&s, Form::Composed).unwrap_or_else(|| Plain { c: s.clone(), at: (0..s.len()).collect() });
    let (mut out, mut kept, mut i) = (Vec::new(), 0, 0);
    while i < p.c.len() {
        let Some((end, sound, name)) = shapes.label(&p.c, i) else {
            i += 1;
            continue;
        };
        let inside = p.c[i..end].contains(&'-');
        i = end;
        // the apostrophe stands right after the label, the letters right after it: no hidden character or mark between
        let tight = |a: usize| (end..=a).all(|k| p.at.get(k).map_or(false, |x| *x == p.at[k - 1] + 1));
        if let Some((a, b, to)) = suffix_at(&p.c, end, sound, name, inside).filter(|(a, ..)| tight(*a)) {
            let (from, until) = plain::origin(&s, &p, a, b);
            if s[from..until] != to[..] {
                out.extend_from_slice(&s[kept..from]);
                out.extend(to);
                kept = until;
            }
            i = b;
        }
    }
    if kept == 0 {
        return text;
    }
    out.extend_from_slice(&s[kept..]);
    out.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every chain as every kind of stem writes it gives the one form of the label: so the suffix after a label says
    /// nothing about the name (and a second run changes nothing: the result is the chain on one more stem)
    #[test]
    fn every_stem_gives_every_chain_the_same_form() {
        let heads: [&[&'static str]; 15] = [&[], &["lAr"], &["Jm"], &["lAr", "Jm"], &["JmIz"], &["JnIz"], &["CIK", "Jm"], &["CI"], &["lI"],
                                    &["sIz"], &["lIK"], &["CI", "lIK"], &["gil"], &["CIm"], &["CAKIz"]];
        let tails: [&[&'static str]; 40] = [&[], &["YA"], &["YI"], &["NIn"], &["DA"], &["DAn"], &["YlA"], &["CA"], &["DA", "ki"],
                                    &["NIn", "ki"], &["DA", "ki", "lAr", "DAn"], &["NIn", "ki", "nA"], &["YDI"], &["YmIş"], &["YsA"],
                                    &["Yken"], &["DIr"], &["sIn"], &["sInIz"], &["YIz"], &["YDI", "m"], &["YmIş", "lAr"],
                                    &["DA", "YDI"], &["YlA", "DIr"], &["DA", "YIm"], &["DAn", "YIm"], &["DA", "mI"], &["DAn", "YIz"],
                                    &["DA", "ki", "mI"], &["DA", "lAr"], &["YA", "DA"], &["YI", "DA"], &["DAn", "DA"], &["YlA", "DA"],
                                    &["YI", "mI"], &["DAn", "lAr"], &["YA", "DAmI"], &["YI", "DAmI"], &["DAn", "DAmI"],
                                    &["YlA", "DAmI"]];
        let mut stems = Vec::new();
        for vowel in "aeıioöuü".chars() {
            for (open, hard) in [(true, false), (false, false), (false, true)] {
                stems.push(Sound { vowel, open, hard });
            }
        }
        let labels: Vec<Sound> = ["bir", "iki", "üç", "altı", "dokuz", "kırk", "yüz", "firma"].iter().map(|w| Sound::of(w)).collect();
        let mut wrong = Vec::new();
        for head in heads {
            for tail in tails {
                let chain: Vec<&'static str> = head.iter().chain(tail).copied().collect();
                if chain.is_empty() {
                    continue;
                }
                let mut settled = chain.clone();
                settle(&mut settled);
                for stem in &stems {
                    let typed = realize(&chain, *stem);
                    if WORDS.iter().any(|w| w.chars().eq(typed.iter().copied())) {
                        continue;
                    }
                    for label in &labels {
                        let want = realize(&settled, *label);
                        let got = refit(&typed, *label, false);
                        if got.as_ref() != Some(&want) {
                            wrong.push(format!("{chain:?} typed {:?}: {:?}, expected {:?}", typed.iter().collect::<String>(),
                                               got.map(|x| x.into_iter().collect::<String>()), want.iter().collect::<String>()));
                        }
                    }
                }
            }
        }
        wrong.sort();
        wrong.dedup();
        assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
    }

    /// Whatever is typed after a label: a second run over the result changes nothing
    #[test]
    fn a_second_run_changes_nothing() {
        let letters: Vec<char> = "aeıiudtnylmskrcz".chars().collect();
        let labels: Vec<Sound> = ["bir", "altı", "üç"].iter().map(|w| Sound::of(w)).collect();
        let mut words = vec![Vec::new()];
        for _ in 0..4 {
            words = words.iter().flat_map(|w| letters.iter().map(move |c| {
                let mut x = w.clone();
                x.push(*c);
                x
            })).collect();
            for typed in &words {
                for label in &labels {
                    for glued in [false, true] {
                        if let Some(once) = refit(typed, *label, glued) {
                            let twice = refit(&once, *label, glued).unwrap_or_else(|| once.clone());
                            assert!(twice == once, "{typed:?}: {once:?} then {twice:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_last_word_of_a_number() {
        let word = |n: &str| number_word(&n.chars().collect::<Vec<_>>());
        for (n, want) in [("0", "sıfır"), ("7", "yedi"), ("40", "kırk"), ("300", "yüz"), ("1000", "bin"), ("250000", "bin"),
                          ("1000000", "milyon"), ("2000000000", "milyar"), ("1001", "bir")] {
            assert_eq!(word(n), want, "{n}");
        }
    }
}
