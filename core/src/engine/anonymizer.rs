//! `class Anonymizer` of wa2md.py: construction (people, first scan, patterns), learning, masking (`text`, `sender`,
//! `media_name`). Message identity (`id(m)`) is the message index; texts without a message use the key `S(text)`.

use super::location;
use super::names::{Dec, Lm, TITLE_BARE};
use super::patterns::*;
use super::rx::{Rx, M};
use super::secrets::Sink;
use super::system::{pv, Msg, Part};
use crate::plain::{self, Form, LabelShapes, Plain, Sub};
use crate::pystr::*;
use crate::suffix;
use crate::uni;
use indexmap::IndexMap;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum CtxKey {
    None,
    Msg(usize),
    S(String),
}

#[derive(Clone)]
pub enum Src {
    Parts(Rc<Vec<Part>>),
    Text(String),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Lmap {
    Labels,
    Found,
    FoundCap,
    Ctx,
}

pub const FILE_EXT: &[&str] = &[
    ".jpg", ".jpeg", ".png", ".webp", ".gif", ".heic", ".bmp", ".mp4", ".3gp", ".mov", ".mkv", ".avi", ".webm", ".opus", ".ogg",
    ".mp3", ".m4a", ".aac", ".wav", ".amr", ".vcf", ".pdf", ".doc", ".docx", ".xls", ".xlsx", ".ppt", ".pptx", ".odt", ".ods",
    ".odp", ".rtf", ".csv", ".txt", ".pages", ".numbers", ".key", ".zip", ".rar", ".7z", ".tar", ".gz", ".tgz", ".bz2", ".xz",
];

pub struct Anonymizer {
    pub a: Rc<Active>,
    pub dom: Option<String>,
    pub chat: String,
    pub code: String,
    pub group: bool,
    pub title_in_text: bool,
    pub labels: IndexMap<String, String>,
    pub found: IndexMap<String, String>,
    pub found_cap: IndexMap<String, String>,
    pub ctx_labels: IndexMap<String, String>,
    label_counts: HashMap<String, usize>,
    pub origin: HashMap<String, String>,
    pub by_key: HashMap<String, String>,
    pub people: HashSet<String>,
    pub single: HashSet<String>,
    media: IndexMap<String, String>,
    pub stats: IndexMap<String, i64>,
    pub review: IndexMap<String, (String, i64, String, Vec<String>)>,
    pub counting: bool,
    cur: Option<usize>,
    pend: u8,
    /// the rule for typed surnames is off for this pass: a piece of a word is being masked (`glued`; the rule needs the
    /// line), or a reader masks the plain form of a text that holds a combining mark (`persons_masked`)
    piece: bool,
    /// the texts above and below the one being masked run on into it in digits (`set_beside`)
    beside: (bool, bool),
    secrets: Sink,
    cand: HashMap<usize, u32>,
    own: HashMap<usize, HashSet<String>>,
    cand_code: HashSet<usize>,
    pub route_keys: HashSet<String>,
    pub mstart: HashSet<String>,
    pub compiled: bool,
    pub lazy: HashSet<String>,
    quiet: HashSet<String>,
    pub pkeys: HashSet<String>,
    pub capk: HashSet<String>,
    /// keys that only the title after them shows (issue #40): no evidence for the word next to them
    pub title_only: HashSet<String>,
    pub capparts: HashMap<String, String>,
    pub contact_keys: HashSet<String>,
    adctx: HashMap<CtxKey, bool>,
    sigs: HashMap<CtxKey, HashSet<String>>,
    pub actx: (CtxKey, Src),
    pub ad_used: bool,
    pub sigok: bool,
    pre: HashMap<(CtxKey, String), (Vec<Dec>, bool)>,
    pre_keys: HashSet<CtxKey>,
    quiet_m: HashSet<(CtxKey, String)>,
    pub partof: HashMap<String, String>,
    pub prev_line: Option<String>,
    cat_keys: HashMap<String, String>,
    rx_t: Rc<Rx>,
    rx: Rc<Rx>,
    caprx: Option<Rc<Rx>>,
    url_rx: Rx,
    mparts: Vec<Rc<Vec<Part>>>,
    extra_msgs: HashMap<usize, Rc<Vec<Part>>>,
    /// the chat as given, for `readers` that are made later; None in a reader itself
    seed: Option<Seed>,
    readers: Vec<Reader>,
    /// the labels made for people that only a reader knows, by the key of the name
    reader_labels: HashMap<String, String>,
    /// the parts (three letters or more) of the names of the people known from the start, as the leak check of the tab
    /// round compares a name (`tab::norm`), in their own spelling and without their marks -> the label of the person,
    /// or the label of a shared name: what the rule for glued names looks up (issue #66, `glued_name`)
    name_parts: HashMap<String, String>,
    /// the text that `text` gave last, as it was before the removal of tracking parameters took something out of it
    /// (None: nothing went): `api::mask_chat_with` hands it to the tab round, whose leak check reads it (issue #64)
    pub before: Option<super::tracking::Before>,
}

struct Seed {
    msgs: Vec<Msg>,
    extra: Vec<String>,
    group: Option<bool>,
    /// what `Engine::anon_new` selected for the plain forms of the chat
    packs: Vec<ReaderPacks>,
}

/// The language packs of a plain form and its dominant language
pub type ReaderPacks = (Form, Rc<Active>, Option<String>);

/// The chat in one of its plain forms (crate::plain, issue #37): a second engine that sees the text as a person reads it
struct Reader {
    form: Form,
    an: Box<Anonymizer>,
    /// its person labels -> the labels of the engine it belongs to
    labels: HashMap<String, String>,
}

thread_local! {
    static PLAIN_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test hook (not reachable through `api::call` or the C ABI): the engine without the plain forms, as the frozen corpus of
/// tests/parity.rs recorded it.
pub fn plain_forms_off_for_test(off: bool) {
    PLAIN_OFF.with(|x| x.set(off));
}

/// A name or text as `form` reads it (the text itself when it has no such form)
fn read(s: &str, form: Form) -> String {
    plain::reading(&cv(s), form).map_or_else(|| s.to_string(), |p| st(&p.c))
}

pub fn read_msg(m: &Msg, form: Form) -> Msg {
    Msg { sender: m.sender.as_ref().map(|s| join_ws(&read(s, form))),
          parts: m.parts.as_ref().map(|ps| ps.iter().map(|p| (p.0.clone(), p.1.as_ref().map(|v| read(v, form)))).collect()),
          lines: m.lines.as_ref().map(|ls| ls.iter().map(|l| read(l, form)).collect()), system: m.system }
}

fn msg_strings(m: &Msg) -> impl Iterator<Item = &str> {
    m.sender.as_deref().into_iter().chain(m.parts.iter().flatten().filter_map(pv)).chain(m.lines.iter().flatten().map(|l| l.as_str()))
}

/// The plain forms that a chat has
pub fn plain_forms(msgs: &[Msg], chat: &str, extra: &[String]) -> Vec<Form> {
    if PLAIN_OFF.with(|x| x.get()) {
        return Vec::new();
    }
    plain::FORMS.iter().copied().filter(|f| {
        msgs.iter().flat_map(msg_strings).chain([chat]).chain(extra.iter().map(|x| x.as_str())).any(|s| plain::plain_str(s, *f).is_some())
    }).collect()
}

/// Runs of more pieces than this are compared as a whole only (`glued`)
const MAX_PIECES: usize = 12;

/// A part of a name with fewer letters than this is no find of the rule for glued names (issue #66): the leak check of
/// the tab round knows a name part from three characters on as well (`tab::leak_input`).
const GLUED_MIN: usize = 3;

pub struct AnonArgs<'a> {
    pub chat: &'a str,
    pub msgs: &'a [Msg],
    pub chat_no: String,
    pub code: Option<String>,
    pub extra: Vec<String>,
    pub group: Option<bool>,
}

fn clen(s: &str) -> usize {
    s.chars().count()
}

impl Anonymizer {
    // ---- _LabelMap
    fn map_mut(&mut self, w: Lmap) -> &mut IndexMap<String, String> {
        match w {
            Lmap::Labels => &mut self.labels,
            Lmap::Found => &mut self.found,
            Lmap::FoundCap => &mut self.found_cap,
            Lmap::Ctx => &mut self.ctx_labels,
        }
    }

    fn count_down(&mut self, old: &str) {
        if let Some(n) = self.label_counts.get_mut(old) {
            *n -= 1;
            if *n == 0 {
                self.label_counts.remove(old);
            }
        }
    }

    pub fn lset(&mut self, w: Lmap, k: &str, v: &str) {
        if let Some(old) = self.map_mut(w).get(k).cloned() {
            self.count_down(&old);
        }
        self.map_mut(w).insert(k.to_string(), v.to_string());
        *self.label_counts.entry(v.to_string()).or_insert(0) += 1;
    }

    fn ldel(&mut self, w: Lmap, k: &str) {
        if let Some(old) = self.map_mut(w).shift_remove(k) {
            self.count_down(&old);
        }
    }

    fn person(&mut self, real: &str, origin: &str, same: Option<&str>) {
        if real.is_empty() || self.labels.contains_key(real) {
            return;
        }
        let a = self.a.clone();
        let kr = a.key(real);
        let lab = if let Some(l) = same.and_then(|s| self.labels.get(s)) {
            l.clone()
        } else if let Some(l) = self.by_key.get(&kr) {
            l.clone()
        } else {
            let l = a.p.labels.person(self.label_counts.len() + 1);
            self.origin.insert(l.clone(), origin.to_string());
            l
        };
        self.lset(Lmap::Labels, real, &lab);
        self.by_key.entry(kr).or_insert_with(|| lab.clone());
        let clean = join_ws(&a.k.clean_name.sub_lit(real, " "));
        if !clean.is_empty() && clean != real && clean.chars().any(uni::is_alpha) && !self.labels.contains_key(&clean) {
            self.lset(Lmap::Labels, &clean, &lab);
            self.by_key.entry(a.key(&clean)).or_insert(lab);
        }
    }

    /// The engine of a chat: `as_is` plus a reader per plain form that a text, a sender or the title has (`readers`: its packs)
    pub fn new(a: Rc<Active>, dom: Option<String>, args: AnonArgs, readers: Vec<ReaderPacks>) -> Result<Anonymizer, String> {
        // kept because a text that comes later without its message (a file name, a quote) can have a plain form too
        let seed = Seed { msgs: args.msgs.to_vec(), extra: args.extra.clone(), group: args.group, packs: readers };
        let mut z = Anonymizer::as_is(a, dom, args)?;
        let forms: Vec<Form> = seed.packs.iter().map(|x| x.0).collect();
        z.seed = Some(seed);
        for f in forms {
            z.add_reader(f)?;
        }
        Ok(z)
    }

    fn add_reader(&mut self, form: Form) -> Result<(), String> {
        let seed = self.seed.as_ref().ok_or("a reader has no reader")?;
        let mut msgs: Vec<Msg> = seed.msgs.iter().map(|m| read_msg(m, form)).collect();
        let extra: Vec<String> = seed.extra.iter().map(|x| read(x, form)).collect();
        let names: Vec<(String, String)> = self.labels.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        // `Bare`: only the words with a mark lose it in a text; a name is known by its letters alone as well, so the reader
        // meets every sender once more under that name (a message without a text)
        if form == Form::Bare {
            for (real, _) in &names {
                let b = plain::bare_name(real);
                if b != *real {
                    msgs.push(Msg { sender: Some(join_ws(&b)), parts: Some(Vec::new()), lines: None, system: false });
                }
            }
        }
        let chat = read(&self.chat, form);
        let (a, dom) = seed.packs.iter().find(|x| x.0 == form).map_or((self.a.clone(), self.dom.clone()), |x| (x.1.clone(), x.2.clone()));
        let mut an = Anonymizer::as_is(a, dom, AnonArgs { chat: &chat, msgs: &msgs, chat_no: String::new(),
            code: Some(self.code.clone()), extra, group: seed.group })?;
        for (id, ps) in &self.extra_msgs {
            an.register_msg(*id, &read_msg(&Msg { sender: None, parts: Some(ps.to_vec()), lines: None, system: false }, form));
        }
        let mut labels = HashMap::new();
        // a name that reads the same in both comes before one that only its plain form gives, and that before the bare one
        let ways: [fn(&str, Form) -> String; 3] = [|s, _| s.to_string(), |s, f| join_ws(&read(s, f)), |s, _| join_ws(&plain::bare_name(s))];
        for way in ways {
            for (real, lab) in &names {
                if let Some(l) = an.labels.get(&way(real, form)) {
                    labels.entry(l.clone()).or_insert_with(|| lab.clone());
                }
            }
        }
        self.readers.push(Reader { form, an: Box::new(an), labels });
        Ok(())
    }

