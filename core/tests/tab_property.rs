//! Issue #36, a randomised check of consecutive tab rounds. Each chat is followed over several rounds, `last5` / `last_iso` of
//! a reply are handed to the next one, and between two rounds messages arrive (also late ones), are edited and are deleted.
//! Fixed seed (env PROPERTY_SEED=<n> for another walk), invented rows only. What must hold:
//! - no message is lost: after a round that is not refused, every message below the oldest known one has been returned (the one
//!   exception: all known messages are gone and the message arrived late, with an older time than the five, or is a photo without a
//!   day heading);
//! - no message comes twice, but an edited one may, and known ones when the oldest of the five and those above it are gone;
//! - a refused round has a `reason`, and it is refused only when the rows are out of order or without any date.

use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};

struct Rng(u64);

impl Rng {
    /// 0 .. n - 1
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) % n as u64) as usize
    }

    fn pick<T: Copy>(&mut self, a: &[T]) -> T {
        a[self.below(a.len())]
    }
}

/// One message in the order of the page. A deleted one keeps its place in the list: it marks where the boundary was.
#[derive(Clone, Copy)]
struct Msg {
    n: u32,
    /// minutes since 2026-12-10T00:00
    t: i64,
    photo: bool,
    version: u32,
    gone: bool,
}

/// Which rows know the day heading above them.
#[derive(Clone, Copy, PartialEq)]
enum Heading {
    All,
    None,
    /// the heading of the first day on the page is not seen
    NotFirst,
}

fn rows(chat: &[Msg], heading: Heading) -> Vec<Value> {
    let (mut day, mut first) = (0, None);
    chat.iter().filter(|m| !m.gone).map(|m| {
        let own = 10 + m.t / 1440;
        day = day.max(own);
        let first = *first.get_or_insert(day);
        let seen = heading == Heading::All || heading == Heading::NotFirst && day > first;
        let hm = format!("{:02}:{:02}", m.t % 1440 / 60, m.t % 60);
        let edit = if m.version > 0 { format!(" surum {}", m.version) } else { String::new() };
        json!({"id": format!("3EB0{:012}", m.n), "system": null, "out": false, "author": "Naime Xandor", "meta": hm, "quote": null,
               "stamp": if m.photo { Value::Null } else { json!(format!("[{hm}, {own}.12.2026] Naime Xandor: ")) },
               "text": format!("mesaj {}{edit}", m.n), "deleted": false, "forwarded": false,
               "media": if m.photo { json!([{"kind": "image", "key": null, "mime": null, "label": ""}]) } else { json!([]) },
               "divider": if seen { json!(format!("{day}.12.2026")) } else { Value::Null }})
    }).collect()
}

fn round(rows: &[Value], boundary: &Value) -> Value {
    let q = json!({"op": "tab_round", "rows": rows, "chat": "Naime Xandor", "today": "2026-12-21", "lang": "tr", "packs": null,
                   "gaps": 0, "opts": {}, "boundary": boundary});
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

/// The numbers of the returned messages (every row has a text, also a photo, so that it can be told apart).
fn returned(r: &Value) -> Vec<u32> {
    r["chat"]["msgs"].as_array().into_iter().flatten().map(|m| {
        let text = m["parts"].as_array().unwrap().iter().filter_map(|p| p[1].as_str()).find_map(|t| t.strip_prefix("mesaj "));
        text.and_then(|t| t.split(' ').next()).and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("no number in {m}"))
    }).collect()
}

/// "2026-12-DDTHH:MM" as a `Msg::t`: the time the boundary recorded (the day of a photo without a heading can be a wrong guess)
fn minutes(iso: &str) -> i64 {
    let n = |a: usize| iso[a..a + 2].parse::<i64>().unwrap();
    (n(8) - 10) * 1440 + n(11) * 60 + n(14)
}

