//! `pyre`: a regular-expression engine that behaves like CPython 3.12 `re`
//! on `str` patterns.
//!
//! The pattern source is taken verbatim. The parser mirrors
//! `Lib/re/_parser.py` (including its branch factoring and set folding), the
//! compiler mirrors `Lib/re/_compiler.py` (IGNORECASE through
//! `_sre.unicode_tolower` plus `_EXTRA_CASES`, charset optimisation rules),
//! and the matcher is a port of `Modules/_sre/sre_lib.h`: an explicit context
//! stack (no native recursion), the same mark/lastmark bookkeeping, the same
//! zero-width rules for repeats and the same `must_advance` handling for
//! `finditer`/`sub`/`split`. Text is a `&[char]`; every index is a code-point
//! index, like Python.
//!
//! Step budget: a match attempt (one `match`/`fullmatch`/`search` call, all start positions of a search included)
//! may take at most `step_limit()` steps (one per executed instruction, context switch and character consumed by a
//! single-character repeat). An attempt that runs out stops with "no match" and raises the thread's `exhausted` flag;
//! from then on every attempt of the thread returns "no match" at once until `take_exhausted()` clears the flag. The
//! caller that owns the request (`api::call`) reads the flag and turns the whole request into an error: a result
//! computed with a cut-short match never leaves the core (fail closed).
//!
//! Prefilters: before the matcher enters a sub-match (a start position of a search, an alternative of a branch, what
//! follows a single-character repeat) it checks the first character that sub-match needs and a leading `(?<!x)`
//! (`Gate`). A "no" is the result the sub-match would have had, at the cost of one step; results do not depend on it.
//!
//! Request budget: `find_iter`/`sub`/`split` start a new attempt for every match and a request runs many patterns, so
//! the attempts of a request are also summed (`begin_request`/`end_request`). An attempt may take what is left of the
//! request budget, at most `step_limit()`; running out of either ends the same way.
//!
//! Unsupported constructs (back-references, conditionals, atomic groups,
//! possessive quantifiers, `\N{...}`, VERBOSE/ASCII/LOCALE flags) give `Err`.

use crate::uni;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// Default step budget of one match attempt: more than 100 times the largest attempt of the recorded data
/// (`cargo test --release -- --nocapture` prints "pyre max steps" per test; the numbers are in NOTES-port.md).
pub const DEFAULT_STEP_LIMIT: u64 = 5_000_000_000;

/// The step budget of a request in attempt budgets: all attempts of one request together may take this many times the
/// budget of one attempt (`api::call` adds an allowance for the length of a host request).
pub const REQUEST_ATTEMPTS: u64 = 3;

thread_local! {
    static STEP_LIMIT: Cell<u64> = const { Cell::new(DEFAULT_STEP_LIMIT) };
    static EXHAUSTED: Cell<bool> = const { Cell::new(false) };
    static MAX_STEPS: Cell<u64> = const { Cell::new(0) };
    static REQUEST: Cell<Request> = const { Cell::new(Request { limit: u64::MAX, used: 0 }) };
    static MAX_REQUEST: Cell<u64> = const { Cell::new(0) };
}

/// The step account of one request: the sum over all its match attempts and the budget that sum must stay in.
#[derive(Clone, Copy)]
pub struct Request {
    limit: u64,
    used: u64,
}

/// Open the account of a request that may take `limit` steps in all; returns the account it replaces, for
/// `end_request`. Outside of a request the sum is not limited.
pub fn begin_request(limit: u64) -> Request {
    REQUEST.with(|r| r.replace(Request { limit, used: 0 }))
}

/// Close the account of a request and put back the one `begin_request` returned.
pub fn end_request(outer: Request) {
    let used = REQUEST.with(|r| r.replace(outer)).used;
    MAX_REQUEST.with(|x| x.set(x.get().max(used)));
}

fn request_left() -> u64 {
    REQUEST.with(|r| r.get().limit.saturating_sub(r.get().used))
}

/// The largest number of steps one request of this thread took so far, all its attempts together.
pub fn max_request_steps_seen() -> u64 {
    MAX_REQUEST.with(|m| m.get())
}

/// Set the step budget of a match attempt for this thread (0: the default).
pub fn set_step_limit(n: u64) {
    STEP_LIMIT.with(|l| l.set(if n == 0 { DEFAULT_STEP_LIMIT } else { n }));
}

pub fn step_limit() -> u64 {
    STEP_LIMIT.with(|l| l.get())
}

/// Did an attempt of this thread run out of steps since the last call? Clears the flag.
pub fn take_exhausted() -> bool {
    EXHAUSTED.with(|e| e.replace(false))
}

fn exhausted() -> bool {
    EXHAUSTED.with(|e| e.get())
}

/// Put the flag back that `take_exhausted` cleared: for a step that keeps its own account of the flag between two
/// calls of `take_exhausted` (crate::tab, `round`: the messages left out after the last count).
pub(crate) fn set_exhausted() {
    EXHAUSTED.with(|e| e.set(true));
}

/// The largest number of steps one attempt of this thread took so far (a measurement for choosing the default).
pub fn max_steps_seen() -> u64 {
    MAX_STEPS.with(|m| m.get())
}

/// re.IGNORECASE
pub const I: u32 = 2;
/// re.MULTILINE
pub const M: u32 = 8;
/// re.DOTALL
pub const S: u32 = 16;
/// re.UNICODE (the default for str patterns; accepted and ignored)
pub const U: u32 = 32;

const F_TEMPLATE: u32 = 1;
const F_LOCALE: u32 = 4;
const F_VERBOSE: u32 = 64;
const F_DEBUG: u32 = 128;
const F_ASCII: u32 = 256;
const TYPE_FLAGS: u32 = F_ASCII | F_LOCALE | U;
const GLOBAL_FLAGS: u32 = F_DEBUG | F_TEMPLATE;

const MAXREPEAT: u32 = u32::MAX;
const MAXWIDTH: u128 = 1u128 << 64;
const NULL: usize = usize::MAX;