    /// `Anonymizer.__init__` (after `select_packs`: `a` is the active pack set, `dom` the dominant language)
    fn as_is(a: Rc<Active>, dom: Option<String>, args: AnonArgs) -> Result<Anonymizer, String> {
        let msgs = args.msgs;
        let chat = nfc(args.chat);
        let code = match args.code {
            Some(c) if !c.is_empty() => c,
            _ => a.p.labels.chat.replace("{n}", &args.chat_no),
        };
        let never = Rc::new(Rx::new(&a.never)?);
        let mut z = Anonymizer {
            a: a.clone(), dom, chat: chat.clone(), code: code.clone(), group: false, title_in_text: false,
            labels: IndexMap::new(), found: IndexMap::new(), found_cap: IndexMap::new(), ctx_labels: IndexMap::new(),
            label_counts: HashMap::new(), origin: HashMap::new(), by_key: HashMap::new(), people: HashSet::new(),
            single: HashSet::new(), media: IndexMap::new(), stats: IndexMap::new(), review: IndexMap::new(),
            counting: false, cur: None, pend: 0, piece: false, beside: (false, false), secrets: BTreeSet::new(), cand: HashMap::new(), own: HashMap::new(),
            cand_code: HashSet::new(), route_keys: HashSet::new(), mstart: HashSet::new(), compiled: false,
            lazy: HashSet::new(), quiet: HashSet::new(), pkeys: HashSet::new(), capk: HashSet::new(), title_only: HashSet::new(),
            capparts: HashMap::new(), contact_keys: HashSet::new(), adctx: HashMap::new(), sigs: HashMap::new(),
            actx: (CtxKey::None, Src::Text(String::new())), ad_used: false, sigok: false, pre: HashMap::new(),
            pre_keys: HashSet::new(), quiet_m: HashSet::new(), partof: HashMap::new(), prev_line: None,
            cat_keys: HashMap::new(), rx_t: never.clone(), rx: never, caprx: None, url_rx: Rx::new(&a.never)?,
            mparts: Vec::new(), extra_msgs: HashMap::new(), seed: None, readers: Vec::new(), reader_labels: HashMap::new(),
            name_parts: HashMap::new(), before: None,
        };
        let mparts: Vec<Rc<Vec<Part>>> = msgs.iter()
            .map(|m| Rc::new(if m.has_body() { a.message_parts(m) } else { Vec::new() })).collect();
        z.mparts = mparts.clone();
        z.group = match args.group {
            Some(g) => g,
            None => a.is_group(msgs, &chat),
        };
        let titles = if z.group { a.title_senders(msgs, &chat) } else { HashSet::new() };
        for m in msgs {
            if let Some(s) = &m.sender {
                z.person(s, "sender", None);
            }
        }
        for (m, ps) in msgs.iter().zip(&mparts) {
            if !ps.is_empty() && m.sender.as_ref().map_or(true, |s| titles.contains(s)) {
                let body = ps.iter().filter(|p| p.0 == "text").filter_map(pv).collect::<Vec<_>>().join(" ");
                if m.sender.is_none() || a.title_event_line(&body) {
                    for (real, same) in a.system_people(&body) {
                        z.person(&real, "system_line", same.as_deref());
                    }
                }
            }
        }
        for real in &args.extra {
            z.person(strip(&nfc(real)), "extra_name", None);
        }
        if !z.group {
            z.person(&chat, "chat_name", None);
        }
        z.people = z.labels.values().cloned().collect();
        z.single = z.labels.keys().filter(|r| count_ws(&nfc(r)) == 1).map(|r| a.key(r)).collect();
        let mut owners: HashMap<String, BTreeSet<String>> = HashMap::new();
        for (real, lab) in &z.labels {
            for w in cv(&nfc(real)).split(|x| !uni::is_alpha(*x)).filter(|w| w.len() >= GLUED_MIN) {
                let w = st(w);
                for form in [crate::tab::norm(&w), crate::tab::norm(&plain::bare_name(&w))] {
                    owners.entry(form).or_default().insert(lab.clone());
                }
            }
        }
        z.name_parts = owners.into_iter().map(|(k, labs)| {
            let lab = if labs.len() == 1 { labs.into_iter().next().unwrap() } else { a.unknown.clone() };
            (k, lab)
        }).collect();
        let mtext: Vec<String> = mparts.iter().map(|ps| {
            ps.iter().filter(|p| p.0 == "text" || p.0 == "quote").filter_map(pv).collect::<Vec<_>>().join(" ")
        }).collect();
        let nm = msgs.len();
        for i in 0..nm {
            if a.code_ctx.has_s(&a.key(&mtext[i])) {
                for j in i.saturating_sub(3)..(i + 4).min(nm) {
                    if j != i && a.k.d68.full_s(strip(&mtext[j])) {
                        z.cand_code.insert(j);
                    }
                }
            }
        }
        for i in 0..nm {
            let c = cv(&mtext[i]);
            if !a.kw_any.has(&c) && !a.otp_kw.has(&c) {
                continue;
            }
            let nd: u32 = if a.otp_short.has_s(&a.key(&mtext[i])) { 4 } else { 6 };
            for j in i.saturating_sub(3)..(i + 4).min(nm) {
                let toks = split_ws(&mtext[j]);
                let mut own: HashSet<String> = mparts[j].iter().filter(|p| p.0 == "file").filter_map(pv)
                    .map(|v| nfc(strip(v))).collect();
                let more: Vec<String> = own.iter().map(|v| basename_any(v)).collect();
                own.extend(more);
                if j != i && (1..=2).contains(&toks.len()) && toks.iter().any(|t| a.cred_like(t, nd) && !own.contains(&nfc(t))) {
                    let cur = *z.cand.get(&j).unwrap_or(&9);
                    z.cand.insert(j, nd.min(cur));
                    if !own.is_empty() {
                        z.own.insert(j, own);
                    }
                }
            }
        }
        let mut firsts: IndexMap<String, Vec<String>> = IndexMap::new();
        let mut lasts: IndexMap<String, Vec<String>> = IndexMap::new();
        let mut toktext: HashMap<String, String> = HashMap::new();
        let reals: Vec<(String, String)> = z.labels.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        for (real, _) in &reals {
            let toks = split_ws(&nfc(real));
            if toks.len() > 1 {
                for (ti, t) in toks.iter().enumerate() {
                    let (d, mn) = if ti == 0 { (&mut firsts, 2) } else { (&mut lasts, 4) };
                    if clen(t) >= mn && first_alpha(t) {
                        let kt = a.key(t);
                        let e = d.entry(kt.clone()).or_default();
                        if !e.contains(real) {
                            e.push(real.clone());
                        }
                        toktext.entry(kt).or_insert_with(|| t.clone());
                    }
                }
            }
        }
        let mut full_keys: HashSet<String> = reals.iter().map(|(r, _)| a.key(r)).collect();
        full_keys.insert(a.key(&chat));
        let mut owners: IndexMap<String, Vec<String>> = IndexMap::new();
        for d in [&firsts, &lasts] {
            for (k, rs) in d {
                let e = owners.entry(k.clone()).or_default();
                for r in rs {
                    if !e.contains(r) {
                        e.push(r.clone());
                    }
                }
            }
        }
        let mut first_names: Vec<String> = Vec::new();
        for (k, own) in &owners {
            if full_keys.contains(k) {
                continue;
            }
            let labs: HashSet<&String> = own.iter().map(|r| &z.labels[r]).collect();
            let v = if labs.len() == 1 { z.labels[&own[0]].clone() } else { a.unknown.clone() };
            z.by_key.insert(k.clone(), v);
            first_names.push(toktext[k].clone());
        }
        let (gl, fl) = (&a.lists.g, &a.lists.f);
        z.route_keys = owners.keys().filter(|k| !full_keys.contains(*k) && a.pure_place(k) && !gl.contains(*k)
            && !fl.contains(*k) && !a.surname_sfx.has_s(k)).cloned().collect();
        let single: Vec<String> = reals.iter().map(|(r, _)| nfc(r)).filter(|r| count_ws(r) == 1).collect();
        let mut win_names: Vec<String> = Vec::new();
        let mut combo: IndexMap<String, (String, HashSet<String>)> = IndexMap::new();
        for (real, lab) in &reals {
            let toks = split_ws(&nfc(real));
            if toks.len() > 2 {
                for w in part_combos(&toks) {
                    let j = w.join(" ");
                    combo.entry(a.key(&j)).or_insert_with(|| (j.clone(), HashSet::new())).1.insert(lab.clone());
                }
            }
        }
        for (k, (disp, labs)) in &combo {
            if full_keys.contains(k) {
                continue;
            }
            let v = if labs.len() == 1 { labs.iter().next().unwrap().clone() } else { a.unknown.clone() };
            z.by_key.insert(k.clone(), v);
            win_names.push(disp.clone());
        }
        z.mstart = reals.iter().map(|(r, _)| r).chain(win_names.iter()).filter(|n| count_ws(n) > 1)
            .map(|n| a.key(&split_ws(n)[0])).collect();
        z.pkeys = z.by_key.iter().filter(|(_, lab)| z.participant(Some(lab.as_str()))).map(|(k, _)| k.clone()).collect();
        // first scan of the chat's own messages
        let mut bare: Vec<String> = Vec::new();
        for (mi, (m, ps)) in msgs.iter().zip(&mparts).enumerate() {
            if m.sender.is_none() {
                continue;
            }
            let mctx = (CtxKey::Msg(mi), Src::Parts(ps.clone()));
            z.prev_line = None;
            for (kind, v0) in ps.iter() {
                let v = v0.as_deref().unwrap_or("");
                if v.is_empty() || kind == "omitted" || kind != "text" {
                    z.prev_line = None;
                }
                if v.is_empty() || kind == "omitted" {
                    continue;
                }
                let v = if kind == "file" { a.k.file_flat.sub_lit(&splitext(v).0, " ") } else { v.to_string() };
                z.actx = if kind == "quote" { (CtxKey::S(v.clone()), Src::Text(v.clone())) } else { mctx.clone() };
                z.sigok = kind == "text";
                for line in v.split('\n') {
                    z.ad_used = false;
                    let dec = z.scan(&cv(line));
                    z.prev_line = Some(line.to_string());
                    if dec.is_empty() && kind != "file" {
                        if z.ad_used {
                            z.quiet_m.insert((z.actx.0.clone(), line.to_string()));
                        } else {
                            z.quiet.insert(line.to_string());
                        }
                    }
                    for d in &dec {
                        if d.why == TITLE_BARE {
                            bare.push(d.disp.clone());
                        } else if d.act == "rx" || d.act == "learn" {
                            z.learn(&d.disp, &d.why);
                        } else if d.act == "ctx" {
                            z.ctx_label(&d.k, &d.why, Some(&d.disp));
                        }
                    }
                    let loc: Vec<Dec> = dec.iter().filter(|d| d.act == "ctx" || d.act == "company").cloned().collect();
                    let done = !dec.is_empty() && dec.iter().all(|d| {
                        d.act == "learn" || (matches!(d.act, "rx" | "ctx" | "company")
                            && matches!(d.why.as_str(), "contact" | "signature" | "company"))
                    });
                    if !loc.is_empty() && kind != "file" {
                        z.pre.entry((z.actx.0.clone(), line.to_string())).or_insert((loc, done));
                        z.pre_keys.insert(z.actx.0.clone());
                    } else if done && kind != "file" {
                        z.quiet_m.insert((z.actx.0.clone(), line.to_string()));
                    }
                }
            }
        }
        z.actx = (CtxKey::None, Src::Text(String::new()));
        z.sigok = false;
        z.by_key.entry(a.key(&chat)).or_insert_with(|| code.clone());
        let (g, f, al) = (&a.lists.g, &a.lists.f, &a.lists.a);
        let toks = split_ws(&chat);
        let ttoks: Vec<String> = toks.iter().map(|t| a.k.not_word.sub_lit(t, "")).collect();
        let cal = |k: &str| a.takvim.contains(k) || a.capword.contains(k);
        let personal = ttoks.iter().filter(|t| !t.is_empty()).any(|t| {
            let k = a.key(t);
            a.family.contains(&k) || (clen(t) >= 3 && owners.contains_key(&k))
                || (clen(t) >= 3 && g.contains(&k) && !al.contains(&k) && !cal(&k))
        });
        z.title_in_text = !z.group || personal;
        let namelike = |i: usize| -> bool {
            let t = &ttoks[i];
            let k = a.key(t);
            if clen(t) < 3 || a.family.contains(&k) || a.hon_stop.contains(&k) || a.title_stop.contains(&k) || cal(&k) {
                return false;
            }
            if owners.contains_key(&k) || ((g.contains(&k) || f.contains(&k)) && !al.contains(&k)) {
                return true;
            }
            first_upper(t) && i + 1 < ttoks.len() && a.family.contains(&a.key(&ttoks[i + 1]))
        };
        let named: BTreeSet<usize> = if !z.group { (0..toks.len()).collect() } else { (0..toks.len()).filter(|i| namelike(*i)).collect() };
        let mut chat_wins: Vec<String> = Vec::new();
        let mut chat_wins_named: Vec<String> = Vec::new();
        if toks.len() > 2 {
            for i in 0..toks.len() {
                for j in i + 2..=toks.len() {
                    let w = &toks[i..j];
                    if w.iter().all(|t| clen(t) >= 2) && w.iter().map(|t| clen(t)).sum::<usize>() >= CAT_MIN {
                        let mut fw = w.to_vec();
                        for _ in 0..2 {
                            let win = fw.join(" ");
                            if !chat_wins.contains(&win) {
                                z.by_key.entry(a.key(&win)).or_insert_with(|| code.clone());
                                chat_wins.push(win.clone());
                                if named.iter().any(|x| (i..j).contains(x)) {
                                    chat_wins_named.push(win);
                                }
                            }
                            fw.reverse();
                        }
                    }
                }
            }
        }
        let mut title_single: Vec<String> = Vec::new();
        if z.group && personal && ttoks.iter().filter(|t| !t.is_empty()).count() > 1 {
            for i in &named {
                let k = a.key(&ttoks[*i]);
                if first_upper(&ttoks[*i]) && !z.by_key.contains_key(&k) {
                    z.by_key.insert(k, code.clone());
                    title_single.push(ttoks[*i].clone());
                }
            }
        }
        for disp in &bare {
            z.learn(disp, TITLE_BARE);
        }
        let found_single: Vec<String> = z.found.keys().filter(|n| count_ws(n) == 1).cloned().collect();
        // py set order
        let sfx_names = sorted_len_desc(first_names.iter().chain(&single).chain(&found_single).chain(&title_single)
            .filter(|n| clen(n) >= 4 && first_alpha(n) && z.by_key.contains_key(&a.key(n))).cloned().collect());
        let (mut forms, mut chat_forms, mut chat_forms_named) = (Vec::new(), Vec::new(), Vec::new());
        for (real, lab) in &reals {
            for fm in a.concat_forms(real) {
                z.cat_keys.entry(a.key(&fm.concat())).or_insert_with(|| lab.clone());
                forms.push(fm);
            }
        }
        let nkeys: HashSet<String> = named.iter().map(|i| a.key(&ttoks[*i])).collect();
        for fm in a.concat_forms(&chat) {
            z.cat_keys.entry(a.key(&fm.concat())).or_insert_with(|| code.clone());
            if fm.iter().any(|x| nkeys.contains(&a.key(x))) {
                chat_forms_named.push(fm.clone());
            }
            chat_forms.push(fm);
        }
        let mut body: Vec<String> = reals.iter().map(|(r, _)| r.clone()).collect();
        body.extend(first_names.iter().cloned());
        body.extend(win_names.iter().cloned());
        body.extend(z.found.keys().cloned());
        let caps: Vec<String> = z.found_cap.keys().cloned().collect();
        let mut names_t = body.clone();
        names_t.push(chat.clone());
        names_t.extend(chat_wins.iter().cloned());
        names_t.extend(title_single.iter().cloned());
        z.rx_t = z.compile(&names_t, &[forms.clone(), chat_forms].concat(), &sfx_names, &caps)?;
        if !z.title_in_text {
            z.rx = z.compile(&body, &forms, &sfx_names, &caps)?;
        } else if z.group {
            let mut nn = body.clone();
            nn.push(chat.clone());
            nn.extend(chat_wins_named.iter().cloned());
            nn.extend(title_single.iter().cloned());
            z.rx = z.compile(&nn, &[forms, chat_forms_named].concat(), &sfx_names, &caps)?;
        } else {
            z.rx = z.rx_t.clone();
        }
        z.caprx = if caps.is_empty() { None } else { Some(z.compile(&[], &[], &[], &caps)?) };
        z.compiled = true;
        z.url_rx = Rx::new(&format!(r"(?:{}|{})[\w\-]*(?:\.[\w\-]+)*?\.(?i:{URL_TLD})(?P<ur>[/?#][^\s]*)", a.url_labels,
                                    re_escape(&code)))?;
        Ok(z)
    }