fn show(chat: &[Msg]) -> String {
    chat.iter().map(|m| format!("{}@{:02}T{:02}:{:02}{}{}{}", m.n, 10 + m.t / 1440, m.t % 1440 / 60, m.t % 60, if m.photo { "p" } else { "" },
                                if m.version > 0 { "e" } else { "" }, if m.gone { "x" } else { "" })).collect::<Vec<_>>().join(" ")
}

#[test]
fn no_message_is_lost_or_repeated_over_consecutive_rounds() {
    let mut rng = Rng(std::env::var("PROPERTY_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(0x36_2026_1222));
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut bad: BTreeMap<&str, (usize, String)> = BTreeMap::new();
    for _ in 0..1200 {
        let heading = rng.pick(&[Heading::All, Heading::All, Heading::None, Heading::NotFirst]);
        let photos = rng.pick(&[0, 25, 60]);
        let very_late = rng.below(25) == 0;
        let steps: &[i64] = rng.pick(&[&[0, 0, 1][..], &[0, 1, 2, 5], &[1, 5, 20, 90]]);
        let mut newest = 1440 * 3 + rng.pick(&[600, 1410, 1430]) + rng.below(20) as i64;
        let (mut chat, mut next): (Vec<Msg>, u32) = (Vec::new(), 0);
        let mut boundary = json!({"last5": [], "last_iso": "2026-12-01T00:00"});
        // number of a message -> version in which it was returned (or was there before the first round)
        let mut had: HashMap<u32, u32> = HashMap::new();
        // the last fifteen messages of the last accepted round (the five and the ten above them), the oldest first
        let mut known: Vec<u32> = Vec::new();
        for turn in 0..5 {
            let mut new = |t: i64, rng: &mut Rng| {
                next += 1;
                Msg { n: next, t, photo: rng.below(100) < photos, version: 0, gone: false }
            };
            for _ in 0..if turn == 0 { 1 + rng.below(12) } else { rng.below(4) } {
                newest += rng.pick(steps);
                let m = new(newest, &mut rng);
                chat.push(m);
            }
            // changes to messages that were returned before
            if turn > 0 {
                let many = rng.below(12) == 0;
                for _ in 0..if many { 6 } else { rng.below(3) } {
                    let i = chat.len() - 1 - rng.below(chat.len().min(8));
                    if many || rng.below(2) == 0 { chat[i].gone = true; } else if !chat[i].photo { chat[i].version += 1; }
                }
            }
            for _ in 0..rng.below(3) {
                let mut m = new(newest - rng.below(if very_late { 150 } else { 50 }) as i64, &mut rng);
                if rng.below(2) == 0 {
                    chat.push(m);                       // shown where it arrived
                } else {                                // shown at its time; above the known ones nothing is seen
                    let place = |n: &u32| chat.iter().position(|x| x.n == *n && !x.gone);
                    let top = known.iter().find_map(place).or(chat.iter().position(|x| known.first() == Some(&x.n))).map_or(0, |i| i + 1);
                    let at = chat.iter().rposition(|x| x.t <= m.t).map_or(0, |i| i + 1).max(top);
                    if at > 0 { m.t = m.t.max(chat[at - 1].t); }
                    chat.insert(at, m);
                }
            }
            // how far the page was scrolled up: at least to the five and to the oldest known one that is still there
            let five = known.len().saturating_sub(5);
            let top = known.get(five).and_then(|n| chat.iter().position(|x| x.n == *n)).unwrap_or(if turn == 0 { chat.len() / 2 } else { 0 });
            let top = chat.iter().position(|x| !x.gone && known.contains(&x.n)).map_or(top, |i| i.min(top));
            let from = rng.below(top + 1);
            let page = rows(&chat[from..], heading);
            let r = round(&page, &boundary);
            let state = r["state"].as_str().unwrap_or("error").to_string();
            let reason = r["reason"].as_str().unwrap_or("").to_string();
            *seen.entry(format!("{state} {}{reason}", r["boundary_kind"].as_str().unwrap_or(""))).or_default() += 1;
            let mut note = |what: &'static str, n: &[u32]| {
                bad.entry(what).or_insert_with(|| (0, format!("{n:?} boundary {boundary} chat {}", show(&chat[from..])))).0 += 1;
            };
            if state != "new" && state != "none" {
                let dated = page.iter().any(|x| !x["stamp"].is_null() || !x["divider"].is_null());
                match reason.as_str() {
                    "" => note("refused without a reason", &[]),
                    "order" if very_late => {}
                    "undated" if !dated => {}
                    _ => note("refused without need", &[]),
                }
                if turn == 0 { break; }
                continue;
            }
            let got = returned(&r);
            let live: Vec<&Msg> = chat[from..].iter().filter(|m| !m.gone).collect();
            let mut lost: Vec<&Msg> = live.iter().filter(|m| !had.contains_key(&m.n) && !got.contains(&m.n)).copied().collect();
            // all known messages are gone: the reply says `boundary_kind` "time" although it was given a last5, and one that
            // arrived late with a time before the oldest of the five, or a photo without a day heading, cannot be told from an
            // old one
            let oldest = boundary["last5"].as_array().unwrap().iter().map(|x| minutes(x["iso"].as_str().unwrap())).min();
            let all_gone = !known.is_empty() && known.iter().all(|n| chat.iter().any(|m| m.n == *n && m.gone));
            if all_gone && r["boundary_kind"] == "time" {
                let (rest, late): (Vec<&Msg>, Vec<&Msg>) = lost.into_iter().partition(|m| {
                    oldest.map_or(true, |t| m.t >= t) && !(m.photo && heading != Heading::All)
                });
                if !late.is_empty() { *seen.entry("late, all known gone".into()).or_default() += 1; }
                for m in late { had.insert(m.n, m.version); }       // counted once, not in every later round
                lost = rest;
            }
            let lost: Vec<u32> = lost.iter().map(|m| m.n).collect();
            let version: HashMap<u32, u32> = live.iter().map(|m| (m.n, m.version)).collect();
            let mut twice: Vec<u32> = got.iter().filter(|n| had.get(n).map_or(false, |v| *v == version[n])).copied().collect();
            twice.extend(got.iter().enumerate().filter(|(i, n)| got[..*i].contains(n)).map(|(_, n)| *n));
            // with those above the five and the oldest of the five gone nothing tells what stood above: rather twice than never
            let blind = !known.is_empty() && known[..=five].iter().all(|n| chat.iter().any(|m| m.n == *n && m.gone));
            if !lost.is_empty() { note("lost", &lost); }
            if !twice.is_empty() {
                if blind { *seen.entry("repeat, oldest known gone".into()).or_default() += 1; } else { note("twice", &twice); }
            }
            for n in &got { had.insert(*n, version[n]); }
            for m in &chat[..from] { had.entry(m.n).or_insert(m.version); }     // not on the page: not this round's messages
            if state == "new" { boundary = json!({"last5": r["last5"], "last_iso": r["last_iso"]}); }
            if state == "new" || turn == 0 { known = live[live.len().saturating_sub(15)..].iter().map(|m| m.n).collect(); }
        }
    }
    println!("tab property: {seen:?}");
    println!("tab property violations: {:?}", bad.iter().map(|(k, v)| (*k, v.0)).collect::<Vec<_>>());
    for (k, (_, example)) in &bad {
        println!("  {k}, first case: {example}");
    }
    assert!(bad.is_empty(), "{} kinds of violation", bad.len());
    // the walk cannot pass empty: every kind of round was there
    for k in ["new hash", "none hash", "new time", "mismatch hashorder", "mismatch timeundated"] {
        assert!(seen.get(k).copied().unwrap_or(0) >= 3, "too few {k:?} rounds: {seen:?}");
    }
}
