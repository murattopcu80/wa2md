//! The entries of `--extra-names` (request field `extra`). An entry is a person's name; `company:<name>` is a business or
//! brand name (issue #11) and gets the company label. Such a name never enters the name rules: its places are found here
//! and united with the masks of the engine (`plain::unite`, as the masks of the readers are). So it takes no person number,
//! is in no people list and changes nothing else that is masked.

use super::patterns::{part_combos, sorted_len_desc, Active};
use super::rx::Rx;
use crate::plain::{self, Sub};
use crate::pystr::*;
use crate::uni;
use std::collections::{BTreeSet, HashSet};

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

/// Is `w`, a word of a name as it is written, a sector, legal or everyday word? The signs around it and its dots do not
/// count (`Ltd.`, `A.Ş.`, `Ltd.Şti.`); a word with another sign in it (`D&R`, `Vex-lund`) is in no list.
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
    w.is_empty() || listed(&w.replace('.', "")) || a.as_.full_s(w)
        || (w.contains('.') && w.split('.').all(|p| p.chars().count() > 1 && listed(p)))
}

/// The finder of the company names of a chat
pub struct Firms {
    rx: Rx,
    label: Vec<char>,
}

impl Firms {
    /// What is masked for `names`: each whole name, and of its words and word combinations what a person entry would
    /// mask and is no sector, legal or everyday word. `persons` (keys of person names and of their words) stays theirs.
    pub fn build(a: &Active, names: &[String], persons: &HashSet<String>) -> Result<Option<Firms>, String> {
        let own = |w: &str| !generic(a, w);
        let free = |w: &str| !persons.contains(&a.key(w));
        let (mut phrases, mut joined) = (BTreeSet::new(), BTreeSet::new());
        for name in names {
            // a name with an emoji is also written without it
            let clean = join_ws(&a.k.clean_name.sub_lit(name, " "));
            for n in [name, &clean] {
                if !n.chars().any(uni::is_alnum) || !free(n) {
                    continue;
                }
                phrases.insert(n.clone());
                // the words as they are written, which is what a person entry looks for, and also without their signs
                let raw = split_ws(n);
                let bare: Vec<String> = raw.iter().map(|t| a.k.not_word.sub_lit(t, "")).filter(|t| !t.is_empty()).collect();
                for toks in [&raw, &bare] {
                    for (i, t) in toks.iter().enumerate() {
                        if t.chars().count() >= if i == 0 { 2 } else { 4 } && first_alpha(t) && own(t) && free(t) {
                            phrases.insert(t.clone());
                        }
                    }
                    if toks.len() > 2 {
                        phrases.extend(part_combos(toks).into_iter().filter(|w| w.iter().any(|t| own(t))).map(|w| w.join(" "))
                            .filter(|w| free(w)));
                    }
                }
                let own_bare: HashSet<String> = raw.iter().filter(|t| own(t)).map(|t| a.k.not_word.sub_lit(t, "")).collect();
                // written as one word, as a file name or a handle has it
                for f in a.concat_forms(n) {
                    if f.len() == bare.len() || f.iter().any(|t| own_bare.contains(t)) {
                        joined.insert(f.iter().enumerate()
                            .map(|(i, p)| format!("{}{}", a.name_regex(p, false), if i == f.len() - 1 { "" } else { r"[._\-]?" }))
                            .collect::<String>());
                    }
                }
            }
        }
        let mut alts = Vec::new();
        if !joined.is_empty() {
            alts.push(format!("(?P<cat>{})", sorted_len_desc(joined).join("|")));
        }
        if !phrases.is_empty() {
            // the endings as for a person: after an apostrophe, without one only after a word of 4 characters and more,
            // signs included (`K-Pop`), and not after a dot, which in a link is no part of the name
            alts.push(format!(r"(?<!\w)@?(?P<nm>{})(?:['\u2019]\w+|(?<=\S{{3}}\w)(?P<sx>{}))?(?!\w)",
                              a.first_alt(&phrases.into_iter().collect::<Vec<_>>()), a.sfx_rx));
        }
        if alts.is_empty() {
            return Ok(None);
        }
        Ok(Some(Firms { rx: Rx::new(&alts.join("|"))?, label: cv(&a.firma) }))
    }

    /// The places of `c` that hold a company name. An ending after an apostrophe stays where it is.
    pub fn subs(&self, c: &[char]) -> Vec<Sub> {
        self.rx.find_iter(c).iter().map(|m| {
            let en = self.rx.named(m, "nm").filter(|(x, y)| y > x).map_or(m.end(), |(_, y)| y);
            let mut to = self.label.clone();
            if self.rx.named(m, "sx").is_some_and(|(x, y)| y > x) {
                to.push('\'');
            }
            Sub { st: m.start(), en, to }
        }).collect()
    }
}