    /// `Anonymizer._compile`
    fn compile(&self, names: &[String], forms: &[Vec<String>], sfx_names: &[String], caps: &[String]) -> Result<Rc<Rx>, String> {
        let a = &self.a;
        // py set order
        let names = sorted_len_desc(names.iter().map(|x| nfc(x)).filter(|n| !strip(n).is_empty()).collect());
        let mut alts = vec![format!("(?P<wame>{WAME})"), format!("(?P<social>{})", social()), format!("(?P<iban>{})", a.iban),
                            format!("(?P<ibanx>{IBAN_ANY})"), format!("(?P<email>{EMAIL})")];
        // py set order
        let cats = sorted_len_desc(forms.iter().map(|f| {
            f.iter().enumerate().map(|(i, p)| format!("{}{}", a.name_regex(p, false), if i == f.len() - 1 { "" } else { r"[._\-]?" }))
                .collect::<String>()
        }).collect());
        if !cats.is_empty() {
            alts.push(format!("(?P<cat>{})", cats.join("|")));
        }
        // py set order
        let caps = sorted_len_desc(caps.iter().filter(|c| !strip(c).is_empty()).map(|c| nfc(c)).collect());
        if !names.is_empty() || !caps.is_empty() {
            let parts = [a.first_alt(&names), caps.iter().map(|c| a.name_regex(c, true)).collect::<Vec<_>>().join("|")];
            let nm = parts.iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join("|");
            alts.push(format!(r"(?P<name>(?<!\w)@?(?P<nm>{nm})(?P<suf>['\u2019]\w+)?(?!\w))"));
        }
        if !sfx_names.is_empty() {
            alts.push(format!(r"(?P<nsfx>(?<!\w)@?(?P<nn>{})(?P<sx>{})(?!\w))", a.first_alt(sfx_names), a.sfx_rx));
        }
        alts.push(format!("(?P<phone>{})", a.phone));
        alts.push(format!("(?P<tckn>{})", a.tckn));
        alts.push(format!("(?P<plaka>{})", a.plaka));
        a.compile_cached(&alts.join("|"))
    }

    /// How many person labels this chat has: they are numbered 1 to this, without a gap (`new_label`)
    pub fn label_count(&self) -> usize {
        self.label_counts.len()
    }

    fn new_label(&mut self, origin: &str) -> String {
        let lab = self.a.p.labels.person(self.label_counts.len() + 1);
        self.origin.insert(lab.clone(), origin.to_string());
        lab
    }

    /// `Anonymizer._learn`
    pub fn learn(&mut self, disp: &str, why: &str) -> String {
        let a = self.a.clone();
        let k = a.key(disp);
        let weak = why == TITLE_BARE;
        let why = if weak { "honorific" } else { why };
        let by_contact = why == "contact" || why == "signature";
        let known = self.by_key.contains_key(&k);
        if weak && known {
            return self.by_key[&k].clone();
        }
        let parts = split_ws(disp);
        let k0: Option<String> = if parts.len() == 2 { Some(a.key(&parts[0])) } else { None };
        let strong_why = why == "mention" || why == "honorific";
        if known && !by_contact && !self.contact_keys.contains(&k)
            && !(k0.as_ref().map_or(false, |x| strong_why && self.contact_keys.contains(x)))
        {
            return self.by_key[&k].clone();
        }
        let (g, f, al) = (&a.lists.g, &a.lists.f, &a.lists.a);
        let part_cap = why == "signature" || (why == "contact" && !parts.iter().any(|p| g.contains(&a.key(p))));
        let mut cap = part_cap && (why == "signature" || !parts.iter().any(|p| self.pkeys.contains(&a.key(p))));
        let lower_word = if a.lcc { &a.lists.lw } else { &a.lists.c };
        cap = cap || (!lower_word.is_empty() && parts.len() == 1 && lower_word.contains(&k));
        cap = cap || (strong_why && parts.len() == 1 && al.contains(&k) && !g.contains(&k));
        cap = cap || weak;
        let lab;
        if known {
            lab = self.by_key[&k].clone();
            if (!by_contact && self.contact_keys.contains(&k)) || (!cap && self.capk.contains(&k)) {
                self.strengthen(&k, disp, by_contact);
            }
        } else {
            let first = match &k0 {
                Some(x) if !self.partof.contains_key(x) => self.by_key.get(x).or_else(|| self.ctx_labels.get(x)).cloned(),
                _ => None,
            };
            lab = match first {
                Some(fl) if !self.people.contains(&fl) && fl != self.code && fl != a.unknown => fl,
                _ => match self.ctx_labels.get(&k).or_else(|| self.capparts.get(&k)).cloned() {
                    Some(l) => l,
                    None => self.new_label(if why == "signature" { "contact" } else { why }),
                },
            };
            self.lset(if cap { Lmap::FoundCap } else { Lmap::Found }, disp, &lab);
            self.by_key.insert(k.clone(), lab.clone());
            if cap {
                self.capk.insert(k.clone());
            }
            if weak {
                self.title_only.insert(k.clone());
            }
            if by_contact {
                self.contact_keys.insert(k.clone());
            }
            if part_cap && parts.len() > 1 {
                for p in &parts {
                    let pk = a.key(p);
                    if clen(p) >= 3 && !self.by_key.contains_key(&pk) && !a.hon_stop.contains(&pk) && !a.hon.full_s(&pk) {
                        let v = if self.capparts.get(&pk).map_or(true, |x| *x == lab) { lab.clone() } else { a.unknown.clone() };
                        self.capparts.insert(pk, v);
                    }
                }
            }
            if self.compiled {
                self.lazy.insert(k.clone());
            }
        }
        if let Some(k0) = &k0 {
            if !al.contains(k0) && (g.contains(k0) || strong_why) {
                if !self.by_key.contains_key(k0) {
                    let lw = !lower_word.is_empty() && lower_word.contains(k0);
                    self.lset(if lw { Lmap::FoundCap } else { Lmap::Found }, &parts[0], &lab);
                    if lw {
                        self.capk.insert(k0.clone());
                    }
                    self.by_key.insert(k0.clone(), lab.clone());
                    if by_contact {
                        self.contact_keys.insert(k0.clone());
                    }
                    if self.compiled {
                        self.lazy.insert(k0.clone());
                    }
                } else if !by_contact && self.contact_keys.contains(k0) {
                    self.strengthen(k0, &parts[0], false);
                }
            }
        }
        if why == "contact" && parts.len() > 1 && !part_cap {
            for p in &parts {
                let pk = a.key(p);
                if !self.by_key.contains_key(&pk) && !al.contains(&pk) && clen(p) >= 3 && !a.ordinary(&pk) {
                    let c = !g.contains(&pk) && !f.contains(&pk);
                    self.lset(if c { Lmap::FoundCap } else { Lmap::Found }, p, &lab);
                    self.by_key.insert(pk.clone(), lab.clone());
                    self.partof.insert(pk.clone(), k.clone());
                    self.contact_keys.insert(pk.clone());
                    if c {
                        self.capk.insert(pk.clone());
                    }
                    if self.compiled {
                        self.lazy.insert(pk);
                    }
                } else if self.partof.get(&pk).map_or(false, |x| *x != k)
                    && self.by_key.get(&pk).map_or(true, |x| *x != lab && *x != a.unknown)
                {
                    self.by_key.insert(pk, a.unknown.clone());
                }
            }
        }
        lab
    }

