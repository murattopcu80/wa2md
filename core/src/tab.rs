//! The tab round (issue #26): everything the reader does today in Python on the raw rows of ONE chat, done inside the
//! page so that only masked data leaves it. rows -> `build_messages` -> boundary hashes and cut -> the selection of
//! `wa_web import --from <day of first new> --max-messages <n_new>` -> `mark_system_lines` / `select_packs` /
//! Anonymizer (`api::mask_chat`) -> the masked payload -> leak check on every string of that payload (`leak_text`).
//! No Markdown is written here: the one writer is wa2md_masked.py, on the Python side.
//! Python reference: tools/reader_ref.py; parity: tests/tab_parity.rs (tests/data/tab.jsonl.gz).

use crate::api;
use crate::engine::rx::Rx;
use crate::engine::system::Msg;
use crate::pystr::*;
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
struct LeakRx {
    split: Rx,
    email: Rx,
    user: Rx,
    digits: Rx,
}

impl LeakRx {
    fn new() -> Result<LeakRx, String> {
        Ok(LeakRx { split: Rx::new("[\\s,.'\u{2019}_@-]+")?, email: Rx::new(r"[\w.+-]+@[\w-]+(?:\.[\w-]+)+")?,
                    user: Rx::new(r"@[\w.]{3,}")?, digits: Rx::new(r"(?<![\d])(?:\+?\d[\d\s().\-/]{6,}\d)")? })
    }

    /// digit runs of a text: `re.sub(r'\D', '', m.group(0))` of every match
    fn runs(&self, c: &[char]) -> BTreeSet<String> {
        self.digits.find_iter(c).iter().map(|m| c[m.start()..m.end()].iter().filter(|x| uni::is_decimal(**x)).collect()).collect()
    }
}

