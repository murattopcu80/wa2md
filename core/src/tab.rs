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
    exts: Vec<Vec<Value>>,
    reasons: Vec<Vec<Value>>,
    leak: LeakInput,
}

/// A media key the collector made up in mask mode: `media-<n>` (the order of saving). Anything else (a key built
/// from a row id, as outside mask mode) is not passed on.
fn neutral_key(k: &str) -> bool {
    k.strip_prefix("media-").map_or(false, |n| !n.is_empty() && n.len() <= 9 && n.bytes().all(|c| c.is_ascii_digit()))
}

/// File name extensions that may leave the page (issue #34). Only known ones: a free ending of a file name can itself be a
/// name ("teklif.naime").
const EXTENSIONS: &str = " pdf doc docx xls xlsx xlsm ppt pptx csv txt rtf odt ods odp zip rar 7z tar gz jpg jpeg png gif webp \
    heic tif tiff bmp svg mp4 mov avi mkv webm 3gp mp3 ogg opus m4a aac wav amr flac dwg dxf step stp stl psd eps cdr xml \
    json html vcf ics eml msg apk kml kmz ";
/// Why an attachment was not saved: larger than the limit, not offered for download any more, tried without success,
/// kind not asked for.
const SKIP_REASONS: [&str; 4] = ["too_large", "not_on_server", "failed", "off"];
const TRANSCRIPT_ERROR: &str = "transcripts: no such message or attachment in this round";

/// The extension of a media item: that of its file name (`ext`, given by the collector) when known, else that of its
/// media type, else `bin`; None for an item nothing is known of.
fn extension(item: &Value) -> Option<String> {
    let field = |k: &str| item.get(k).and_then(|x| x.as_str()).unwrap_or("").to_lowercase();
    let known = |e: &str| !e.is_empty() && e.bytes().all(|c| c.is_ascii_alphanumeric()) && EXTENSIONS.contains(&format!(" {e} "));
    let (ext, mime) = (field("ext"), field("mime"));
    if known(&ext) {
        return Some(ext);
    }
    let mime = mime.split(';').next().unwrap_or("").trim();
    let sub = mime.rsplit('/').next().unwrap_or("");
    let by_type = match mime {
        "image/jpeg" => "jpg",
        "audio/mpeg" => "mp3",
        "audio/mp4" | "audio/x-m4a" => "m4a",
        "video/quicktime" => "mov",
        "video/3gpp" => "3gp",
        "text/plain" => "txt",
        "application/msword" => "doc",
        "application/vnd.ms-excel" => "xls",
        "application/vnd.ms-powerpoint" => "ppt",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => "pptx",
        "application/x-zip-compressed" => "zip",
        _ if known(sub) => sub,
        _ => "bin",
    };
    let saved = item.get("key").map_or(false, |k| !k.is_null());
    (by_type != "bin" || saved || !ext.is_empty()).then(|| by_type.to_string())
}

/// `k`: the neutral join key of a message (position in the round, minute, media kinds): two rounds over the same boundary
/// give the same key to the same message; nothing of the row id or the text is in it
fn join_key(p: &Prep, i: usize) -> String {
    format!("{}-{}-{}", i + 1, p.msgs[i].dt.iso().replace(['-', 'T', ':'], ""),
            if p.kinds[i].is_empty() { "0".to_string() } else { p.kinds[i].join("+") })
}