    /// `_known`
    pub fn known(&self, k: &str) -> bool {
        self.by_key.contains_key(k) && !self.contact_keys.contains(k)
    }

    fn strengthen(&mut self, k: &str, disp: &str, by_contact: bool) -> String {
        let a = self.a.clone();
        let lab = self.by_key[k].clone();
        let ds: Vec<String> = self.found_cap.keys().filter(|d| a.key(d) == k).cloned().collect();
        for d in ds {
            let v = self.found_cap[&d].clone();
            self.ldel(Lmap::FoundCap, &d);
            self.lset(Lmap::Found, &d, &v);
        }
        self.lset(Lmap::Found, disp, &lab);
        self.capk.remove(k);
        self.title_only.remove(k);
        if !by_contact {
            self.contact_keys.remove(k);
        }
        if self.compiled {
            self.lazy.insert(k.to_string());
        }
        lab
    }

    fn src_lines(&self) -> Vec<String> {
        match &self.actx.1 {
            Src::Text(s) => lines(s),
            Src::Parts(ps) => ps.iter().filter(|p| p.0 == "text").filter_map(pv).flat_map(|v| lines(v)).collect(),
        }
    }

    /// `_ad_ctx`
    pub fn ad_ctx(&mut self) -> bool {
        self.ad_used = true;
        if let Some(v) = self.adctx.get(&self.actx.0) {
            return *v;
        }
        let v = self.src_lines().iter().any(|l| self.a.ad_line(l));
        self.adctx.insert(self.actx.0.clone(), v);
        v
    }

    /// `_sig_ctx`
    pub fn sig_ctx(&mut self, line: &str) -> bool {
        if !self.sigs.contains_key(&self.actx.0) {
            let tl: Vec<String> = self.src_lines().into_iter().filter(|l| !strip(l).is_empty()).collect();
            let fl: Vec<bool> = tl.iter().map(|l| self.a.ad_line(l)).collect();
            let s: HashSet<String> = (0..tl.len())
                .filter(|&i| !fl[i] && ((i > 0 && fl[i - 1]) || (i + 1 < tl.len() && fl[i + 1])))
                .map(|i| tl[i].clone()).collect();
            self.sigs.insert(self.actx.0.clone(), s);
        }
        self.sigs[&self.actx.0].contains(line)
    }

    /// `_ctx_label`
    pub fn ctx_label(&mut self, k: &str, why: &str, disp: Option<&str>) -> String {
        if let Some(l) = self.by_key.get(k) {
            return l.clone();
        }
        if !self.ctx_labels.contains_key(k) {
            let a = self.a.clone();
            let parts = split_ws(k);
            let mut lab: Option<String> = None;
            if parts.len() > 1 && !self.partof.contains_key(&parts[0]) {
                lab = self.by_key.get(&parts[0]).or_else(|| self.ctx_labels.get(&parts[0])).cloned();
                if lab.is_none() && disp.map_or(false, |d| !d.is_empty()) && a.lists.g.contains(&parts[0]) && !a.lists.a.contains(&parts[0]) {
                    let d0 = split_ws(disp.unwrap());
                    if let Some(d0) = d0.first() {
                        lab = Some(self.learn(d0, why));
                    }
                }
                if let Some(l) = &lab {
                    if self.participant(Some(l)) || *l == a.unknown {
                        lab = None;
                    }
                }
            }
            let v = match lab.or_else(|| self.capparts.get(k).cloned()) {
                Some(l) => l,
                None => self.new_label(why),
            };
            self.lset(Lmap::Ctx, k, &v);
        }
        self.ctx_labels[k].clone()
    }

    /// `_participant`
    pub fn participant(&self, lab: Option<&str>) -> bool {
        match lab {
            Some(l) => self.people.contains(l) || l == self.code || l == self.a.unknown,
            None => false,
        }
    }

    fn bump(&mut self, cat: &str, n: i64) {
        *self.stats.entry(cat.to_string()).or_insert(0) += n;
    }

    pub fn place_unclear(&mut self) {
        self.bump("place_unclear", 1);
    }

    /// `_ctx`
    fn ctx(&mut self, text: &str, raw: Option<&str>) -> String {
        let mut ls = lines(text);
        let mut rlines = raw.map(lines);
        if rlines.as_ref().map_or(false, |r| r.len() != ls.len()) {
            rlines = None;
        }
        let key = self.actx.0.clone();
        for n in 0..ls.len() {
            if let Some(r) = &rlines {
                if self.quiet.contains(&r[n]) || self.quiet_m.contains(&(key.clone(), r[n].clone())) {
                    continue;
                }
            }
            self.prev_line = if n > 0 {
                Some(match &rlines {
                    Some(r) => r[n - 1].clone(),
                    None => ls[n - 1].clone(),
                })
            } else {
                None
            };
            let line = cv(&ls[n]);
            let dec = self.scan(&line);
            let mut rev: Vec<(String, String, String)> = Vec::new();
            let mut subs: Vec<(usize, usize, String)> = Vec::new();
            for d in dec.iter().rev() {
                if d.act == "review" {
                    rev.push((d.k.clone(), d.disp.clone(), d.why.clone()));
                    continue;
                }
                if d.act == "mark" || d.act == "learn" {
                    if d.act == "learn" {
                        self.learn(&d.disp, &d.why);
                    }
                    continue;
                }
                let lab = match d.act {
                    "rx" => self.learn(&d.disp, &d.why),
                    "ctx" => self.ctx_label(&d.k, &d.why, Some(&d.disp)),
                    "company" => self.a.firma.clone(),
                    _ => d.k.clone(),
                };
                if self.counting {
                    let cat = self.origin.get(&lab).cloned().unwrap_or_else(|| d.why.clone());
                    self.bump(&cat, 1);
                }
                subs.push((d.st, d.en, lab));
            }
            let mut out = line.clone();
            if !subs.is_empty() {
                out = Vec::with_capacity(line.len());
                let mut pos = 0;
                for (s, e, lab) in subs.iter().rev() {
                    out.extend_from_slice(&line[pos.min(*s)..*s]);
                    out.extend(lab.chars());
                    pos = *e;
                }
                out.extend_from_slice(&line[pos.min(line.len())..]);
            }
            ls[n] = st(&out);
            if !rev.is_empty() && self.counting {
                for (k, disp, why) in rev.iter().rev() {
                    let why = if why == "honorific" { "honorific" } else if first_upper(disp) { "capitalized" } else { "lowercase" };
                    let r = self.review.entry(k.clone()).or_insert_with(|| (disp.clone(), 0, why.to_string(), Vec::new()));
                    r.1 += 1;
                    if r.3.len() < 3 {
                        if let Ok(rx) = Rx::new(&format!(r"(?<!\w){}(?!\w)", re_escape(disp))) {
                            if let Some(mo) = rx.search(&out) {
                                let (x, y) = (mo.start().saturating_sub(40), (mo.end() + 40).min(out.len()));
                                r.3.push(strip(&st(&out[x..y])).to_string());
                            }
                        }
                    }
                }
            }
        }
        ls.join("\n")
    }

    /// `_pre_apply`
    fn pre_apply(&mut self, text: &str, key: &CtxKey, rx: &Rc<Rx>) -> String {
        let mut ls = lines(text);
        let mut hit = false;
        for i in 0..ls.len() {
            let (dec, done) = match self.pre.get(&(key.clone(), ls[i].clone())) {
                Some((d, done)) if !d.is_empty() => (d.clone(), *done),
                _ => continue,
            };
            hit = true;
            let line = cv(&ls[i]);
            let mut spans: Vec<(usize, usize)> = Vec::new();
            for mm in rx.find_iter(&line) {
                for (g1, gn) in [("name", "nm"), ("nsfx", "nn")] {
                    if rx.named(&mm, g1).map_or(false, |(x, y)| y > x) && self.name_label(rx, &mm, &line, gn, false).is_some() {
                        if let Some(sp) = rx.named(&mm, gn) {
                            spans.push(sp);
                        }
                    }
                }
            }
            let inner0: HashSet<Dec> = dec.iter().filter(|d| (d.act == "ctx" || d.act == "company")
                && spans.iter().any(|(x, y)| *x <= d.st && d.en <= *y && y - x > d.en - d.st)).cloned().collect();
            let inner: HashSet<Dec> = inner0.iter().filter(|d| {
                !dec.iter().any(|x| spans.iter().any(|(sa, sb)| {
                    *sa <= d.st && d.en <= *sb && !inner0.contains(x) && x.st < *sb && *sa < x.en
                }))
            }).cloned().collect();
            let mut parts: Vec<char> = Vec::new();
            let mut pos = 0;
            for d in &dec {
                if inner.contains(d) {
                    continue;
                }
                let lab = if d.act == "company" { self.a.firma.clone() } else { self.ctx_label(&d.k, &d.why, Some(&d.disp)) };
                if self.counting {
                    let cat = if d.act == "company" { "company".to_string() } else { self.origin.get(&lab).cloned().unwrap_or_else(|| d.why.clone()) };
                    self.bump(&cat, 1);
                }
                parts.extend_from_slice(&line[pos.min(d.st)..d.st.min(line.len())]);
                parts.extend(lab.chars());
                pos = d.en;
            }
            parts.extend_from_slice(&line[pos.min(line.len())..]);
            ls[i] = st(&parts);
            if done {
                self.quiet_m.insert((key.clone(), ls[i].clone()));
            }
        }
        if hit { ls.join("\n") } else { text.to_string() }
    }

    fn sub_one(&mut self, rx: &Rx, m: &M, s: &[char]) -> Vec<char> {
        let (out, cat) = self.mask(rx, m, s);
        if self.counting {
            if let Some(c) = cat {
                self.bump(&c, 1);
            }
        }
        out
    }

    fn truthy(rx: &Rx, m: &M, name: &str) -> bool {
        rx.named(m, name).map_or(false, |(a, b)| b > a)
    }