/// What must not appear in the output: names, e-mails, handles (tokens) and digit runs taken from the RAW rows
pub struct LeakInput {
    tokens: BTreeSet<String>,
    digits: BTreeSet<String>,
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
    if let Some(t) = title.filter(|t| !t.is_empty()) {
        names.insert(t.to_string());
    }
    let mut tokens = BTreeSet::new();
    for n in &names {
        let v = w.visible(n);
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
    let all: Vec<String> = rows.iter().map(|r| format!("{}\n{}\n{}", field(r, "text"), field(r, "quote"), field(r, "stamp"))).collect();
    let all = cv(&all.join("\n"));
    for m in rx.email.find_iter(&all).iter().chain(rx.user.find_iter(&all).iter()) {
        tokens.insert(st(&all[m.start()..m.end()]));
    }
    let digits = rx.runs(&all).into_iter().filter(|d| d.chars().count() >= 7).collect();
    Ok(LeakInput { tokens, digits })
}

/// the reader's `norm`
fn norm(s: &str) -> String {
    let c: Vec<char> = s.chars().map(|c| if matches!(c, '\u{130}' | 'I' | '\u{131}') { 'i' } else { c }).collect();
    uni::py_casefold(&c).into_iter().collect()
}

/// `sizinti_say`: how many raw names / e-mails / handles / numbers a text shows (a count only). The reader ran it over
/// the Markdown file; the round runs it over `leak_text` of the payload.
pub fn leak_count(md: &str, input: &LeakInput) -> Result<u64, String> {
    let rx = LeakRx::new()?;
    // the reader reads the file in text mode: universal newlines
    let text = md.replace("\r\n", "\n").replace('\r', "\n");
    let nt = norm(&text);
    let hit_tok: usize = input.tokens.iter().map(|t| count_sub(&nt, &norm(t))).sum();
    let c = cv(&text);
    let seqs = rx.runs(&c);
    let long: Vec<&String> = seqs.iter().filter(|s| s.chars().count() >= 7).collect();
    let hit_dig = input.digits.iter().filter(|d| long.iter().any(|s| s.contains(d.as_str()) || d.contains(s.as_str()))).count();
    let email = rx.email.find_iter(&c).len();
    let phone = seqs.iter().filter(|s| s.chars().count() >= 10).count();
    Ok((hit_tok + hit_dig + email + phone) as u64)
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
    const CUT: &str = "\u{0}";
    let empty = Vec::new();
    let mut out: Vec<&str> = Vec::new();
    let omitted = labels.get("media_omitted").and_then(|x| x.as_str()).unwrap_or("");
    for k in ["participants", "message_count", "date_range"] {
        out.push(labels.get(k).and_then(|x| x.as_str()).unwrap_or(""));
        out.push(CUT);
    }
    out.push(chat["code"].as_str().unwrap_or(""));
    out.push(CUT);
    out.extend(chat["people"].as_array().unwrap_or(&empty).iter().filter_map(|p| p.as_str()));
    for m in chat["msgs"].as_array().unwrap_or(&empty) {
        let (day, hm) = m["dt"].as_str().unwrap_or("").split_once('T').unwrap_or_default();
        out.extend([CUT, day, CUT]);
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

// ---------------------------------------------------------------- the round
struct Prep {
    title: String,
    collected: usize,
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
    leak: LeakInput,
}

/// A media key the collector made up in mask mode: `media-<n>` (the order of saving). Anything else (a key built
/// from a row id, as outside mask mode) is not passed on.
fn neutral_key(k: &str) -> bool {
    k.strip_prefix("media-").map_or(false, |n| !n.is_empty() && n.len() <= 9 && n.bytes().all(|c| c.is_ascii_digit()))
}

/// A message may stand a few minutes before the one above it (it arrived late). A step back of this many minutes or more
/// is not that: runs of rows were joined in the wrong order, and the date of a row without its own stamp (taken from its
/// neighbours) cannot be trusted either.
const MAX_STEP_BACK: i64 = 60;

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

/// Stable time order; a message without a stamp of its own stays behind the stamped one above it.
fn sort_by_time(msgs: &mut Vec<WMsg>, stamped: &HashSet<&str>) {
    let mut at = msgs.iter().find(|m| stamped.contains(m.id.as_str())).map(|m| m.dt);
    let mut keyed: Vec<(Option<Dt>, WMsg)> = msgs.drain(..).map(|m| {
        if stamped.contains(m.id.as_str()) {
            at = Some(m.dt);
        }
        (at, m)
    }).collect();
    keyed.sort_by_key(|x| x.0);
    msgs.extend(keyed.into_iter().map(|x| x.1));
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
        let real: Vec<&WMsg> = all.iter().filter(|m| m.who().is_some()).collect();
        let hashes: Vec<String> = real.iter().map(|m| msg_hash(&w, m)).collect();
        let b = &q["boundary"];
        let old: HashSet<&str> = b["last5"].as_array().unwrap_or(&empty).iter()
            .filter_map(|x| x.as_str().or_else(|| x["sha256"].as_str())).collect();
        // `select {from, to, max}`: no boundary, the selection of `wa_web import --from --to --max-messages` (an export)
        let select = q["select"].as_object();
        let day = |v: Option<&Value>, what: &'static str| -> Result<Option<Date>, String> {
            match v {
                None | Some(Value::Null) => Ok(None),
                Some(v) => Date::parse(v.as_str().unwrap_or("")).map(Some).ok_or_else(|| what.to_string()),
            }
        };
        let (cut, kind) = if select.is_some() {
            (0, "select")
        } else {
            match (0..hashes.len()).rev().find(|i| old.contains(hashes[*i].as_str())) {
                Some(i) => (i + 1, "hash"),
                None => {
                    let lim = parse_iso(b["last_iso"].as_str().unwrap_or("")).ok_or("boundary.last_iso missing (YYYY-MM-DDTHH:MM)")?;
                    (real.iter().filter(|m| (m.dt, 0) <= lim).count(), "time")
                }
            }
        };
        let k = real.len().saturating_sub(5);
        let last5 = real[k..].iter().zip(&hashes[k..]).map(|(m, h)| json!({"iso": m.dt.iso(), "sha256": h})).collect();
        // `boundary.until_iso`: the new messages end before this minute (a window of the past; the reader's request hook)
        let until = match &b["until_iso"] {
            Value::Null => None,
            v => Some(parse_iso(v.as_str().unwrap_or("")).ok_or("boundary.until_iso malformed (YYYY-MM-DDTHH:MM)")?),
        };
        // Between the known messages (last5 stood next to each other) more unknown ones than known ones are missing: a late
        // message was put in between. They are new. Not more: a known message was edited or deleted and has another hash.
        let mut late: HashSet<String> = HashSet::new();
        if kind == "hash" {
            let first = hashes.iter().position(|h| old.contains(h.as_str())).unwrap_or(0);
            let unknown: Vec<usize> = (first..cut).filter(|i| !old.contains(hashes[*i].as_str())).collect();
            if unknown.len() > old.len() - (cut - first - unknown.len()).min(old.len()) {
                late = unknown.iter().map(|i| real[*i].id.clone()).collect();
            }
        }
        let collected = real.len();
        let last_iso = real.last().map(|m| m.dt.iso());
        let cut = cut - late.len();
        if steps_back > 0 || !late.is_empty() {
            // everything below is cut by position, so the messages are put in time order first; those after a known boundary
            // message stay after it, whatever their minute (a late one is new)
            let known = if kind != "hash" { 0 } else {
                all.iter().position(|m| std::ptr::eq(m, real[cut + late.len() - 1])).map_or(0, |i| i + 1)
            };
            let mut after = all.split_off(known);
            let (moved, mut before): (Vec<WMsg>, Vec<WMsg>) = all.drain(..).partition(|m| late.contains(&m.id));
            after.splice(0..0, moved);
            sort_by_time(&mut before, &stamped);
            sort_by_time(&mut after, &stamped);
            before.append(&mut after);
            all = before;
        }
        let real: Vec<&WMsg> = all.iter().filter(|m| m.who().is_some()).collect();
        let mut new = &real[cut.min(real.len())..];
        if let Some(u) = until {
            new = &new[..new.iter().take_while(|m| (m.dt, 0) < u).count()];
        }
        let (sel_from, sel_to) = (day(select.and_then(|s| s.get("from")), "select.from malformed (YYYY-MM-DD)")?,
                                  day(select.and_then(|s| s.get("to")), "select.to malformed (YYYY-MM-DD)")?);
        let sel_max = select.and_then(|s| s.get("max")).and_then(|x| x.as_u64()).map(|x| x as usize);
        let mut p = Prep { title: title.clone(), collected, kind, last5, last_iso, steps_back, most_back, n_dated: 0,
                           n_new: new.len(), first_iso: String::new(), new_last_iso: String::new(), group: false, msgs: Vec::new(),
                           senders: Vec::new(), own: Vec::new(), kinds: Vec::new(), keys: Vec::new(),
                           leak: LeakInput { tokens: BTreeSet::new(), digits: BTreeSet::new() } };
        if new.is_empty() {
            return Ok(p);
        }
        p.first_iso = new[0].dt.iso();
        p.new_last_iso = new[new.len() - 1].dt.iso();
        let from = new[0].dt.date;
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
        p.n_dated = p.msgs.iter().filter(|m| m.who().is_some() && stamped.contains(m.id.as_str())).count();
        p.leak = leak_input(&w, rows, chat)?;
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
        }
        Ok(p)
    })
}

