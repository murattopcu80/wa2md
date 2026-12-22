//! `class Anonymizer` of wa2md.py: construction (people, first scan, patterns), learning, masking (`text`, `sender`,
//! `media_name`). Message identity (`id(m)`) is the message index; texts without a message use the key `S(text)`.

use super::names::{Dec, Lm};
use super::patterns::*;
use super::rx::{Rx, M};
use super::secrets::Sink;
use super::system::{pv, Msg, Part};
use crate::plain::{self, Form};
use crate::pystr::*;
use crate::uni;
use indexmap::IndexMap;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum CtxKey {
    None,
    Msg(usize),
    /// a message in plain form (crate::plain)
    Plain(usize, Form),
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
}

pub struct AnonArgs<'a> {
    pub chat: &'a str,
    pub msgs: &'a [Msg],
    pub chat_no: String,
    pub code: Option<String>,
    pub extra: Vec<String>,
    pub group: Option<bool>,
}

thread_local! {
    static PLAIN_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test hook (not reachable through `api::call` or the C ABI): the engine without the plain forms, as the frozen corpus of
/// tests/parity.rs recorded it.
pub fn plain_forms_off_for_test(off: bool) {
    PLAIN_OFF.with(|x| x.set(off));
}

/// Runs of more pieces than this are compared as a whole only (`glued_parts`)
const MAX_PIECES: usize = 12;

/// The parts of a message in plain form; None when no part has one of its own.
fn plain_parts(ps: &[Part], form: Form) -> Option<Rc<Vec<Part>>> {
    let new: Vec<Option<String>> = ps.iter().map(|p| pv(p).and_then(|v| plain::plain_str(v, form))).collect();
    if new.iter().all(|x| x.is_none()) {
        return None;
    }
    Some(Rc::new(ps.iter().zip(new).map(|(p, n)| (p.0.clone(), n.or_else(|| p.1.clone()))).collect()))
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
        } else if let Some(l) = self.forms().iter().filter_map(|f| plain::plain_str(real, *f)).find_map(|p| self.by_key.get(&a.key(&join_ws(&p)))) {
            l.clone()
        } else {
            let l = a.p.labels.person(self.label_counts.len() + 1);
            self.origin.insert(l.clone(), origin.to_string());
            l
        };
        self.lset(Lmap::Labels, real, &lab);
        self.by_key.entry(kr).or_insert_with(|| lab.clone());
        // the name as it is read, when characters inside it hide it (crate::plain)
        for &form in self.forms() {
            if let Some(p) = plain::plain_str(real, form).map(|p| join_ws(&p)) {
                if p.chars().any(uni::is_alpha) && !self.labels.contains_key(&p) {
                    self.lset(Lmap::Labels, &p, &lab);
                    self.by_key.entry(a.key(&p)).or_insert_with(|| lab.clone());
                }
            }
        }
        let clean = join_ws(&a.k.clean_name.sub_lit(real, " "));
        if !clean.is_empty() && clean != real && clean.chars().any(uni::is_alpha) && !self.labels.contains_key(&clean) {
            self.lset(Lmap::Labels, &clean, &lab);
            self.by_key.entry(a.key(&clean)).or_insert(lab);
        }
    }

    /// `Anonymizer.__init__` (after `select_packs`: `a` is the active pack set, `dom` the dominant language)
    pub fn new(a: Rc<Active>, dom: Option<String>, args: AnonArgs) -> Result<Anonymizer, String> {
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
            counting: false, cur: None, pend: 0, secrets: BTreeSet::new(), cand: HashMap::new(), own: HashMap::new(),
            cand_code: HashSet::new(), route_keys: HashSet::new(), mstart: HashSet::new(), compiled: false,
            lazy: HashSet::new(), quiet: HashSet::new(), pkeys: HashSet::new(), capk: HashSet::new(),
            capparts: HashMap::new(), contact_keys: HashSet::new(), adctx: HashMap::new(), sigs: HashMap::new(),
            actx: (CtxKey::None, Src::Text(String::new())), ad_used: false, sigok: false, pre: HashMap::new(),
            pre_keys: HashSet::new(), quiet_m: HashSet::new(), partof: HashMap::new(), prev_line: None,
            cat_keys: HashMap::new(), rx_t: never.clone(), rx: never, caprx: None, url_rx: Rx::new(&a.never)?,
            mparts: Vec::new(), extra_msgs: HashMap::new(),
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
        // from here on the title is compared as it is read
        let chat = z.forms().iter().rev().find_map(|f| plain::plain_str(&chat, *f)).unwrap_or(chat);
        z.people = z.labels.values().cloned().collect();
        z.single = z.labels.keys().filter(|r| count_ws(&nfc(r)) == 1).map(|r| a.key(r)).collect();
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
        for (mi, (m, ps)) in msgs.iter().zip(&mparts).enumerate() {
            if m.sender.is_none() {
                continue;
            }
            // the plain forms first: a whole name is learned before the pieces of a split one
            for &form in z.forms() {
                if let Some(ps) = plain_parts(ps, form) {
                    z.first_scan(CtxKey::Plain(mi, form), &ps);
                }
            }
            z.first_scan(CtxKey::Msg(mi), ps);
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

    /// The first scan of one message of the chat: learns its names and keeps what the scan decided per line
    fn first_scan(&mut self, key: CtxKey, ps: &Rc<Vec<Part>>) {
        let mctx = (key, Src::Parts(ps.clone()));
        self.prev_line = None;
        for (kind, v0) in ps.iter() {
            let v = v0.as_deref().unwrap_or("");
            if v.is_empty() || kind == "omitted" || kind != "text" {
                self.prev_line = None;
            }
            if v.is_empty() || kind == "omitted" {
                continue;
            }
            let v = if kind == "file" { self.a.k.file_flat.sub_lit(&splitext(v).0, " ") } else { v.to_string() };
            self.actx = if kind == "quote" { (CtxKey::S(v.clone()), Src::Text(v.clone())) } else { mctx.clone() };
            self.sigok = kind == "text";
            for line in v.split('\n') {
                self.ad_used = false;
                let dec = self.scan(&cv(line));
                self.prev_line = Some(line.to_string());
                if dec.is_empty() && kind != "file" {
                    if self.ad_used {
                        self.quiet_m.insert((self.actx.0.clone(), line.to_string()));
                    } else {
                        self.quiet.insert(line.to_string());
                    }
                }
                for d in &dec {
                    if d.act == "rx" || d.act == "learn" {
                        self.learn(&d.disp, &d.why);
                    } else if d.act == "ctx" {
                        self.ctx_label(&d.k, &d.why, Some(&d.disp));
                    }
                }
                let loc: Vec<Dec> = dec.iter().filter(|d| d.act == "ctx" || d.act == "company").cloned().collect();
                let done = !dec.is_empty() && dec.iter().all(|d| {
                    d.act == "learn" || (matches!(d.act, "rx" | "ctx" | "company")
                        && matches!(d.why.as_str(), "contact" | "signature" | "company"))
                });
                if !loc.is_empty() && kind != "file" {
                    self.pre.entry((self.actx.0.clone(), line.to_string())).or_insert((loc, done));
                    self.pre_keys.insert(self.actx.0.clone());
                } else if done && kind != "file" {
                    self.quiet_m.insert((self.actx.0.clone(), line.to_string()));
                }
            }
        }
    }

    /// The plain forms that are compared besides the text itself
    fn forms(&self) -> &'static [Form] {
        if PLAIN_OFF.with(|x| x.get()) { &[] } else { &plain::FORMS }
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

    fn new_label(&mut self, origin: &str) -> String {
        let lab = self.a.p.labels.person(self.label_counts.len() + 1);
        self.origin.insert(lab.clone(), origin.to_string());
        lab
    }

    /// `Anonymizer._learn`
    pub fn learn(&mut self, disp: &str, why: &str) -> String {
        let a = self.a.clone();
        let k = a.key(disp);
        let by_contact = why == "contact" || why == "signature";
        let known = self.by_key.contains_key(&k);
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
    }

    /// `Anonymizer.text`: the text masked as it is and, when characters inside its words hide what a reader sees
    /// (crate::plain, issue #37), also in its plain forms; every place that one of them masks is masked. The rest of the
    /// text keeps its characters.
    pub fn text(&mut self, s: &str, m: Option<usize>, title: bool, cred: bool, count: bool) -> String {
        let c = if s.is_ascii() { Vec::new() } else { cv(s) };
        let forms: Vec<(Form, plain::Plain)> = self.forms().iter().filter_map(|f| plain::plain(&c, *f).map(|p| (*f, p))).collect();
        if forms.is_empty() {
            return self.text_as(s, m, None, title, cred, count);
        }
        let pend = if m.is_none() || m != self.cur { 0 } else { self.pend };
        let words = self.label_words();
        let before = self.stats.clone();
        let mut res = self.text_as(s, m, None, title, cred, count);
        let mut last = self.pend;
        let mut most = std::mem::replace(&mut self.stats, before.clone());
        let mut all = plain::subs(&c, &cv(&res), &words);
        for (form, p) in &forms {
            self.pend = pend;
            let out = cv(&self.text_as(&st(&p.c), m, Some(*form), title, cred, count));
            last = last.max(self.pend);
            // the counts of the form that found most
            for (k, v) in std::mem::replace(&mut self.stats, before.clone()) {
                let e = most.entry(k).or_insert(0);
                *e = v.max(*e);
            }
            all = match (all, plain::subs(&p.c, &out, &words)) {
                (Some(mut all), Some(new)) => {
                    all.extend(new.into_iter().map(|x| {
                        let (st, en) = plain::origin(&c, p, x.st, x.en);
                        plain::Sub { st, en, to: x.to }
                    }));
                    Some(all)
                }
                _ => None,
            };
        }
        match all {
            Some(mut all) => {
                self.glued_parts(&c, title, &mut all);
                res = st(&plain::unite(&c, all));
            }
            // too many places to compare: the masked text itself is masked again in plain form
            None => for (form, _) in &forms {
                if let Some(p) = plain::plain_str(&res, *form) {
                    self.pend = pend;
                    res = self.text_as(&p, m, Some(*form), title, cred, false);
                }
            },
        }
        self.stats = most;
        self.pend = last;
        res
    }

    /// The words that numbered labels start with: a person, a chat
    fn label_words(&self) -> [Vec<char>; 2] {
        [cv(&self.a.person_word), self.code.chars().take_while(|c| uni::is_alpha(*c)).collect()]
    }

    /// A name that hidden characters both split and glue to other words (`selam|Xan|dor`, `|` a hidden character): the
    /// pieces of such a run are joined two by two and more, and a joined piece that is a name of its own is masked.
    fn glued_parts(&mut self, c: &[char], title: bool, all: &mut Vec<plain::Sub>) {
        let word = |x: char| (uni::is_alnum(x) && !plain::is_hidden(x)) || plain::is_mark(x);
        let (pend, cur, words) = (self.pend, self.cur, self.label_words());
        let mut i = 0;
        while i < c.len() {
            if !word(c[i]) {
                i += 1;
                continue;
            }
            let mut pieces: Vec<(usize, usize)> = Vec::new();
            loop {
                let a = i;
                while i < c.len() && word(c[i]) {
                    i += 1;
                }
                pieces.push((a, i));
                let mut j = i;
                while j < c.len() && plain::is_hidden(c[j]) {
                    j += 1;
                }
                if j == i || j == c.len() || !word(c[j]) {
                    break;
                }
                i = j;
            }
            if !(3..=MAX_PIECES).contains(&pieces.len()) {
                continue;
            }
            for a in 0..pieces.len() {
                for b in a + 1..pieces.len() {
                    let (x, y) = (pieces[a].0, pieces[b].1);
                    if b - a + 1 == pieces.len() || all.iter().any(|s| s.st <= x && y <= s.en) {
                        continue;
                    }
                    let at: Vec<usize> = (x..y).filter(|i| !plain::is_hidden(c[*i])).collect();
                    if at.len() < 3 {
                        continue;
                    }
                    let one: Vec<char> = at.iter().map(|i| c[*i]).collect();
                    let out = cv(&self.text_as(&st(&one), None, None, title, false, false));
                    for d in plain::subs(&one, &out, &words).unwrap_or_default().into_iter().filter(|d| d.en > d.st) {
                        all.push(plain::Sub { st: at[d.st], en: at[d.en - 1] + 1, to: d.to });
                    }
                }
            }
        }
        (self.pend, self.cur) = (pend, cur);
    }

    /// One masking pass; `form`: `s` is the plain form of a text of message `m`
    fn text_as(&mut self, s: &str, m: Option<usize>, form: Option<Form>, title: bool, cred: bool, count: bool) -> String {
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
            Some(i) => match form.and_then(|f| plain_parts(&self.msg_parts(i), f).map(|p| (f, p))) {
                Some((f, ps)) => (CtxKey::Plain(i, f), Src::Parts(ps)),
                None => (CtxKey::Msg(i), Src::Parts(self.msg_parts(i))),
            },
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
        let mut res = self.ctx(&masked, Some(&joined));
        if (res.contains(a.person_word.as_str()) || res.contains(a.firma.as_str()) || res.contains(self.code.as_str()))
            && a.k.url_q.has_s(&res)
        {
            let c = cv(&res);
            res = st(&self.url_rx.sub(&c, |mm| self.url_rest(mm, &c)));
        }
        self.counting = false;
        res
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
        if self.text(&flat, None, true, false, false) == flat && self.text(&stem, None, true, false, false) == stem {
            return real.to_string();
        }
        let name = self.a.p.labels.media.replace("{n}", &(self.media.len() + 1).to_string()).replace("{ext}", &ext);
        self.media.insert(real.to_string(), name.clone());
        name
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