/// `transcripts {k: {item number from 0: text}}` -> per message [(item number, text)] in item order. Every key must be a
/// message and an attachment of this round.
fn transcripts(q: &Value, p: &Prep) -> Result<Vec<Vec<(usize, String)>>, String> {
    let mut out = vec![Vec::new(); p.msgs.len()];
    let given = match &q["transcripts"] {
        Value::Null => return Ok(out),
        v => v.as_object().ok_or(TRANSCRIPT_ERROR)?,
    };
    let at: HashMap<String, usize> = (0..p.msgs.len()).map(|i| (join_key(p, i), i)).collect();
    for (k, items) in given {
        let i = *at.get(k).ok_or(TRANSCRIPT_ERROR)?;
        for (n, text) in items.as_object().ok_or(TRANSCRIPT_ERROR)? {
            let n = n.parse::<usize>().ok().filter(|n| *n < p.kinds[i].len()).ok_or(TRANSCRIPT_ERROR)?;
            out[i].push((n, text.as_str().ok_or(TRANSCRIPT_ERROR)?.to_string()));
        }
        out[i].sort();
    }
    Ok(out)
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
        let all = w.build_messages(&l, rows, &title, today, &Map::new(), true, None)?;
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
        let mut new = &real[cut.min(real.len())..];
        if let Some(u) = until {
            new = &new[..new.iter().take_while(|m| (m.dt, 0) < u).count()];
        }
        let (sel_from, sel_to) = (day(select.and_then(|s| s.get("from")), "select.from malformed (YYYY-MM-DD)")?,
                                  day(select.and_then(|s| s.get("to")), "select.to malformed (YYYY-MM-DD)")?);
        let sel_max = select.and_then(|s| s.get("max")).and_then(|x| x.as_u64()).map(|x| x as usize);
        let mut p = Prep { title: title.clone(), collected: real.len(), kind, last5, last_iso: real.last().map(|m| m.dt.iso()),
                           n_new: new.len(), first_iso: String::new(), new_last_iso: String::new(), group: false, msgs: Vec::new(),
                           senders: Vec::new(), own: Vec::new(), kinds: Vec::new(), keys: Vec::new(),
                           exts: Vec::new(), reasons: Vec::new(),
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
        let mut all = all;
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
        // a number or address that only a transcript names is raw text too
        let spoken = q["transcripts"].as_object().into_iter().flat_map(|o| o.values()).filter_map(|v| v.as_object())
            .flat_map(|o| o.values()).filter(|t| t.is_string()).map(|t| json!({"text": t}));
        p.leak = leak_input(&w, &rows.iter().cloned().chain(spoken).collect::<Vec<_>>(), chat)?;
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
            let items = r.and_then(|r| r.get("media")).and_then(|x| x.as_array()).unwrap_or(&empty);
            p.exts.push(items.iter().map(|x| json!(extension(x))).collect());
            p.reasons.push(items.iter().zip(p.keys.last().unwrap()).map(|(x, key)| {
                if !key.is_null() {
                    return Value::Null;
                }
                json!(x.get("skip").and_then(|s| s.as_str()).filter(|s| SKIP_REASONS.contains(s)).unwrap_or("failed"))
            }).collect());
        }
        Ok(p)
    })
}

fn round(q: &Value, raw: bool) -> R {
    let p = prepare(q)?;
    let mut out = json!({"state": "none", "n_new": p.n_new, "boundary_kind": p.kind, "collected": p.collected, "last_iso": p.last_iso});
    if p.n_new == 0 {
        return Ok(out);
    }
    let spoken = transcripts(q, &p)?;
    // a transcript is masked as further text lines of its message: the engine learns names from it and applies the same rules
    let msgs: Vec<Value> = p.msgs.iter().zip(&p.senders).zip(&spoken).map(|((m, s), tr)| {
        let mut parts: Vec<Value> = m.parts.iter().map(|(k, v)| json!([k, v])).collect();
        parts.extend(tr.iter().flat_map(|(_, t)| t.lines()).map(|line| json!(["text", line])));
        json!({"s": s, "p": parts})
    }).collect();
    let chat_no = if q["chat_no"].is_null() { json!(1) } else { q["chat_no"].clone() };
    let masked = api::mask_chat_with(&json!({"chat": p.title, "msgs": msgs, "chat_no": chat_no, "code": null, "extra": q["extra"],
                                             "group": p.group, "no_media": true}), raw)?;
    let empty = Vec::new();
    let with_media = truthy(&q["opts"]["media"]);
    let mut n_real = 0;
    let rows: Vec<Value> = masked["msgs"].as_array().unwrap_or(&empty).iter().enumerate().map(|(i, m)| {
        n_real += !m["s"].is_null() as usize;
        let mut parts = m["parts"].as_array().cloned().unwrap_or_default();
        let mut lines = parts.split_off(p.msgs[i].parts.len().min(parts.len())).into_iter();
        for (n, t) in &spoken[i] {      // the masked lines of a transcript, one part again
            let text: Vec<String> = lines.by_ref().take(t.lines().count()).map(|x| x[1].as_str().unwrap_or("").to_string()).collect();
            parts.push(json!(["transcript", text.join("\n"), n]));
        }
        let mut v = json!({"dt": p.msgs[i].dt.iso(), "s": m["s"], "own": !m["s"].is_null() && p.own[i], "mk": p.kinds[i],
                           "k": join_key(&p, i), "parts": parts});
        if truthy(&q["opts"]["attachments"]) {
            v["mx"] = json!(p.exts[i]);
            v["mr"] = json!(p.reasons[i]);
        }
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
/// chat_no?, transcripts?, opts: {media, attachments, regex_steps}}` -> see the module text and NOTES-port.md ("Tab round"). Raw names, raw text, the review words and the name -> label map are never returned;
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