    /// `_rx_sub`
    fn rx_sub(&mut self, rx: &Rc<Rx>, s: &[char]) -> Vec<char> {
        let a = self.a.clone();
        let mut cur = match rx.search(s) {
            Some(m) => Some(m),
            None => return s.to_vec(),
        };
        let names: Vec<&str> = ["name", "nsfx"].into_iter().filter(|g| rx.gi(g).is_some()).collect();
        let caprx = self.caprx.clone();
        let mut out: Vec<char> = Vec::new();
        let mut pos = 0;
        while let Some(m0) = cur.take() {
            let mut m = m0;
            let mut mrx: &Rx = rx;
            if let Some(cr) = &caprx {
                if names.contains(&"name") && Self::truthy(rx, &m, "name") {
                    if let Some(cm) = cr.match_at(s, m.start()) {
                        if Self::truthy(cr, &cm, "name") && cm.end() > m.end() {
                            m = cm;
                            mrx = cr;
                        }
                    }
                }
            }
            let mut rep = self.sub_one(mrx, &m, s);
            let mut end = m.end();
            let gn = names.iter().find(|g| Self::truthy(mrx, &m, g)).map(|g| if *g == "name" { "nm" } else { "nn" });
            let mut p = end;
            if let Some(gn) = gn {
                if rep[..] != s[m.start()..m.end()] {
                    if let Some((x, y)) = mrx.named(&m, gn) {
                        if self.contact_keys.contains(&a.key(&join_ws_c(&s[x..y]))) {
                            p = x;
                        }
                    }
                }
            }
            while p < end {
                let mut ext: Option<M> = None;
                for w in a.k.gap_ws.find_iter_in(s, p, end) {
                    if let Some(mm) = rx.match_at(s, w.end()) {
                        if mm.end() > end && names.iter().any(|g| Self::truthy(rx, &mm, g)) {
                            ext = Some(mm);
                            break;
                        }
                    }
                }
                let ext = match ext {
                    Some(e) => e,
                    None => break,
                };
                let tail = self.sub_one(rx, &ext, s);
                if tail[..] == s[ext.start()..ext.end()] {
                    break;
                }
                if let Some(lead) = a.k.gap_ws.match_at(s, end) {
                    rep.extend_from_slice(&s[lead.start()..lead.end()]);
                }
                rep.extend(tail);
                p = ext.start();
                end = ext.end();
            }
            out.extend_from_slice(&s[pos.min(m.start())..m.start()]);
            out.extend(rep);
            pos = end;
            cur = if pos < s.len() { rx.search_in(s, pos, s.len()) } else { None };
        }
        out.extend_from_slice(&s[pos.min(s.len())..]);
        out
    }

    /// Do the texts above and below the next one end and begin with digits? A line of a message is a text of its own, but
    /// the leak check of the web round reads one number across lines, and a phone label inside that run would leave the
    /// other line readable (issue #59). The guards of the `phone_rest` shapes read such a neighbour as a digit.
    pub fn set_beside(&mut self, beside: (bool, bool)) {
        self.beside = beside;
    }

    /// The phone shapes of `Active::rest` in a text that all other patterns have masked
    fn rest_sub(&mut self, s: String) -> String {
        let a = self.a.clone();
        let c = cv(&s);
        let Some(rest) = a.rest().filter(|_| a.k.phone_q.has(&c)) else { return s };
        let tel = cv(&a.tel);
        // the text between a digit for the line above and one for the line below; no shape crosses a line break
        let (above, below) = (if self.beside.0 { "0\n" } else { "" }, if self.beside.1 { "\n0" } else { "" });
        let t = [cv(above), c, cv(below)].concat();
        let (from, to) = (above.len(), t.len() - below.len());
        let (mut out, mut pos, mut n) = (Vec::with_capacity(t.len()), from, 0);
        for m in rest.find_iter(&t).iter().filter(|m| m.start() >= from && m.end() <= to) {
            out.extend_from_slice(&t[pos..m.start()]);
            out.extend_from_slice(&tel);
            pos = m.end();
            n += 1;
        }
        out.extend_from_slice(&t[pos..to]);
        if self.counting && n > 0 {
            self.bump("phone", n);
        }
        st(&out)
    }

    /// `_web`
    fn web(&mut self, m: &M, s: &[char]) -> Vec<char> {
        let a = self.a.clone();
        let whole = s[m.start()..m.end()].to_vec();
        let host = a.web_rx.text(m, s, "wbh");
        let wbt = a.web_rx.text(m, s, "wbt");
        if !a.web_sq.has_s(&a.key(&host)) {
            return whole;
        }
        let mut labels: Vec<String> = host.split('.').map(|x| x.to_string()).collect();
        let nl = labels.len();
        if nl > 1 && lower(&wbt) == ".tr" && a.tr_sld_nc.contains(&lower(&labels[nl - 1])) {
            return whole;
        }
        let mut i = 0;
        while i < nl - 1 && a.web_pre.contains(&a.key(&labels[i])) {
            i += 1;
        }
        let lo = i.max(nl.saturating_sub(2));
        let cand: Vec<usize> = (lo..nl).collect();
        let keys: Vec<String> = cand.iter().map(|c| a.key(&labels[*c])).collect();
        if !keys.iter().any(|k| a.web_keys.iter().any(|w| k.contains(w.as_str()))) {
            return whole;
        }
        let mut hit: Vec<usize> = cand.iter().zip(&keys).filter(|(_, k)| a.web_distinct(k)).map(|(c, _)| *c).collect();
        if hit.is_empty() {
            hit = (i..lo).filter(|c| a.web_distinct(&a.key(&labels[*c]))).collect();
        }
        if !hit.is_empty() && !a.web_strong.has_s(&a.key(&host)) && !self.ad_ctx() {
            hit.retain(|c| a.web_sq.has_s(&a.key(&labels[*c])));
        }
        if hit.is_empty() {
            return whole;
        }
        for c in hit {
            labels[c] = a.firma.clone();
        }
        if self.counting {
            self.bump("company", 1);
        }
        cv(&format!("{}{}{}", a.web_rx.text(m, s, "wbp"), labels.join("."), wbt))
    }

    /// `_url_rest`
    fn url_rest(&self, m: &M, s: &[char]) -> Vec<char> {
        let (ua, ub) = match self.url_rx.named(m, "ur") {
            Some(x) => x,
            None => return s[m.start()..m.end()].to_vec(),
        };
        let r = &s[ua..ub];
        let mut end = r.len();
        let cnt = |c: char, e: usize| r[..e].iter().filter(|x| **x == c).count();
        while end > 1 {
            let c = r[end - 1];
            let opener = match c {
                ')' => Some('('),
                ']' => Some('['),
                '}' => Some('{'),
                _ => None,
            };
            if ".,;:!?'\"\u{2026}".contains(c) || opener.map_or(false, |o| cnt(c, end) > cnt(o, end)) {
                end -= 1;
            } else {
                break;
            }
        }
        if end <= 1 {
            return s[m.start()..m.end()].to_vec();
        }
        let mut out = s[m.start()..ua].to_vec();
        out.push(r[0]);
        out.extend(self.a.p.labels.mask("path").chars());
        out.extend_from_slice(&r[end..]);
        out
    }

    fn cat(&self, lab: &str) -> String {
        if lab == self.code { "chat_name".to_string() } else { self.origin.get(lab).cloned().unwrap_or_else(|| "sender".to_string()) }
    }

    /// `_mask` -> (replacement, category)
    fn mask(&mut self, rx: &Rx, m: &M, s: &[char]) -> (Vec<char>, Option<String>) {
        let a = self.a.clone();
        let l = &a.p.labels;
        let t = |n: &str| Self::truthy(rx, m, n);
        let some = |c: &str| Some(c.to_string());
        if t("wame") {
            return (cv(&format!("{}{}", rx.text(m, s, "wp"), a.tel)), some("phone"));
        }
        if t("social") {
            return (cv(&format!("{}{}", rx.text(m, s, "sp"), l.mask("user"))), some("username"));
        }
        if t("iban") {
            return (cv(l.mask("iban")), some("iban"));
        }
        if t("ibanx") {
            let x = rx.text(m, s, "ibanx");
            if iban_valid(&a, &x) {
                return (cv(l.mask("iban")), some("iban"));
            }
            let mut hit = false;
            let tel = cv(&a.tel);
            let txt = a.phone_rx.sub(&cv(&x), |_| {
                hit = true;
                tel.clone()
            });
            return (txt, if hit { some("phone") } else { None });
        }
        if t("email") {
            return (cv(l.mask("email")), some("email"));
        }
        if t("cat") {
            let (cs, ce) = rx.named(m, "cat").unwrap();
            let raw = st(&s[cs..ce]);
            let lab = match self.cat_keys.get(&a.key(&a.k.cat_strip.sub_lit(&raw, ""))) {
                Some(l) => l.clone(),
                None => return (cv(&raw), None),
            };
            let b = if cs > 0 { Some(s[cs - 1]) } else { None };
            let af = s.get(ce).copied();
            let a2 = s.get(ce + 1).copied();
            let inside = b.map_or(false, |c| uni::is_alnum(c) || TOKEN_BEFORE.contains(c))
                || af.map_or(false, |c| uni::is_alnum(c) || TOKEN_AFTER.contains(c))
                || (af.map_or(false, |c| "-.".contains(c)) && a2.map_or(false, uni::is_alnum));
            let cat = self.cat(&lab);
            return (cv(&if inside { lab.replace(' ', "-") } else { lab }), Some(cat));
        }
        if t("nsfx") {
            return match self.name_label(rx, m, s, "nn", true) {
                None => (cv(&rx.text(m, s, "nsfx")), None),
                Some(lab) => {
                    let sx = rx.text(m, s, "sx");
                    let cat = self.cat(&lab);
                    (cv(&if sx.is_empty() { lab } else { format!("{lab}'{sx}") }), Some(cat))
                }
            };
        }
        if t("name") {
            return match self.name_label(rx, m, s, "nm", true) {
                None => (cv(&rx.text(m, s, "name")), None),
                Some(lab) => {
                    let cat = self.cat(&lab);
                    (cv(&format!("{lab}{}", rx.text(m, s, "suf"))), Some(cat))
                }
            };
        }
        if t("tckn") {
            return (cv(l.mask("national_id")), some("national_id"));
        }
        if t("plaka") {
            return (cv(l.mask("plate")), some("plate"));
        }
        (cv(&a.tel), some("phone"))
    }

    /// `_name_label` (with `_landmark_hit` and `_route_hit`)
    fn name_label(&mut self, rx: &Rx, m: &M, s: &[char], grp: &str, count: bool) -> Option<String> {
        let a = self.a.clone();
        let (gs, ge) = rx.named(m, grp)?;
        let lab = self.by_key.get(&a.key(&join_ws_c(&s[gs..ge])))?.clone();
        if !self.participant(Some(&lab)) {
            let lm = a.landmark(s, gs, ge, Some(m.end()));
            if lm == Lm::Unclear && self.counting && count {
                self.place_unclear();
            }
            if lm == Lm::Yes {
                return None;
            }
        }
        if !self.route_keys.is_empty() && self.route_keys.contains(&a.key_c(&s[gs..ge])) && a.route(s, gs, ge, m.end()) {
            return None;
        }
        Some(lab)
    }

    fn msg_parts(&self, id: usize) -> Rc<Vec<Part>> {
        self.mparts.get(id).or_else(|| self.extra_msgs.get(&id)).cloned().unwrap_or_default()
    }

    /// a message that was not part of the construction (`mx` of the recorder): known by its id from now on
    pub fn register_msg(&mut self, id: usize, m: &Msg) {
        let parts = if m.has_body() { self.a.message_parts(m) } else { Vec::new() };
        self.extra_msgs.insert(id, Rc::new(parts));
        for r in &mut self.readers {
            r.an.register_msg(id, &read_msg(m, r.form));
        }
    }

