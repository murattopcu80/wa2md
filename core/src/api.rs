//! Public API of the core: JSON in, JSON out. One function per op and `call` dispatching on `"op"`.
//! The engine state lives in one thread-local `Engine` (the module globals of wa2md.py).

use crate::engine::anonymizer::{iban_valid, AnonArgs};
use crate::engine::patterns::{dg, dg0, dl, gs, gs0, gs_t, part_combos, SEP};
use crate::engine::system::{pv, Msg, Part};
use crate::engine::Engine;
use crate::pystr::*;
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashSet};

thread_local! {
    static ENGINE: RefCell<Option<Engine>> = const { RefCell::new(None) };
}

type R = Result<Value, String>;

/// The error of a request during which a pattern ran out of steps (`pyre` step budget). Fixed text.
pub const STEP_ERROR: &str = "regex step limit exceeded";

/// Run one request fail-closed against the step budgets of the regex engine: when a match attempt ran out of steps
/// while `f` ran, or all its attempts together took more than `steps`, whatever `f` computed is dropped, the engine of
/// this thread is discarded (its anonymizers and caches may hold results of the cut-short match) and the request ends
/// with `STEP_ERROR`.
pub(crate) fn guarded(steps: u64, f: impl FnOnce() -> R) -> R {
    crate::pyre::take_exhausted();
    let outer = crate::pyre::begin_request(steps);
    let r = f();
    crate::pyre::end_request(outer);
    if crate::pyre::take_exhausted() {
        ENGINE.with(|e| *e.borrow_mut() = None);
        return Err(STEP_ERROR.to_string());
    }
    r
}

/// Steps per byte of a host request on top of `pyre::REQUEST_ATTEMPTS` attempt budgets: one request masks a whole
/// chat, and an export may be long without any pattern rescanning. About 6 times the most that ordinary text took
/// (NOTES-port.md, "Regex step budget").
const STEPS_PER_BYTE: u64 = 2_000;

/// The step budget of a whole host request of `bytes` bytes.
fn host_request_steps(bytes: usize) -> u64 {
    crate::pyre::step_limit().saturating_mul(crate::pyre::REQUEST_ATTEMPTS)
        .saturating_add((bytes as u64).saturating_mul(STEPS_PER_BYTE))
}

fn with<F: FnOnce(&mut Engine) -> R>(f: F) -> R {
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        if e.is_none() {
            *e = Some(Engine::new()?);
        }
        f(e.as_mut().unwrap())
    })
}

fn msgs_of(v: &Value) -> Vec<Msg> {
    v.as_array().map(|a| a.iter().map(Msg::from_json).collect()).unwrap_or_default()
}