// ---------------------------------------------------------------------------
// parse tree (the subset of sre_parse opcodes we support)

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Cat {
    Digit,
    NotDigit,
    Space,
    NotSpace,
    Word,
    NotWord,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum SetItem {
    Neg,
    Lit(u32),
    Range(u32, u32),
    Cat(Cat),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum AtCode {
    Beginning,
    BeginningLine,
    BeginningString,
    Boundary,
    NonBoundary,
    End,
    EndLine,
    EndString,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RepKind {
    Max,
    Min,
}

#[derive(Clone, Debug)]
enum Node {
    Lit(u32),
    NotLit(u32),
    Any,
    In(Vec<SetItem>),
    At(AtCode),
    Branch(Vec<Vec<Node>>),
    Repeat { kind: RepKind, min: u32, max: u32, body: Vec<Node> },
    Sub { group: Option<usize>, add: u32, del: u32, body: Vec<Node> },
    Assert { neg: bool, behind: bool, body: Vec<Node> },
}

/// Python's tuple equality for parse items: value items compare by value,
/// items holding a SubPattern compare by identity (never equal here).
fn value_eq(a: &Node, b: &Node) -> bool {
    match (a, b) {
        (Node::Lit(x), Node::Lit(y)) => x == y,
        (Node::NotLit(x), Node::NotLit(y)) => x == y,
        (Node::Any, Node::Any) => true,
        (Node::In(x), Node::In(y)) => x == y,
        (Node::At(x), Node::At(y)) => x == y,
        _ => false,
    }
}

fn getwidth(nodes: &[Node]) -> (u128, u128) {
    let mut lo: u128 = 0;
    let mut hi: u128 = 0;
    for n in nodes {
        match n {
            Node::Branch(alts) => {
                let mut i = MAXWIDTH;
                let mut j = 0;
                for a in alts {
                    let (l, h) = getwidth(a);
                    i = i.min(l);
                    j = j.max(h);
                }
                lo = lo.saturating_add(i);
                hi = hi.saturating_add(j);
            }
            Node::Sub { body, .. } => {
                let (i, j) = getwidth(body);
                lo = lo.saturating_add(i);
                hi = hi.saturating_add(j);
            }
            Node::Repeat { min, max, body, .. } => {
                let (i, j) = getwidth(body);
                lo = lo.saturating_add(i.saturating_mul(*min as u128));
                if *max == MAXREPEAT && j != 0 {
                    hi = MAXWIDTH;
                } else {
                    hi = hi.saturating_add(j.saturating_mul(*max as u128));
                }
            }
            Node::Lit(_) | Node::NotLit(_) | Node::Any | Node::In(_) => {
                lo = lo.saturating_add(1);
                hi = hi.saturating_add(1);
            }
            Node::At(_) | Node::Assert { .. } => {}
        }
    }
    (lo.min(MAXWIDTH), hi.min(MAXWIDTH))
}

// ---------------------------------------------------------------------------
// tokenizer (Lib/re/_parser.py Tokenizer)

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tk {
    Ch(char),
    Esc(char),
}

struct Source<'a> {
    s: &'a [char],
    index: usize,
    next: Option<Tk>,
}

type PResult<T> = Result<T, String>;

impl<'a> Source<'a> {
    fn new(s: &'a [char]) -> PResult<Self> {
        let mut src = Source { s, index: 0, next: None };
        src.advance()?;
        Ok(src)
    }
    fn advance(&mut self) -> PResult<()> {
        let index = self.index;
        if index >= self.s.len() {
            self.next = None;
            return Ok(());
        }
        let ch = self.s[index];
        if ch == '\\' {
            if index + 1 >= self.s.len() {
                return Err("bad escape (end of pattern)".into());
            }
            self.next = Some(Tk::Esc(self.s[index + 1]));
            self.index = index + 2;
        } else {
            self.next = Some(Tk::Ch(ch));
            self.index = index + 1;
        }
        Ok(())
    }
    fn is(&self, c: char) -> bool {
        self.next == Some(Tk::Ch(c))
    }
    fn matches(&mut self, c: char) -> PResult<bool> {
        if self.is(c) {
            self.advance()?;
            Ok(true)
        } else {
            Ok(false)
        }
    }
    fn get(&mut self) -> PResult<Option<Tk>> {
        let this = self.next;
        self.advance()?;
        Ok(this)
    }
    fn next_ch_in(&self, set: &str) -> Option<char> {
        match self.next {
            Some(Tk::Ch(c)) if set.contains(c) => Some(c),
            _ => None,
        }
    }
    fn getwhile(&mut self, n: usize, set: &str) -> PResult<String> {
        let mut out = String::new();
        for _ in 0..n {
            match self.next_ch_in(set) {
                Some(c) => {
                    out.push(c);
                    self.advance()?;
                }
                None => break,
            }
        }
        Ok(out)
    }
    fn getuntil(&mut self, term: char, name: &str) -> PResult<String> {
        let mut out = String::new();
        loop {
            let c = self.get()?;
            match c {
                None => {
                    if out.is_empty() {
                        return Err(format!("missing {}", name));
                    }
                    return Err(format!("missing {}, unterminated name", term));
                }
                Some(Tk::Ch(c)) if c == term => {
                    if out.is_empty() {
                        return Err(format!("missing {}", name));
                    }
                    break;
                }
                Some(Tk::Ch(c)) => out.push(c),
                Some(Tk::Esc(c)) => {
                    out.push('\\');
                    out.push(c);
                }
            }
        }
        Ok(out)
    }
    fn tell(&self) -> usize {
        self.index
            - match self.next {
                None => 0,
                Some(Tk::Ch(_)) => 1,
                Some(Tk::Esc(_)) => 2,
            }
    }
    fn seek(&mut self, index: usize) -> PResult<()> {
        self.index = index;
        self.advance()
    }
}

const SPECIAL_CHARS: &str = ".\\[{()*+?^$|";
const DIGITS: &str = "0123456789";
const OCTDIGITS: &str = "01234567";
const HEXDIGITS: &str = "0123456789abcdefABCDEF";

struct PState {
    flags: u32,
    groupdict: Vec<(String, usize)>,
    groups: usize, // including group 0
}

impl PState {
    fn opengroup(&mut self, name: Option<String>) -> PResult<usize> {
        let gid = self.groups;
        self.groups += 1;
        if let Some(name) = name {
            if let Some((_, ogid)) = self.groupdict.iter().find(|(n, _)| *n == name) {
                return Err(format!(
                    "redefinition of group name {:?} as group {}; was group {}",
                    name, gid, ogid
                ));
            }
            self.groupdict.push((name, gid));
        }
        Ok(gid)
    }
}

fn is_identifier(name: &str) -> bool {
    let mut it = name.chars();
    match it.next() {
        Some(c) if c == '_' || uni::is_alpha(c) => {}
        _ => return false,
    }
    it.all(|c| c == '_' || uni::is_alnum(c))
}

enum Esc {
    Lit(u32),
    Cat(Cat),
    At(AtCode),
}

fn hexval(s: &str) -> u32 {
    u32::from_str_radix(s, 16).unwrap_or(0)
}

fn category_escape(c: char) -> Option<Esc> {
    Some(match c {
        'A' => Esc::At(AtCode::BeginningString),
        'b' => Esc::At(AtCode::Boundary),
        'B' => Esc::At(AtCode::NonBoundary),
        'd' => Esc::Cat(Cat::Digit),
        'D' => Esc::Cat(Cat::NotDigit),
        's' => Esc::Cat(Cat::Space),
        'S' => Esc::Cat(Cat::NotSpace),
        'w' => Esc::Cat(Cat::Word),
        'W' => Esc::Cat(Cat::NotWord),
        'Z' => Esc::At(AtCode::EndString),
        _ => return None,
    })
}

fn simple_escape(c: char) -> Option<u32> {
    Some(match c {
        'a' => 7,
        'b' => 8,
        'f' => 12,
        'n' => 10,
        'r' => 13,
        't' => 9,
        'v' => 11,
        '\\' => 92,
        _ => return None,
    })
}

/// Shared tail of `_escape` / `_class_escape`: \x \u \U \N.
fn hex_escape(src: &mut Source, c: char) -> PResult<Option<u32>> {
    match c {
        'x' => {
            let d = src.getwhile(2, HEXDIGITS)?;
            if d.len() != 2 {
                return Err(format!("incomplete escape \\x{}", d));
            }
            Ok(Some(hexval(&d)))
        }
        'u' => {
            let d = src.getwhile(4, HEXDIGITS)?;
            if d.len() != 4 {
                return Err(format!("incomplete escape \\u{}", d));
            }
            Ok(Some(hexval(&d)))
        }
        'U' => {
            let d = src.getwhile(8, HEXDIGITS)?;
            if d.len() != 8 {
                return Err(format!("incomplete escape \\U{}", d));
            }
            let v = hexval(&d);
            if v > 0x10FFFF {
                return Err(format!("bad escape \\U{}", d));
            }
            Ok(Some(v))
        }
        'N' => Err("unsupported: named unicode escape \\N{...}".into()),
        _ => Ok(None),
    }
}

fn class_escape(src: &mut Source, c: char) -> PResult<Esc> {
    if let Some(v) = simple_escape(c) {
        return Ok(Esc::Lit(v));
    }
    if let Some(Esc::Cat(cat)) = category_escape(c) {
        return Ok(Esc::Cat(cat));
    }
    if let Some(v) = hex_escape(src, c)? {
        return Ok(Esc::Lit(v));
    }
    if OCTDIGITS.contains(c) {
        let mut e = String::new();
        e.push(c);
        e.push_str(&src.getwhile(2, OCTDIGITS)?);
        let v = u32::from_str_radix(&e, 8).unwrap_or(0);
        if v > 0o377 {
            return Err(format!("octal escape value \\{} outside of range 0-0o377", e));
        }
        return Ok(Esc::Lit(v));
    }
    if DIGITS.contains(c) || c.is_ascii_alphabetic() {
        return Err(format!("bad escape \\{}", c));
    }
    Ok(Esc::Lit(c as u32))
}

fn escape(src: &mut Source, c: char) -> PResult<Esc> {
    if let Some(e) = category_escape(c) {
        return Ok(e);
    }
    if let Some(v) = simple_escape(c) {
        return Ok(Esc::Lit(v));
    }
    if let Some(v) = hex_escape(src, c)? {
        return Ok(Esc::Lit(v));
    }
    if c == '0' {
        let mut e = String::from("0");
        e.push_str(&src.getwhile(2, OCTDIGITS)?);
        return Ok(Esc::Lit(u32::from_str_radix(&e, 8).unwrap_or(0)));
    }
    if DIGITS.contains(c) {
        let mut e = String::new();
        e.push(c);
        if let Some(d) = src.next_ch_in(DIGITS) {
            src.advance()?;
            e.push(d);
            if OCTDIGITS.contains(c) && OCTDIGITS.contains(d) {
                if let Some(d3) = src.next_ch_in(OCTDIGITS) {
                    src.advance()?;
                    e.push(d3);
                    let v = u32::from_str_radix(&e, 8).unwrap_or(0);
                    if v > 0o377 {
                        return Err(format!(
                            "octal escape value \\{} outside of range 0-0o377",
                            e
                        ));
                    }
                    return Ok(Esc::Lit(v));
                }
            }
        }
        return Err(format!("unsupported: group reference \\{}", e));
    }
    if c.is_ascii_alphabetic() {
        return Err(format!("bad escape \\{}", c));
    }
    Ok(Esc::Lit(c as u32))
}

fn uniq(items: Vec<SetItem>) -> Vec<SetItem> {
    let mut seen = HashSet::new();
    items.into_iter().filter(|x| seen.insert(*x)).collect()
}

fn parse_sub(src: &mut Source, st: &mut PState, nested: usize) -> PResult<Vec<Node>> {
    let mut items: Vec<Vec<Node>> = Vec::new();
    loop {
        let first = nested == 0 && items.is_empty();
        items.push(parse(src, st, nested + 1, first)?);
        if !src.matches('|')? {
            break;
        }
    }
    if items.len() == 1 {
        return Ok(items.pop().unwrap());
    }
    let mut sub: Vec<Node> = Vec::new();
    // common prefix
    loop {
        let mut prefix: Option<&Node> = None;
        let mut all = true;
        for item in &items {
            if item.is_empty() {
                all = false;
                break;
            }
            match prefix {
                None => prefix = Some(&item[0]),
                Some(p) => {
                    if !value_eq(&item[0], p) {
                        all = false;
                        break;
                    }
                }
            }
        }
        if all {
            let p = items[0][0].clone();
            for item in items.iter_mut() {
                item.remove(0);
            }
            sub.push(p);
            continue;
        }
        break;
    }
    // branch of single characters -> set
    let mut set = Vec::new();
    let mut ok = true;
    for item in &items {
        if item.len() != 1 {
            ok = false;
            break;
        }
        match &item[0] {
            Node::Lit(c) => set.push(SetItem::Lit(*c)),
            Node::In(v) if v[0] != SetItem::Neg => set.extend(v.iter().copied()),
            _ => {
                ok = false;
                break;
            }
        }
    }
    if ok {
        sub.push(Node::In(uniq(set)));
        return Ok(sub);
    }
    sub.push(Node::Branch(items));
    Ok(sub)
}

fn parse_flags(src: &mut Source, st: &mut PState, first_char: char) -> PResult<Option<(u32, u32)>> {
    let flag_of = |c: char| -> Option<u32> {
        Some(match c {
            'i' => I,
            'L' => F_LOCALE,
            'm' => M,
            's' => S,
            'x' => F_VERBOSE,
            'a' => F_ASCII,
            't' => F_TEMPLATE,
            'u' => U,
            _ => return None,
        })
    };
    let mut add = 0u32;
    let mut del = 0u32;
    let mut ch = Some(Tk::Ch(first_char));
    if first_char != '-' {
        loop {
            let c = match ch {
                Some(Tk::Ch(c)) => c,
                _ => unreachable!(),
            };
            if c == 'L' {
                return Err("bad inline flags: cannot use 'L' flag with a str pattern".into());
            }
            let flag = flag_of(c).unwrap();
            add |= flag;
            if flag & TYPE_FLAGS != 0 && (add & TYPE_FLAGS) != flag {
                return Err("bad inline flags: flags 'a', 'u' and 'L' are incompatible".into());
            }
            ch = src.get()?;
            match ch {
                None => return Err("missing -, : or )".into()),
                Some(Tk::Ch(c)) if ")-:".contains(c) => break,
                Some(Tk::Ch(c)) if flag_of(c).is_some() => continue,
                _ => return Err("unknown flag or missing -, : or )".into()),
            }
        }
    }
    if ch == Some(Tk::Ch(')')) {
        st.flags |= add;
        return Ok(None);
    }
    if add & GLOBAL_FLAGS != 0 {
        return Err("bad inline flags: cannot turn on global flag".into());
    }
    if ch == Some(Tk::Ch('-')) {
        ch = src.get()?;
        match ch {
            Some(Tk::Ch(c)) if flag_of(c).is_some() => {}
            None => return Err("missing flag".into()),
            _ => return Err("unknown flag or missing flag".into()),
        }
        loop {
            let c = match ch {
                Some(Tk::Ch(c)) => c,
                _ => unreachable!(),
            };
            let flag = flag_of(c).unwrap();
            if flag & TYPE_FLAGS != 0 {
                return Err("bad inline flags: cannot turn off flags 'a', 'u' and 'L'".into());
            }
            del |= flag;
            ch = src.get()?;
            match ch {
                None => return Err("missing :".into()),
                Some(Tk::Ch(':')) => break,
                Some(Tk::Ch(c)) if flag_of(c).is_some() => continue,
                _ => return Err("unknown flag or missing :".into()),
            }
        }
    }
    if del & GLOBAL_FLAGS != 0 {
        return Err("bad inline flags: cannot turn off global flag".into());
    }
    if add & del != 0 {
        return Err("bad inline flags: flag turned on and off".into());
    }
    Ok(Some((add, del)))
}

fn parse(src: &mut Source, st: &mut PState, nested: usize, first: bool) -> PResult<Vec<Node>> {
    let mut sp: Vec<Node> = Vec::new();
    loop {
        let this = match src.next {
            None => break,
            Some(t) => t,
        };
        if this == Tk::Ch('|') || this == Tk::Ch(')') {
            break;
        }
        src.advance()?;
        let c = match this {
            Tk::Esc(e) => {
                match escape(src, e)? {
                    Esc::Lit(v) => sp.push(Node::Lit(v)),
                    Esc::Cat(cat) => sp.push(Node::In(vec![SetItem::Cat(cat)])),
                    Esc::At(a) => sp.push(Node::At(a)),
                }
                continue;
            }
            Tk::Ch(c) => c,
        };
        if !SPECIAL_CHARS.contains(c) {
            sp.push(Node::Lit(c as u32));
        } else if c == '[' {
            let mut set: Vec<SetItem> = Vec::new();
            let negate = src.matches('^')?;
            loop {
                let this = match src.get()? {
                    None => return Err("unterminated character set".into()),
                    Some(t) => t,
                };
                if this == Tk::Ch(']') && !set.is_empty() {
                    break;
                }
                let code1 = match this {
                    Tk::Esc(e) => class_escape(src, e)?,
                    Tk::Ch(ch) => Esc::Lit(ch as u32),
                };
                if src.matches('-')? {
                    let that = match src.get()? {
                        None => return Err("unterminated character set".into()),
                        Some(t) => t,
                    };
                    if that == Tk::Ch(']') {
                        match code1 {
                            Esc::Cat(cat) => set.push(SetItem::Cat(cat)),
                            Esc::Lit(v) => set.push(SetItem::Lit(v)),
                            Esc::At(_) => unreachable!(),
                        }
                        set.push(SetItem::Lit('-' as u32));
                        break;
                    }
                    let code2 = match that {
                        Tk::Esc(e) => class_escape(src, e)?,
                        Tk::Ch(ch) => Esc::Lit(ch as u32),
                    };
                    match (code1, code2) {
                        (Esc::Lit(lo), Esc::Lit(hi)) => {
                            if hi < lo {
                                return Err("bad character range".into());
                            }
                            set.push(SetItem::Range(lo, hi));
                        }
                        _ => return Err("bad character range".into()),
                    }
                } else {
                    match code1 {
                        Esc::Cat(cat) => set.push(SetItem::Cat(cat)),
                        Esc::Lit(v) => set.push(SetItem::Lit(v)),
                        Esc::At(_) => unreachable!(),
                    }
                }
            }
            let mut set = uniq(set);
            if set.len() == 1 {
                if let SetItem::Lit(v) = set[0] {
                    sp.push(if negate { Node::NotLit(v) } else { Node::Lit(v) });
                    continue;
                }
            }
            if negate {
                set.insert(0, SetItem::Neg);
            }
            sp.push(Node::In(set));
        } else if "*+?{".contains(c) {
            let here = src.tell();
            let (min, max);
            match c {
                '?' => {
                    min = 0;
                    max = 1;
                }
                '*' => {
                    min = 0;
                    max = MAXREPEAT;
                }
                '+' => {
                    min = 1;
                    max = MAXREPEAT;
                }
                _ => {
                    if src.is('}') {
                        sp.push(Node::Lit('{' as u32));
                        continue;
                    }
                    let mut lo = String::new();
                    let mut hi = String::new();
                    while let Some(d) = src.next_ch_in(DIGITS) {
                        src.advance()?;
                        lo.push(d);
                    }
                    if src.matches(',')? {
                        while let Some(d) = src.next_ch_in(DIGITS) {
                            src.advance()?;
                            hi.push(d);
                        }
                    } else {
                        hi = lo.clone();
                    }
                    if !src.matches('}')? {
                        sp.push(Node::Lit('{' as u32));
                        src.seek(here)?;
                        continue;
                    }
                    let num = |s: &str| -> PResult<u32> {
                        let mut v: u128 = 0;
                        for d in s.chars() {
                            v = (v * 10 + d.to_digit(10).unwrap() as u128).min(1u128 << 40);
                        }
                        if v >= MAXREPEAT as u128 {
                            return Err("the repetition number is too large".into());
                        }
                        Ok(v as u32)
                    };
                    let mn = if lo.is_empty() { 0 } else { num(&lo)? };
                    let mx = if hi.is_empty() { MAXREPEAT } else { num(&hi)? };
                    if !hi.is_empty() && mx < mn {
                        return Err("min repeat greater than max repeat".into());
                    }
                    min = mn;
                    max = mx;
                }
            }
            let item = match sp.pop() {
                None => return Err("nothing to repeat".into()),
                Some(Node::At(_)) => return Err("nothing to repeat".into()),
                Some(Node::Repeat { .. }) => return Err("multiple repeat".into()),
                Some(n) => n,
            };
            let body = match item {
                Node::Sub { group: None, add: 0, del: 0, body } => body,
                other => vec![other],
            };
            let kind = if src.matches('?')? {
                RepKind::Min
            } else if src.is('+') {
                return Err("unsupported: possessive quantifier".into());
            } else {
                RepKind::Max
            };
            sp.push(Node::Repeat { kind, min, max, body });
        } else if c == '.' {
            sp.push(Node::Any);
        } else if c == '(' {
            let mut capture = true;
            let mut name: Option<String> = None;
            let mut add = 0;
            let mut del = 0;
            if src.matches('?')? {
                let ch = match src.get()? {
                    None => return Err("unexpected end of pattern".into()),
                    Some(Tk::Esc(e)) => return Err(format!("unknown extension ?\\{}", e)),
                    Some(Tk::Ch(ch)) => ch,
                };
                if ch == 'P' {
                    if src.matches('<')? {
                        let n = src.getuntil('>', "group name")?;
                        if !is_identifier(&n) {
                            return Err(format!("bad character in group name {:?}", n));
                        }
                        name = Some(n);
                    } else if src.is('=') {
                        return Err("unsupported: named back-reference (?P=...)".into());
                    } else {
                        return Err("unknown extension ?P".into());
                    }
                } else if ch == ':' {
                    capture = false;
                } else if ch == '#' {
                    loop {
                        match src.get()? {
                            None => return Err("missing ), unterminated comment".into()),
                            Some(Tk::Ch(')')) => break,
                            _ => {}
                        }
                    }
                    continue;
                } else if ch == '=' || ch == '!' || ch == '<' {
                    let mut kind = ch;
                    let mut behind = false;
                    if ch == '<' {
                        kind = match src.get()? {
                            None => return Err("unexpected end of pattern".into()),
                            Some(Tk::Ch(k)) if k == '=' || k == '!' => k,
                            _ => return Err("unknown extension ?<".into()),
                        };
                        behind = true;
                    }
                    let p = parse_sub(src, st, nested + 1)?;
                    if !src.matches(')')? {
                        return Err("missing ), unterminated subpattern".into());
                    }
                    sp.push(Node::Assert { neg: kind == '!', behind, body: p });
                    continue;
                } else if ch == '(' {
                    return Err("unsupported: conditional group".into());
                } else if ch == '>' {
                    return Err("unsupported: atomic group".into());
                } else if "iLmsxatu-".contains(ch) {
                    match parse_flags(src, st, ch)? {
                        None => {
                            if !first || !sp.is_empty() {
                                return Err("global flags not at the start of the expression".into());
                            }
                            continue;
                        }
                        Some((a, d)) => {
                            add = a;
                            del = d;
                            capture = false;
                        }
                    }
                } else {
                    return Err(format!("unknown extension ?{}", ch));
                }
            }
            if (add | st.flags) & (F_VERBOSE | F_ASCII | F_TEMPLATE) != 0 {
                return Err("unsupported flag (x, a or t)".into());
            }
            let group = if capture { Some(st.opengroup(name)?) } else { None };
            let p = parse_sub(src, st, nested + 1)?;
            if !src.matches(')')? {
                return Err("missing ), unterminated subpattern".into());
            }
            sp.push(Node::Sub { group, add, del, body: p });
        } else if c == '^' {
            sp.push(Node::At(AtCode::Beginning));
        } else if c == '$' {
            sp.push(Node::At(AtCode::End));
        } else {
            // ')' and '|' are handled above
            return Err(format!("unexpected {}", c));
        }
    }
    // unpack non-capturing groups without flags
    let mut out = Vec::with_capacity(sp.len());
    for n in sp {
        match n {
            Node::Sub { group: None, add: 0, del: 0, body } => out.extend(body),
            other => out.push(other),
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// compiled program

/// Code points below this (Latin with the Turkish letters) are answered from a bit map.
const LOW: u32 = 0x180;
type Low = [u64; (LOW / 64) as usize];

#[inline]
fn low_has(low: &Low, ch: u32) -> bool {
    low[(ch >> 6) as usize] & (1 << (ch & 63)) != 0
}

fn low_of(f: impl Fn(u32) -> bool) -> Low {
    let mut low = Low::default();
    (0..LOW).filter(|&c| f(c)).for_each(|c| low_set(&mut low, c));
    low
}

/// Add `ch` when the map covers it.
#[inline]
fn low_set(low: &mut Low, ch: u32) {
    if ch < LOW {
        low[(ch >> 6) as usize] |= 1 << (ch & 63);
    }
}

fn low_add(low: &mut Low, other: &Low) {
    low.iter_mut().zip(other).for_each(|(a, b)| *a |= b);
}

fn low_not(low: &Low) -> Low {
    low.map(|w| !w)
}

/// What the maps of all patterns are put together from, asked of the Unicode tables once: a chat builds thousands of maps
/// (issue #42).
struct LowFacts {
    digit: Low,
    space: Low,
    word: Low,
    /// code points below `LOW` that `sre_lower` leaves alone, and the others with their lower case
    same: Low,
    moved: Vec<(u32, u32)>,
}

fn low_facts() -> &'static LowFacts {
    static FACTS: std::sync::OnceLock<LowFacts> = std::sync::OnceLock::new();
    FACTS.get_or_init(|| LowFacts {
        digit: low_of(|c| category(Cat::Digit, c)),
        space: low_of(|c| category(Cat::Space, c)),
        word: low_of(|c| category(Cat::Word, c)),
        same: low_of(|c| uni::sre_lower(c) == c),
        moved: (0..LOW).map(|c| (c, uni::sre_lower(c))).filter(|(c, l)| c != l).collect(),
    })
}

fn low_category(cat: Cat) -> Low {
    let f = low_facts();
    match cat {
        Cat::Digit => f.digit,
        Cat::NotDigit => low_not(&f.digit),
        Cat::Space => f.space,
        Cat::NotSpace => low_not(&f.space),
        Cat::Word => f.word,
        Cat::NotWord => low_not(&f.word),
    }
}

#[derive(Clone, Copy, Debug)]
enum CItem {
    Lit(u32),
    RangeUI(u32, u32),
    Cat(Cat),
}

#[derive(Clone, Debug)]
struct CSet {
    negate: bool,
    /// the answer of `contains` for every code point below `LOW`
    low: Low,
    ranges: Vec<(u32, u32)>,
    items: Vec<CItem>,
}

#[inline]
fn category(cat: Cat, ch: u32) -> bool {
    let c = match char::from_u32(ch) {
        Some(c) => c,
        None => return matches!(cat, Cat::NotDigit | Cat::NotSpace | Cat::NotWord),
    };
    match cat {
        Cat::Digit => uni::is_decimal(c),
        Cat::NotDigit => !uni::is_decimal(c),
        Cat::Space => uni::is_space(c),
        Cat::NotSpace => !uni::is_space(c),
        Cat::Word => uni::is_word(c),
        Cat::NotWord => !uni::is_word(c),
    }
}

impl CSet {
    fn from_points(negate: bool, mut ranges: Vec<(u32, u32)>, items: Vec<CItem>) -> CSet {
        ranges.sort_unstable();
        let mut merged: Vec<(u32, u32)> = Vec::with_capacity(ranges.len());
        for (a, b) in ranges {
            if let Some(last) = merged.last_mut() {
                if a <= last.1.saturating_add(1) {
                    last.1 = last.1.max(b);
                    continue;
                }
            }
            merged.push((a, b));
        }
        let mut low = Low::default();
        merged.iter().flat_map(|&(a, b)| a..=b.min(LOW - 1)).for_each(|c| low_set(&mut low, c));
        for it in &items {
            match *it {
                CItem::Lit(v) => low_set(&mut low, v),
                CItem::Cat(c) => low_add(&mut low, &low_category(c)),
                CItem::RangeUI(a, b) => low_add(&mut low, &low_of(|c| {
                    let u = uni::sre_upper(c);
                    (a <= c && c <= b) || (a <= u && u <= b)
                })),
            }
        }
        if negate {
            low = low_not(&low);
        }
        CSet { negate, low, ranges: merged, items }
    }
    #[inline]
    fn contains(&self, ch: u32) -> bool {
        if ch < LOW {
            low_has(&self.low, ch)
        } else {
            self.slow(ch)
        }
    }
    fn slow(&self, ch: u32) -> bool {
        let r = &self.ranges;
        let i = r.partition_point(|&(_, b)| b < ch);
        let mut hit = i < r.len() && r[i].0 <= ch;
        if !hit {
            for it in &self.items {
                if match *it {
                    CItem::Lit(v) => ch == v,
                    CItem::RangeUI(a, b) => {
                        (a <= ch && ch <= b) || {
                            let u = uni::sre_upper(ch);
                            a <= u && u <= b
                        }
                    }
                    CItem::Cat(c) => category(c, ch),
                } {
                    hit = true;
                    break;
                }
            }
        }
        hit != self.negate
    }
}

#[derive(Clone, Debug)]
enum Op {
    Success,
    Failure,
    Any,
    AnyAll,
    At(AtCode),
    Lit(u32),
    NotLit(u32),
    LitI(u32),
    NotLitI(u32),
    In(usize),
    InI(usize),
    Mark(usize),
    Jump(usize),
    /// (first instruction, gate) of every alternative
    Branch(Box<[(usize, usize)]>),
    RepeatOne { min: u32, max: u32, tail: usize, gate: usize },
    MinRepeatOne { min: u32, max: u32, tail: usize, gate: usize },
    Repeat { min: u32, max: u32, until: usize },
    MaxUntil,
    MinUntil,
    Assert { back: usize, next: usize },
    AssertNot { back: usize, next: usize },
}

fn combine_flags(flags: u32, add: u32, del: u32) -> u32 {
    let mut f = flags;
    if add & TYPE_FLAGS != 0 {
        f &= !TYPE_FLAGS;
    }
    (f | add) & !del
}

fn is_simple(body: &[Node]) -> bool {
    if body.len() != 1 {
        return false;
    }
    match &body[0] {
        Node::Lit(_) | Node::NotLit(_) | Node::Any | Node::In(_) => true,
        Node::Sub { group: None, body, .. } => is_simple(body),
        _ => false,
    }
}

struct Compiler {
    code: Vec<Op>,
    sets: Vec<CSet>,
}

impl Compiler {
    fn add_set(&mut self, s: CSet) -> usize {
        self.sets.push(s);
        self.sets.len() - 1
    }

    /// `_optimize_charset` semantics: returns the set and `hascased`.
    fn optimize(&mut self, items: &[SetItem], ic: bool) -> (CSet, bool) {
        let mut negate = false;
        let mut ranges: Vec<(u32, u32)> = Vec::new();
        let mut tail: Vec<CItem> = Vec::new();
        let mut hascased = false;
        for it in items {
            match *it {
                SetItem::Neg => negate = true,
                SetItem::Cat(c) => tail.push(CItem::Cat(c)),
                SetItem::Lit(av) => {
                    if ic {
                        let lo = uni::sre_lower(av);
                        if lo >= 0x10000 {
                            tail.push(CItem::Lit(av));
                            hascased = true;
                            continue;
                        }
                        ranges.push((lo, lo));
                        for &k in uni::sre_fixes(lo) {
                            ranges.push((k, k));
                        }
                        if uni::sre_iscased(av) {
                            hascased = true;
                        }
                    } else {
                        ranges.push((av, av));
                    }
                }
                SetItem::Range(a, b) => {
                    if ic {
                        let mut overflow = false;
                        for i in a..=b {
                            let lo = uni::sre_lower(i);
                            if lo >= 0x10000 {
                                overflow = true;
                                break;
                            }
                            ranges.push((lo, lo));
                            for &k in uni::sre_fixes(lo) {
                                ranges.push((k, k));
                            }
                        }
                        if overflow {
                            hascased = true;
                            tail.push(CItem::RangeUI(a, b));
                        } else if !hascased {
                            hascased = (a..=b).any(uni::sre_iscased);
                        }
                    } else {
                        ranges.push((a, b));
                    }
                }
            }
        }
        (CSet::from_points(negate, ranges, tail), hascased)
    }

    fn compile(&mut self, nodes: &[Node], flags: u32) -> PResult<()> {
        let ic = flags & I != 0;
        for n in nodes {
            match n {
                Node::Lit(av) | Node::NotLit(av) => {
                    let not = matches!(n, Node::NotLit(_));
                    let av = *av;
                    if !ic || !uni::sre_iscased(av) {
                        self.code.push(if not { Op::NotLit(av) } else { Op::Lit(av) });
                    } else {
                        let lo = uni::sre_lower(av);
                        let fx = uni::sre_fixes(lo);
                        if fx.is_empty() {
                            self.code.push(if not { Op::NotLitI(lo) } else { Op::LitI(lo) });
                        } else {
                            let mut r = vec![(lo, lo)];
                            r.extend(fx.iter().map(|&k| (k, k)));
                            let idx = self.add_set(CSet::from_points(not, r, vec![]));
                            self.code.push(Op::InI(idx));
                        }
                    }
                }
                Node::In(items) => {
                    let (set, hascased) = self.optimize(items, ic);
                    let idx = self.add_set(set);
                    self.code.push(if ic && hascased { Op::InI(idx) } else { Op::In(idx) });
                }
                Node::Any => self.code.push(if flags & S != 0 { Op::AnyAll } else { Op::Any }),
                Node::At(a) => {
                    let mut a = *a;
                    if flags & M != 0 {
                        a = match a {
                            AtCode::Beginning => AtCode::BeginningLine,
                            AtCode::End => AtCode::EndLine,
                            x => x,
                        };
                    }
                    self.code.push(Op::At(a));
                }
                Node::Repeat { kind, min, max, body } => {
                    let pc = self.code.len();
                    if is_simple(body) {
                        self.code.push(Op::Failure);
                        self.compile(body, flags)?;
                        self.code.push(Op::Success);
                        let tail = self.code.len();
                        self.code[pc] = match kind {
                            RepKind::Max => Op::RepeatOne { min: *min, max: *max, tail, gate: NULL },
                            RepKind::Min => Op::MinRepeatOne { min: *min, max: *max, tail, gate: NULL },
                        };
                    } else {
                        self.code.push(Op::Failure);
                        self.compile(body, flags)?;
                        let until = self.code.len();
                        self.code[pc] = Op::Repeat { min: *min, max: *max, until };
                        self.code.push(match kind {
                            RepKind::Max => Op::MaxUntil,
                            RepKind::Min => Op::MinUntil,
                        });
                    }
                }
                Node::Sub { group, add, del, body } => {
                    if let Some(g) = group {
                        self.code.push(Op::Mark((g - 1) * 2));
                    }
                    self.compile(body, combine_flags(flags, *add, *del))?;
                    if let Some(g) = group {
                        self.code.push(Op::Mark((g - 1) * 2 + 1));
                    }
                }
                Node::Assert { neg, behind, body } => {
                    let back = if *behind {
                        let (lo, hi) = getwidth(body);
                        if lo > u32::MAX as u128 {
                            return Err("looks too much behind".into());
                        }
                        if lo != hi {
                            return Err("look-behind requires fixed-width pattern".into());
                        }
                        lo as usize
                    } else {
                        0
                    };
                    let pc = self.code.len();
                    self.code.push(Op::Failure);
                    self.compile(body, flags)?;
                    self.code.push(Op::Success);
                    let next = self.code.len();
                    self.code[pc] = if *neg {
                        Op::AssertNot { back, next }
                    } else {
                        Op::Assert { back, next }
                    };
                }
                Node::Branch(alts) => {
                    let pc = self.code.len();
                    self.code.push(Op::Failure);
                    let mut starts = Vec::with_capacity(alts.len());
                    let mut jumps = Vec::with_capacity(alts.len());
                    for a in alts {
                        starts.push((self.code.len(), NULL));
                        self.compile(a, flags)?;
                        jumps.push(self.code.len());
                        self.code.push(Op::Jump(0));
                    }
                    let end = self.code.len();
                    for j in jumps {
                        self.code[j] = Op::Jump(end);
                    }
                    self.code[pc] = Op::Branch(starts.into_boxed_slice());
                }
            }
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// prefilters: the set of characters a match can start with, for the start positions of a search (`Prog::start`) and
// for the places inside of a pattern where the matcher would enter a sub-match only to see it fail at its first
// character: the alternatives of a branch and what follows a single-character repeat (`Prog::gates`)

#[derive(Clone, Copy, PartialEq, Debug)]
enum FI {
    Lit(u32),
    NotLit(u32),
    LitI(u32),
    NotLitI(u32),
    Set(usize, bool),
}

struct Filter {
    low: Low,
    exact: Vec<u32>,
    lowered: Vec<u32>,
    others: Vec<FI>,
}

const FILTER_CAP: usize = 4096;

fn fi_of(op: &Op) -> Option<FI> {
    Some(match *op {
        Op::Lit(c) => FI::Lit(c),
        Op::NotLit(c) => FI::NotLit(c),
        Op::LitI(c) => FI::LitI(c),
        Op::NotLitI(c) => FI::NotLitI(c),
        Op::In(s) => FI::Set(s, false),
        Op::InI(s) => FI::Set(s, true),
        _ => return None,
    })
}

fn union(a: Option<Vec<FI>>, b: Option<Vec<FI>>) -> Option<Vec<FI>> {
    let mut a = a?;
    let b = b?;
    for x in b {
        if !a.contains(&x) {
            a.push(x);
        }
    }
    if a.len() > FILTER_CAP {
        None
    } else {
        Some(a)
    }
}

/// The characters the code at `pc0` can start with; None: not known, or it can match without a character. `inner`:
/// `pc0` may lie in the body of a repeat, whose end also leads back to the start of the body (not followed: None).
fn firsts(code: &[Op], pc0: usize, inner: bool, memo: &mut HashMap<usize, Option<Vec<FI>>>) -> Option<Vec<FI>> {
    if let Some(r) = memo.get(&pc0) {
        return r.clone();
    }
    let mut pc = pc0;
    let r = loop {
        match &code[pc] {
            Op::MaxUntil | Op::MinUntil if inner => break None,
            Op::Mark(_) | Op::At(_) | Op::MaxUntil | Op::MinUntil => pc += 1,
            // (?!) never matches
            Op::AssertNot { back: 0, .. } if matches!(code[pc + 1], Op::Success) => break Some(vec![]),
            Op::Assert { back, next } => {
                if *back == 0 {
                    let ahead = firsts(code, pc + 1, inner, memo);
                    if ahead.is_some() {
                        break ahead;
                    }
                }
                pc = *next;
            }
            Op::AssertNot { next, .. } => pc = *next,
            Op::Jump(t) => pc = *t,
            Op::Success | Op::Any | Op::AnyAll => break None,
            Op::Failure => break Some(vec![]),
            Op::Branch(alts) => {
                let mut acc = Some(vec![]);
                for &(a, _) in alts.iter() {
                    acc = union(acc, firsts(code, a, inner, memo));
                    if acc.is_none() {
                        break;
                    }
                }
                break acc;
            }
            Op::RepeatOne { min, tail, .. } | Op::MinRepeatOne { min, tail, .. } => {
                let it = match fi_of(&code[pc + 1]) {
                    Some(x) => vec![x],
                    None => break None,
                };
                if *min > 0 {
                    break Some(it);
                }
                break union(Some(it), firsts(code, *tail, inner, memo));
            }
            Op::Repeat { min, until, .. } => {
                let b = firsts(code, pc + 1, inner, memo);
                if *min > 0 {
                    break b;
                }
                break union(b, firsts(code, until + 1, inner, memo));
            }
            op => break fi_of(op).map(|x| vec![x]),
        }
    };
    memo.insert(pc0, r.clone());
    r
}

impl Filter {
    fn build(items: Vec<FI>, sets: &[CSet]) -> Filter {
        let mut f = Filter { low: Low::default(), exact: vec![], lowered: vec![], others: vec![] };
        for it in items {
            match it {
                FI::Lit(c) => f.exact.push(c),
                FI::LitI(c) => f.lowered.push(c),
                other => f.others.push(other),
            }
        }
        f.exact.sort_unstable();
        f.exact.dedup();
        f.lowered.sort_unstable();
        f.lowered.dedup();
        f.low = f.low_map(sets);
        f
    }
    /// The answers of `slow` below `LOW`, put together from the maps of the classes: `folded` holds the lower-case
    /// characters asked for, the rest is asked for as it is.
    fn low_map(&self, sets: &[CSet]) -> Low {
        let (mut low, mut folded) = (Low::default(), Low::default());
        self.exact.iter().for_each(|&c| low_set(&mut low, c));
        self.lowered.iter().for_each(|&c| low_set(&mut folded, c));
        for it in &self.others {
            match *it {
                FI::Lit(c) => low_set(&mut low, c),
                FI::LitI(c) => low_set(&mut folded, c),
                FI::NotLit(c) => low_add(&mut low, &low_of(|x| x != c)),
                FI::NotLitI(c) => low_add(&mut folded, &low_of(|x| x != c)),
                FI::Set(s, ic) => low_add(if ic { &mut folded } else { &mut low }, &sets[s].low),
            }
        }
        let facts = low_facts();
        low.iter_mut().zip(folded.iter().zip(&facts.same)).for_each(|(a, (b, same))| *a |= b & same);
        for &(c, l) in &facts.moved {
            let hit = if l < LOW { low_has(&folded, l) } else { self.slow(c, sets) };
            if hit {
                low_set(&mut low, c);
            }
        }
        low
    }
    fn slow(&self, ch: u32, sets: &[CSet]) -> bool {
        if self.exact.binary_search(&ch).is_ok() {
            return true;
        }
        let lo = uni::sre_lower(ch);
        if self.lowered.binary_search(&lo).is_ok() {
            return true;
        }
        self.others.iter().any(|it| match *it {
            FI::NotLit(c) => ch != c,
            FI::NotLitI(c) => lo != c,
            FI::Set(s, true) => sets[s].contains(lo),
            FI::Set(s, false) => sets[s].contains(ch),
            FI::Lit(c) => ch == c,
            FI::LitI(c) => lo == c,
        })
    }
    #[inline]
    fn ok(&self, ch: u32, sets: &[CSet]) -> bool {
        if ch < LOW {
            low_has(&self.low, ch)
        } else {
            self.slow(ch, sets)
        }
    }
}

/// Two conditions the code at some place needs, checked without running it; `behind` is the character class of a
/// leading `(?<!x)`.
struct Gate {
    filter: Option<Filter>,
    behind: Option<usize>,
}

impl Gate {
    fn at(code: &[Op], sets: &[CSet], pc0: usize, inner: bool, memo: &mut HashMap<usize, Option<Vec<FI>>>) -> Gate {
        let filter = firsts(code, pc0, inner, memo).map(|v| Filter::build(v, sets));
        let mut pc = pc0;
        let behind = loop {
            match code[pc] {
                Op::Mark(_) | Op::At(_) => pc += 1,
                Op::AssertNot { back: 1, next } if next == pc + 3 && fi_of(&code[pc + 1]).is_some() => break Some(pc + 1),
                Op::Assert { next, .. } | Op::AssertNot { next, .. } => pc = next,
                _ => break None,
            }
        };
        Gate { filter, behind }
    }
}

impl Gate {
    #[inline]
    fn open(&self, m: &Machine, ptr: usize) -> bool {
        if let Some(f) = &self.filter {
            if ptr >= m.end || !f.ok(m.ch(ptr), &m.p.sets) {
                return false;
            }
        }
        self.behind.map_or(true, |op| ptr == 0 || !m.one(&m.p.code[op], m.ch(ptr - 1)))
    }
}

/// Put a gate before every alternative and every rest of a repeat that has a condition to check. A literal (and for
/// an alternative a class) is checked by the matcher itself.
fn add_gates(code: &mut [Op], sets: &[CSet]) -> Vec<Gate> {
    let (mut gates, mut memo) = (Vec::new(), HashMap::new());
    let mut gate = |code: &[Op], pc: usize| {
        let g = Gate::at(code, sets, pc, true, &mut memo);
        if g.filter.is_none() && g.behind.is_none() {
            return NULL;
        }
        gates.push(g);
        gates.len() - 1
    };
    for pc in 0..code.len() {
        match &code[pc] {
            Op::Branch(alts) => {
                let alts = alts.iter().map(|&(a, _)| match code[a] {
                    Op::Lit(_) | Op::In(_) => (a, NULL),
                    _ => (a, gate(code, a)),
                }).collect();
                code[pc] = Op::Branch(alts);
            }
            &Op::RepeatOne { min, max, tail, .. } if !matches!(code[tail], Op::Lit(_) | Op::Success) => {
                code[pc] = Op::RepeatOne { min, max, tail, gate: gate(code, tail) };
            }
            &Op::MinRepeatOne { min, max, tail, .. } if !matches!(code[tail], Op::Success) => {
                code[pc] = Op::MinRepeatOne { min, max, tail, gate: gate(code, tail) };
            }
            _ => {}
        }
    }
    gates
}

struct Prog {
    code: Vec<Op>,
    sets: Vec<CSet>,
    groups: usize,
    names: Rc<Vec<(String, usize)>>,
    minw: usize,
    start: Gate,
    gates: Vec<Gate>,
    anchored: bool,
}

// ---------------------------------------------------------------------------
// matcher: port of sre_lib.h SRE(match) with an explicit context stack

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum J {
    None,
    MaxUntil1,
    MaxUntil2,
    MaxUntil3,
    MinUntil1,
    MinUntil2,
    MinUntil3,
    Repeat,
    RepeatOne1,
    RepeatOne2,
    MinRepeatOne,
    Branch,
    Assert,
    AssertNot,
}

#[derive(Clone, Copy, Debug)]
struct Ctx {
    pc: usize,
    ptr: usize,
    count: isize,
    u: usize,
    lastmark: isize,
    lastindex: isize,
    toplevel: bool,
    jump: J,
}

#[derive(Clone, Copy, Debug)]
struct Rep {
    count: isize,
    pc: usize,
    prev: Option<usize>,
    last_ptr: usize,
}

#[derive(Default)]
struct Scratch {
    marks: Vec<usize>,
    data: Vec<usize>,
    ctxs: Vec<Ctx>,
    reps: Vec<Rep>,
}

enum F {
    Dispatch,
    Ret(bool),
    Call(usize, J, bool),
}

struct Machine<'a> {
    p: &'a Prog,
    t: &'a [char],
    end: usize,
    start: usize,
    ptr: usize,
    lastmark: isize,
    lastindex: isize,
    repeat: Option<usize>,
    match_all: bool,
    must_advance: bool,
    s: &'a mut Scratch,
    steps: Cell<u64>,
    limit: u64,
    /// characters the start filter of a search passed over: booked on the request, not on the attempt
    skipped: u64,
    dead: bool,
}

impl<'a> Machine<'a> {
    #[inline]
    fn cx(&mut self) -> &mut Ctx {
        self.s.ctxs.last_mut().unwrap()
    }
    #[inline]
    fn ch(&self, i: usize) -> u32 {
        self.t[i] as u32
    }

    fn lastmark_save(&mut self) {
        let (lm, li) = (self.lastmark, self.lastindex);
        let c = self.cx();
        c.lastmark = lm;
        c.lastindex = li;
    }
    fn lastmark_restore(&mut self) {
        let c = *self.s.ctxs.last().unwrap();
        self.lastmark = c.lastmark;
        self.lastindex = c.lastindex;
    }
    fn mark_push(&mut self, lastmark: isize) {
        if lastmark >= 0 {
            let n = (lastmark + 1) as usize;
            let s = &mut *self.s;
            s.data.extend_from_slice(&s.marks[..n]);
        }
    }
    fn mark_pop(&mut self, lastmark: isize, discard: bool) {
        if lastmark >= 0 {
            let n = (lastmark + 1) as usize;
            let s = &mut *self.s;
            let base = s.data.len() - n;
            s.marks[..n].copy_from_slice(&s.data[base..]);
            if discard {
                s.data.truncate(base);
            }
        }
    }
    fn mark_discard(&mut self, lastmark: isize) {
        if lastmark >= 0 {
            let n = (lastmark + 1) as usize;
            let l = self.s.data.len() - n;
            self.s.data.truncate(l);
        }
    }

    fn at(&self, ptr: usize, at: AtCode) -> bool {
        let end = self.end;
        match at {
            AtCode::Beginning | AtCode::BeginningString => ptr == 0,
            AtCode::BeginningLine => ptr == 0 || self.t[ptr - 1] == '\n',
            AtCode::End => (end == ptr + 1 && self.t[ptr] == '\n') || ptr == end,
            AtCode::EndLine => ptr == end || (ptr < self.t.len() && self.t[ptr] == '\n'),
            AtCode::EndString => ptr == end,
            AtCode::Boundary | AtCode::NonBoundary => {
                if end == 0 {
                    return false;
                }
                let thatp = ptr > 0 && uni::is_word(self.t[ptr - 1]);
                let thisp = ptr < end && uni::is_word(self.t[ptr]);
                if at == AtCode::Boundary {
                    thisp != thatp
                } else {
                    thisp == thatp
                }
            }
        }
    }

    #[inline]
    fn one(&self, op: &Op, ch: u32) -> bool {
        match *op {
            Op::Lit(c) => ch == c,
            Op::NotLit(c) => ch != c,
            Op::LitI(c) => uni::sre_lower(ch) == c,
            Op::NotLitI(c) => uni::sre_lower(ch) != c,
            Op::In(s) => self.p.sets[s].contains(ch),
            Op::InI(s) => self.p.sets[s].contains(uni::sre_lower(ch)),
            Op::Any => ch != '\n' as u32,
            Op::AnyAll => true,
            _ => false,
        }
    }

    /// Can the code behind `gate` match at `ptr`? A "no" counts as one step.
    #[inline]
    fn passes(&self, gate: usize, ptr: usize) -> bool {
        if gate == NULL || self.p.gates[gate].open(self, ptr) {
            return true;
        }
        self.steps.set(self.steps.get() + 1);
        false
    }

    /// SRE(count): how many times the single-character item at `item` matches from `ptr`.
    fn count(&self, item: usize, ptr: usize, maxcount: u32) -> isize {
        let n = self.count_chars(item, ptr, maxcount);
        self.steps.set(self.steps.get() + n.max(0) as u64);
        n
    }

    fn count_chars(&self, item: usize, ptr: usize, maxcount: u32) -> isize {
        let mut end = self.end;
        if maxcount != MAXREPEAT && (maxcount as isize) < end as isize - ptr as isize {
            end = ptr + maxcount as usize;
        }
        let op = &self.p.code[item];
        let t = self.t;
        let mut p = ptr;
        match *op {
            Op::AnyAll => {
                if end > p {
                    p = end;
                }
            }
            Op::Lit(c) => {
                while p < end && t[p] as u32 == c {
                    p += 1
                }
            }
            Op::NotLit(c) => {
                while p < end && t[p] as u32 != c {
                    p += 1
                }
            }
            Op::Any => {
                while p < end && t[p] != '\n' {
                    p += 1
                }
            }
            Op::In(s) => {
                let set = &self.p.sets[s];
                while p < end && set.contains(t[p] as u32) {
                    p += 1
                }
            }
            _ => {
                while p < end && self.one(op, t[p] as u32) {
                    p += 1
                }
            }
        }
        p as isize - ptr as isize
    }

    fn run(&mut self, pc0: usize, toplevel: bool) -> bool {
        let base = self.s.ctxs.len();
        self.s.ctxs.push(Ctx {
            pc: pc0,
            ptr: self.ptr,
            count: 0,
            u: 0,
            lastmark: -1,
            lastindex: -1,
            toplevel,
            jump: J::None,
        });
        let mut pc = pc0;
        let mut ptr = self.ptr;
        let mut f = F::Dispatch;
        loop {
            self.steps.set(self.steps.get() + 1);
            if self.dead || self.steps.get() > self.limit {
                // out of steps: the attempt ends as "no match" and is reported through the thread's flag
                self.dead = true;
                self.s.ctxs.truncate(base);
                return false;
            }
            f = match f {
                F::Dispatch => self.dispatch(&mut pc, &mut ptr),
                F::Call(next, j, tl) => {
                    {
                        let c = self.cx();
                        c.pc = pc;
                        c.ptr = ptr;
                    }
                    ptr = self.ptr;
                    self.s.ctxs.push(Ctx {
                        pc: next,
                        ptr,
                        count: 0,
                        u: 0,
                        lastmark: -1,
                        lastindex: -1,
                        toplevel: tl,
                        jump: j,
                    });
                    pc = next;
                    F::Dispatch
                }
                F::Ret(r) => {
                    let c = self.s.ctxs.pop().unwrap();
                    if self.s.ctxs.len() == base {
                        return r;
                    }
                    let top = *self.s.ctxs.last().unwrap();
                    pc = top.pc;
                    ptr = top.ptr;
                    self.resume(c.jump, r, &mut pc, &mut ptr)
                }
            }
        }
    }

    fn dispatch(&mut self, pcr: &mut usize, ptrr: &mut usize) -> F {
        let p = self.p;
        let end = self.end;
        let mut pc = *pcr;
        let mut ptr = *ptrr;
        loop {
            self.steps.set(self.steps.get() + 1);
            if self.steps.get() > self.limit {
                self.dead = true;
                return F::Ret(false);
            }
            match &p.code[pc] {
                Op::Mark(i) => {
                    let i = *i;
                    if i & 1 == 1 {
                        self.lastindex = (i / 2 + 1) as isize;
                    }
                    if i as isize > self.lastmark {
                        let mut j = (self.lastmark + 1) as usize;
                        while j < i {
                            self.s.marks[j] = NULL;
                            j += 1;
                        }
                        self.lastmark = i as isize;
                    }
                    self.s.marks[i] = ptr;
                    pc += 1;
                }
                Op::Lit(c) => {
                    if ptr >= end || self.ch(ptr) != *c {
                        return F::Ret(false);
                    }
                    pc += 1;
                    ptr += 1;
                }
                Op::NotLit(c) => {
                    if ptr >= end || self.ch(ptr) == *c {
                        return F::Ret(false);
                    }
                    pc += 1;
                    ptr += 1;
                }
                Op::LitI(c) => {
                    if ptr >= end || uni::sre_lower(self.ch(ptr)) != *c {
                        return F::Ret(false);
                    }
                    pc += 1;
                    ptr += 1;
                }
                Op::NotLitI(c) => {
                    if ptr >= end || uni::sre_lower(self.ch(ptr)) == *c {
                        return F::Ret(false);
                    }
                    pc += 1;
                    ptr += 1;
                }
                Op::In(s) => {
                    if ptr >= end || !p.sets[*s].contains(self.ch(ptr)) {
                        return F::Ret(false);
                    }
                    pc += 1;
                    ptr += 1;
                }
                Op::InI(s) => {
                    if ptr >= end || !p.sets[*s].contains(uni::sre_lower(self.ch(ptr))) {
                        return F::Ret(false);
                    }
                    pc += 1;
                    ptr += 1;
                }
                Op::Any => {
                    if ptr >= end || self.t[ptr] == '\n' {
                        return F::Ret(false);
                    }
                    pc += 1;
                    ptr += 1;
                }
                Op::AnyAll => {
                    if ptr >= end {
                        return F::Ret(false);
                    }
                    pc += 1;
                    ptr += 1;
                }
                Op::At(a) => {
                    if !self.at(ptr, *a) {
                        return F::Ret(false);
                    }
                    pc += 1;
                }
                Op::Jump(t) => pc = *t,
                Op::Failure => return F::Ret(false),
                Op::Success => {
                    let tl = self.s.ctxs.last().unwrap().toplevel;
                    if tl
                        && ((self.match_all && ptr != end)
                            || (self.must_advance && ptr == self.start))
                    {
                        return F::Ret(false);
                    }
                    self.ptr = ptr;
                    return F::Ret(true);
                }
                Op::Branch(_) => {
                    *pcr = pc;
                    *ptrr = ptr;
                    self.lastmark_save();
                    if self.repeat.is_some() {
                        let lm = self.cx().lastmark;
                        self.mark_push(lm);
                    }
                    return self.branch_from(0, pc, ptr);
                }
                Op::RepeatOne { min, max, tail, .. } => {
                    let (min, max, tail) = (*min, *max, *tail);
                    if min as isize > end as isize - ptr as isize {
                        return F::Ret(false);
                    }
                    self.ptr = ptr;
                    let count = self.count(pc + 1, ptr, max);
                    ptr = (ptr as isize + count) as usize;
                    if count < min as isize {
                        return F::Ret(false);
                    }
                    let tl = self.s.ctxs.last().unwrap().toplevel;
                    if matches!(p.code[tail], Op::Success)
                        && ptr == end
                        && !(tl && self.must_advance && ptr == self.start)
                    {
                        self.ptr = ptr;
                        return F::Ret(true);
                    }
                    *pcr = pc;
                    self.lastmark_save();
                    self.cx().count = count;
                    if self.repeat.is_some() {
                        let lm = self.cx().lastmark;
                        self.mark_push(lm);
                    }
                    if let Op::Lit(chr) = p.code[tail] {
                        self.cx().u = chr as usize;
                        return self.repeat_one_1(pc, ptr, ptrr);
                    }
                    return self.repeat_one_2(pc, ptr, ptrr);
                }
                Op::MinRepeatOne { min, tail, .. } => {
                    let (min, tail) = (*min, *tail);
                    if min as isize > end as isize - ptr as isize {
                        return F::Ret(false);
                    }
                    self.ptr = ptr;
                    let mut count: isize = 0;
                    if min != 0 {
                        let r = self.count(pc + 1, ptr, min);
                        if r < min as isize {
                            return F::Ret(false);
                        }
                        count = r;
                        ptr = (ptr as isize + count) as usize;
                    }
                    let tl = self.s.ctxs.last().unwrap().toplevel;
                    if matches!(p.code[tail], Op::Success)
                        && !(tl
                            && ((self.match_all && ptr != end)
                                || (self.must_advance && ptr == self.start)))
                    {
                        self.ptr = ptr;
                        return F::Ret(true);
                    }
                    *pcr = pc;
                    self.lastmark_save();
                    self.cx().count = count;
                    if self.repeat.is_some() {
                        let lm = self.cx().lastmark;
                        self.mark_push(lm);
                    }
                    return self.min_repeat_one(pc, ptr, ptrr);
                }
                Op::Repeat { until, .. } => {
                    let until = *until;
                    *pcr = pc;
                    *ptrr = ptr;
                    let rep = Rep { count: -1, pc, prev: self.repeat, last_ptr: NULL };
                    self.s.reps.push(rep);
                    let idx = self.s.reps.len() - 1;
                    self.repeat = Some(idx);
                    self.cx().u = idx;
                    self.ptr = ptr;
                    let tl = self.cx().toplevel;
                    return F::Call(until, J::Repeat, tl);
                }
                Op::MaxUntil => {
                    *pcr = pc;
                    *ptrr = ptr;
                    let rep = match self.repeat {
                        Some(r) => r,
                        None => return F::Ret(false),
                    };
                    self.cx().u = rep;
                    self.ptr = ptr;
                    let count = self.s.reps[rep].count + 1;
                    self.cx().count = count;
                    let rpc = self.s.reps[rep].pc;
                    let (min, max) = match p.code[rpc] {
                        Op::Repeat { min, max, .. } => (min, max),
                        _ => unreachable!(),
                    };
                    let tl = self.cx().toplevel;
                    if count < min as isize {
                        self.s.reps[rep].count = count;
                        return F::Call(rpc + 1, J::MaxUntil1, tl);
                    }
                    if (count < max as isize || max == MAXREPEAT)
                        && self.ptr != self.s.reps[rep].last_ptr
                    {
                        self.s.reps[rep].count = count;
                        self.lastmark_save();
                        let lm = self.cx().lastmark;
                        self.mark_push(lm);
                        let lp = self.s.reps[rep].last_ptr;
                        self.s.data.push(lp);
                        self.s.reps[rep].last_ptr = self.ptr;
                        return F::Call(rpc + 1, J::MaxUntil2, tl);
                    }
                    self.repeat = self.s.reps[rep].prev;
                    return F::Call(pc + 1, J::MaxUntil3, tl);
                }
                Op::MinUntil => {
                    *pcr = pc;
                    *ptrr = ptr;
                    let rep = match self.repeat {
                        Some(r) => r,
                        None => return F::Ret(false),
                    };
                    self.cx().u = rep;
                    self.ptr = ptr;
                    let count = self.s.reps[rep].count + 1;
                    self.cx().count = count;
                    let rpc = self.s.reps[rep].pc;
                    let min = match p.code[rpc] {
                        Op::Repeat { min, .. } => min,
                        _ => unreachable!(),
                    };
                    let tl = self.cx().toplevel;
                    if count < min as isize {
                        self.s.reps[rep].count = count;
                        return F::Call(rpc + 1, J::MinUntil1, tl);
                    }
                    self.repeat = self.s.reps[rep].prev;
                    self.lastmark_save();
                    if self.repeat.is_some() {
                        let lm = self.cx().lastmark;
                        self.mark_push(lm);
                    }
                    return F::Call(pc + 1, J::MinUntil2, tl);
                }
                Op::Assert { back, next } => {
                    let (back, next) = (*back, *next);
                    let _ = next;
                    if ptr < back {
                        return F::Ret(false);
                    }
                    *pcr = pc;
                    *ptrr = ptr;
                    self.ptr = ptr - back;
                    return F::Call(pc + 1, J::Assert, false);
                }
                Op::AssertNot { back, next } => {
                    let (back, next) = (*back, *next);
                    if ptr >= back {
                        *pcr = pc;
                        *ptrr = ptr;
                        self.ptr = ptr - back;
                        self.lastmark_save();
                        if self.repeat.is_some() {
                            let lm = self.cx().lastmark;
                            self.mark_push(lm);
                        }
                        return F::Call(pc + 1, J::AssertNot, false);
                    }
                    pc = next;
                }
            }
        }
    }

    fn branch_from(&mut self, mut i: usize, pc: usize, ptr: usize) -> F {
        let p = self.p;
        let alts = match &p.code[pc] {
            Op::Branch(a) => a,
            _ => unreachable!(),
        };
        while i < alts.len() {
            let (a, gate) = alts[i];
            match p.code[a] {
                Op::Lit(c) => {
                    if ptr >= self.end || self.ch(ptr) != c {
                        i += 1;
                        continue;
                    }
                }
                Op::In(s) => {
                    if ptr >= self.end || !p.sets[s].contains(self.ch(ptr)) {
                        i += 1;
                        continue;
                    }
                }
                _ => {
                    if !self.passes(gate, ptr) {
                        i += 1;
                        continue;
                    }
                }
            }
            self.ptr = ptr;
            let c = self.cx();
            c.count = i as isize;
            let tl = c.toplevel;
            return F::Call(a, J::Branch, tl);
        }
        if self.repeat.is_some() {
            let lm = self.cx().lastmark;
            self.mark_discard(lm);
        }
        F::Ret(false)
    }

    fn repeat_one_1(&mut self, pc: usize, mut ptr: usize, ptrr: &mut usize) -> F {
        let p = self.p;
        let (min, tail) = match p.code[pc] {
            Op::RepeatOne { min, tail, .. } => (min as isize, tail),
            _ => unreachable!(),
        };
        let c = *self.s.ctxs.last().unwrap();
        let chr = c.u as u32;
        let mut count = c.count;
        loop {
            while count >= min && (ptr >= self.end || self.ch(ptr) != chr) {
                ptr = ptr.wrapping_sub(1);
                count -= 1;
            }
            if count < min {
                break;
            }
            self.ptr = ptr;
            *ptrr = ptr;
            let c = self.cx();
            c.count = count;
            let tl = c.toplevel;
            return F::Call(tail, J::RepeatOne1, tl);
        }
        if self.repeat.is_some() {
            let lm = self.cx().lastmark;
            self.mark_discard(lm);
        }
        F::Ret(false)
    }

    fn repeat_one_2(&mut self, pc: usize, mut ptr: usize, ptrr: &mut usize) -> F {
        let p = self.p;
        let (min, tail, gate) = match p.code[pc] {
            Op::RepeatOne { min, tail, gate, .. } => (min as isize, tail, gate),
            _ => unreachable!(),
        };
        let mut count = self.s.ctxs.last().unwrap().count;
        while count >= min && !self.passes(gate, ptr) {
            ptr = ptr.wrapping_sub(1);
            count -= 1;
        }
        if count >= min {
            self.cx().count = count;
            self.ptr = ptr;
            *ptrr = ptr;
            let tl = self.cx().toplevel;
            return F::Call(tail, J::RepeatOne2, tl);
        }
        if self.repeat.is_some() {
            let lm = self.cx().lastmark;
            self.mark_discard(lm);
        }
        F::Ret(false)
    }

    fn min_repeat_one(&mut self, pc: usize, mut ptr: usize, ptrr: &mut usize) -> F {
        let p = self.p;
        let (max, tail, gate) = match p.code[pc] {
            Op::MinRepeatOne { max, tail, gate, .. } => (max, tail, gate),
            _ => unreachable!(),
        };
        let mut count = self.s.ctxs.last().unwrap().count;
        let mut more = true;
        while more && (max == MAXREPEAT || count <= max as isize) && !self.passes(gate, ptr) {
            more = self.count(pc + 1, ptr, 1) == 1;
            ptr += 1;
            count += 1;
        }
        if more && (max == MAXREPEAT || count <= max as isize) {
            self.cx().count = count;
            self.ptr = ptr;
            *ptrr = ptr;
            let tl = self.cx().toplevel;
            return F::Call(tail, J::MinRepeatOne, tl);
        }
        if self.repeat.is_some() {
            let lm = self.cx().lastmark;
            self.mark_discard(lm);
        }
        F::Ret(false)
    }

    fn resume(&mut self, j: J, r: bool, pc: &mut usize, ptr: &mut usize) -> F {
        let p = self.p;
        match j {
            J::None => unreachable!(),
            J::Branch => {
                let lm = self.s.ctxs.last().unwrap().lastmark;
                if r {
                    if self.repeat.is_some() {
                        self.mark_discard(lm);
                    }
                    return F::Ret(true);
                }
                if self.repeat.is_some() {
                    self.mark_pop(lm, false);
                }
                self.lastmark_restore();
                let i = self.s.ctxs.last().unwrap().count as usize + 1;
                self.branch_from(i, *pc, *ptr)
            }
            J::RepeatOne1 | J::RepeatOne2 => {
                let lm = self.s.ctxs.last().unwrap().lastmark;
                if r {
                    if self.repeat.is_some() {
                        self.mark_discard(lm);
                    }
                    return F::Ret(true);
                }
                if self.repeat.is_some() {
                    self.mark_pop(lm, false);
                }
                self.lastmark_restore();
                let np = ptr.wrapping_sub(1);
                self.cx().count -= 1;
                if j == J::RepeatOne1 {
                    self.repeat_one_1(*pc, np, ptr)
                } else {
                    *ptr = np;
                    self.repeat_one_2(*pc, np, ptr)
                }
            }
            J::MinRepeatOne => {
                let lm = self.s.ctxs.last().unwrap().lastmark;
                if r {
                    if self.repeat.is_some() {
                        self.mark_discard(lm);
                    }
                    return F::Ret(true);
                }
                if self.repeat.is_some() {
                    self.mark_pop(lm, false);
                }
                self.lastmark_restore();
                self.ptr = *ptr;
                let c = self.count(*pc + 1, *ptr, 1);
                if c == 0 {
                    if self.repeat.is_some() {
                        self.mark_discard(lm);
                    }
                    return F::Ret(false);
                }
                let np = *ptr + 1;
                self.cx().count += 1;
                self.min_repeat_one(*pc, np, ptr)
            }
            J::Repeat => {
                let idx = self.s.ctxs.last().unwrap().u;
                self.repeat = self.s.reps[idx].prev;
                debug_assert_eq!(idx + 1, self.s.reps.len());
                self.s.reps.truncate(idx);
                F::Ret(r)
            }
            J::MaxUntil1 | J::MinUntil1 => {
                if r {
                    return F::Ret(true);
                }
                let c = *self.s.ctxs.last().unwrap();
                self.s.reps[c.u].count = c.count - 1;
                self.ptr = *ptr;
                F::Ret(false)
            }
            J::MaxUntil2 => {
                let c = *self.s.ctxs.last().unwrap();
                let rep = c.u;
                self.s.reps[rep].last_ptr = self.s.data.pop().unwrap();
                if r {
                    self.mark_discard(c.lastmark);
                    return F::Ret(true);
                }
                self.mark_pop(c.lastmark, true);
                self.lastmark_restore();
                self.s.reps[rep].count = c.count - 1;
                self.ptr = *ptr;
                self.repeat = self.s.reps[rep].prev;
                F::Call(*pc + 1, J::MaxUntil3, c.toplevel)
            }
            J::MaxUntil3 => {
                let c = *self.s.ctxs.last().unwrap();
                self.repeat = Some(c.u);
                if r {
                    return F::Ret(true);
                }
                self.ptr = *ptr;
                F::Ret(false)
            }
            J::MinUntil2 => {
                let c = *self.s.ctxs.last().unwrap();
                let rep = c.u;
                let repeat_of_tail = self.repeat;
                self.repeat = Some(rep);
                if r {
                    if repeat_of_tail.is_some() {
                        self.mark_discard(c.lastmark);
                    }
                    return F::Ret(true);
                }
                if repeat_of_tail.is_some() {
                    self.mark_pop(c.lastmark, true);
                }
                self.lastmark_restore();
                self.ptr = *ptr;
                let max = match p.code[self.s.reps[rep].pc] {
                    Op::Repeat { max, .. } => max,
                    _ => unreachable!(),
                };
                if (c.count >= max as isize && max != MAXREPEAT) || self.ptr == self.s.reps[rep].last_ptr {
                    return F::Ret(false);
                }
                self.s.reps[rep].count = c.count;
                let lp = self.s.reps[rep].last_ptr;
                self.s.data.push(lp);
                self.s.reps[rep].last_ptr = self.ptr;
                F::Call(self.s.reps[rep].pc + 1, J::MinUntil3, c.toplevel)
            }
            J::MinUntil3 => {
                let c = *self.s.ctxs.last().unwrap();
                let rep = c.u;
                self.s.reps[rep].last_ptr = self.s.data.pop().unwrap();
                if r {
                    return F::Ret(true);
                }
                self.s.reps[rep].count = c.count - 1;
                self.ptr = *ptr;
                F::Ret(false)
            }
            J::Assert => {
                if !r {
                    return F::Ret(false);
                }
                *pc = match p.code[*pc] {
                    Op::Assert { next, .. } => next,
                    _ => unreachable!(),
                };
                F::Dispatch
            }
            J::AssertNot => {
                let lm = self.s.ctxs.last().unwrap().lastmark;
                if r {
                    if self.repeat.is_some() {
                        self.mark_discard(lm);
                    }
                    return F::Ret(false);
                }
                if self.repeat.is_some() {
                    self.mark_pop(lm, true);
                }
                self.lastmark_restore();
                *pc = match p.code[*pc] {
                    Op::AssertNot { next, .. } => next,
                    _ => unreachable!(),
                };
                F::Dispatch
            }
        }
    }
}

// ---------------------------------------------------------------------------
// public API

/// A match: spans of group 0..n as code-point indices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match {
    spans: Vec<(usize, usize)>,
    names: Rc<Vec<(String, usize)>>,
}

impl Match {
    pub fn start(&self) -> usize {
        self.spans[0].0
    }
    pub fn end(&self) -> usize {
        self.spans[0].1
    }
    /// `m.span(group)`; `None` when the group did not take part in the match.
    pub fn span(&self, group: usize) -> Option<(usize, usize)> {
        match self.spans.get(group) {
            Some(&(a, b)) if a != NULL => Some((a, b)),
            _ => None,
        }
    }
    /// Span of a named group.
    pub fn named(&self, name: &str) -> Option<(usize, usize)> {
        let g = self.names.iter().find(|(n, _)| n == name)?.1;
        self.span(g)
    }
    /// Number of capturing groups (without group 0).
    pub fn groups(&self) -> usize {
        self.spans.len() - 1
    }
    /// Text of a group (`None` if it did not take part).
    pub fn text<'t>(&self, t: &'t [char], group: usize) -> Option<&'t [char]> {
        self.span(group).map(|(a, b)| &t[a..b])
    }
}

/// A compiled pattern.
pub struct Regex {
    prog: Rc<Prog>,
    scratch: RefCell<Scratch>,
}

impl Clone for Regex {
    fn clone(&self) -> Self {
        Regex { prog: self.prog.clone(), scratch: RefCell::new(Scratch::default()) }
    }
}

impl std::fmt::Debug for Regex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Regex({} groups)", self.prog.groups)
    }
}

impl Regex {
    /// Compile a pattern given in Python source syntax. `flags` may hold
    /// [`I`], [`M`], [`S`] and [`U`].
    pub fn new(pattern: &str, flags: u32) -> Result<Regex, String> {
        Self::build(pattern, flags, true)
    }

    /// `gated: false` leaves the prefilters out (the reference of the tests: they must not change a result).
    fn build(pattern: &str, flags: u32, gated: bool) -> Result<Regex, String> {
        if flags & !(I | M | S | U) != 0 {
            return Err(format!("unsupported flags 0x{:x}", flags & !(I | M | S | U)));
        }
        let chars: Vec<char> = pattern.chars().collect();
        let mut src = Source::new(&chars)?;
        let mut st = PState { flags, groupdict: Vec::new(), groups: 1 };
        let tree = parse_sub(&mut src, &mut st, 0)?;
        if src.next.is_some() {
            return Err("unbalanced parenthesis".into());
        }
        let gflags = st.flags | flags | U;
        if gflags & (F_VERBOSE | F_ASCII | F_TEMPLATE | F_LOCALE | F_DEBUG) != 0 {
            return Err("unsupported flag (x, a, t or L)".into());
        }
        let mut c = Compiler { code: Vec::new(), sets: Vec::new() };
        c.compile(&tree, gflags)?;
        c.code.push(Op::Success);
        let (lo, _) = getwidth(&tree);
        let minw = lo.min(u32::MAX as u128) as usize;
        let (start, gates) = if gated {
            (Gate::at(&c.code, &c.sets, 0, false, &mut HashMap::new()), add_gates(&mut c.code, &c.sets))
        } else {
            (Gate { filter: None, behind: None }, Vec::new())
        };
        let anchored = matches!(c.code[0], Op::At(AtCode::Beginning) | Op::At(AtCode::BeginningString));
        let groups = st.groups - 1;
        Ok(Regex {
            prog: Rc::new(Prog {
                code: c.code,
                sets: c.sets,
                groups,
                names: Rc::new(st.groupdict),
                minw,
                start,
                gates,
                anchored,
            }),
            scratch: RefCell::new(Scratch::default()),
        })
    }

    /// Number of capturing groups.
    pub fn groups(&self) -> usize {
        self.prog.groups
    }

    /// Index of a named group.
    pub fn group_index(&self, name: &str) -> Option<usize> {
        self.prog.names.iter().find(|(n, _)| n == name).map(|x| x.1)
    }

    fn with_scratch<R>(&self, f: impl FnOnce(&mut Scratch) -> R) -> R {
        match self.scratch.try_borrow_mut() {
            Ok(mut s) => f(&mut s),
            Err(_) => f(&mut Scratch::default()),
        }
    }

    fn machine<'a>(&'a self, s: &'a mut Scratch, t: &'a [char], start: usize, end: usize) -> Machine<'a> {
        let n = self.prog.groups * 2;
        s.marks.clear();
        s.marks.resize(n, NULL);
        s.data.clear();
        s.ctxs.clear();
        s.reps.clear();
        Machine {
            p: &self.prog,
            t,
            end,
            start,
            ptr: start,
            lastmark: -1,
            lastindex: -1,
            repeat: None,
            match_all: false,
            must_advance: false,
            s,
            steps: Cell::new(0),
            limit: step_limit().min(request_left()),
            skipped: 0,
            dead: false,
        }
    }

    /// Book the steps of a finished attempt; true when it ran out of steps (its result must not be used).
    fn finish(m: &Machine) -> bool {
        MAX_STEPS.with(|x| x.set(x.get().max(m.steps.get().min(m.limit))));
        REQUEST.with(|r| {
            let mut a = r.get();
            a.used = a.used.saturating_add(m.steps.get()).saturating_add(m.skipped);
            r.set(a);
        });
        if m.dead {
            EXHAUSTED.with(|e| e.set(true));
        }
        m.dead
    }

    fn make_match(&self, m: &Machine) -> Match {
        let mut spans = Vec::with_capacity(self.prog.groups + 1);
        spans.push((m.start, m.ptr));
        for g in 0..self.prog.groups {
            let j = 2 * g;
            if (j + 1) as isize <= m.lastmark && m.s.marks[j] != NULL && m.s.marks[j + 1] != NULL {
                spans.push((m.s.marks[j], m.s.marks[j + 1]));
            } else {
                spans.push((NULL, NULL));
            }
        }
        Match { spans, names: self.prog.names.clone() }
    }

    fn clamp(t: &[char], pos: usize, endpos: usize) -> (usize, usize) {
        (pos.min(t.len()), endpos.min(t.len()))
    }

    fn do_match(&self, t: &[char], pos: usize, endpos: usize, all: bool) -> Option<Match> {
        let (start, end) = Self::clamp(t, pos, endpos);
        if exhausted() {
            return None;
        }
        self.with_scratch(|s| {
            let mut m = self.machine(s, t, start, end);
            m.match_all = all;
            let minw = self.prog.minw;
            if minw > 0 && end >= start && end - start < minw {
                return None;
            }
            let hit = if self.prog.start.open(&m, start) { m.run(0, true) } else { m.skipped = 1; false };
            if !Self::finish(&m) && hit {
                Some(self.make_match(&m))
            } else {
                None
            }
        })
    }

    /// `re.match(t, pos, endpos)`
    pub fn match_at(&self, t: &[char], pos: usize, endpos: usize) -> Option<Match> {
        self.do_match(t, pos, endpos, false)
    }

    /// `re.fullmatch(t, pos, endpos)`
    pub fn fullmatch(&self, t: &[char], pos: usize, endpos: usize) -> Option<Match> {
        self.do_match(t, pos, endpos, true)
    }

    /// SRE(search) from `start` (already clamped) with the scanner's must_advance flag.
    fn search_from(&self, s: &mut Scratch, t: &[char], start: usize, end: usize, must_advance: bool) -> Option<Match> {
        if start > end || exhausted() {
            return None;
        }
        let prog = &*self.prog;
        let minw = prog.minw;
        if minw > 0 && end - start < minw {
            return None;
        }
        let mut last = end;
        if minw > 1 {
            last = end - (minw - 1);
            if last <= start {
                last = start;
            }
        }
        let mut m = self.machine(s, t, start, end);
        m.must_advance = must_advance;
        if prog.anchored {
            last = start;
        }
        let mut p = start;
        let mut first = true;
        while p <= last {
            // skip positions where no match can start
            let from = p;
            while p < end && p <= last && !prog.start.open(&m, p) {
                p += 1;
            }
            m.skipped += (p - from) as u64;
            if p > last || (p >= end && prog.start.filter.is_some()) {
                break;
            }
            m.lastmark = -1;
            m.lastindex = -1;
            m.start = p;
            m.ptr = p;
            m.repeat = None;
            let toplevel = first && p == start;
            if !toplevel {
                m.must_advance = false;
            }
            let hit = m.run(0, toplevel);
            if m.dead {
                break;
            }
            if hit {
                Self::finish(&m);
                return Some(self.make_match(&m));
            }
            m.must_advance = false;
            first = false;
            p += 1;
        }
        Self::finish(&m);
        None
    }

    /// `re.search(t, pos, endpos)`
    pub fn search(&self, t: &[char], pos: usize, endpos: usize) -> Option<Match> {
        let (start, end) = Self::clamp(t, pos, endpos);
        self.with_scratch(|s| self.search_from(s, t, start, end, false))
    }

    /// `re.finditer(t, pos, endpos)` collected.
    pub fn find_iter(&self, t: &[char], pos: usize, endpos: usize) -> Vec<Match> {
        let (mut start, end) = Self::clamp(t, pos, endpos);
        let mut out = Vec::new();
        self.with_scratch(|s| {
            let mut must_advance = false;
            while let Some(m) = self.search_from(s, t, start, end, must_advance) {
                must_advance = m.end() == m.start();
                start = m.end();
                out.push(m);
            }
        });
        out
    }

    /// `re.sub(func, t)`: every match replaced by `f(match)`.
    pub fn sub<F: FnMut(&Match) -> Vec<char>>(&self, t: &[char], mut f: F) -> Vec<char> {
        let ms = self.find_iter(t, 0, t.len());
        let mut out = Vec::with_capacity(t.len());
        let mut i = 0;
        for m in &ms {
            out.extend_from_slice(&t[i..m.start()]);
            out.extend(f(m));
            i = m.end();
        }
        out.extend_from_slice(&t[i..]);
        out
    }

    /// `re.split(t)`; groups that did not take part are `None`.
    pub fn split(&self, t: &[char]) -> Vec<Option<Vec<char>>> {
        let ms = self.find_iter(t, 0, t.len());
        let mut out = Vec::new();
        let mut last = 0;
        for m in &ms {
            out.push(Some(t[last..m.start()].to_vec()));
            for g in 1..=self.prog.groups {
                out.push(m.span(g).map(|(a, b)| t[a..b].to_vec()));
            }
            last = m.end();
        }
        out.push(Some(t[last..].to_vec()));
        out
    }

    /// Convenience: search over the whole text.
    pub fn search_all(&self, t: &[char]) -> Option<Match> {
        self.search(t, 0, t.len())
    }

    /// Convenience: `re.finditer` over the whole text.
    pub fn find_all(&self, t: &[char]) -> Vec<Match> {
        self.find_iter(t, 0, t.len())
    }

    /// Convenience: `bool(re.search(t))`.
    pub fn is_match(&self, t: &[char]) -> bool {
        self.search(t, 0, t.len()).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Vec<char> {
        s.chars().collect()
    }
    fn spans(r: &Regex, s: &str) -> Vec<Vec<Option<(usize, usize)>>> {
        let t = v(s);
        r.find_iter(&t, 0, t.len())
            .iter()
            .map(|m| (0..=r.groups()).map(|g| m.span(g)).collect())
            .collect()
    }

    #[test]
    fn basics() {
        let r = Regex::new(r"(a|)*", 0).unwrap();
        let t = v("b");
        assert_eq!(r.match_at(&t, 0, 1).unwrap().span(1), Some((0, 0)));
        let r = Regex::new(r"|a", 0).unwrap();
        assert_eq!(spans(&r, "a").len(), 3);
        let r = Regex::new(r"(?i)ı", 0).unwrap();
        assert_eq!(spans(&r, "iIİı").len(), 4);
        let r = Regex::new(r"(?<=\d)x", 0).unwrap();
        assert_eq!(spans(&r, "1x x"), vec![vec![Some((1, 2))]]);
        assert!(Regex::new(r"(?<=a+)x", 0).is_err());
        assert!(Regex::new(r"(a)\1", 0).is_err());
        let r = Regex::new(r"a{,2}b{", 0).unwrap();
        assert_eq!(spans(&r, "aaab{"), vec![vec![Some((1, 5))]]);
    }

    /// A random pattern of groups, alternatives, greedy and lazy repeats and look-around.
    fn random_pattern(depth: usize, rnd: &mut dyn FnMut(usize) -> usize) -> String {
        const ATOMS: &[&str] = &["a", "b", "1", " ", "ı", "[ab]", r"\w", r"\d", r"\s", "[^a]", ".", "(?i:B)", "(?i:[a-c])",
                                 "(?i:k)", "(?i:[r-t])", "(?i:i)", "(?i:[^k])"];
        const LOOK: &[&str] = &[r"\b", "^", "$", "(?!)", "(?<!a)", r"(?<!\w)", "(?<=a)", "(?=b)", "(?=[ab]b)", "(?!b)", "(?<!a1)"];
        const REPEAT: &[&str] = &["", "", "", "*", "+", "?", "*?", "+?", "??", "{0,2}", "{1,2}?", "{2}"];
        let mut out = String::new();
        for _ in 0..1 + rnd(3) {
            match rnd(6) {
                0 => {
                    out += LOOK[rnd(LOOK.len())];
                    continue;
                }
                1 | 2 if depth > 0 => {
                    let alts: Vec<String> = (0..1 + rnd(3))
                        .map(|_| if rnd(8) == 0 { String::new() } else { random_pattern(depth - 1, rnd) }).collect();
                    out += &format!("{}{})", if rnd(2) == 0 { "(" } else { "(?:" }, alts.join("|"));
                }
                _ => out += ATOMS[rnd(ATOMS.len())],
            }
            out += REPEAT[rnd(REPEAT.len())];
        }
        out
    }

    #[test]
    fn prefilters_change_no_result() {
        let mut x = 0x9E37_79B9_7F4A_7C15u64;
        let mut rnd = move |k: usize| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 11) as usize % k
        };
        // the last three fold to a letter on the other side of the bit maps (LOW) or of ASCII: İ i, ſ s, Kelvin sign k
        let letters = ['a', 'b', '1', ' ', 'ı', 'B', 'c', '\n', 'é', '中', 'İ', 'ſ', '\u{212A}'];
        let (mut compared, mut matched) = (0, 0);
        set_step_limit(200_000);
        for _ in 0..20_000 {
            let p = random_pattern(3, &mut rnd);
            let flags = [0, I, M][rnd(3)];
            let (with, without) = match (Regex::new(&p, flags), Regex::build(&p, flags, false)) {
                (Ok(a), Ok(b)) => (a, b),
                (a, b) => {
                    assert_eq!(a.is_err(), b.is_err(), "{p:?}");
                    continue;
                }
            };
            for _ in 0..8 {
                let t: Vec<char> = (0..rnd(9)).map(|_| letters[rnd(letters.len())]).collect();
                let (i, j) = (rnd(t.len() + 1), rnd(t.len() + 1));
                let (i, j) = if rnd(2) == 0 { (0, t.len()) } else { (i.min(j), i.max(j)) };
                let all = |r: &Regex| (r.find_iter(&t, i, j), r.match_at(&t, i, j), r.fullmatch(&t, i, j));
                let (a, b) = (all(&with), all(&without));
                if take_exhausted() {
                    continue; // nested repeats: cut short, no result to compare
                }
                assert_eq!(a, b, "{p:?} flags {flags} on {t:?} {i}..{j}");
                compared += 1;
                matched += !a.0.is_empty() as usize;
            }
        }
        set_step_limit(0);
        println!("prefilters: {compared} texts compared, {matched} with a match");
        assert!(compared > 100_000 && matched > 20_000);
    }

    /// The bit maps are put together from finished parts; they hold what asking for every character gives (issue #42).
    #[test]
    fn low_maps_are_the_slow_answers() {
        let ranges = [r"[\w\-]", r"[^\W\d_]", r"[^\w\s'.+]", r"[\d\D]", r"[^\S]", "[a-zİ-ş]", "[^a-zK]", "[ſ-ƀ]", "[\u{100}-\u{212A}]",
                      "[a-\u{10450}]", "[\u{10400}k]", "k", "s", "i", "İ", "ı", "ſ", "\u{212A}", "ÿ", "µ", "[^İ]", "[^i]", "[^k]", "\u{10400}"];
        let (mut sets, mut filters) = (0, 0);
        for a in ranges {
            for b in ranges {
                for flags in [0, I] {
                    let r = Regex::new(&format!("(?:{a}|(?i:{b})|{b}{a})(?:1*(?:{b}|_{a}))"), flags).unwrap();
                    for s in &r.prog.sets {
                        assert_eq!(s.low, low_of(|c| s.slow(c)), "{a} {b} {flags}: {s:?}");
                        sets += 1;
                    }
                    for f in r.prog.gates.iter().chain([&r.prog.start]).filter_map(|g| g.filter.as_ref()) {
                        assert_eq!(f.low, low_of(|c| f.slow(c, &r.prog.sets)), "{a} {b} {flags}");
                        filters += 1;
                    }
                }
            }
        }
        println!("bit maps: {sets} classes and {filters} filters compared");
        assert!(sets > 1_000 && filters > 1_000);
    }

    #[test]
    fn step_budget_fails_closed() {
        // nested repeats that cannot match: the number of ways to split the run of 'a' doubles with every character
        let t = v(&("a".repeat(40) + "b"));
        let r = Regex::new(r"(a+)+$", 0).unwrap();
        set_step_limit(100_000);
        assert!(!take_exhausted());
        assert!(r.search(&t, 0, t.len()).is_none());
        assert!(exhausted(), "the attempt must report that it ran out of steps");
        // while the flag is up nothing matches, not even a pattern that would
        let easy = Regex::new("a", 0).unwrap();
        assert!(easy.search(&t, 0, t.len()).is_none());
        assert!(easy.match_at(&t, 0, t.len()).is_none());
        assert!(easy.find_iter(&t, 0, t.len()).is_empty());
        assert!(take_exhausted());
        assert!(!take_exhausted());
        assert_eq!(easy.find_iter(&t, 0, t.len()).len(), 40);
        // a match that would have been found with more steps is not returned as "found" either
        let t2 = v(&"a".repeat(5000));
        set_step_limit(1000);
        assert!(Regex::new(r"(?:a|b)+$", 0).unwrap().match_at(&t2, 0, t2.len()).is_none());
        assert!(take_exhausted());
        // the single-character repeat counts the characters it consumes (quadratic scans are bounded too)
        let t3 = v(&"1".repeat(3000));
        assert!(Regex::new(r"\d*x", 0).unwrap().search(&t3, 0, t3.len()).is_none());
        assert!(take_exhausted());
        set_step_limit(0);
        assert_eq!(step_limit(), DEFAULT_STEP_LIMIT);
        assert!(Regex::new(r"(?:a|b)+$", 0).unwrap().match_at(&t2, 0, t2.len()).is_some());
        assert!(!take_exhausted());
    }

    #[test]
    fn long_lines_do_not_overflow() {
        let t: Vec<char> = "ab c1".repeat(4000).chars().collect();
        for p in [r"[^\s]*", r"(?:\D{0,14}\d){6}", r"(?:[ab]|c)*", r"(?:ab|c|\s|1)+$", r"(?:(a)|b|(\s)|c|1)*?$"] {
            let r = Regex::new(p, 0).unwrap();
            let ms = r.find_iter(&t, 0, t.len());
            assert!(!ms.is_empty(), "{}", p);
        }
        // a single 20,000-iteration complex repeat (heap context stack, no native recursion)
        let r = Regex::new(r"(?:ab|c|\s|1)+$", 0).unwrap();
        assert_eq!(r.search(&t, 0, t.len()).map(|m| (m.start(), m.end())), Some((0, t.len())));
    }
}