fn round(q: &Value, raw: bool) -> R {
    let p = prepare(q)?;
    let mut out = json!({"state": "none", "n_new": p.n_new, "boundary_kind": p.kind, "collected": p.collected, "last_iso": p.last_iso});
    // completeness first (issue #36), also when nothing looks new: a round whose rows may miss messages gives no chat
    let gaps = q["gaps"].as_u64().unwrap_or(0);
    if gaps > 0 || p.most_back >= MAX_STEP_BACK {
        out["state"] = json!("mismatch");
        out["reason"] = json!(if gaps > 0 { "gap" } else { "order" });
        out["gaps"] = json!(gaps);
        out["order_back"] = json!(p.steps_back);
        return Ok(out);
    }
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
    let msgs: Vec<Value> = p.msgs.iter().zip(&p.senders)
        .map(|(m, s)| json!({"s": s, "p": m.parts.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>()})).collect();
    let chat_no = if q["chat_no"].is_null() { json!(1) } else { q["chat_no"].clone() };
    let masked = api::mask_chat_with(&json!({"chat": p.title, "msgs": msgs, "chat_no": chat_no, "code": null, "extra": q["extra"],
                                             "group": p.group, "no_media": true}), raw)?;
    let empty = Vec::new();
    let with_media = truthy(&q["opts"]["media"]);
    let mut n_real = 0;
    let rows: Vec<Value> = masked["msgs"].as_array().unwrap_or(&empty).iter().enumerate().map(|(i, m)| {
        n_real += !m["s"].is_null() as usize;
        // `k`: the neutral join key of a message (position in the round, minute, media kinds): two rounds over the same
        // boundary give the same key to the same message; nothing of the row id or the text is in it
        let k = format!("{}-{}-{}", i + 1, p.msgs[i].dt.iso().replace(['-', 'T', ':'], ""),
                        if p.kinds[i].is_empty() { "0".to_string() } else { p.kinds[i].join("+") });
        let mut v = json!({"dt": p.msgs[i].dt.iso(), "s": m["s"], "own": !m["s"].is_null() && p.own[i], "mk": p.kinds[i], "k": k,
                           "parts": m["parts"]});
        if with_media {
            v["mf"] = json!(p.keys[i]);
        }
        v
    }).collect();
    let chat = json!({"code": masked["code"], "people": masked["people"], "msgs": rows});
    // `_L` after select_packs: the labels the writer will use
    let (labels, pack) = api::with_engine(|e| Ok((e.active.p.v.get("labels").cloned().unwrap_or(Value::Null), e.active.set_key.clone())))?;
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
        return Ok(out);
    }
    let leak = leak_count(&leak_text(&labels, &chat), &p.leak)?;
    o.insert("state".into(), json!(if leak > 0 { "leak" } else { "new" }));
    o.insert("leak".into(), json!(leak));
    if leak == 0 {
        o.insert("chat".into(), chat);
    }
    Ok(out)
}