fn s_of(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn strs_of(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().map(s_of).collect()).unwrap_or_default()
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map_or(false, |x| x != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

fn id_of(q: &Value) -> Result<u64, String> {
    q["id"].as_u64().ok_or_else(|| "id missing".to_string())
}

/// `config {lang, packs: "auto"|[codes], pinned: setKey|null, pack: <custom pack JSON>|null, missing: [files],
/// reset: bool, regex_steps?: n}`; `regex_steps` sets the step budget of one match attempt (0: the default; it stays
/// until it is set again, also across an engine reset) and with it the budget of a whole request (`host_request_steps`); `reset` with `pinned: null` is `use_pack(None)`: back to the default pack until the next chat
/// selects its packs, also when no pack was pinned.
pub fn config(q: &Value) -> R {
    if let Some(n) = q["regex_steps"].as_u64() {
        crate::pyre::set_step_limit(n);
    }
    with(|e| {
        if truthy(&q["reset"]) && q["pinned"].is_null() && !q["pack"].is_object() {
            e.pinned = true;
        }
        let packs = if q["packs"].is_array() { Some(strs_of(&q["packs"])) } else { None };
        let custom = if q["pack"].is_object() { Some(&q["pack"]) } else { None };
        e.config(q["lang"].as_str().unwrap_or("en"), packs, q["pinned"].as_str(), custom, strs_of(&q["missing"]))?;
        Ok(json!({"pack": e.active.set_key}))
    })
}

fn anon_args<'a>(q: &'a Value, msgs: &'a [Msg]) -> AnonArgs<'a> {
    let chat_no = match &q["chat_no"] {
        Value::Null => "1".to_string(),
        Value::String(s) => s.clone(),
        v => v.to_string(),
    };
    AnonArgs { chat: q["chat"].as_str().unwrap_or(""), msgs, chat_no, code: q["code"].as_str().map(|s| s.to_string()),
               extra: strs_of(&q["extra"]), group: if q["group"].is_null() { None } else { Some(truthy(&q["group"])) } }
}

/// `anon_new {chat, msgs, chat_no, code, extra, group}` -> `{id, code, group, pack, dom, title_in_text, labels}`
pub fn anon_new(q: &Value) -> R {
    with(|e| {
        let msgs = msgs_of(&q["msgs"]);
        let id = e.anon_new(anon_args(q, &msgs))?;
        let pack = e.active.set_key.clone();
        let an = e.anon(id)?;
        let mut labels = Map::new();
        for m in &msgs {
            if let Some(s) = m.who() {
                if !labels.contains_key(s) {
                    labels.insert(s.to_string(), an.labels.get(s).map_or(Value::Null, |l| json!(l)));
                }
            }
        }
        Ok(json!({"id": id, "code": an.code, "group": an.group, "pack": pack, "dom": an.dom,
                  "title_in_text": an.title_in_text, "labels": labels}))
    })
}

/// `select_packs {msgs}` -> `{pack, dom}`: the selection rule for one chat (what `anon_new` does first)
pub fn select_packs(q: &Value) -> R {
    with(|e| {
        e.select_packs(&msgs_of(&q["msgs"]))?;
        Ok(json!({"pack": e.active.set_key, "dom": e.dominant}))
    })
}

/// `anon_text {id, s, m: idx|null, mx: msg|null, title, cred, count}` -> `{r}`
pub fn anon_text(q: &Value) -> R {
    with(|e| {
        let an = e.anon(id_of(q)?)?;
        let m = q["m"].as_u64().map(|x| x as usize);
        if let (Some(i), true) = (m, q["mx"].is_object()) {
            an.register_msg(i, &Msg::from_json(&q["mx"]));
        }
        let cred = if q["cred"].is_null() { true } else { truthy(&q["cred"]) };
        Ok(json!({"r": an.text(q["s"].as_str().unwrap_or(""), m, truthy(&q["title"]), cred, truthy(&q["count"]))}))
    })
}

/// `anon_sender {id, s}` -> `{r}`
pub fn anon_sender(q: &Value) -> R {
    with(|e| Ok(json!({"r": e.anon(id_of(q)?)?.sender(q["s"].as_str())})))
}

/// `anon_media_name {id, s}` -> `{r}`
pub fn anon_media_name(q: &Value) -> R {
    with(|e| Ok(json!({"r": e.anon(id_of(q)?)?.media_name(q["s"].as_str().unwrap_or(""))})))
}

fn state(an: &crate::engine::anonymizer::Anonymizer) -> (Value, Value) {
    let mut stats = Map::new();
    for (k, v) in &an.stats {
        stats.insert(k.clone(), json!(v));
    }
    let mut review = Map::new();
    for (k, v) in &an.review {
        review.insert(k.clone(), json!([v.0, v.1, v.2, v.3]));
    }
    (Value::Object(stats), Value::Object(review))
}

/// `anon_state {id}` -> `{stats, review, order: {stats: [keys], review: [keys]}, labels: [[name, label]],
/// people: [labels]}`; `order` and `labels` keep the insertion order of the Python dicts (a JSON object does not).
pub fn anon_state(q: &Value) -> R {
    with(|e| {
        let an = e.anon(id_of(q)?)?;
        let (stats, review) = state(an);
        let mut people: Vec<&String> = an.people.iter().collect();
        people.sort();
        Ok(json!({"stats": stats, "review": review,
                  "order": {"stats": an.stats.keys().collect::<Vec<_>>(), "review": an.review.keys().collect::<Vec<_>>()},
                  "labels": an.labels.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(), "people": people}))
    })
}

/// `anon_free {id}`
pub fn anon_free(q: &Value) -> R {
    with(|e| Ok(json!({"r": e.anons.remove(&id_of(q)?).is_some()})))
}

/// `unit {f, a}` -> `{r}`: the pure engine functions recorded as unit oracles
pub fn unit(q: &Value) -> R {
    with(|e| {
        let a = e.active.clone();
        let args = q["a"].as_array().cloned().unwrap_or_default();
        let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Null);
        let s0 = s_of(&arg(0));
        let num = |v: &Value| match v {
            Value::Bool(b) => *b as u32,
            v => v.as_u64().unwrap_or(0) as u32,
        };
        let r = match q["f"].as_str().unwrap_or("") {
            "_key" => json!(a.key(&s0)),
            "_name_regex" => json!(a.name_regex(&s0, truthy(&arg(1)))),
            "_iban_valid" => json!(iban_valid(&a, &s0)),
            "_tokens" => {
                let c = cv(&s0);
                json!(a.tokens(&c).iter().map(|t| json!([t.st, t.en, t.w, t.ini, t.men])).collect::<Vec<_>>())
            }
            "_ordinary" => json!(a.ordinary(&s0)),
            "_is_sector" => json!(a.is_sector(&s0)),
            "_is_strong_sector" => json!(a.is_strong_sector(&s0)),
            "_concat_forms" => json!(a.concat_forms(&s0)),
            "_part_combos" => json!(part_combos(&strs_of(&arg(0)))),
            "_cred_like" => json!(a.cred_like(&s0, num(&arg(1)))),
            "_next_line_value" => json!(a.next_line_value(&s0)),
            "system_people" => json!(a.system_people(&s0).iter().map(|(x, same)| json!([x, same])).collect::<Vec<_>>()),
            "group_only_event" => json!(a.group_only_event(&s0, truthy(&arg(1)))),
            "title_event_line" => json!(a.title_event_line(&s0)),
            "split_line" => json!(a.split_line(&s0).iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>()),
            "is_group" => json!(a.is_group(&msgs_of(&arg(0)), arg(1).as_str().unwrap_or(""))),
            "detect_packs" => {
                let av = if arg(1).is_array() { Some(strs_of(&arg(1))) } else { None };
                json!(e.detect_packs(&msgs_of(&arg(0)), av)?)
            }
            "mark_system_lines" => {
                let group = if arg(2).is_null() { None } else { Some(truthy(&arg(2))) };
                json!(a.mark_system_lines(arg(0).as_str().unwrap_or(""), &msgs_of(&arg(1)), group))
            }
            "_sources" => json!(a.sources().into_iter().map(|(n, s)| json!([n, s])).collect::<Vec<_>>()),
            // ---- what the Python host and its tests ask besides the recorded oracles
            "_first_alt" => json!(a.first_alt(&strs_of(&arg(0)))),
            "message_parts" => json!(a.message_parts(&Msg::from_json(&arg(0))).iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>()),
            // the parts of every message as `render()` walks them: [kind, value, title line? (text parts)]
            "render_parts" => {
                let mut out = Vec::new();
                for m in msgs_of(&arg(0)) {
                    let parts = a.message_parts(&m);
                    let files = part_files(&parts);
                    out.push(parts.iter().map(|(kind, val)| {
                        let ttl = if kind == "text" { json!(e.is_title_line(val.as_deref().unwrap_or(""), &files)) } else { Value::Null };
                        json!([kind, val, ttl])
                    }).collect::<Vec<_>>());
                }
                json!(out)
            }
            "is_title_line" => json!(e.is_title_line(&s0, &strs_of(&arg(1)).into_iter().collect())),
            "media_kind" => json!(crate::engine::media_kind(&s0)),
            "pack_scores" => {
                let av = if arg(1).is_array() && !strs_of(&arg(1)).is_empty() { strs_of(&arg(1)) } else { e.data.order.clone() };
                let (scores, votes) = e.pack_scores(&msgs_of(&arg(0)), &av)?;
                json!([scores, votes])
            }
            "_dominant" => {
                let votes: Vec<u32> = arg(1).as_array().map(|v| v.iter().map(&num).collect()).unwrap_or_default();
                json!(Engine::dominant_of(&e.data.order, &strs_of(&arg(0)), &votes)?)
            }
            "name_lists" => {
                let sorted = |h: &HashSet<String>| { let mut v: Vec<&String> = h.iter().collect(); v.sort(); json!(v) };
                json!([sorted(&a.lists.g), sorted(&a.lists.f), sorted(&a.lists.a)])
            }
            // engine values by their Python name: a pattern source, a word list or a number
            "_value" => match s0.as_str() {
                "_SEL_FLOOR" => json!(Engine::sel_floor()),
                "_SECTOR_W" => json!(a.sector_w),
                "_WEB_KEYS" => json!(a.web_keys),
                "_PHONE" => json!(a.phone_rx.src),
                name => match a.sources().into_iter().find(|(n, _)| *n == name) {
                    Some((_, src)) => json!(src),
                    None => return Err(format!("unknown engine value {name:?}")),
                },
            },
            // building blocks of the national phone shapes of a language pack (wa2md_lang: phone_national(b))
            "_blocks" => {
                let d0 = dg0();
                json!({"DG": dg(), "DG0": d0, "GS": gs(), "GS0": gs0(), "GS_T": gs_t(), "SEP": SEP,
                       "DATE_AHEAD": format!(r"(?!{d0}{{1,2}}[./]{d0}{{1,2}}[./]{d0}{{2,4}}(?!{d0}))")})
            }
            "_dl" => json!(dl(&args.iter().map(&num).collect::<Vec<_>>())),
            "_after_words" => json!(after_words(&strs_of(&arg(0)), &strs_of(&arg(1)), &e.data.never)),
            other => return Err(format!("unknown unit function {other:?}")),
        };
        Ok(json!({"r": r}))
    })
}

/// `_after_words(words, links)`: "right after one of these words + link" as fixed-width lookbehinds (any case);
/// strings of the same length share one lookbehind.
fn after_words(words: &[String], links: &[String], never: &str) -> String {
    let mut by_len: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for w in words {
        for k in links {
            let s = format!("{w}{k}");
            by_len.entry(s.chars().count()).or_default().insert(re_escape(&s));
        }
    }
    if by_len.is_empty() {
        return never.to_string();
    }
    let alts: Vec<String> = by_len.values()
        .map(|v| format!("(?<=(?i:{}))", v.iter().cloned().collect::<Vec<_>>().join("|"))).collect();
    format!("(?:{})", alts.join("|"))
}

/// The attachment names of a message as `render()` collects them (each name and its basename)
fn part_files(parts: &[crate::engine::system::Part]) -> HashSet<String> {
    let mut files: HashSet<String> = parts.iter().filter(|p| p.0 == "file").filter_map(pv).map(|v| nfc(strip(v))).collect();
    let more: Vec<String> = files.iter().map(|v| basename_any(v)).collect();
    files.extend(more);
    files
}

/// `mask_chat {chat, msgs:[{s, p|l, sys}], chat_no, code, extra, group, no_media}` ->
/// `{code, people, msgs:[{s, parts:[[kind, masked]], fk?}], stats, review_count}`: every Anonymizer call the Markdown of
/// a chat needs, in the order the writer walks the chat (people, then per message its parts and its sender), returning
/// the masked parts. The Markdown itself is written by the ONE writer, wa2md_masked.py.
/// - `id` (the host's Anonymizer handle): mask with that anonymizer instead of a new one; it stays alive and keeps the
///   counts. A message is then known by `i` (its index in the handle; default: its position), and one the handle has
///   not seen carries `mx: true` (as in `anon_text`).
/// - `f`: per message the real file name of each of its file parts in the export, or null (not in the export): the
///   name that `media_name` gets (else the basename of the part). A message with file parts gets `fk`, per file part
///   the kind id (`media_kind`) of the real name, or of the part's own name when the file is absent or `no_media`.
pub fn mask_chat(q: &Value) -> R {
    mask_chat_with(q, false)
}

/// `mask_chat`; `raw` (test hook of the tab round's leak check, never set by an op): message text stays unmasked.
pub(crate) fn mask_chat_with(q: &Value, raw: bool) -> R {
    with(|e| {
        let msgs = msgs_of(&q["msgs"]);
        let handle = q["id"].as_u64();
        let id = match handle {
            Some(id) => { e.anon(id)?; id }
            None => e.anon_new(anon_args(q, &msgs))?,
        };
        // messages above `msgs` that went out earlier: they only say whether a card number is near (crate::engine::cards)
        let earlier = msgs_of(&q["before"]);
        if !earlier.is_empty() {
            e.anon(id)?.cards_before(&earlier, &msgs);
        }
        let act = e.active.clone();
        let no_media = truthy(&q["no_media"]);
        let empty = Vec::new();
        let (qm, qf) = (q["msgs"].as_array().unwrap_or(&empty), q["f"].as_array().unwrap_or(&empty));
        let mut people: Vec<String> = Vec::new();
        for m in &msgs {
            if let Some(s) = m.who() {
                if !people.iter().any(|p| p == s) {
                    people.push(s.to_string());
                }
            }
        }
        let people: Vec<Option<String>> = { let an = e.anon(id)?; people.iter().map(|p| an.sender(Some(p))).collect() };
        let (mut out, mut before) = (Vec::new(), Vec::new());
        for (pos, m) in msgs.iter().enumerate() {
            let i = if handle.is_some() { qm[pos]["i"].as_u64().map_or(pos, |x| x as usize) } else { pos };
            if handle.is_some() && truthy(&qm[pos]["mx"]) {
                e.anon(id)?.register_msg(i, m);
            }
            let parts = act.message_parts(m);
            let files = part_files(&parts);
            let sysline = m.sender.is_none();
            let (mut rendered, mut texts) = (Vec::new(), Vec::new());
            let mut kinds: Vec<&str> = Vec::new();
            let found = qf.get(pos).and_then(|x| x.as_array()).unwrap_or(&empty);
            for (k, (kind, val)) in parts.iter().enumerate() {
                let v = val.as_deref().unwrap_or("");
                e.anon(id)?.set_beside(digits_beside(&parts, k));
                e.anon(id)?.before = None;
                match kind.as_str() {
                    "text" | "quote" | "note" if raw => rendered.push(json!([kind, v])),
                    "text" => {
                        let ttl = e.is_title_line(v, &files);
                        rendered.push(json!(["text", e.anon(id)?.text(v, Some(i), sysline || ttl, !ttl, true)]));
                    }
                    "quote" => rendered.push(json!(["quote", e.anon(id)?.text(v, None, false, true, true)])),
                    "note" => rendered.push(json!(["note", e.anon(id)?.text(v, None, sysline, true, true)])),
                    "omitted" => rendered.push(json!(["omitted", null])),
                    _ => {
                        let real = found.get(kinds.len()).and_then(|x| x.as_str());
                        kinds.push(crate::engine::media_kind(match real { Some(r) if !no_media => r, _ => v }));
                        let name = real.map_or_else(|| basename_any(v), |r| r.to_string());
                        rendered.push(json!(["file", e.anon(id)?.media_name(&name)]));
                    }
                }
                texts.push(e.anon(id)?.before.take());
            }
            before.push(texts);
            e.anon(id)?.set_beside((false, false));
            let s = if sysline { None } else { e.anon(id)?.sender(m.sender.as_deref()) };
            let mut o = json!({"s": s, "parts": rendered});
            if !kinds.is_empty() {
                o["fk"] = json!(kinds);
            }
            out.push(o);
        }
        let an = e.anon(id)?;
        let (stats, review) = state(an);
        let r = json!({"code": an.code, "people": people, "msgs": out, "stats": stats,
                       "review_count": review.as_object().map_or(0, |o| o.len())});
        let labels = an.label_count();
        e.last_label_count = labels;
        e.last_before = before;
        if handle.is_none() {
            e.anons.remove(&id);
        }
        Ok(r)
    })
}

/// Do the texts around part `k` of a message run on into it in digits, as the leak check of the tab round reads a number
/// (`tab::DIGIT_RUN`: across blanks, line breaks and `().-/`; hidden characters and marks count as nothing)?
/// -> (above, below)
fn digits_beside(parts: &[Part], k: usize) -> (bool, bool) {
    fn digit<'a>(texts: impl Iterator<Item = &'a Part>, from_end: bool) -> bool {
        for (kind, val) in texts {
            if !matches!(kind.as_str(), "text" | "quote" | "note") {
                return false;
            }
            let seen = |x: &char| !(x.is_whitespace() || "().-/".contains(*x) || crate::plain::is_hidden(*x) || crate::plain::is_mark(*x));
            let v = val.as_deref().unwrap_or("");
            if let Some(x) = if from_end { v.chars().rev().find(seen) } else { v.chars().find(seen) } {
                return crate::uni::is_decimal(x);
            }
        }
        false
    }
    (digit(parts[..k].iter().rev(), true), digit(parts[k + 1..].iter(), false))
}

