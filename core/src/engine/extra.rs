//! The entries of `--extra-names` (request field `extra`). An entry is a person's name; `company:<name>` is a business or
//! brand name (issue #11) and gets the company label. Such a name never enters the name rules of the chat's engine: a
//! second engine, in which the name is a person's (a reader, `Anonymizer::add_reader`), finds its places with the person
//! rules, and they are united with the masks of the engine as those of every reader are. So the name takes no person
//! number, is in no people list and hides what a person entry hides. This file reads the entries and knows the one
//! thing a company entry leaves readable: sector, legal and everyday words standing alone (`alone`).

use super::patterns::Active;
use crate::plain;
use crate::pystr::*;
use crate::uni;
use std::collections::HashSet;

/// The one kind marker, the same in every language
const COMPANY: &str = "company";

/// Why an entry is refused. The texts are fixed and hold nothing of the entry.
#[derive(Debug)]
pub enum Bad {
    Kind,
    NoName,
}

impl Bad {
    pub fn text(&self) -> &'static str {
        match self {
            Bad::Kind => "extra names: unknown kind marker before ':' (known: company:)",
            Bad::NoName => "extra names: no name after company:",
        }
    }

    /// What the host gets to word its own message (unit `extra_entry`)
    pub fn code(&self) -> &'static str {
        match self {
            Bad::Kind => "kind",
            Bad::NoName => "name",
        }
    }
}

pub enum Entry {
    Person(String),
    Company(String),
}

/// `s` as a person reads it: the plain forms (crate::plain) in which the readers of a chat get the entry
fn read(s: &str) -> String {
    plain::FORMS.iter().fold(s.to_string(), |s, f| plain::plain_str(&s, *f).unwrap_or(s))
}

/// One word before the first `:` is a kind marker; an entry without one is a person's name. Marker and colon are judged
/// as they are read (`firma：X` with a full-width colon), so an entry that passes here passes in the readers too.
pub fn parse(entry: &str) -> Result<Entry, Bad> {
    let e = nfc(entry);
    match e.split_once(|c: char| c == ':' || read(&c.to_string()) == ":") {
        Some((kind, name)) if is_alpha(strip(&read(kind))) => {
            if strip(&read(kind)) != COMPANY {
                return Err(Bad::Kind);
            }
            let name = join_ws(name);
            if ![&name, &read(&name)].iter().all(|n| n.chars().any(uni::is_alnum)) {
                return Err(Bad::NoName);
            }
            Ok(Entry::Company(name))
        }
        _ => Ok(Entry::Person(strip(&e).to_string())),
    }
}

/// Is `w`, a word of a text as it is written, a sector, legal or everyday word? The signs around it do not count (`Ltd.`).
/// A word with a dot inside is one only as a legal form (`A.Ş.`) or as listed words with dots between them (`Ltd.Şti.`):
/// initials are a name, whatever word their letters spell (`D.R.`, `B.İ.Z.`). A word with another sign in it (`D&R`,
/// `Vex-lund`) is in no list.
fn generic(a: &Active, w: &str) -> bool {
    let word = |c: char| uni::is_alnum(c) || c == '_';
    let listed = |w: &str| {
        let k = a.key(w);
        a.ordinary_word(&k) || (a.lists.c.contains(&k) && !a.lists.g.contains(&k) && !a.lists.f.contains(&k))
    };
    let w = w.trim_matches(|c| !word(c));
    if !w.chars().all(|c| word(c) || c == '.') {
        return false;
    }
    if w.is_empty() {
        return true;
    }
    if !w.contains('.') {
        return listed(w) || a.as_.full_s(w);
    }
    a.as_.full_s(w) || w.split('.').all(|p| p.chars().count() > 1 && listed(p))
}

/// Does the place `text`, which the person rules mask for a company name, hold nothing but sector, legal and everyday
/// words standing alone? `names`: the keys of the whole names, which are masked whatever their words are.
pub fn alone(a: &Active, text: &str, names: &HashSet<String>) -> bool {
    !names.contains(&a.key(&join_ws(text))) && split_ws(text).iter().all(|w| generic(a, w))
}

/// A company name without the signs of its words (`Vex-lund Lojistik` -> `Vexlund Lojistik`): it is written so as well
pub fn bare(a: &Active, name: &str) -> String {
    split_ws(name).iter().map(|t| a.k.not_word.sub_lit(t, "")).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")
}
