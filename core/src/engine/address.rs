//! Street addresses (issue #32): a street-level address becomes one label. The words come from the language packs (fields
//! `address_*`), this file holds the rule.
//!
//! The text is cut into words and numbers. Two kinds of parts are looked for: a street part, that is a type word with the
//! name or number before it (`Gül Sk.`, `1453 sokak`, `A blok`; English `12 Rose Street`), and a number part (`No:5`,
//! `kat 3`, `3. kat`, `45/B`). Parts that stand next to each other are a chain. A chain is an address when it has
//! enough evidence (`enough`); then the places and the postcode around it go with it. Every step looks at a fixed number of
//! words around a word, so the time grows with the length of the text.
//!
//! The rule only adds a mask: `Anonymizer::masked` masks the text as without it and puts the labels over the result, so
//! names are learned and numbered as before.

use super::patterns::Active;
use super::rx::Rx;
use crate::packs::Pack;
use crate::pystr::*;
use crate::uni;
use std::collections::{HashMap, HashSet};

thread_local! {
    static OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test hook (not reachable through `api::call` or the C ABI): the engine without this rule, as the frozen corpus of
/// tests/parity.rs recorded it.
pub fn off_for_test(off: bool) {
    OFF.with(|x| x.set(off));
}

/// Test hook: the number of addresses in a text under the Turkish pack
pub fn find_for_test(text: &str) -> usize {
    crate::api::with_engine(|e| Ok(e.active.addresses(&cv(text)).len())).unwrap_or(0)
}

/// Test hook: the places of the addresses in a text under the packs of the last chat (characters)
pub fn spans_for_test(text: &str) -> Vec<(usize, usize)> {
    crate::api::with_engine(|e| Ok(e.active.addresses(&cv(text)).iter().map(|f| (f.st, f.en)).collect())).unwrap_or_default()
}

/// How many words of a name before a type word are looked at, how many words may stand between a street and its number,
/// how many places around an address go with it, the longest multi-word entry of a list
const NAME_WORDS: usize = 4;
const BRIDGE: usize = 3;
const PLACES: usize = 6;
const PHRASE: usize = 3;

/// How a type word stands (first two words of an entry of `address_types`: group, form)
#[derive(Clone, Copy, PartialEq, Debug)]
enum Form {
    /// the bare word: 'sokak'
    Full,
    /// with the possessive that a name before it asks for: 'sokağı'
    Own,
    /// an abbreviation: 'mah'
    Short,
    /// an abbreviation that is another word or name too: 'cd', 'sk'
    Loose,
    /// the same, and it needs its dot: 'bul.'
    Dotted,
    /// no street by itself: 'site', 'plaza'
    Weak,
    /// weak, with the possessive that a name before it asks for: 'sitesi'
    WeakOwn,
    /// weak, only capitalised: 'House'
    WeakCap,
    /// weak, and it needs no name: 'köy yolu'
    Bare,
    /// 'blok': its name is a letter or a number
    Block,
    /// the house number stands before the name: 'street'; `FirstCap` only in capitals: 'drive'
    First,
    FirstCap,
}

/// Forms of an entry of `address_numbers`
const BEFORE: u16 = 1; // 'no 5'
const LETTER: u16 = 2; // 'D:5', 'K3'
const AFTER: u16 = 4; // '5 nolu'
const NTH: u16 = 8; // '3. kat'
const WITH: u16 = 16; // stands before such a word: 'kapı no'
const NAMED: u16 = 32; // stands in place of the number: 'zemin kat'
const WHOLE: u16 = 64; // enough by itself: 'P.O. Box 5'
const ORDINAL: u16 = 128; // '5th'
// these two are read by `inside` only: they belong to an address and say nothing by themselves
const INSIDE: u16 = 256; // 'ofis 12', '#4'
const COUNTED: u16 = 512; // 'ikinci kat'
const TENS: u16 = 1024; // 'on' of 'on ikinci kat'

type Group = u8;

/// The word lists of the pack for this rule, in key form
pub struct Address {
    types: HashMap<String, (Group, Form)>,
    numbers: HashMap<String, (Group, u16)>,
    /// first words of the entries that have several
    phrases: HashSet<String>,
    endings: HashSet<String>,
    never: HashSet<String>,
    unnamed: HashSet<String>,
    unnamed_ending: Rx,
    adjective: Rx,
    listing: HashSet<String>,
    titles: HashSet<String>,
    units: HashSet<String>,
    field: HashSet<String>,
    lead: HashSet<String>,
    postcode: Rx,
    /// the group of the house number
    door: Group,
    building: Group,
    flat: Group,
}

impl Address {
    pub fn build(p: &Pack, key: &dyn Fn(&str) -> String) -> Result<Address, String> {
        let set = |f: &str| p.list(f).iter().map(|w| key(w)).collect::<HashSet<String>>();
        let (mut types, mut numbers, mut phrases, mut groups) = (HashMap::new(), HashMap::new(), HashSet::new(), Vec::<String>::new());
        for (field, is_type) in [("address_types", true), ("address_numbers", false)] {
            for line in p.list(field) {
                let words = split_ws(&line);
                if words.len() < 3 {
                    return Err(format!("{field}: {line:?}"));
                }
                let g = groups.iter().position(|x| *x == words[0]).unwrap_or_else(|| {
                    groups.push(words[0].clone());
                    groups.len() - 1
                }) as Group;
                for w in &words[2..] {
                    let k = key(w);
                    if let Some((first, _)) = k.split_once('_') {
                        phrases.insert(first.to_string());
                    }
                    if is_type {
                        let form = match words[1].as_str() {
                            "full" => Form::Full,
                            "own" => Form::Own,
                            "short" => Form::Short,
                            "loose" => Form::Loose,
                            "dotted" => Form::Dotted,
                            "weak" => Form::Weak,
                            "weakown" => Form::WeakOwn,
                            "weakcap" => Form::WeakCap,
                            "bare" => Form::Bare,
                            "block" => Form::Block,
                            "first" => Form::First,
                            "firstcap" => Form::FirstCap,
                            x => return Err(format!("{field}: {x:?}")),
                        };
                        types.entry(k).or_insert((g, form));
                    } else {
                        let form = match words[1].as_str() {
                            "before" => BEFORE,
                            "letter" => LETTER,
                            "after" => AFTER,
                            "nth" => NTH,
                            "with" => WITH,
                            "named" => NAMED,
                            "whole" => WHOLE,
                            "ordinal" => ORDINAL,
                            "inside" => INSIDE,
                            "counted" => COUNTED,
                            "tens" => TENS,
                            x => return Err(format!("{field}: {x:?}")),
                        };
                        numbers.entry(k).or_insert((g, 0)).1 |= form;
                    }
                }
            }
        }
        Ok(Address {
            types, numbers, phrases,
            door: groups.iter().position(|x| x == "door").map_or(Group::MAX - 1, |x| x as Group),
            building: groups.iter().position(|x| x == "building").map_or(Group::MAX - 1, |x| x as Group),
            flat: groups.iter().position(|x| x == "flat").map_or(Group::MAX - 1, |x| x as Group),
            listing: set("address_listing"),
            lead: set("address_lead"),
            endings: set("address_endings"),
            never: set("address_never"),
            unnamed: set("address_unnamed"),
            unnamed_ending: Rx::new(p.s("address_unnamed_ending"))?,
            adjective: Rx::new(p.s("address_adjective"))?,
            titles: set("address_titles"),
            units: set("address_units"),
            field: set("address_field"),
            postcode: Rx::new(p.s("address_postcode"))?,
        })
    }

    /// The entry of `list` for a word, also with a case ending: (entry, letters of the ending)
    fn with_ending<T: Copy>(&self, list: &HashMap<String, T>, k: &str, takes: impl Fn(T) -> bool) -> Option<(T, usize)> {
        if let Some(x) = list.get(k) {
            return Some((*x, 0));
        }
        let cuts: Vec<usize> = k.char_indices().map(|x| x.0).collect();
        // the longest ending first: 'sokağı-nda', not 'sokağın-da'
        (1..=6.min(cuts.len().saturating_sub(2))).rev().find_map(|n| {
            let (stem, end) = k.split_at(cuts[cuts.len() - n]);
            let x = *list.get(stem).filter(|x| takes(**x))?;
            self.endings.contains(end).then_some((x, n))
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Word,
    Num,
    Sign,
}

struct Tok {
    st: usize,
    en: usize,
    kind: Kind,
    line: usize,
    /// key form of a word
    k: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Case {
    Lower,
    Upper,
    Cap,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum What {
    /// `sure`: enough by itself; `plain`: the word before it is hardly a name ('dar sokak'); `listing`: it is none ('lüks sitede')
    Street { sure: bool, plain: bool, weak: bool, numbered: bool, first: bool, listing: bool },
    Number(Val),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Val {
    /// with its word: 'no 5'
    Labelled,
    /// the same before a unit: 'daire 120 m2'
    Unit,
    /// a house number behind the street: '45/B'
    Bare,
    /// belongs to an address only next to its other parts: 'D 3', '2 kat'
    Loose,
    /// belongs to an address and says nothing by itself: 'ofis 12', 'ikinci kat', '#4'
    Inside,
    /// enough by itself: 'P.O. Box 5'
    Whole,
}

/// A part of an address
#[derive(Clone, Debug)]
struct Part {
    /// first and last token (exclusive), without a case ending
    a: usize,
    b: usize,
    /// first token of the name without the words that were added before it
    name: usize,
    /// where the label ends, where the ending after it ends (characters)
    en: usize,
    tail: usize,
    glued: bool,
    group: Group,
    what: What,
}

/// An address of a text
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub st: usize,
    pub en: usize,
    /// where the street name itself starts: before it stand words that may be something else (a person)
    pub name: usize,
    /// a case ending follows without an apostrophe
    pub glued: bool,
}

/// A text during the search
struct Look<'a> {
    a: &'a Active,
    l: &'a Address,
    c: &'a [char],
    t: Vec<Tok>,
}

fn apostrophe(c: char) -> bool {
    matches!(c, '\'' | '\u{2019}' | '\u{2018}' | '\u{2bc}' | '\u{b4}' | '`')
}

fn dash(c: char) -> bool {
    super::patterns::DASH_CH.contains(c)
}

fn tokens(a: &Active, c: &[char]) -> Vec<Tok> {
    let letter = |x: char| (uni::is_alpha(x) || crate::plain::is_mark(x)) && !uni::is_decimal(x);
    let (mut out, mut i, mut line) = (Vec::new(), 0, 0);
    while i < c.len() {
        if c[i] == '\n' {
            line += 1;
        }
        if uni::is_space(c[i]) {
            i += 1;
            continue;
        }
        let kind = if uni::is_decimal(c[i]) { Kind::Num } else if letter(c[i]) { Kind::Word } else { Kind::Sign };
        let mut j = i + 1;
        while j < c.len() && ((kind == Kind::Num && uni::is_decimal(c[j])) || (kind == Kind::Word && letter(c[j]))) {
            j += 1;
        }
        // a longer run is no word of an address
        let k = if kind == Kind::Word && j - i <= 40 { a.key_c(&c[i..j]) } else { String::new() };
        out.push(Tok { st: i, en: j, kind, line, k });
        i = j;
    }
    out
}

impl Look<'_> {
    fn tok(&self, i: usize) -> Option<&Tok> {
        self.t.get(i)
    }

    fn is(&self, i: usize, kind: Kind) -> bool {
        self.tok(i).map_or(false, |t| t.kind == kind)
    }

    /// Is token i the sign `c`?
    fn sign(&self, i: usize, c: impl Fn(char) -> bool) -> bool {
        self.tok(i).map_or(false, |t| t.kind == Kind::Sign && c(self.c[t.st]))
    }

    /// Nothing between tokens i-1 and i
    fn joined(&self, i: usize) -> bool {
        i > 0 && i < self.t.len() && self.t[i - 1].en == self.t[i].st
    }

    fn same_line(&self, i: usize, j: usize) -> bool {
        j < self.t.len() && self.t[i].line == self.t[j].line
    }

    fn len(&self, i: usize) -> usize {
        self.t[i].en - self.t[i].st
    }

    fn case(&self, i: usize) -> Case {
        let w = &self.c[self.t[i].st..self.t[i].en];
        if !uni::is_upper(w[0]) {
            Case::Lower
        } else if w.len() > 1 && w.iter().all(|x| !uni::is_lower(*x)) {
            Case::Upper
        } else {
            Case::Cap
        }
    }

    /// The first letter is a capital
    fn capital(&self, i: usize) -> bool {
        self.is(i, Kind::Word) && self.case(i) != Case::Lower
    }

    /// The part of a name that an apostrophe cuts off ('nin' of `Ali'nin`)
    fn after_apostrophe(&self, i: usize) -> bool {
        i > 0 && self.joined(i) && self.sign(i - 1, apostrophe)
    }

    /// The entry of a word list that starts at token i: (key, token after it). Entries of several words may have dots,
    /// apostrophes and blanks between them.
    fn phrase(&self, i: usize, has: impl Fn(&str) -> bool) -> Option<(String, usize)> {
        let first = &self.tok(i).filter(|t| t.kind == Kind::Word)?.k;
        if self.l.phrases.contains(first) {
            let (mut k, mut j, mut found) = (first.clone(), i, None);
            for _ in 1..PHRASE {
                let mut n = j + 1;
                if self.sign(n, |c| c == '.' || apostrophe(c)) && self.joined(n) {
                    n += 1;
                }
                if !self.is(n, Kind::Word) || !self.same_line(i, n) {
                    break;
                }
                k = format!("{k}_{}", self.t[n].k);
                j = n;
                if has(&k) {
                    found = Some((k.clone(), j + 1));
                }
            }
            if found.is_some() {
                return found;
            }
        }
        Some((first.clone(), i + 1))
    }

    /// The type word at token i: (group, form, token after it, letters of its ending)
    fn type_at(&self, i: usize) -> Option<(Group, Form, usize, usize)> {
        let (k, j) = self.phrase(i, |k| self.l.types.contains_key(k))?;
        let takes = |x: (Group, Form)| !matches!(x.1, Form::Short | Form::Loose | Form::Dotted | Form::First | Form::FirstCap);
        let ((g, f), n) = self.l.with_ending(&self.l.types, &k, takes)?;
        Some((g, f, j, n))
    }

    fn number_word(&self, i: usize) -> Option<(Group, u16, usize, usize)> {
        let (k, j) = self.phrase(i, |k| self.l.numbers.contains_key(k))?;
        let ((g, f), n) = self.l.with_ending(&self.l.numbers, &k, |x| x.1 & (AFTER | NTH) != 0)?;
        (f & !(INSIDE | COUNTED | TENS) != 0).then_some((g, f, j, n))
    }

    /// The word at token i has one of the forms that only `inside` reads
    fn inside_word(&self, i: usize, form: u16) -> bool {
        self.is(i, Kind::Word) && self.l.numbers.get(&self.t[i].k).is_some_and(|x| x.1 & form != 0)
    }

    // ---------------------------------------------------------------- numbers
    /// 'D 3', 'K:2': a letter of the pack with its number, at token i
    fn letter_number(&self, i: usize) -> bool {
        self.is(i, Kind::Word) && self.len(i) == 1 && self.number_word(i).is_some_and(|x| x.1 & LETTER != 0 && self.number_after(x.2).is_some())
    }

    /// The number at token i belongs to the word after it: '2. kat', '3 nolu', '1453. Sokak'
    fn led(&self, i: usize) -> bool {
        let dot = self.sign(i + 1, |c| c == '.') && self.joined(i + 1);
        let j = i + 1 + dot as usize;
        self.is(i, Kind::Num) && self.same_line(i, j)
            && (self.number_word(j).is_some_and(|x| x.1 & if dot { NTH } else { AFTER } != 0)
                || self.type_at(j).is_some_and(|x| dot || x.1 != Form::Block || self.letter_behind(j, x.2).is_none()))
    }

    /// Does another part of an address start at token i? Looks at a few words, so it may be asked for every number. What it
    /// calls (`led`, `block_after`, `letter_behind`) never asks back: the depth does not grow with the text.
    fn part_starts(&self, i: usize) -> bool {
        if self.sign(i, |c| ",/()".contains(c) || dash(c)) || self.led(i)
            || self.is(i, Kind::Num) && self.l.postcode.match_at(self.c, self.t[i].st).is_some() {
            return true;
        }
        if !self.is(i, Kind::Word) {
            return false;
        }
        if let Some((_, form, b, _)) = self.type_at(i) {
            return form == Form::Block && self.letter_behind(i, b).is_some();
        }
        // 'b blok', 'a2 blok'
        if self.len(i) == 1 && (self.block_after(i) || self.joined(i + 1) && self.is(i + 1, Kind::Num) && self.is_block(i + 2)) {
            return true;
        }
        self.number_word(i).is_some() || self.inside_starts(i) || self.near(i) || self.sign(i + 1, |c| c == '/') && self.near(i + 2) || (i + 1..=i + BRIDGE).take_while(|x| self.same_line(i, *x) && self.is(*x, Kind::Word))
            .any(|x| self.type_at(x).is_some_and(|t| !matches!(t.1, Form::Block | Form::First | Form::FirstCap)))
    }

    /// A unit stands at token i ('120 m2', '3 oda'), and no part of an address starts there ('kat 2')
    fn unit(&self, i: usize) -> bool {
        self.is(i, Kind::Word) && self.l.units.contains(&self.t[i].k) && self.numbered(i).is_none()
    }

    /// The number part at token i, also one that says nothing by itself
    fn numbered(&self, i: usize) -> Option<Part> {
        self.number(i).or_else(|| self.inside(i))
    }

    /// The house number at token i ('5', '7/2', '45/B', '12A', '5-7'): (token after it, letters glued to it as an ending)
    fn value(&self, i: usize, digits: usize) -> Option<(usize, usize)> {
        if !self.is(i, Kind::Num) || self.len(i) > digits
            // a piece of a time, a date, a price, a longer number
            || (self.joined(i) && self.sign(i - 1, |c| matches!(c, ',' | '+' | '%' | '\u{20ac}' | '$')))
            || (i > 1 && self.joined(i) && self.joined(i - 1) && self.is(i - 2, Kind::Num))
        {
            return None;
        }
        let mut j = i + 1;
        if self.is(j, Kind::Word) && self.joined(j) {
            // 'no5d:3', 'no5kat2'
            if self.letter_number(j) && self.sign(j + 1, |c| c == ':') || self.len(j) > 1 && self.number_word(j).is_some_and(|x| x.1 & (BEFORE | NTH) != 0) {
                return Some((j, 0));
            }
            // '12B-Blok': the letter is the name of the block
            if self.is_block(j + 2) && self.block_dash(j + 2) {
                return Some((j, 0));
            }
            if self.len(j) > 1 || self.case(j) == Case::Lower && self.sign(j + 1, |c| c == ':') {
                return self.l.endings.contains(&self.t[j].k).then(|| (j, self.len(j)));
            }
            j += 1;
        }
        // '7/2', '7 / B', '12-A'
        for _ in 0..2 {
            let n = j + 1;
            let slash = self.sign(j, |c| c == '/');
            if !(slash || self.sign(j, dash) && self.joined(j) && self.joined(n)) || !self.same_line(i, n) {
                break;
            }
            let short = (self.is(n, Kind::Num) && self.len(n) <= 4) || (self.is(n, Kind::Word) && self.len(n) == 1);
            // 'No 5 / D 3', '5 / 2. kat'
            let other = self.letter_number(n) || self.is(n, Kind::Word) && (self.block_after(n) || self.is_block(n + 2) && self.block_dash(n + 2) || self.joined(n + 1) && self.is(n + 1, Kind::Num)) || self.is(n, Kind::Num) && !(self.joined(j) && self.joined(n)) && self.led(n);
            if !short || other || (self.is(n + 1, Kind::Word) && self.joined(n + 1) && self.len(n + 1) > 1) {
                break;
            }
            j = n + 1;
            if self.is(n, Kind::Num) && self.is(j, Kind::Word) && self.joined(j) && self.len(j) == 1 {
                j += 1;
            }
        }
        // '101 A', but not the flat of '5 D 3', the block of '5 A blok' or a sentence that goes on ('Flat 3 I live')
        // in small letters only before another part of an address: '12 b beşiktaş', 'no 5 b kat 2'
        if self.is(j, Kind::Word) && !self.joined(j) && self.same_line(i, j) && self.len(j) == 1 && !self.letter_number(j)
            && !(self.joined(j + 1) && self.is(j + 1, Kind::Num))
            && !(self.is_block(j + 2) && self.block_dash(j + 2))
            && (!self.same_line(j, j + 1) || self.part_starts(j + 1) || self.capital(j)
            && !(self.same_line(j, j + 1) && (self.sign(j + 1, |c| matches!(c, ':' | '.')) || self.joined(j + 1) && !self.is(j + 1, Kind::Sign)
                 || self.is(j + 1, Kind::Word) && (!self.capital(j + 1) || self.type_at(j + 1).is_some())))) {
            j += 1;
        }
        // '14:30', '45.000', '3,5', the rooms '2+1'
        if self.sign(j, |c| matches!(c, ':' | '.' | ',' | '+')) && self.joined(j) && self.joined(j + 1) && self.is(j + 1, Kind::Num) {
            return None;
        }
        Some((j, 0))
    }

    /// The end of a number part whose last token is before `b`, with a case ending: (end, tail)
    fn tail(&self, b: usize, ending: usize) -> (usize, usize, bool) {
        let last = self.t[b - 1].en;
        if ending > 0 {
            return (last - ending, last, true);
        }
        if self.sign(b, apostrophe) && self.joined(b) && self.is(b + 1, Kind::Word) && self.joined(b + 1) {
            return (last, self.t[b + 1].en, false);
        }
        (last, last, false)
    }

    fn number(&self, i: usize) -> Option<Part> {
        let made = |b: usize, ending: usize, g: Group, v: Val| {
            let (en, tail, glued) = self.tail(b, ending);
            Some(Part { a: i, b, name: i, en, tail, glued, group: g, what: What::Number(v) })
        };
        let part = |b: usize, ending: usize, g: Group, whole: bool| made(b, ending, g, if whole { Val::Whole } else { Val::Labelled });
        if self.is(i, Kind::Num) {
            // '5 nolu daire', '12 numara', '3. kat'
            let (mut j, 0) = self.value(i, 5)? else { return None };
            let nth = self.sign(j, |c| c == '.') && self.joined(j);
            j += nth as usize;
            if !self.same_line(i, j) {
                return None;
            }
            let (g, f, b, n) = self.number_word(j)?;
            if nth && f & NTH != 0 {
                return part(b, n, g, false);
            }
            if !nth && f & AFTER != 0 {
                if n == 0 && self.same_line(i, b) {
                    if let Some((g2, f2, b2, n2)) = self.number_word(b).filter(|x| x.1 & (BEFORE | NTH) != 0 && x.0 != g) {
                        // '5 nolu daire', but '12 numara daire 5'
                        if f2 & BEFORE != 0 && self.number(b).is_none() {
                            return part(b2, n2, g2, false);
                        }
                    }
                }
                // '12 numara 5 ...' is a number before its word only when no number follows
                if f & BEFORE == 0 || self.number_after(b).is_none() {
                    return part(b, n, g, false);
                }
            }
            return None;
        }
        // 'no 5', 'daire no: 3', 'D:5', 'P.O. Box 5'
        if self.after_apostrophe(i) {
            return None;
        }
        let (mut g, mut f, mut j, n) = self.number_word(i)?;
        if i > 0 && self.joined(i) && self.is(i - 1, Kind::Num) && self.len(i) > 1 && self.number_after(j).is_none() {
            return None;
        }
        if n > 0 {
            return None;
        }
        if f & NAMED != 0 {
            let (g, f, b, n) = self.number_word(j).filter(|_| self.same_line(i, j))?;
            return if f & NTH != 0 { part(b, n, g, false) } else { None };
        }
        for _ in 0..2 {
            let at = j + (self.sign(j, |c| c == '.') && self.joined(j)) as usize;
            match self.number_word(at).filter(|_| f & (WITH | BEFORE) != 0 && self.same_line(i, at)) {
                Some((g2, f2, b, 0)) if f2 & (BEFORE | WITH) != 0 => {
                    g = if f & WITH != 0 { g2 } else { g };
                    (f, j) = (f | f2, b);
                }
                _ => break,
            }
        }
        if f & (BEFORE | LETTER | WHOLE) == 0 {
            return None;
        }
        let Some(v) = self.number_after(j) else {
            let (b, v) = self.floor_value(j).filter(|_| f & NTH != 0)?;
            return made(b, 0, g, v);
        };
        if self.sign(v + 1, |c| c == '.') && self.joined(v + 1) && self.same_line(v, v + 2) && self.type_at(v + 2).is_some() {
            return None; // '3 nolu daire 1453. Sokak': the number of the street
        }
        if f & (BEFORE | WHOLE) == 0 && self.t[v].st > self.t[j - 1].en && v == j {
            // 'd 5': a single letter without a colon says nothing by itself
            let (b, n) = self.value(v, 3).filter(|_| !self.led(v))?;
            return made(b + (n > 0) as usize, n, g, Val::Loose);
        }
        let (b, n) = self.value(v, 5)?;
        // 'daire 3. kat' is the third floor, 'daire 3. kat 2' is not
        if n == 0 && b == v + 1 && self.sign(b, |c| c == '.') && self.joined(b) && self.same_line(v, b + 1) {
            if let Some((g2, _, b2, n2)) = self.number_word(b + 1).filter(|x| x.1 & NTH != 0) {
                if self.number_after(b2).filter(|x| !self.led(*x)).and_then(|x| self.value(x, 5)).map_or(true, |x| self.is(x.0, Kind::Word) && self.l.units.contains(&self.t[x.0].k)) {
                    return made(b2, n2, g2, Val::Labelled);
                }
            }
        }
        let b = b + (n > 0) as usize;
        let unit = self.same_line(v, b) && self.is(b, Kind::Word) && self.l.units.contains(&self.t[b].k) && self.number_word(b).map_or(true, |x| self.number_after(x.2).is_none())
            && !self.inside_starts(b);
        made(b, n, g, if f & WHOLE != 0 { Val::Whole } else if unit { Val::Unit } else { Val::Labelled })
    }

    /// Can a part that says nothing by itself start at token i (`inside`)? A short look, for `part_starts`.
    fn inside_starts(&self, i: usize) -> bool {
        if self.sign(i, |c| c == '#') {
            return self.l.numbers.contains_key("#") && self.joined(i + 1) && self.is(i + 1, Kind::Num);
        }
        self.inside_word(i, INSIDE) && (self.number_after(i + 1).is_some() || self.no_word(i + 1).is_some() || self.sign(i + 1, |c| c == ':')
                || self.same_line(i, i + 1) && self.is(i + 1, Kind::Word) && self.len(i + 1) == 1)
            || self.counted(i).is_some_and(|j| self.same_line(i, j) && self.number_word(j).is_some_and(|x| x.1 & NTH != 0))
    }

    /// A number in words at token i, 'ikinci', 'on ikinci', 'yirminci': the token after it
    fn counted(&self, i: usize) -> Option<usize> {
        if self.inside_word(i, COUNTED) {
            return Some(i + 1);
        }
        (self.inside_word(i, TENS) && self.same_line(i, i + 1) && self.inside_word(i + 1, COUNTED)).then_some(i + 2)
    }

    /// 'no' with its number behind the word that ends before token j: 'depo no 3' -> its token
    fn no_word(&self, j: usize) -> Option<usize> {
        let at = j + (self.sign(j, |c| c == '.') && self.joined(j)) as usize;
        (self.same_line(j - 1, at) && self.number_word(at).is_some_and(|x| x.0 == self.l.door && x.1 & BEFORE != 0 && self.number_after(x.2).is_some())).then_some(at)
    }

    /// A part that belongs to an address and says nothing by itself: 'ofis 12', 'dükkan: 2', 'ikinci kat', '2nd floor', '#4',
    /// 'flat b', 'K:Z'. In 'depo no 3' the number is what it is without the word.
    fn inside(&self, i: usize) -> Option<Part> {
        let made = |b: usize, ending: usize| {
            let (en, tail, glued) = self.tail(b, ending);
            Some(Part { a: i, b, name: i, en, tail, glued, group: Group::MAX, what: What::Number(Val::Inside) })
        };
        let hash = |v: usize| self.sign(v, |c| c == '#') && self.inside_starts(v);
        // the number of a shop is none before a unit ('depo 3 araç')
        let value = |v: usize| {
            let (b, n) = self.value(v, 5)?;
            let b = b + (n > 0) as usize;
            let count = self.same_line(v, b) && self.is(b, Kind::Word) && self.number(b).is_none() && !self.inside_starts(b)
                && (self.l.units.contains(&self.t[b].k) || self.a.lists.ilan.contains(&self.t[b].k));
            (!count).then_some((b, n))
        };
        if hash(i) {
            return self.value(i + 1, 5).filter(|x| x.1 == 0).and_then(|x| made(x.0, 0));
        }
        // '2nd floor'
        if self.is(i, Kind::Num) {
            let (_, _, b, n) = self.number_word(i + 2).filter(|x| x.1 & NTH != 0 && self.same_line(i, i + 2) && self.joined(i + 1)
                && self.number_word(i + 1).is_some_and(|y| y.1 & ORDINAL != 0))?;
            return made(b, n);
        }
        if !self.is(i, Kind::Word) || self.after_apostrophe(i) {
            return None;
        }
        if let Some(j) = self.counted(i) {
            let (_, _, b, n) = self.number_word(j).filter(|x| x.1 & NTH != 0 && self.same_line(i, j))?;
            return made(b, n);
        }
        let shop = self.inside_word(i, INSIDE);
        let j = if shop {
            if let Some(mut p) = self.no_word(i + 1).and_then(|at| self.number(at)) {
                (p.a, p.name) = (i, i);
                return Some(p);
            }
            i + 1
        } else {
            self.number_word(i).filter(|x| x.3 == 0 && (x.0 == self.l.flat && x.1 & BEFORE != 0 || x.1 & LETTER != 0 && self.sign(i + 1, |c| c == ':')))?.2
        };
        if let Some(v) = self.number_after(j) {
            let (b, n) = value(v).filter(|_| shop)?;
            return made(b, n);
        }
        let v = j + self.sign(j, |c| matches!(c, '.' | ':')) as usize;
        if !self.same_line(i, v) {
            return None;
        }
        if hash(v) {
            return self.value(v + 1, 5).filter(|x| x.1 == 0).and_then(|x| made(x.0, 0));
        }
        self.flat_letter(v).and_then(|b| made(b, 0))
    }

    /// The letter of a flat at token v, 'flat B', 'apt B2': the token after it. A vowel may be a word ('flat a mess'), so it
    /// needs the end of the line, a sign, a number or another part behind it.
    fn flat_letter(&self, v: usize) -> Option<usize> {
        if !self.is(v, Kind::Word) || self.len(v) != 1 || self.after_apostrophe(v) || self.letter_number(v) || self.block_after(v) || self.sign(v + 1, |c| c == ':') {
            return None;
        }
        let next = v + 1;
        if self.joined(next) && self.is(next, Kind::Num) {
            return Some(next + 1);
        }
        let alone = !self.same_line(v, next) || self.is(next, Kind::Num) || self.is(next, Kind::Sign) && !(self.sign(next, apostrophe) && self.joined(next)) || self.part_starts(next)
            || self.capital(v) && self.capital(next) || self.l.postcode.match_at(self.c, self.t[next].st).is_some();
        (alone || !matches!(self.t[v].k.as_str(), "a" | "e" | "i" | "ı" | "o" | "ö" | "u" | "ü")).then_some(next)
    }

    /// The floor after its word that ends before token j, when it is no plain number: 'Kat:Giriş', 'Kat -1' -> token after it
    fn floor_value(&self, j: usize) -> Option<(usize, Val)> {
        let v = j + self.sign(j, |c| matches!(c, ':' | '.' | '=')) as usize;
        if !self.same_line(j - 1, v) {
            return None;
        }
        if self.sign(v, dash) && self.joined(v + 1) && (v > j || !self.joined(v)) {
            return self.value(v + 1, 2).filter(|x| x.1 == 0).map(|x| (x.0, Val::Labelled));
        }
        // 'Kat:Z', 'Kat: B': a letter behind the colon. It belongs to an address and says nothing by itself.
        if v > j && self.sign(j, |c| c == ':') && self.is(v, Kind::Word) && self.len(v) == 1 && !self.letter_number(v) && !self.block_after(v) {
            return Some((v + 1, Val::Inside));
        }
        let (_, f, b, _) = self.number_word(v).filter(|x| x.1 & NAMED != 0)?;
        let b = self.number_word(b).filter(|x| f & NAMED != 0 && x.1 & NTH != 0 && self.same_line(v, b) && self.number_after(x.2).is_none()).map_or(b, |x| x.2);
        Some((b, if v > j { Val::Labelled } else { Val::Loose }))
    }

    /// '3 kat', 'zemin' right after the number of an address
    fn floor(&self, i: usize) -> Option<Part> {
        if self.is(i, Kind::Word) {
            let (g, _, b, _) = self.number_word(i).filter(|x| x.1 & NAMED != 0)?;
            if self.same_line(i, b) && !self.part_starts(b) {
                return None;
            }
            let (en, tail, glued) = self.tail(b, 0);
            return Some(Part { a: i, b, name: i, en, tail, glued, group: g, what: What::Number(Val::Loose) });
        }
        let (j, 0) = self.value(i, 2)? else { return None };
        let (g, _, b, n) = self.number_word(j).filter(|x| x.1 & NTH != 0 && self.same_line(i, j) && self.number_after(x.2).is_none())?;
        let (en, tail, glued) = self.tail(b, n);
        Some(Part { a: i, b, name: i, en, tail, glued, group: g, what: What::Number(Val::Loose) })
    }

    /// The number after a word that ends before token j: its token, behind a dot or a colon
    fn number_after(&self, j: usize) -> Option<usize> {
        let mut v = j;
        while v < j + 2 && self.sign(v, |c| matches!(c, '.' | ':' | '=')) {
            v += 1;
        }
        (self.is(v, Kind::Num) && j > 0 && self.same_line(j - 1, v)).then_some(v)
    }

    /// The bare house number after a street part that ends before token `b`: 'Barış Caddesi 45/B'
    fn house(&self, b: usize, strict: bool) -> Option<Part> {
        let i = b + self.sign(b, |c| matches!(c, ',' | '.')) as usize;
        if !self.same_line(b.checked_sub(1)?, i) || self.numbered(i).is_some() {
            return None;
        }
        let (mut e, n) = self.value(i, 4)?;
        let mut next = e + (n > 0) as usize;
        e += (n > 0) as usize;
        next += self.sign(next, |c| c == '.') as usize;
        if self.same_line(i, next) && self.is(next, Kind::Word) && !self.after_apostrophe(next) {
            let k = &self.t[next].k;
            if self.type_at(next).is_some_and(|x| x.1 != Form::Block || self.block_letter(next, x.2).is_none()) || self.number_word(next).is_some_and(|x| x.1 & (NAMED | WITH) == 0) && self.numbered(next).is_none() || self.unit(next) || self.a.lists.ilan.contains(k) && self.numbered(next).is_none()
                || (strict && !self.place(next) && self.numbered(next).is_none())
            {
                return None;
            }
        }
        let (en, tail, glued) = self.tail(e, n);
        Some(Part { a: i, b: e, name: i, en, tail, glued, group: Group::MAX, what: What::Number(Val::Bare) })
    }

    // ---------------------------------------------------------------- names and places
    /// A city or district of the place list; in lower case only one that is no other word
    fn place(&self, i: usize) -> bool {
        self.is(i, Kind::Word) && {
            let k = &self.t[i].k;
            self.a.lists.p.contains_key(k) && !self.l.never.contains(k) && (self.capital(i) || (self.a.pure_place(k) && !self.a.everyday_listed(k)))
        }
    }

    /// The same right after an address, where a place that is a surname too is a place: 'gül sokak no 5 çankaya'
    fn near(&self, i: usize) -> bool {
        self.place(i) || self.is(i, Kind::Word) && {
            let k = &self.t[i].k;
            let l = &self.a.lists;
            l.p.contains_key(k) && !l.g.contains(k) && !l.a.contains(k) && !l.c.contains(k) && !self.l.never.contains(k) && !self.a.everyday_listed(k)
        }
    }

    fn listed(&self, k: &str) -> bool {
        self.a.lists.g.contains(k) || self.a.lists.f.contains(k) || self.a.lists.a.contains(k)
    }

    /// The word is hardly a name: an everyday word, a verb form
    fn everyday(&self, i: usize) -> bool {
        let t = &self.t[i];
        !self.listed(&t.k) && !self.a.lists.p.contains_key(&t.k) && !self.l.titles.contains(&t.k)
            && self.a.everyday(&st(&self.c[t.st..t.en]), &t.k)
    }

    /// Can the word stand in front of a street name and belong to it ('Fevzi' of `Fevzi Çakmak Cad.`)?
    fn belongs(&self, i: usize) -> bool {
        let k = &self.t[i].k;
        if self.l.never.contains(k) || self.l.field.contains(k) || self.after_apostrophe(i) || self.a.contact.contains(k) {
            return false;
        }
        if self.place(i) || self.l.titles.contains(k) {
            return true;
        }
        if self.a.everyday_listed(k) || self.a.is_sector(k) || self.a.legal_k.contains(k) || self.a.lists.ilan.contains(k) {
            return false;
        }
        self.listed(k) || !(self.everyday(i) || self.case(i) == Case::Lower && self.a.ordinary(k))
    }

    /// The start of the words before token i that belong to the name; `prev`: the last street part before it
    fn widen(&self, i: usize, prev: Option<&Part>) -> usize {
        let mut j = i;
        // what stands between two parts of one address goes with it
        if let Some(p) = prev.filter(|p| p.tail == p.en) {
            let from = p.b + self.sign(p.b, |c| c == '.') as usize;
            if from <= i && i - from <= BRIDGE && self.same_line(p.a, i)
                && (from..i).all(|x| self.is(x, Kind::Word) && !self.l.never.contains(&self.t[x].k)) {
                return from;
            }
        }
        for _ in 0..NAME_WORDS {
            let Some(mut w) = j.checked_sub(1) else { break };
            // 'M. Kemal', 'Ali-Veli'
            if self.sign(w, |c| c == '.') && w > 0 && self.joined(w)
                && self.is(w - 1, Kind::Word) && (self.len(w - 1) == 1 || self.l.titles.contains(&self.t[w - 1].k)) {
                w -= 1;
                // 'A.Ş.' is the end of a company name
                if w > 1 && self.a.as_.match_at(self.c, self.t[w - 2].st).map_or(false, |m| m.end() >= self.t[w].en) {
                    break;
                }
            } else if self.sign(w, dash) && self.joined(w) && self.joined(w + 1) && w > 0 && self.is(w - 1, Kind::Word) && !self.place(w - 1) {
                w -= 1;
            }
            if !self.is(w, Kind::Word) || !self.same_line(w, i) || self.type_at(w).is_some() || self.number_word(w).map_or(false, |x| x.1 & LETTER == 0)
                || (w > 0 && self.joined(w) && self.is(w - 1, Kind::Num)) || !(self.len(w) == 1 && self.capital(w) || self.belongs(w)) {
                break;
            }
            j = w;
        }
        j
    }

    // ---------------------------------------------------------------- streets
    fn street(&self, i: usize, prev: Option<&Part>) -> Option<Part> {
        let (group, form, b, ending) = self.type_at(i)?;
        // 'B-Blok': the letter of a block with a dash
        let hyphen = form == Form::Block && self.block_dash(i);
        if self.after_apostrophe(i) || (i > 0 && self.joined(i) && self.sign(i - 1, |c| "@/_#-".contains(c)) && !hyphen) {
            return None;
        }
        let (en, tail, glued) = self.tail(b, ending);
        // the n before a case is no part of the ending that is shown ('mahallesi-n-de')
        let en = en + (glued && form == Form::Own && self.c[en] == 'n' || glued && form == Form::Own && self.c[en] == 'N') as usize;
        let glued = glued && en < tail;
        let apostrophe = tail > en && !glued && ending == 0;
        let make = |a: usize, name: usize, sure: bool, plain: bool, numbered: bool| {
            let weak = matches!(form, Form::Weak | Form::WeakOwn | Form::WeakCap | Form::Bare | Form::Block);
            let first = matches!(form, Form::First | Form::FirstCap);
            Some(Part { a, b, name, en, tail, glued, group, what: What::Street { sure: sure && !weak, plain, weak, numbered, first, listing: false } })
        };
        if form == Form::Bare {
            return make(i, i, false, false, false);
        }
        if form == Form::Dotted && !(self.sign(b, |c| c == '.') && i > 0 && (self.is(i - 1, Kind::Sign) || self.belongs(i - 1))) {
            return None;
        }
        if matches!(form, Form::Full | Form::Own | Form::Short | Form::Loose | Form::Dotted) && ending == 0
            && (i == 0 || !self.same_line(i - 1, i) || self.is(i - 1, Kind::Sign)) {
            if let Some(e) = self.named_after(b) {
                let (en, tail, glued) = self.tail(e, 0);
                return Some(Part { a: i, b: e, name: i, en, tail, glued, group,
                                   what: What::Street { sure: false, plain: false, weak: false, numbered: false, first: false, listing: false } });
            }
        }
        // the word or number before it
        let dot = i > 0 && self.sign(i - 1, |c| c == '.') && i > 1 && self.joined(i - 1);
        let p = i.checked_sub(1 + (dot || hyphen) as usize).filter(|p| self.same_line(*p, i));
        if form == Form::Block {
            return self.block(i, b, p, dot).and_then(|(a, e)| {
                let (en, tail, glued) = if e > b { self.tail(e, 0) } else { (en, tail, glued) };
                Some(Part { a, b: e, name: a, en, tail, glued, group,
                            what: What::Street { sure: false, plain: false, weak: true, numbered: false, first: false, listing: false } })
            });
        }
        let p = p?;
        let first = matches!(form, Form::First | Form::FirstCap);
        if self.is(p, Kind::Num) || (!dot && self.number_word(p).map_or(false, |x| x.1 & (AFTER | ORDINAL) != 0) && p > 0 && self.is(p - 1, Kind::Num)) {
            let n = if self.is(p, Kind::Num) { p } else { p - 1 };
            if first {
                return self.house_first(i, form, make).flatten();
            }
            // the '2' of '60 m2 Cadde Üzeri' belongs to its unit
            if n > 0 && self.joined(n) && self.is(n - 1, Kind::Word) {
                return None;
            }
            // '1453/2 sokak'
            let start = if n > 1 && self.sign(n - 1, |c| c == '/') && self.joined(n) && self.is(n - 2, Kind::Num) { n - 2 } else { n };
            if self.len(n) > 5 || (start > 0 && self.joined(start) && self.sign(start - 1, |c| ":.,".contains(c)) && start > 1 && self.is(start - 2, Kind::Num) && self.joined(start - 1)) {
                return None;
            }
            let long = self.len(n) >= 3 || start < n;
            let case = self.case(i);
            let shown = case == Case::Cap || apostrophe || form == Form::Own || matches!(form, Form::Short | Form::Loose | Form::Dotted) && self.sign(b, |c| c == '.');
            let sure = if long { shown || dot || ending > 0 || n < p } else { case == Case::Cap && !matches!(form, Form::Loose | Form::Dotted) || apostrophe };
            return make(start, start, sure, !long && !sure, true);
        }
        if first {
            if let Some(x) = self.house_first(i, form, make) {
                return x;
            }
            if self.is(p, Kind::Word) && self.l.units.contains(&self.t[p].k) {
                return None; // '30 mph road'
            }
        }
        if !self.is(p, Kind::Word) || self.after_apostrophe(p) || self.type_at(p).is_some_and(|x| !matches!(x.1, Form::Weak | Form::WeakOwn | Form::WeakCap))
            || form == Form::WeakCap && !(self.capital(p) && self.capital(i)) {
            return None;
        }
        let (k, case) = (&self.t[p].k, self.case(p));
        if self.l.never.contains(k) || self.l.field.contains(k) || (self.len(p) == 1 && case == Case::Lower)
            || (dot && self.len(p) > 1 && !self.l.titles.contains(k)) || self.number_word(p).is_some_and(|x| x.1 & (BEFORE | AFTER | NTH) != 0) {
            return None;
        }
        // '19 Mayıs Caddesi', '100. Yıl Mah.'
        let before = p.checked_sub(1).map(|x| if self.sign(x, |c| c == '.') { x.saturating_sub(1) } else { x })
            .filter(|n| self.is(*n, Kind::Num) && self.same_line(*n, p) && self.len(*n) <= 3 && !first
                    && (self.a.takvim.contains(k) || *n + 2 == p));
        let named = |x: usize| self.capital(x);
        let both = named(p) && self.capital(i) && !(case == Case::Upper && self.case(i) == Case::Upper && !matches!(form, Form::Short));
        // a shop word is a street name only like the words of `address_unnamed`, when a number follows, or with the
        // possessive or an apostrophe: 'Depo Sokak No 5', 'Depo Sokağı', but 'Satılık Dükkan Cadde Üzeri'
        let hardly = before.is_none() && (self.l.unnamed.contains(k) || self.inside_word(p, INSIDE) && form != Form::Own && !apostrophe
            || (!both && !apostrophe && (self.everyday(p) || (case != Case::Cap && !self.listed(k) && self.l.unnamed_ending.full_s(k)))));
        // 'asansörlü apartmanda', 'Lüks Sitede': a building that has no name. The ending without the possessive says so too
        // ('merkezi konumda sitede', but 'Lale Sitesi'nde'), when no known name stands before it.
        let bare = (group == self.l.building && form != Form::Own || form == Form::Weak) && form != Form::WeakOwn;
        let known = self.listed(k) || self.a.lists.p.contains_key(k);
        // 'Çamlı Apt.', 'Kardelen Plazada': a capitalised word before a capitalised building word is its name, unless the pack
        // lists it as a word of a listing. A readable address weighs more than a label in a listing (issue #32, the decision
        // after review round 4); in a text without capitals the guesses below still say what is no name.
        let titled = both && case == Case::Cap && !self.everyday(p);
        let adjective = self.l.listing.contains(k) || !known && !titled && self.l.adjective.full_s(k);
        let listing = adjective && (bare || form == Form::WeakOwn && self.case(i) != Case::Cap);
        let nameless = listing || bare && ending > 0 && !known && !titled;
        let hardly = hardly || form == Form::Dotted || nameless;
        let sure = !hardly && match form {
            Form::Own => !self.a.is_sector(k),
            Form::Full => both || apostrophe,
            Form::Short => named(p) || self.sign(b, |c| c == '.'),
            Form::Loose => case == Case::Cap && self.case(i) == Case::Cap && self.sign(b, |c| c == '.'),
            _ => false,
        };
        let mut a = match before {
            Some(n) => n,
            None => self.widen(p, prev),
        };
        // the number never stays alone before an English street that counts
        if first && a > 0 && self.is(a - 1, Kind::Num) && self.same_line(a - 1, a) {
            a -= 1;
        }
        // 'Uzun Site Kat 5' has a name, 'lüks sitede' has none
        let mut part = make(a, p, sure, hardly && (nameless || !(both && matches!(form, Form::Weak | Form::WeakOwn | Form::WeakCap))), false)?;
        if let What::Street { listing: l, .. } = &mut part.what {
            *l = listing && ending > 0;
        }
        Some(part)
    }

    /// The name in a field behind the type word that ends before token b, 'Sokak: Gül': the token after it
    fn named_after(&self, b: usize) -> Option<usize> {
        if !self.sign(b, |c| c == ':') || !self.same_line(b, b + 1) {
            return None;
        }
        let mut e = b + 1;
        while e < b + 1 + NAME_WORDS && self.same_line(b, e) && self.is(e, Kind::Word) && self.type_at(e).is_none()
            && self.number_word(e).is_none() && self.belongs(e) {
            e += 1;
        }
        if e == b + 1 && self.is(e, Kind::Num) && self.len(e) <= 5 {
            e += 1;
        }
        (e > b + 1).then_some(e)
    }

    /// A single letter and a dash stand right before the word at token i: 'B-Blok'
    fn block_dash(&self, i: usize) -> bool {
        i > 1 && self.joined(i) && self.joined(i - 1) && self.sign(i - 1, |c| c == '-') && self.is(i - 2, Kind::Word) && self.len(i - 2) == 1
            && !self.after_apostrophe(i - 2)
    }

    fn is_block(&self, i: usize) -> bool {
        self.type_at(i).is_some_and(|x| x.1 == Form::Block)
    }

    /// The letter at token i is the name of a block: 'B blok', but not in '45/B Blok C'
    fn block_after(&self, i: usize) -> bool {
        self.type_at(i + 1).is_some_and(|x| x.1 == Form::Block && self.letter_behind(i + 1, x.2).is_none())
    }

    /// The letter behind the word 'blok' at token i that ends before token b: 'Blok B' -> token after it. A small one only
    /// at the end of the line or before another part of an address.
    fn block_letter(&self, i: usize, b: usize) -> Option<usize> {
        self.letter_behind(i, b).filter(|e| self.capital(e - 1) || !self.same_line(e - 1, *e) || self.part_starts(*e))
    }

    /// The same without a look at what follows the letter
    fn letter_behind(&self, i: usize, b: usize) -> Option<usize> {
        let v = b + self.sign(b, |c| matches!(c, '.' | ':')) as usize;
        (self.same_line(i, v) && self.is(v, Kind::Word) && self.len(v) == 1 && !self.after_apostrophe(v) && !self.letter_number(v)
            && !self.sign(v + 1, |c| matches!(c, ':' | '.')) && !(self.joined(v + 1) && self.is(v + 1, Kind::Num))).then_some(v + 1)
    }

    /// The name of a block: 'A blok', 'B2 blok', '3. blok', 'Lale Blok', 'blok A', 'blok: 3' -> (first token, token after)
    fn block(&self, i: usize, b: usize, p: Option<usize>, dot: bool) -> Option<(usize, usize)> {
        // '18 Blok B', '45/B Blok C': the name stands behind it, and before it the end of another part; 'Lale Blok B' is one
        if let Some(e) = self.block_letter(i, b) {
            let named = p.filter(|p| !dot && self.is(*p, Kind::Word) && self.len(*p) > 1 && self.capital(*p) && self.capital(i) && !self.after_apostrophe(*p)
                                     && !self.l.never.contains(&self.t[*p].k) && self.type_at(*p).is_none() && self.number_word(*p).is_none());
            return Some((named.unwrap_or(i), e));
        }
        if let Some(p) = p {
            let glued = p > 0 && self.joined(p) && self.is(p - 1, Kind::Word) && self.len(p - 1) == 1 && self.is(p, Kind::Num);
            if glued {
                return Some((p - 1, b));
            }
            if self.is(p, Kind::Num) && self.len(p) <= 3 && (dot || self.capital(i)) && !(p > 0 && self.joined(p) && self.sign(p - 1, |c| ":.,/".contains(c))) {
                return Some((p, b));
            }
            if self.is(p, Kind::Word) && !dot && !self.after_apostrophe(p) && !self.l.never.contains(&self.t[p].k) {
                if self.len(p) == 1 {
                    // '12-C blok' is the block C
                    return Some((p, b));
                }
                if self.capital(p) && self.capital(i) && self.case(p) == Case::Cap && !self.l.unnamed.contains(&self.t[p].k)
                    && self.type_at(p).is_none() && self.number_word(p).is_none() {
                    return Some((p, b));
                }
            }
        }
        let v = b + self.sign(b, |c| matches!(c, '.' | ':')) as usize;
        if !self.same_line(i, v) || self.after_apostrophe(v) {
            return None;
        }
        if self.is(v, Kind::Num) && self.number(v).is_none() && self.house(b, true).is_some() {
            return Some((i, v + 1));
        }
        None
    }

    /// '12 Rose Street', '221B Example Road', '221 5th Avenue': the house number stands up to three words before the type.
    /// None: there is no number; Some(None): there is one, and it is no address ('5 main road closures')
    fn house_first(&self, i: usize, form: Form, make: impl Fn(usize, usize, bool, bool, bool) -> Option<Part>) -> Option<Option<Part>> {
        if form == Form::FirstCap && !self.capital(i) {
            return None;
        }
        let (mut j, mut words, mut common, mut title) = (i, 0, false, false);
        let ordinal = |x: usize| self.is(x, Kind::Word) && x > 0 && self.joined(x) && self.is(x - 1, Kind::Num)
            && self.number_word(x).map_or(false, |y| y.1 & ORDINAL != 0);
        loop {
            let mut p = j.checked_sub(1)?;
            let last = p;
            // '12 St. James Street', '12 N. Main Street'
            if words > 0 && p > 0 && self.sign(p, |c| c == '.') && self.joined(p) && self.is(p - 1, Kind::Word)
                && (self.len(p - 1) == 1 || self.type_at(p - 1).is_some() || self.l.titles.contains(&self.t[p - 1].k)) {
                p -= 1;
            }
            if !self.same_line(p, i) {
                return None;
            }
            if ordinal(p) && words < 3 {
                (j, words) = (p - 1, words + 1);
                continue;
            }
            let glued = self.is(p, Kind::Word) && self.len(p) == 1 && p > 0 && self.joined(p) && self.is(p - 1, Kind::Num);
            let n = if glued { p - 1 } else { p };
            if self.is(n, Kind::Num) {
                // '12-14', '3/12'
                let n = if n > 1 && self.sign(n - 1, |c| c == '/' || dash(c)) && self.joined(n) && self.is(n - 2, Kind::Num) { n - 2 } else { n };
                let cut = n > 0 && self.joined(n) && self.sign(n - 1, |c| ":.,+$\u{a3}\u{20ac}".contains(c));
                let none = words == 0 || cut || self.len(n) > 5 || (n > 1 && self.joined(n) && self.is(n - 1, Kind::Num));
                return Some(if none || !self.shown(n, i, common, title) { None } else { make(n, n, true, false, false) });
            }
            // '5 King's Road', '5 Queens' Road'; in small letters the second may be anything ('5 kids' road trip')
            // 'O' of `12 O'Connor Street` is a piece of the name, also where another pack lists 'o' as a word that is no name
            let mut piece = false;
            if self.is(p, Kind::Word) && self.len(p) == 1 && self.after_apostrophe(p) && p > 1 {
                p -= 2;
            } else if self.sign(p, apostrophe) && self.joined(p) && p > 0 {
                p -= 1;
                common |= !self.capital(p);
                piece = self.is(p, Kind::Word) && self.len(p) == 1 && self.joined(p + 1);
            } else if words > 0 && p > 0 && self.sign(p, |c| c == '-') && self.joined(p) && self.joined(p + 1) && self.is(p - 1, Kind::Word) {
                // 'Rose-Marie Street': the dash inside a name
                p -= 1;
            }
            // '5 st mary's road'
            let saint = words > 0 && p + 1 == j && self.sign(j + 1, apostrophe);
            let k = &self.t[p].k;
            // '7 The Grove'
            let the = words == 0 && self.case(p) == Case::Cap && self.case(i) == Case::Cap && p > 0 && self.is(p - 1, Kind::Num);
            if words == 3 || !self.is(p, Kind::Word) || self.l.never.contains(k) && !the && !piece || self.l.units.contains(k) || p == last && !saint && self.type_at(p).is_some_and(|x| x.1 == Form::First && !self.capital(p))
                || (form == Form::FirstCap && !self.capital(p)) {
                return None;
            }
            // an everyday word in lower case, or in a text in capitals, is hardly the name of a street
            let word = self.common(p) && !self.a.lists.g.contains(k);
            common |= word && (self.case(p) == Case::Lower || self.case(p) == Case::Upper && self.case(i) == Case::Upper && self.len(p) > 1);
            title |= word;
            (j, words) = (p, words + 1);
        }
    }

    /// An everyday word of the pack's list
    fn common(&self, i: usize) -> bool {
        self.is(i, Kind::Word) && self.a.lists.c.contains(&self.t[i].k)
    }

    /// Is the number at token n the house number of the street word at token i? Three forms are doubtful and need more
    /// (`evidence`): `common`, an everyday word as the name in small letters ('10 best street food'); a number like a year
    /// ('In 2024 Wall Street crashed'); `title`, such a word in a heading ('10 Best Street Food Spots').
    fn shown(&self, n: usize, i: usize, common: bool, title: bool) -> bool {
        let after = i + 1 + self.sign(i + 1, |c| c == '.') as usize;
        let on = self.same_line(i, after);
        let number: String = st(&self.c[self.t[n].st..self.t[n].en]);
        let year = on && self.len(n) == 4 && (number.starts_with("19") || number.starts_with("20")) && self.is(after, Kind::Word) && self.case(after) == Case::Lower;
        let heading = title && on && self.common(after) && self.case(after) == Case::Cap && !self.place(after) && self.same_line(i, after + 1) && self.capital(after + 1);
        !(common || year || heading) || self.evidence(n, after, on)
    }

    /// What makes a doubtful English street an address: a line of its own; 'at', 'live on', 'Address:' or a flat before it; a
    /// flat, a place or a postcode after it. `after`: the token after the street, `on`: it is on the same line.
    fn evidence(&self, n: usize, after: usize, on: bool) -> bool {
        let lead = |x: usize| self.is(x, Kind::Word) && self.l.lead.contains(&self.t[x].k);
        let start = n == 0 || !self.same_line(n - 1, n);
        if start && !on {
            return true;
        }
        if !start && (lead(n - 1) || n > 1 && self.is(n - 1, Kind::Word) && self.l.never.contains(&self.t[n - 1].k) && lead(n - 2)
            || n > 1 && self.sign(n - 1, |c| c == ':') && self.l.field.contains(&self.t[n - 2].k)) {
            return true;
        }
        // 'Flat 3, 34 church street', 'Rose House, 34 ...'
        if n > 1 && self.t[n].line <= self.t[n - 1].line + 1 {
            let q = n - 1 - self.sign(n - 1, |c| c == ',') as usize;
            let d = q - (q > 0 && self.is(q, Kind::Word) && self.len(q) == 1 && self.joined(q)) as usize;
            if self.is(d, Kind::Num) && (d.saturating_sub(2)..d).any(|x| self.number(x).is_some_and(|p| p.b == q + 1))
                || (q.saturating_sub(4)..=q).any(|x| self.inside(x).is_some_and(|p| p.b == q + 1))
                || self.type_at(q).is_some_and(|x| x.1 == Form::WeakCap) {
                return true;
            }
        }
        let comma = self.sign(after, |c| c == ',');
        let t = after + comma as usize;
        if t >= self.t.len() || self.t[t].line > self.t[after - 1].line + 1 {
            return false;
        }
        self.numbered(t).is_some() || self.near(t) || comma && (self.capital(t) || self.is(t, Kind::Word) && self.a.lists.p.contains_key(&self.t[t].k))
            || (t..t + 4).take_while(|x| self.same_line(t, *x)).any(|x| self.is(x, Kind::Word) && self.l.postcode.match_at(self.c, self.t[x].st).is_some())
    }

    // ---------------------------------------------------------------- chains
    /// Does part `y` continue the address of part `x`?
    fn linked(&self, x: &Part, y: &Part) -> bool {
        let (a, b) = (x.tail, self.t[y.a].st);
        if b < a || matches!(y.what, What::Number(Val::Loose | Val::Inside)) && x.tail > x.en {
            return false;
        }
        let gap = &self.c[a..b];
        let lines = gap.iter().filter(|c| **c == '\n').count();
        if gap.len() <= 12 && lines <= 1 && gap.iter().all(|c| uni::is_space(*c) || dash(*c) || ",;./()|\\*".contains(*c)) {
            return true;
        }
        let from = self.t.partition_point(|t| t.st < a);
        // 'Gül Sokak Kadıköy No 5'
        if lines <= 1 && y.a - from <= 2 * BRIDGE && (from..y.a).any(|i| self.is(i, Kind::Word))
            && (from..y.a).all(|i| self.place(i) && !self.route(i) || self.sign(i, |c| ",/().".contains(c))) {
            return true;
        }
        // 'gül sokak eczanenin yanı no 5'
        let street = matches!(x.what, What::Street { plain: false, weak: false, first: false, .. });
        let number = matches!(y.what, What::Number(Val::Labelled | Val::Unit));
        street && number && lines == 0 && y.a - from <= BRIDGE + 1
            && (from..y.a).all(|i| self.is(i, Kind::Word) && !self.l.never.contains(&self.t[i].k) || self.sign(i, |c| c == ','))
    }

    /// Is the chain an address? `field`: it stands after 'Adres:'
    fn enough(&self, chain: &[Part], field: bool) -> bool {
        // numbers with their word, by group; the house number; any number
        let (mut labelled, mut door, mut any, mut loose) = (Vec::new(), false, false, 0);
        let mut streets: Vec<(Group, bool)> = Vec::new(); // group, it can carry a second one
        let (mut some, mut weak, mut numbered, mut plain_one, mut unnamed, mut doubtful) = (false, false, false, false, false, false);
        for p in chain {
            match p.what {
                What::Number(Val::Whole) | What::Street { sure: true, .. } => return true,
                What::Number(Val::Inside) => {}
                What::Number(v) => {
                    any = true;
                    loose += (v == Val::Loose) as usize;
                    door |= v == Val::Bare || v != Val::Loose && p.group == self.l.door;
                    if v == Val::Labelled && !labelled.contains(&p.group) {
                        labelled.push(p.group);
                    }
                }
                What::Street { plain, weak: w, numbered: n, first, listing, .. } => {
                    some |= !w && !plain;
                    weak |= w && !plain;
                    // a building without a name: 'lüks sitede'
                    unnamed |= plain && (w || p.group == self.l.building);
                    // 'Yeni Apt. kat 2 daire 5' may be one
                    doubtful |= plain && !listing && (w || p.group == self.l.building);
                    plain_one |= plain && !w && p.group != self.l.building;
                    numbered |= n && plain;
                    if !plain && !first {
                        streets.push((p.group, !w || self.type_is_block(p)));
                    }
                }
            }
        }
        let groups = streets.iter().any(|x| x.1) && streets.iter().any(|x| x.0 != streets[0].0);
        // a flat without a street or a building ('3. kat 5 nolu daire') is no address, and a listing has the same words
        (some && (any || field)) || (weak && (!labelled.is_empty() || loose > 1 || field)) || ((plain_one || unnamed) && (door || field)) || groups
            || (doubtful && labelled.len() + loose > 1)
            || (numbered && !streets.is_empty()) || labelled.len() > if field || plain_one { 1 } else { 2 }
    }

    fn type_is_block(&self, p: &Part) -> bool {
        (p.a..p.b).any(|i| self.type_at(i).map_or(false, |x| x.1 == Form::Block))
    }

    /// Is token i the end of a route: a dash or an arrow stands next to it and is no part of a word ('Gebze - Ankara')?
    fn route(&self, i: usize) -> bool {
        let line = |x: char| dash(x) || matches!(x, '>' | '\u{2192}' | '\u{27a1}' | '\u{21d2}' | '\u{279c}' | '\u{2794}');
        self.same_line(i, i + 1) && self.sign(i + 1, line) || i > 0 && self.same_line(i - 1, i) && self.sign(i - 1, line)
    }

    /// The end of the places and the postcode after an address that ends before token `b`: the token after them
    fn after(&self, b: usize) -> usize {
        self.after_from(b, 0)
    }

    /// The same behind `from` places: over all lines together `PLACES` places at most, so the depth is bounded
    fn after_from(&self, mut b: usize, from: usize) -> usize {
        for n in from..PLACES {
            // blanks, a comma, a slash or a new line between them
            let mut i = b + self.sign(b, |c| matches!(c, ',' | '/' | '(' | '.' | '-')) as usize;
            i += (i == b + 1 && self.sign(b, |c| c == '.') && self.sign(i, |c| c == ',' || c == '/')) as usize;
            let Some(t) = self.tok(i) else { break };
            let new_line = t.line != self.t[b - 1].line;
            // a full stop ends the address, the dot of an abbreviation does not ('Gül Sk. Kadıköy', 'Rose St., London')
            let stop = self.sign(b, |c| c == '-') || self.sign(b, |c| c == '.') && i == b + 1 && !self.abbreviated(b - 1);
            if t.line > self.t[b - 1].line + 1 || stop && !self.is(i, Kind::Num) {
                break;
            }
            // 'Gebze Kayseri 24 ton' is a route: the second place belongs to it only when the line ends there
            if n > 0 && i == b && !new_line && self.place(i) && self.same_line(i, i + 1)
                && (self.is(i + 1, Kind::Num) || self.place(i + 1) || self.is(i + 1, Kind::Word) && (self.a.lists.ilan.contains(&self.t[i + 1].k) || self.l.units.contains(&self.t[i + 1].k))) {
                break;
            }
            let slash = self.sign(i - 1, |c| c == '/') && i > b;
            let Some(mut e) = self.place_group(i, slash) else { break };
            // '(Kadıköy)'
            e += (self.sign(b, |c| c == '(') && self.sign(e, |c| c == ')')) as usize;
            if new_line && self.same_line(i, e) {
                // a line that goes on with something else is no part of the address
                let end = self.after_from(e, n + 1);
                if self.same_line(i, end) && !self.sign(end, |c| matches!(c, '.' | ')' | ',')) || self.same_line(i, end + 1) {
                    break;
                }
                return end;
            }
            b = e;
        }
        b
    }

    fn abbreviated(&self, i: usize) -> bool {
        self.type_at(i).map_or(false, |t| matches!(t.1, Form::Short | Form::Loose | Form::Dotted))
    }

    /// A postcode, a place or 'Place/Place' at token i: the token after it
    fn place_group(&self, i: usize, slash: bool) -> Option<usize> {
        let ends = |j: usize| self.after_apostrophe(j + 2) && self.sign(j + 1, apostrophe);
        // up to three capitalised words, then the postcode ('Springfield, IL 62704')
        let (mut j, mut small) = (i, 0);
        for _ in 0..4 {
            let Some(t) = self.tok(j) else { break };
            if let Some(m) = self.l.postcode.match_at(self.c, t.st).filter(|_| small < 1 || t.kind == Kind::Word) {
                let mut e = self.t.partition_point(|x| x.st < m.end());
                if self.is(e, Kind::Word) && self.same_line(j, e) && self.t[e].st > m.end() && (self.l.units.contains(&self.t[e].k) || self.a.lists.ilan.contains(&self.t[e].k) && !self.place(e)) {
                    return None;
                }
                // '34000 Örnekköy'
                if t.kind == Kind::Num && self.is(e, Kind::Word) && self.same_line(j, e) && !self.a.everyday_listed(&self.t[e].k) && !self.route(e)
                    && self.type_at(e).is_none() && (self.capital(e) || !self.same_line(e, e + 1) || !self.is(e + 1, Kind::Word)) {
                    e += 1;
                }
                return Some(e);
            }
            // in small letters one word: 'leeds ls1 4ab'
            small += !self.capital(j) as usize;
            if !self.is(j, Kind::Word) || small > 1 || !self.same_line(i, j) || self.l.never.contains(&t.k) {
                break;
            }
            j += 1;
            j += self.sign(j, |c| c == ',') as usize;
        }
        if !self.is(i, Kind::Word) || self.route(i) && !slash {
            return None;
        }
        // 'Örnekşehir/İstanbul', 'Örnek Mahalle / Örnekşehir'
        for n in 0..3 {
            if !self.is(i + n, Kind::Word) || !self.same_line(i, i + n) || self.type_at(i + n).is_some() || self.l.never.contains(&self.t[i + n].k) {
                break;
            }
            let o = i + n + 2;
            if self.sign(i + n + 1, |c| c == '/') && self.is(o, Kind::Word) && self.same_line(i, o)
                && (self.place(o) || self.place(i + n) || (0..=n).all(|x| self.capital(i + x)) && self.capital(o)) {
                return Some(o + 1);
            }
        }
        // a district that is a name too, before its city at the end of the line: 'kartal istanbul'
        if !slash && !self.near(i) && self.a.lists.p.contains_key(&self.t[i].k) && !self.l.never.contains(&self.t[i].k) && self.near(i + 1)
            && self.same_line(i, i + 1) && !self.same_line(i + 1, i + 2) && !self.route(i + 1) {
            return Some(i + 2);
        }
        (slash && self.capital(i) || self.near(i) && !ends(i)).then_some(i + 1)
    }

    /// The first token of the places before an address, over a comma or a slash: 'Kadıköy, Gül Sokak No 5'; `number`: it
    /// starts with a number, then also over a blank: 'Kadıköy No 5 Gül Sokak'
    fn before(&self, mut a: usize, number: bool) -> usize {
        let from = a;
        if let Some(p) = a.checked_sub(1).filter(|p| number && self.same_line(*p, a) && self.place(*p) && !self.route(*p) && !self.after_apostrophe(*p)) {
            a = p;
        }
        for _ in 0..PLACES {
            let Some(p) = a.checked_sub(2).filter(|_| self.sign(a - 1, |c| c == ',' || c == '/')) else { break };
            if !self.place(p) || !self.same_line(p, a) || self.route(p) || self.after_apostrophe(p) {
                break;
            }
            a = p;
        }
        // '34710 Kadıköy, Gül Sokak No 5': the postcode before the first of these places
        if a < from && a > 0 && self.is(a - 1, Kind::Num) && self.same_line(a - 1, a) && !(a > 1 && self.joined(a - 1))
            && self.l.postcode.match_at(self.c, self.t[a - 1].st).is_some_and(|m| m.end() == self.t[a - 1].en) {
            a -= 1;
        }
        a
    }
}

impl Active {
    /// The street addresses of a text, in its order
    pub fn addresses(&self, c: &[char]) -> Vec<Found> {
        if self.addr.types.is_empty() && self.addr.numbers.is_empty() || OFF.with(|x| x.get()) {
            return Vec::new();
        }
        let s = Look { a: self, l: &self.addr, c, t: tokens(self, c) };
        let mut parts: Vec<Part> = Vec::new();
        // where the text after the last 'Adres:' starts, for every token
        let mut fields: Vec<usize> = Vec::new();
        let mut i = 0;
        while i < s.t.len() {
            if s.is(i, Kind::Word) && self.addr.field.contains(&s.t[i].k) && s.sign(i + 1, |c| c == ':') {
                fields.push(i + 1);
            }
            let from = parts.last().map_or(0, |p| p.b);
            let streets = parts.last().filter(|p| matches!(p.what, What::Street { .. }));
            if let Some(mut p) = s.street(i, streets) {
                // a part that was taken for a number belongs to the street ('A blok 3. Cadde')
                while parts.last().map_or(false, |x| x.b > p.name) {
                    parts.pop();
                }
                p.a = p.a.max(parts.last().map_or(0, |x| x.b));
                let (b, strict) = (p.b, p.tail > p.en || matches!(p.what, What::Street { plain: true, .. })
                    && !s.type_at(p.b - 1).is_some_and(|x| x.1 == Form::Dotted));
                let numbers = matches!(p.what, What::Street { weak: false, first: false, .. });
                i = b;
                let house = (numbers && p.tail == p.en).then(|| s.house(b, strict)).flatten()
                    .or_else(|| if numbers && p.tail > p.en { s.house(s.t.partition_point(|t| t.st < p.tail), true) } else { None });
                parts.push(p);
                if let Some(h) = house {
                    i = h.b;
                    parts.push(h);
                }
                continue;
            }
            if i >= from {
                if let Some(p) = s.numbered(i) {
                    i = p.b.max(i + 1);
                    parts.push(p);
                    continue;
                }
                // 'no 5 3 kat'
                if !s.is(i, Kind::Sign) && parts.last().is_some_and(|p| matches!(p.what, What::Number(_)) && p.tail == p.en && (p.b == i || p.b + 1 == i && s.sign(p.b, |c| c == ','))) {
                    if let Some(p) = s.floor(i) {
                        i = p.b;
                        parts.push(p);
                        continue;
                    }
                }
            }
            i += 1;
        }
        let mut out: Vec<Found> = Vec::new();
        let mut x = 0;
        while x < parts.len() {
            let mut y = x + 1;
            let mut groups: Vec<Group> = Vec::new();
            let street = |p: &Part| matches!(p.what, What::Street { .. });
            groups.extend(street(&parts[x]).then_some(parts[x].group));
            // a second street of the same kind starts another address
            while y < parts.len() && !(street(&parts[y]) && groups.contains(&parts[y].group)) && s.linked(&parts[y - 1], &parts[y]) {
                groups.extend(street(&parts[y]).then_some(parts[y].group));
                y += 1;
            }
            let chain = &parts[x..y];
            x = y;
            let a = chain[0].a;
            let field = fields[..fields.partition_point(|f| *f < a)].last().map_or(false, |f| {
                s.same_line(*f, a) || (!s.same_line(*f, f + 1) && s.t[a].line <= s.t[*f].line + 2 && s.t[f + 1].line == s.t[a].line)
            });
            if !s.enough(chain, field) {
                continue;
            }
            let last = &chain[chain.len() - 1];
            let floor = out.last().map_or(0, |f| f.en);
            let start = s.t[s.before(a, !street(&chain[0]) || s.is(a, Kind::Num))].st.max(floor);
            let (mut en, mut glued) = (last.en, last.glued);
            if last.tail == last.en {
                let e = s.after(last.b);
                if e > last.b {
                    (en, glued) = (s.t[e - 1].en, false);
                } else if s.sign(e, |c| c == '.') && s.joined(e) && s.same_line(e, e + 1) && s.abbreviated(e - 1) {
                    en += 1; // the dot of an abbreviation
                }
            }
            let name = s.t[chain[0].name].st.max(start);
            out.push(Found { st: start, en, name, glued });
            // parts that the places after it covered
            while x < parts.len() && s.t[parts[x].a].st < en {
                x += 1;
            }
        }
        out
    }
}