/// The engine of this thread, for the modules that build on it (`web`, `tab`).
pub(crate) fn with_engine<T, F: FnOnce(&mut Engine) -> Result<T, String>>(f: F) -> Result<T, String> {
    ENGINE.with(|e| {
        let mut e = e.borrow_mut();
        if e.is_none() {
            *e = Some(Engine::new()?);
        }
        f(e.as_mut().unwrap())
    })
}

/// Dispatch on `"op"`; errors come back as `{"error": text}`.
pub fn call(json_text: &str) -> String {
    let q: Value = match serde_json::from_str(json_text) {
        Ok(v) => v,
        Err(e) => return json!({"error": format!("json: {e}")}).to_string(),
    };
    let r = guarded(host_request_steps(json_text.len()), || match q["op"].as_str().unwrap_or("") {
        "config" => config(&q),
        "anon_new" => anon_new(&q),
        "select_packs" => select_packs(&q),
        "anon_text" => anon_text(&q),
        "anon_sender" => anon_sender(&q),
        "anon_media_name" => anon_media_name(&q),
        "anon_state" => anon_state(&q),
        "anon_free" => anon_free(&q),
        "unit" => unit(&q),
        "mask_chat" => mask_chat(&q),
        "web" => with(|e| crate::web::op(e, &q)),
        "tab_round" => crate::tab::op(&q),
        other => Err(format!("unknown op {other:?}")),
    });
    match r {
        Ok(v) => v.to_string(),
        // `reset`: the engine state is gone (step budget): the host must configure again and its handles are void
        Err(e) if e == STEP_ERROR => json!({"error": e, "reset": true}).to_string(),
        Err(e) => json!({"error": e}).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pyre;

    /// The attempts of one request share its budget (issue #30); each request starts with a full one.
    #[test]
    fn request_budget_sums_the_attempts() {
        // quadratic: every start position of the run of digits is scanned to its end, about 500,000 steps per search
        let (rx, t) = (pyre::Regex::new(r"\d*x", 0).unwrap(), "1".repeat(1000).chars().collect::<Vec<char>>());
        let searches = |n: usize, steps: u64| guarded(steps, || {
            for _ in 0..n {
                assert!(rx.search(&t, 0, t.len()).is_none());
            }
            Ok(json!({"r": n}))
        });
        pyre::set_step_limit(1_000_000);
        let budget = host_request_steps(0);
        assert_eq!(budget, 3_000_000);
        assert_eq!(host_request_steps(1000), budget + 1000 * STEPS_PER_BYTE);
        assert!(searches(3, budget).is_ok());
        assert_eq!(searches(20, budget), Err(STEP_ERROR.to_string()));
        assert!(searches(3, budget).is_ok());
        // a longer request has more
        assert!(searches(20, host_request_steps(10_000)).is_ok());
        // a request inside a request has an account of its own and gives the outer one back
        assert_eq!(guarded(budget, || { searches(3, budget)?; searches(3, budget)?; searches(3, budget) }), Ok(json!({"r": 3})));
        // outside of a request the sum is not limited
        for _ in 0..20 {
            rx.search(&t, 0, t.len());
        }
        assert!(!pyre::take_exhausted());
        pyre::set_step_limit(0);
    }
}