    /// `Anonymizer.text`: the text masked (`masked`), then in text of the Turkish pack the suffixes after labels made to fit
    /// the labels (crate::suffix, issue #38). This is the one place: it runs on the final text, after the masks of all
    /// readers are united. Last, the tracking parameters of links go (crate::engine::tracking, issue #10): a mask that went
    /// with one is not counted.
    pub fn text(&mut self, s: &str, m: Option<usize>, title: bool, cred: bool, count: bool) -> String {
        let mut out = self.masked(s, m, title, cred, count);
        let turkish = |a: &Active| a.p.code().split('+').any(|x| x == "tr");
        if turkish(&self.a) || self.readers.iter().any(|r| turkish(&r.an.a)) {
            out = suffix::fit(out, &suffix::Shapes::new(&self.a.p.labels, &[]));
        }
        let shapes = self.label_shapes();
        let (out, gone, before) = self.a.drop_tracking(s, out, &shapes);
        self.before = before;
        if count {
            for to in gone {
                self.count_label(&to, &shapes, -1);
            }
        }
        out
    }

    /// `persons_masked`, then the shared locations of the text (crate::engine::location, issue #56) as one label each. The
    /// rule reads the text as written and adds its places to what is masked without it. No other rule sees its label, so
    /// nothing that they mask can become readable. A mask that overlaps a place is one with it under the label of the
    /// place (`location::joined`), and counts no more.
    fn masked(&mut self, s: &str, m: Option<usize>, title: bool, cred: bool, count: bool) -> String {
        let c = cv(s);
        let places = self.location_places(&c);
        if places.is_empty() {
            return self.persons_masked(s, m, title, cred, count);
        }
        // the review words of this text alone: `review_again` puts them back to the others
        let review = std::mem::take(&mut self.review);
        let masked = self.persons_masked(s, m, title, cred, count);
        let shapes = self.label_shapes();
        let all = plain::subs(&c, &cv(&masked), &shapes);
        let places = location::widened(&c, places, &all);
        let (places, mut all, inside) = location::joined(places, all);
        let label = cv(self.a.p.labels.mask("location"));
        if count {
            for x in &inside {
                self.count_label(&x.to, &shapes, -1);
            }
            self.bump("location", places.len() as i64);
        }
        all.extend(places.into_iter().map(|(a, b)| Sub { st: a, en: b, to: label.clone() }));
        let out = st(&plain::unite(&c, all));
        self.review_again(review, &out);
        out
    }

    /// The shared locations of a text, also those that only its plain forms show (crate::plain, issue #37)
    fn location_places(&self, c: &[char]) -> Vec<(usize, usize)> {
        let mut all = location::spans(c);
        if self.seed.is_some() && !PLAIN_OFF.with(|x| x.get()) && !c.iter().all(|x| x.is_ascii()) {
            for f in plain::FORMS {
                if let Some(p) = plain::reading(c, f) {
                    all.extend(location::spans(&p.c).into_iter().map(|(a, b)| plain::origin(c, &p, a, b)));
                }
            }
        }
        location::merged(all)
    }

    /// The review words of a text that has locations: one that only a location held is no suspect, and no sample shows
    /// what a location label covers. `before`: the review words without this text, `out`: the text with its labels.
    fn review_again(&mut self, before: IndexMap<String, (String, i64, String, Vec<String>)>, out: &str) {
        let now = std::mem::replace(&mut self.review, before);
        let c = cv(out);
        for (k, (disp, n, why, _)) in now {
            let found = Rx::new(&format!(r"(?<!\w){}(?!\w)", re_escape(&disp))).map(|rx| rx.find_iter(&c)).unwrap_or_default();
            let at = match found.first() {
                Some(x) => x.start(),
                None => continue,
            };
            let end = (at + clen(&disp) + 40).min(c.len());
            let r = self.review.entry(k).or_insert_with(|| (disp, 0, why, Vec::new()));
            r.1 += n.min(found.len() as i64);
            if r.3.len() < 3 {
                r.3.push(strip(&st(&c[at.saturating_sub(40)..end])).to_string());
            }
        }
    }

    /// The masks of `Anonymizer.text`. In a chat with characters that hide what a person reads (crate::plain, issue #37) the readers mask
    /// the text too, and every place that the engine or one of them masks is masked; the rest of the text keeps its
    /// characters. The engine itself never sees the plain forms, so nothing it masks depends on them.
    fn persons_masked(&mut self, s: &str, m: Option<usize>, title: bool, cred: bool, count: bool) -> String {
        let res = self.text_as(s, m, title, cred, count);
        if self.seed.is_none() || PLAIN_OFF.with(|x| x.get()) {
            return res;
        }
        if !s.is_ascii() {
            for f in plain::FORMS {
                if self.readers.iter().all(|r| r.form != f) && plain::plain_str(s, f).is_some() && self.add_reader(f).is_err() {
                    // no engine for the plain form: nothing of the text is shown
                    return self.a.unknown.clone();
                }
            }
        }
        if self.readers.is_empty() {
            return res;
        }
        let shapes = self.label_shapes();
        let c = cv(s);
        let own = plain::subs(&c, &cv(&res), &shapes);
        let mut all = plain::neighbours(&c, own);
        let own = all.len();
        let mut readers = std::mem::take(&mut self.readers);
        // a text with a combining mark is read without the rule for typed surnames (`typed_surnames`): a reader no longer
        // sees the mark in its plain form
        let marked = c.iter().any(|x| plain::is_mark(*x));
        for r in &mut readers {
            let p = plain::reading(&c, r.form).unwrap_or_else(|| Plain { c: c.clone(), at: (0..c.len()).collect() });
            r.an.piece = marked;
            r.an.beside = self.beside;
            let out = cv(&r.an.text_as(&st(&p.c), m, title, cred, false));
            r.an.piece = false;
            let mut found: Vec<Sub> = plain::subs(&p.c, &out, &shapes);
            found.extend(r.an.glued(&c, &p, title, &found, &shapes));
            found.sort_by_key(|x| (x.st, x.en));
            let mut mine = Vec::with_capacity(found.len());
            for x in found {
                let (a, b) = plain::origin(&c, &p, x.st, x.en);
                let to = self.own_labels(r, &x.to, &shapes);
                if count && a < b && !all.iter().any(|o| o.st < b && a < o.en) {
                    self.count_label(&to, &shapes, 1);
                }
                mine.push(Sub { st: a, en: b, to });
            }
            all.extend(plain::neighbours(&c, mine));
        }
        self.readers = readers;
        if all.len() == own { res } else { st(&plain::unite(&c, all)) }
    }

    fn label_shapes(&self) -> LabelShapes {
        LabelShapes { words: vec![cv(&self.a.person_word), self.code.chars().take_while(|c| uni::is_alpha(*c)).collect()],
                      marks: self.a.p.labels.masks.values().filter(|x| !x.is_empty()).map(|x| cv(x)).collect() }
    }

    /// The replacement of a reader with the person labels of this engine.
    fn own_labels(&mut self, r: &mut Reader, to: &[char], shapes: &LabelShapes) -> Vec<char> {
        let person = cv(&self.a.person_word);
        let mut out = Vec::with_capacity(to.len());
        for (i, j, label) in plain::tokens(to, shapes) {
            let t = &to[i..j];
            let n = person.len();
            if !label || !t.starts_with(&person) || !t.get(n + 1).map_or(false, |c| uni::is_decimal(*c)) {
                out.extend_from_slice(t);
                continue;
            }
            let theirs = format!("{}{}{}", self.a.p.labels.person_word, self.a.p.labels.person_sep, st(&t[n + 1..]));
            if !r.labels.contains_key(&theirs) {
                let lab = self.reader_person(&r.an, &theirs);
                r.labels.insert(theirs.clone(), lab);
            }
            let lab = &r.labels[&theirs];
            out.extend(if t[n] == '-' { lab.replace(' ', "-") } else { lab.clone() }.chars());
        }
        out
    }

    /// The label of a person whom a reader found in the text: the one this engine gave the same name (never a
    /// participant's: those are known from the start), else a new one.
    fn reader_person(&mut self, an: &Anonymizer, theirs: &str) -> String {
        let mut keys: Vec<&String> = an.by_key.iter().chain(&an.ctx_labels).filter(|(_, l)| l.as_str() == theirs).map(|(k, _)| k).collect();
        keys.sort_by_key(|k| (std::cmp::Reverse(clen(k)), k.as_str()));
        let known = keys.iter().take(1).find_map(|k| {
            self.reader_labels.get(*k).or_else(|| self.by_key.get(*k)).or_else(|| self.ctx_labels.get(*k)).filter(|l| !self.participant(Some(l.as_str()))).cloned()
        });
        let lab = known.unwrap_or_else(|| {
            let l = self.new_label("dictionary");
            self.label_counts.insert(l.clone(), 1);
            l
        });
        for k in keys {
            self.reader_labels.entry(k.clone()).or_insert_with(|| lab.clone());
        }
        lab
    }

    /// Count a place that only a reader masked (`n` 1), or take one back that `text` removed (-1)
    fn count_label(&mut self, to: &[char], shapes: &LabelShapes, n: i64) {
        for (i, j, label) in plain::tokens(to, shapes) {
            if !label {
                continue;
            }
            let t = st(&to[i..j]);
            let cat = match self.a.p.labels.masks.iter().find(|(_, v)| **v == t) {
                Some((k, _)) => if k == "user" { "username".to_string() } else { k.clone() },
                None => self.cat(&t.replace('-', " ")),
            };
            if n > 0 {
                self.bump(&cat, n);
            } else if let Some(x) = self.stats.get_mut(&cat) {
                *x += n;
                if *x <= 0 {
                    self.stats.shift_remove(&cat);
                }
            }
        }
    }

    /// A name that hidden characters both split and glue to other words (`selam|Xan|dor`, `|` a hidden character): the
    /// pieces of such a run are joined two by two and more; a joined piece that is a known or listed name is masked. The
    /// places are those of the plain form `p` of `c`.
    fn glued(&mut self, c: &[char], p: &Plain, title: bool, found: &[Sub], shapes: &LabelShapes) -> Vec<Sub> {
        let mut out = Vec::new();
        let letter = |x: char| uni::is_alnum(x) || plain::is_mark(x);
        let mut i = 0;
        while i < p.c.len() {
            if !letter(p.c[i]) {
                i += 1;
                continue;
            }
            // the run i..end, cut where the original has something between two characters
            let (start, mut cuts) = (i, vec![i]);
            i += 1;
            while i < p.c.len() && letter(p.c[i]) {
                if c[p.at[i - 1]..p.at[i]].iter().any(|x| plain::is_hidden(*x)) {
                    cuts.push(i);
                }
                i += 1;
            }
            cuts.push(i);
            let n = cuts.len() - 1;
            if !(3..=MAX_PIECES).contains(&n) {
                continue;
            }
            for a in 0..n {
                for b in a + 2..=n {
                    let (x, y) = (cuts[a], cuts[b]);
                    if (x == start && y == i) || y - x < 3 || found.iter().any(|s| s.st <= x && y <= s.en) {
                        continue;
                    }
                    let one = st(&p.c[x..y]);
                    let k = self.a.key(&one);
                    if !(self.by_key.contains_key(&k) || self.a.lists.g.contains(&k) || self.a.lists.f.contains(&k)) {
                        continue;
                    }
                    let (pend, cur) = (self.pend, self.cur);
                    self.piece = true;
                    let masked = cv(&self.text_as(&one, None, title, false, false));
                    self.piece = false;
                    (self.pend, self.cur) = (pend, cur);
                    out.extend(plain::subs(&p.c[x..y], &masked, shapes).into_iter().map(|d| Sub { st: x + d.st, en: x + d.en, to: d.to }));
                }
            }
        }
        out
    }