/// `tab_round {rows, chat, today, lang, packs, boundary: {last5, last_iso, until_iso?} | select: {from, to, max}, extra?,
/// chat_no?, opts: {media, regex_steps}}` -> see the module text and NOTES-port.md ("Tab round"). Raw names, raw text, the review words and the name -> label map are never returned;
/// with `leak > 0` (state "leak") or a message count that differs from `n_new` (state "mismatch") neither is the
/// masked chat.
pub fn op(q: &Value) -> R {
    budgeted(q, false)
}

/// Step budget of ONE MATCH ATTEMPT inside a tab round: `opts.regex_steps`, default `TAB_STEP_LIMIT`. Smaller than the host default (`pyre::DEFAULT_STEP_LIMIT`) because the round runs in the
/// owner's live tab: a text that makes a pattern rescan must fail closed in seconds, not in a minute. About 20 times
/// the largest attempt of the recorded data (NOTES-port.md, "Regex step budget"). The round as a whole may take
/// `pyre::REQUEST_ATTEMPTS` times as much, whatever its length: the tab is frozen while it runs.
pub const TAB_STEP_LIMIT: u64 = 1_000_000_000;

fn budgeted(q: &Value, raw: bool) -> R {
    let host = crate::pyre::step_limit();
    let attempt = q["opts"]["regex_steps"].as_u64().filter(|n| *n > 0).unwrap_or(TAB_STEP_LIMIT);
    crate::pyre::set_step_limit(attempt);
    let r = api::guarded(attempt.saturating_mul(crate::pyre::REQUEST_ATTEMPTS), || round(q, raw));
    crate::pyre::set_step_limit(host);
    r
}

/// Test hook (not reachable through `api::call` or the C ABI): the same round with message text left unmasked, the
/// planted leak that the leak check must catch (tests/tab_parity.rs).
pub fn round_unmasked_for_test(q: &Value) -> R {
    budgeted(q, true)
}