    /// One masking pass over a text
    fn text_as(&mut self, s: &str, m: Option<usize>, title: bool, cred: bool, count: bool) -> String {
        let a = self.a.clone();
        let l = &a.p.labels;
        if m.is_none() || m != self.cur {
            self.cur = m;
            self.pend = 0;
        }
        let cand: u32 = m.and_then(|i| self.cand.get(&i).copied()).unwrap_or(0);
        let mut out: Vec<String> = Vec::new();
        for line0 in s.split('\n') {
            let mut line = line0.to_string();
            let lead = || line0[..line0.len() - lstrip(line0).len()].to_string();
            if !cred {
                let v = strip(&line);
                let (stem, ext) = splitext(v);
                let capt = cand != 0 && count_ws(v) == 1
                    && !m.and_then(|i| self.own.get(&i)).map_or(false, |o| o.contains(&nfc(v)))
                    && a.cred_like(if FILE_EXT.contains(&lower(&ext).as_str()) { &stem } else { v }, cand);
                if (self.pend != 0 && a.next_line_value(&line)) || capt {
                    out.push(format!("{}{}", lead(), a.mask_tok(v, Some(&mut self.secrets))));
                } else {
                    out.push(line);
                }
                continue;
            }
            if self.pend != 0 {
                let toks = split_ws(&line);
                if a.next_line_value(&line) && (self.pend == 2 || a.cred_like(strip(&line), 0)) {
                    self.pend -= 1;
                    out.push(format!("{}{}", lead(), a.mask_tok(strip(&line), Some(&mut self.secrets))));
                    continue;
                }
                if toks.len() > 1 && toks.len() <= 3 && a.cred_like(&toks[0], 0) {
                    let mut ws = Vec::new();
                    for t in &toks {
                        ws.push(if a.cred_like(t, 0) { a.mask_tok(t, Some(&mut self.secrets)) } else { t.clone() });
                    }
                    out.push(ws.join(" "));
                    self.pend = 0;
                    continue;
                }
                self.pend = 0;
            }
            if m.map_or(false, |i| self.cand_code.contains(&i)) {
                let c = cv(&line);
                if let Some(x) = a.k.code_line.search(&c) {
                    let (ga, gb) = x.span(1).unwrap_or((0, 0));
                    line = format!("{}{}", st(&c[ga..gb]), l.mask("code"));
                }
            }
            if cand != 0 {
                let mut ws = Vec::new();
                for t in line.split(' ') {
                    ws.push(if a.cred_like(t, cand) { a.mask_tok(t, Some(&mut self.secrets)) } else { t.to_string() });
                }
                line = ws.join(" ");
            }
            // py set order
            let mut secs: Vec<String> = self.secrets.iter().cloned().collect();
            secs.sort_by(|x, y| clen(y).cmp(&clen(x)));
            for sec in secs {
                if line.contains(sec.as_str()) {
                    if let Ok(rx) = Rx::new(&format!(r"(?<![\w]){}(?!\w)", re_escape(&sec))) {
                        line = rx.sub_lit(&line, l.mask("password"));
                    }
                }
            }
            let (nl, pend) = a.cred_line(&line, &mut self.secrets);
            if pend && m.is_some() {
                self.pend = 2;
            }
            out.push(nl);
        }
        if m.is_none() || !cred {
            self.pend = 0;
        }
        let mut joined = out.join("\n");
        self.counting = count;
        self.actx = match m {
            Some(i) => (CtxKey::Msg(i), Src::Parts(self.msg_parts(i))),
            None => (CtxKey::S(s.to_string()), Src::Text(s.to_string())),
        };
        if count {
            for (tag, cat) in [(l.mask("password"), "password"), (l.mask("code"), "code")] {
                let n = count_sub(&joined, tag) as i64 - count_sub(s, tag) as i64;
                if n > 0 {
                    self.bump(cat, n);
                }
            }
        }
        if title && a.subject.has_s(&joined) {
            let c = cv(&joined);
            let code = cv(&self.code);
            joined = st(&a.k.quoted.sub(&c, |q| {
                let (g1, g3) = (q.span(1).unwrap_or((0, 0)), q.span(3).unwrap_or((0, 0)));
                let mut o = c[g1.0..g1.1].to_vec();
                o.extend_from_slice(&code);
                o.extend_from_slice(&c[g3.0..g3.1]);
                o
            }));
            if count {
                self.bump("chat_name", 1);
            }
        }
        let rx = if title { self.rx_t.clone() } else { self.rx.clone() };
        if self.pre_keys.contains(&self.actx.0) {
            let key = self.actx.0.clone();
            joined = self.pre_apply(&joined, &key, &rx);
        }
        if a.web_q.has_s(&joined) {
            let c = cv(&joined);
            let mut o: Vec<char> = Vec::new();
            let mut pos = 0;
            for mm in a.web_rx.find_iter(&c) {
                o.extend_from_slice(&c[pos..mm.start()]);
                o.extend(self.web(&mm, &c));
                pos = mm.end();
            }
            o.extend_from_slice(&c[pos..]);
            joined = st(&o);
        }
        if joined.contains('@') {
            let c = cv(&joined);
            let user = cv(l.mask("user"));
            let mut n = 0;
            joined = st(&a.k.handle.sub(&c, |_| {
                n += 1;
                user.clone()
            }));
            if self.counting && n > 0 {
                self.bump("username", n);
            }
        }
        let masked = st(&self.rx_sub(&rx, &cv(&joined)));
        let masked = self.rest_sub(masked);
        let mut res = self.ctx(&masked, Some(&joined));
        if (res.contains(a.person_word.as_str()) || res.contains(a.firma.as_str()) || res.contains(self.code.as_str()))
            && a.k.url_q.has_s(&res)
        {
            let c = cv(&res);
            res = st(&self.url_rx.sub(&c, |mm| self.url_rest(mm, &c)));
        }
        // issue #66; off in a round that the leak check reads by bare letters: it leaves whole messages out there
        let glued = glued_names() && !self.name_parts.is_empty() && !crate::tab::round_reads_bare();
        if (a.typed_surnames() || glued) && !self.piece && !s.chars().any(plain::is_mark) {
            res = self.typed_surnames(&res, s, glued);
        }
        self.counting = false;
        res
    }

    /// Surnames as they are typed in a chat (issue #58): one directly after the label of a person goes with the label
    /// (`Kişi 2 demiroğluna` -> `Kişi 2'na`), a family form alone gets a label of its own. This runs on the finished text of
    /// the pass and teaches the engine nothing (`ctx_label` names this family only), so whatever is masked without the rule
    /// is masked with it: words are only taken out. Three things keep that true:
    /// - the WHOLE word goes (`plain::word_around`, the word of the tab round's leak check): what is glued to the surname by
    ///   `_`, a mark, a hidden character or a look-alike letter goes with it, so the leak check, which no longer sees the
    ///   name, has nothing left to clear; a word that starts before the surname stays as it is;
    /// - a word that holds a decimal digit, as written or in a plain form (`yılmaz34`, `zorvanoğulları_12`, a digit behind
    ///   a hidden character or written as a look-alike), is left alone (issue #65): the surname stays as it is without the
    ///   rule. A label over the word took its digits out of the text, and when they were the head of a digit run that the
    ///   leak check of the tab round clears (`zorvanoğulları12 34567`, the rest also on the next line or under a quote),
    ///   the rest was too short to be a run and stayed readable. A label that ends before the digits instead would read
    ///   as another person (`Kişi 3` + `34`). So no label of this rule stands where a digit stood or directly before one;
    /// - a line of `src` (the text of this pass as it came in) that holds a link stays as it is: a mask that reaches a
    ///   tracking value, or a label with its blank inside a link, would keep what `crate::engine::tracking` removes;
    /// - a piece of a word (`glued`) is not looked at;
    /// - in a text with a label that somebody typed (`Kişi 3 demiroğlu`) no word goes with a label: next to a label that
    ///   is no mask the word would go without a replacement, a place that `plain::unite` cannot name when another reader
    ///   masks a part of it (`Kişi 2Kişi 3`). A family form gets its label there as everywhere.
    /// - a text that holds a combining mark stays as it is (review round 2; `text_as` and the readers of `persons_masked`
    ///   do not call this then): the word that goes takes its mark along, and the leak check of the tab round reads the
    ///   names of the participants by their bare letters only in a text with a mark (`plain::plain`, `Form::Bare`). With
    ///   the last mark gone it no longer saw `solen_a` beside a participant `Şölen`. So the marks of the output are those
    ///   of the output without the rule. A surname with a mark or in decomposed letters is a miss, as without the rule.
    ///
    /// Issue #66, the same step with `glued`: a word in which a part of the name of a person known from the start
    /// (`name_parts`: a sender, a person of a system line, an extra name, the other side of a chat of two) stands glued to
    /// `_` or to digits (`demiroglu_a`, `demiroğlu34`, `a_demiroglu`, `34demiroğlu`) becomes the label of that person, with
    /// every pack selection. The name pattern cannot see such a word (it ends at `(?!\w)`), and on the file path nothing
    /// reads the text after the engine. `glued_name` says what a find is. The guards above hold for it as they stand (the
    /// whole word goes, a line with a link, a piece, a text with a mark); the guard for digits is another one, because
    /// here the digits are the find. Nothing is learned and no other rule sees the label.
    /// - On the file path (no round is running: `tab::finds_of_round` is None) every find gets its label. This is the
    ///   last step and the whole word goes, so words are only taken out of the text that the engine gives without the
    ///   rule, and nothing reads that text afterwards.
    /// - In a round of the web page in which a text holds a mark on a letter the rule is off (`tab::round_reads_bare`).
    /// - In any other round of the web page that is not enough: the leak check reads the text after the engine, and a label
    ///   changes what it finds. The check clears a find as a whole, and a find can be longer than the word: a full name
    ///   or a chat title as one phrase, with a part that the check never searches alone (`_Ayşe Er_`, `m demiroğlu34`,
    ///   `a_demiroğlu 34`, title `Demiroğlu Su`), a handle of a raw row with a head before its `@`
    ///   (`zelvo@demiroglu_a`), a digit run. A label over the word would leave the rest of such a find readable (review
    ///   round 1; issue #65 for the digits). So the rule gives way, and the word stays for the check as without the
    ///   rule, wherever (a) a find of the round's check in this text, by the check's own search (`tab::finds_of_round`),
    ///   reaches over an end of the word, or (b) the digits of the word run on outside it (`runs_on`: a digit behind or
    ///   before it across blanks, line breaks and `().-/`, in this text, in one of its plain forms, or in the text above
    ///   or below it, `beside`; any digit, whatever the length of the run, because the engine sees neither the other
    ///   texts of the message nor the labels of the finished round), or (c) the word reads differently in a plain form of
    ///   the text (a hidden character or a look-alike inside it): the reader of that form has this rule too and masks the
    ///   word there, after the other rules. A find that lies inside the word is no reason to give way: the whole word goes
    ///   either way.
    fn typed_surnames(&mut self, text: &str, src: &str, glued: bool) -> String {
        let a = self.a.clone();
        let (surnames, beside) = (a.typed_surnames(), self.beside);
        let c = cv(text);
        let person = cv(&a.person_prefix);
        let dashed = cv(&format!("{}-", a.person_word));
        // issue #66: the masks of the engine as they stand in a text (`label_shapes`, the one list of label shapes)
        let marks = if glued { self.label_shapes().marks } else { Vec::new() };
        let unknown = cv(&a.p.labels.unknown_mark);
        let typed = src.match_indices(a.person_prefix.as_str()).any(|(k, p)| {
            let rest = &src[k + p.len()..];
            rest.starts_with(|x: char| uni::is_decimal(x)) || !unknown.is_empty() && rest.starts_with(a.p.labels.unknown_mark.as_str())
        });
        let letters = |i: usize| c[i.min(c.len())..].iter().take_while(|x| uni::is_alpha(**x)).count();
        let breaks: Vec<usize> = c.iter().enumerate().filter(|x| *x.1 == '\n').map(|x| x.0).collect();
        // the lines of `src` with a link, and the plain forms of the text: made when the first surname is found
        let mut seen: Option<(Vec<bool>, Vec<Plain>)> = None;
        // issue #66, in a round of the web page: `inside[k]` says that a find of the round's leak check begins before
        // character k of the text and ends behind it (one pass over the finds of `tab::finds_of_round`). The inner None:
        // no round is running. Made when the first glued name is found.
        let mut inside: Option<Option<Vec<bool>>> = None;
        // Where the word ends that starts at `st` with a surname of `len` letters; None when the surname is left alone.
        // `name`: the word is a find of issue #66, its digits belong to it unless they run on outside it
        let mut whole = |st: usize, len: usize, name: bool| -> Option<usize> {
            let (links, forms) = seen.get_or_insert_with(|| {
                (a.link_lines(src), plain::FORMS.iter().filter_map(|f| plain::plain(&c, *f)).collect())
            });
            if links.len() != breaks.len() + 1 || links[breaks.partition_point(|x| *x < st)] {
                return None;
            }
            let (x, y) = plain::word_around(&c, forms, st, st + len);
            // issue #65: a word that holds a digit, as written or as read, is left alone
            let digit = |s: &[char]| s.iter().any(|d| uni::is_decimal(*d));
            let read = |p: &Plain| digit(&p.c[p.at.partition_point(|k| *k < st)..p.at.partition_point(|k| *k < y)]);
            if x != st {
                return None;
            }
            if name {
                let cuts = inside.get_or_insert_with(|| crate::tab::finds_of_round(&c).map(|finds| {
                    let mut d = vec![0i32; c.len() + 2];
                    for (a, b) in finds.into_iter().filter(|(a, b)| *b > a + 1 && *b <= c.len()) {
                        d[a + 1] += 1;
                        d[b] -= 1;
                    }
                    let mut n = 0;
                    d.into_iter().map(|x| { n += x; n > 0 }).collect()
                }));
                // the file path: nothing reads the text after the engine
                let Some(cut) = cuts else { return Some(y) };
                // a find of the check that reaches over an end of the word is cleared as a whole by the check
                if cut[st] || cut[y] {
                    return None;
                }
                let place = |p: &Plain| (p.at.partition_point(|k| *k < st), p.at.partition_point(|k| *k < y));
                // a word that reads differently in a plain form (a hidden character or a look-alike inside it): its reader
                // masks it, with the rules in their order; a label here would win over the mask of the rule that takes
                // the word there (`plain::unite`), and the check clears a digit beside that mask, not beside this label
                if forms.iter().any(|p| { let (i, j) = place(p); p.c[i..j] != c[st..y] }) {
                    return None;
                }
                let on = runs_on(&c, st, y, beside) || forms.iter().any(|p| { let (i, j) = place(p); runs_on(&p.c, i, j, beside) });
                return if on { None } else { Some(y) };
            }
            if digit(&c[st..y]) || forms.iter().any(|p| read(p)) {
                return None;
            }
            Some(y)
        };
        let mut out: Vec<char> = Vec::with_capacity(c.len());
        let (mut i, mut changed) = (0, false);
        while i < c.len() {
            if i > 0 && plain::word(c[i - 1]) {
                out.push(c[i]);
                i += 1;
                continue;
            }
            if c[i..].starts_with(&person) {
                let n = i + person.len();
                let end = n + c[n..].iter().take_while(|x| uni::is_decimal(**x)).count();
                let end = if end == n && c[n..].starts_with(&unknown) { n + unknown.len() } else { end };
                if end > n {
                    out.extend_from_slice(&c[i..end]);
                    i = end;
                    // at most three words, until one has a suffix or other text glued to it
                    let words = if typed || !surnames { 0 } else { 3 };
                    for _ in 0..words {
                        let gap = c[i..].iter().take_while(|x| matches!(**x, ' ' | '\t' | '\u{a0}' | '\u{202f}')).count();
                        let st_w = i + gap;
                        let n = letters(st_w);
                        let w = &c[st_w..st_w + n];
                        let Some(len) = (if gap > 0 { a.typed_surname(w, true) } else { None }) else { break };
                        if first_upper(&st(w)) && a.landmark(&c, st_w, st_w + len, None) == Lm::Yes {
                            break;
                        }
                        let Some(en) = whole(st_w, len, false) else { break };
                        changed = true;
                        i = en;
                        if en != st_w + n {
                            break;
                        }
                        if n > len {
                            push_suffix(&mut out, &w[len..]);
                            break;
                        }
                    }
                    continue;
                }
            }
            // issue #66: a part of a known person's name glued to `_` or digits. A word that begins with a digit directly
            // behind the label word of a person (`Kişi 3_brin`; `Kişi-35çelik`: the dashed label of a piece of a word)
            // is none: its first digits are the number of that label, and a label over the word would take it
            if glued && plain::word(c[i]) && !(uni::is_decimal(c[i]) && (c[..i].ends_with(&person) || c[..i].ends_with(&dashed))) {
                let n = c[i..].iter().take_while(|x| plain::word(**x)).count();
                // fix round 2: a mask of another rule directly before or behind the word is glue, as the digits were that
                // it replaced (`07700 900 123Kowalczyk` -> `[telefon]Kowalczyk`, `kowalczyk0532…` -> `kowalczyk[telefon]`)
                let label = marks.iter().any(|m| c[..i].ends_with(m) || c[i + n..].starts_with(m));
                if let Some((lab, en)) = self.glued_name(&c[i..i + n], label).and_then(|lab| whole(i, n, true).map(|en| (lab, en))) {
                    if self.counting {
                        let cat = self.cat(&lab);
                        self.bump(&cat, 1);
                    }
                    out.extend(lab.chars());
                    changed = true;
                    i = en;
                    continue;
                }
            }
            let n = letters(i);
            // `oğulları` and a stem
            let family = if surnames && n >= 10 { a.typed_surname(&c[i..i + n], false) } else { None };
            let family = family.filter(|len| !(uni::is_upper(c[i]) && a.landmark(&c, i, i + len, None) == Lm::Yes));
            match family.and_then(|len| whole(i, len, false).map(|en| (len, en))) {
                Some((len, en)) => {
                    let name = st(&c[i..i + len]);
                    let lab = self.ctx_label(&a.key(&name), "dictionary", None);
                    if self.counting {
                        let cat = self.cat(&lab);
                        self.bump(&cat, 1);
                    }
                    out.extend(lab.chars());
                    if en == i + n {
                        push_suffix(&mut out, &c[i + len..i + n]);
                    }
                    changed = true;
                    i = en;
                }
                None => {
                    out.extend_from_slice(&c[i..i + n.max(1)]);
                    i += n.max(1);
                }
            }
        }
        if changed { st(&out) } else { text.to_string() }
    }

    /// Issue #66: the label of the person whose name part stands in the word `w` (a run of `plain::word`) glued to `_` or
    /// to digits. A find is a run of letters of the word that IS such a part (three letters or more, compared as the leak
    /// check compares a name, in its own spelling or without its marks: `name_parts`) and has `_`, a digit or the end of
    /// the word on each side, in a word that holds `_` or a digit. So a name alone is none (the name pattern decides
    /// there, and a short name typed without its marks is an everyday word: `sen`, `cam`, `gul`), and the letters of a
    /// name inside a longer run of letters are none (`insan_1`, `uygulama_a`, `customer_1`).
    /// `label` (fix round 2): a mask of the engine stands directly before or behind the word (`[telefon]Kowalczyk`,
    /// `kowalczyk[telefon]`). That is glue too: the mask stands where another rule found digits or other text glued to
    /// the word, and with that rule off the same word is a find by its digits (`07700 900 123Kowalczyk`). Without this
    /// the label of another rule took the find away (the call of issue #6 in tests/only_adds.rs). The end of the word
    /// that touches the mask is an edge like any end of the word, so the same letters decide: `[telefon]sensin` is none.
    fn glued_name(&self, w: &[char], label: bool) -> Option<String> {
        let glue = |x: char| x == '_' || uni::is_decimal(x);
        if !label && !w.iter().any(|x| glue(*x)) {
            return None;
        }
        let edge = |x: Option<&char>| x.map_or(true, |x| glue(*x));
        let mut i = 0;
        while i < w.len() {
            let n = w[i..].iter().take_while(|x| uni::is_alpha(**x)).count();
            if n >= GLUED_MIN && edge(i.checked_sub(1).and_then(|k| w.get(k))) && edge(w.get(i + n)) {
                if let Some(lab) = self.name_parts.get(&crate::tab::norm(&st(&w[i..i + n]))) {
                    return Some(lab.clone());
                }
            }
            i += n.max(1);
        }
        None
    }

    /// `Anonymizer.sender`
    pub fn sender(&self, s: Option<&str>) -> Option<String> {
        match s {
            Some(x) if !x.is_empty() => Some(self.labels.get(x).cloned().unwrap_or_else(|| x.to_string())),
            other => other.map(|x| x.to_string()),
        }
    }

    /// `Anonymizer.media_name`
    pub fn media_name(&mut self, real: &str) -> String {
        if let Some(v) = self.media.get(real) {
            return v.clone();
        }
        let (stem, ext) = splitext(real);
        let flat = self.a.k.file_flat.sub_lit(&stem, " ");
        if self.masked(&flat, None, true, false, false) == flat && self.masked(&stem, None, true, false, false) == stem {
            return real.to_string();
        }
        let name = self.a.p.labels.media.replace("{n}", &(self.media.len() + 1).to_string()).replace("{ext}", &ext);
        self.media.insert(real.to_string(), name.clone());
        name
    }
}

/// Issue #66, asked in a round of the web page only: do the digits of the word `r[i..j]` run on outside it, across what
/// the leak check of the tab round lets a digit run cross (`tab::DIGIT_RUN`: blanks, line breaks and `().-/`; hidden
/// characters and marks count as nothing)? `beside`: the texts above and below this one end and begin with a digit
/// (`Anonymizer::set_beside`), which the end of the text stands for. One look at what stands between the word and the
/// next other character on each side. This is wider than a run of the check, which needs eight characters and seven
/// digits: ANY digit that runs on counts (`demiroglu34 5 kişi`), because the run can go on in another text of the message
/// and behind a label of the finished round, which the engine does not see. The cost is a word that stays as without the
/// rule in a round; on the file path the question is not asked.
fn runs_on(r: &[char], i: usize, j: usize, beside: (bool, bool)) -> bool {
    let nothing = |x: &char| plain::is_hidden(*x) || plain::is_mark(*x);
    let between = |x: &char| nothing(x) || uni::is_space(*x) || "().-/".contains(*x);
    let digit = |x: Option<&char>| x.map_or(false, |x| uni::is_decimal(*x));
    let (i, j) = (i.min(r.len()), j.min(r.len()));
    if digit(r[i..j].iter().rev().find(|x| !nothing(x))) && r[j..].iter().find(|x| !between(x)).map_or(beside.1, |x| uni::is_decimal(*x)) {
        return true;
    }
    digit(r[i..j].iter().find(|x| !nothing(x))) && r[..i].iter().rev().find(|x| !between(x)).map_or(beside.0, |x| uni::is_decimal(*x))
}

/// The letters behind a surname that a label replaced: a suffix stays, with an apostrophe; anything else goes with the name.
fn push_suffix(out: &mut Vec<char>, w: &[char]) {
    if suffix::is_suffix(w) {
        out.push('\'');
        out.extend_from_slice(w);
    }
}

/// `_iban_valid`
pub fn iban_valid(a: &Active, s: &str) -> bool {
    let s: Vec<char> = cv(&a.k.ws.sub_lit(s, ""));
    if !(15..=34).contains(&s.len()) {
        return false;
    }
    // int("".join(str(int(c, 36)) ...)) % 97, digit by digit
    let mut rem: u32 = 0;
    for c in s[4..].iter().chain(s[..4].iter()) {
        let v = match c.to_digit(36) {
            Some(v) => v,
            None => return false,
        };
        if v >= 10 {
            rem = (rem * 100 + v) % 97;
        } else {
            rem = (rem * 10 + v) % 97;
        }
    }
    rem == 1
}
