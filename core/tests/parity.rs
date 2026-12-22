//! Parity replay (issue #26): every Anonymizer construction and call the Python test suite makes, plus unit oracles
//! of pure engine functions, recorded from the former Python engine (frozen, see NOTES-port.md), must give byte-identical results here.
//! Env: PARITY_SHOW=<n> prints the first n differing records; PARITY_T=unit|anon and PARITY_F=<function> filter;
//! SOURCES_OUT=<file> writes the pattern sources of every pack set (drift check against wa2md.py).

use flate2::read::GzDecoder;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use wa2md_core::plain;

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

/// Word lists that a language pack got after the corpus was recorded: a recorded custom pack has them empty (the rule
/// is off, as it was at the recording).
const FIELDS_ADDED_SINCE: [&str; 5] = ["unit_names", "unit_subjects", "unit_after", "unit_before", "firm_category"];

struct Run {
    show: usize,
    mismatches: usize,
}

impl Run {
    fn diff(&mut self, idx: usize, what: &str, exp: &Value, got: &Value) -> bool {
        if exp == got {
            return false;
        }
        self.mismatches += 1;
        if self.show > 0 {
            self.show -= 1;
            println!("DIFF rec={idx} {what}\n  expected: {exp}\n  got:      {got}");
        }
        true
    }
}

fn configure(cfg: &Value, packs: &HashMap<String, Value>) -> Value {
    let mut q = json!({"op": "config", "lang": cfg["lang"], "packs": cfg["packs"], "pinned": cfg["pinned"],
                       "missing": cfg["missing"]});
    if let Some(p) = cfg["pinned"].as_str().and_then(|k| packs.get(k)) {
        q["pack"] = p.clone();
    }
    call(q)
}

#[test]
fn parity() {
    replay(false);
}

/// Issue #38: with the suffixes after labels fitted to the labels, the replay of the whole corpus differs from the record
/// in such suffixes only: every other byte of every masked text, and the stats and review words, are as recorded.
#[test]
fn the_suffix_rewrite_changes_suffixes_only() {
    let changed = replay(true);
    let wrong: Vec<&(String, String)> = changed.iter().filter(|(was, now)| !only_suffixes(was, now)).take(20).collect();
    println!("suffix rewrite: {} recorded texts differ", changed.len());
    assert!(changed.len() > 100, "the corpus has Turkish suffixes after labels: {}", changed.len());
    assert!(wrong.is_empty(), "more than a suffix differs: {wrong:#?}");
}

/// The two texts are equal except for runs of letters right after a label (and its apostrophe)
fn only_suffixes(was: &str, now: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (was.chars().collect(), now.chars().collect());
    let apostrophe = |c: char| "'\u{2019}\u{2bc}\u{2018}\u{b4}\u{2032}".contains(c);
    let unseen = |c: char| matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}') || plain::is_mark(c);
    let part = |c: char| c.is_alphabetic() && !apostrophe(c) || unseen(c);
    let label_before = |end: usize| {
        let mut e = end;
        while e > 0 && (apostrophe(a[e - 1]) || " *_~\"\u{201d}\u{bb})`".contains(a[e - 1]) || unseen(a[e - 1])) {
            e -= 1;
        }
        let head: String = a[e.saturating_sub(24)..e].iter().collect();
        let person = head.trim_end_matches('?').trim_end_matches(|c: char| c.is_ascii_digit());
        // `Pers` and `<ph>`: the labels of a custom pack of the corpus
        head.ends_with(']') || head.ends_with("<ph>")
            || (person.len() < head.len() && ["Kişi ", "Kişi-", "Person ", "Person-", "Pers ", "Pers-", "Sohbet-", "Chat-"]
                .iter().any(|w| person.ends_with(w)))
    };
    let (mut i, mut j) = (0, 0);
    loop {
        while i < a.len() && j < b.len() && a[i] == b[j] {
            i += 1;
            j += 1;
        }
        if i == a.len() && j == b.len() {
            return true;
        }
        // back to the start of the letters in which they differ
        while i > 0 && j > 0 && part(a[i - 1]) && a[i - 1] == b[j - 1] {
            i -= 1;
            j -= 1;
        }
        let run = |c: &[char], from: usize| from + c[from..].iter().take_while(|x| part(**x)).count();
        let (x, y) = (run(&a, i), run(&b, j));
        if a[i..x] == b[j..y] || x == i || y == j || x - i > 40 || y - j > 40 || !label_before(i) {
            return false;
        }
        (i, j) = (x, y);
    }
}

/// Replay the corpus. `fit`: with the suffix rewrite (issue #38), which the recorded engine did not have; the texts that
/// then differ from the record are returned as (recorded, now) instead of counted as mismatches.
fn replay(fit: bool) -> Vec<(String, String)> {
    wa2md_core::suffix::off_for_test(!fit);
    let mut changed = Vec::new();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/corpus.jsonl.gz");
    let rd = BufReader::new(GzDecoder::new(std::fs::File::open(path).expect("corpus")));
    let only_t = std::env::var("PARITY_T").ok();
    let only_f = std::env::var("PARITY_F").ok();
    let mut run = Run { show: std::env::var("PARITY_SHOW").ok().and_then(|s| s.parse().ok()).unwrap_or(0), mismatches: 0 };
    let mut packs: HashMap<String, Value> = HashMap::new();
    let (mut anon, mut calls, mut unit, mut skipped, mut hidden) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let mut last = json!({"lang": "en", "packs": "auto", "missing": []});
    let t0 = std::time::Instant::now();
    for (idx, line) in rd.lines().enumerate() {
        let line = line.expect("line");
        // a record with characters that hide a word (issue #37) replays the pass the corpus recorded; the plain forms
        // only add masks to it (tests/hidden.rs). Every other record runs with them.
        let hides = !line.is_ascii() && plain::FORMS.iter().any(|f| plain::plain_str(&line, *f).is_some());
        wa2md_core::engine::anonymizer::plain_forms_off_for_test(hides);
        hidden += hides as usize;
        let r: Value = serde_json::from_str(&line).expect("record");
        let t = r["t"].as_str().unwrap_or("");
        if t == "pack" {
            let mut pack = r["pack"].clone();
            for f in FIELDS_ADDED_SINCE {
                assert!(pack[f].is_null(), "recorded pack with a field added later: {f}");
                pack[f] = json!([]);
            }
            packs.insert(r["key"].as_str().unwrap().to_string(), pack);
            continue;
        }
        if only_t.as_deref().map_or(false, |x| x != t) {
            continue;
        }
        if t == "unit" {
            if only_f.as_deref().map_or(false, |x| r["f"].as_str() != Some(x)) {
                continue;
            }
            unit += 1;
            let key = r["pack"].as_str().unwrap_or("");
            let lang = key.split('@').nth(1).map(|s| json!(s)).unwrap_or(last["lang"].clone());
            let c = configure(&json!({"lang": lang, "packs": last["packs"], "pinned": key, "missing": last["missing"]}), &packs);
            if !c["error"].is_null() {
                run.diff(idx, "unit config", &json!("ok"), &c);
                continue;
            }
            let got = call(json!({"op": "unit", "f": r["f"], "a": r["a"]}));
            let what = format!("unit {} a={}", r["f"], r["a"]);
            if !got["error"].is_null() {
                run.diff(idx, &what, &r["r"], &got);
            } else {
                run.diff(idx, &what, &r["r"], &got["r"]);
            }
            continue;
        }
        if t != "anon" {
            continue;
        }
        if r["cfg"]["phonenumbers"].as_bool() == Some(true) {
            skipped += 1;
            continue;
        }
        anon += 1;
        last = r["cfg"].clone();
        let c = configure(&r["cfg"], &packs);
        if !c["error"].is_null() {
            run.diff(idx, "anon config", &json!("ok"), &c);
            continue;
        }
        let a = call(json!({"op": "anon_new", "chat": r["chat"], "msgs": r["msgs"], "chat_no": r["chat_no"], "code": r["code"],
                            "extra": r["extra"], "group": r["group"]}));
        if !r["exc"].is_null() {
            run.diff(idx, "anon_new exc", &json!(true), &json!(!a["error"].is_null()));
            continue;
        }
        if !a["error"].is_null() {
            run.diff(idx, "anon_new", &r["init"], &a);
            continue;
        }
        let id = a["id"].clone();
        for f in ["code", "group", "pack", "dom", "title_in_text", "labels"] {
            run.diff(idx, &format!("init.{f} chat={}", r["chat"]), &r["init"][f], &a[f]);
        }
        for (ci, c) in r["calls"].as_array().map(|x| x.as_slice()).unwrap_or(&[]).iter().enumerate() {
            calls += 1;
            let f = c["f"].as_str().unwrap_or("");
            let got = match f {
                "text" => call(json!({"op": "anon_text", "id": id, "s": c["s"], "m": c["m"], "mx": c["mx"], "title": c["title"],
                                      "cred": c["cred"], "count": c["count"]})),
                "sender" => call(json!({"op": "anon_sender", "id": id, "s": c["s"]})),
                _ => call(json!({"op": "anon_media_name", "id": id, "s": c["s"]})),
            };
            let what = format!("call#{ci} {f} s={} m={} title={} cred={} count={} cfg={}", c["s"], c["m"], c["title"], c["cred"],
                               c["count"], r["cfg"]);
            if !got["error"].is_null() {
                run.diff(idx, &what, &c["r"], &got);
            } else if let (true, "text", Some(was), Some(now)) = (fit, f, c["r"].as_str(), got["r"].as_str()) {
                if was != now {
                    changed.push((was.to_string(), now.to_string()));
                }
            } else {
                run.diff(idx, &what, &c["r"], &got["r"]);
            }
        }
        let s = call(json!({"op": "anon_state", "id": id}));
        run.diff(idx, "stats", &r["stats"], &s["stats"]);
        run.diff(idx, "review", &r["review"], &s["review"]);
        call(json!({"op": "anon_free", "id": id}));
    }
    if let Ok(out) = std::env::var("SOURCES_OUT") {
        let mut all = serde_json::Map::new();
        for key in ["tr@tr", "tr@en", "en@en", "en@tr", "tr+en@tr", "tr+en@en"] {
            call(json!({"op": "config", "lang": "en", "packs": "auto", "pinned": key, "missing": []}));
            all.insert(key.to_string(), call(json!({"op": "unit", "f": "_sources", "a": []}))["r"].clone());
        }
        std::fs::write(out, Value::Object(all).to_string()).expect("write sources");
    }
    println!("parity: anon={anon} calls={calls} unit={unit} skipped={skipped} hidden={hidden} mismatches={} ({:.1}s)", run.mismatches,
             t0.elapsed().as_secs_f64());
    println!("pyre max steps: {} (limit {}), max steps of a request: {}", wa2md_core::pyre::max_steps_seen(),
             wa2md_core::pyre::step_limit(), wa2md_core::pyre::max_request_steps_seen());
    // the replay cannot pass empty: the frozen corpus has 1573 anonymizers, 45186 calls and 32541 unit oracles, and no
    // record may be skipped
    assert_eq!(skipped, 0, "parity: {skipped} records skipped");
    if only_t.is_none() && only_f.is_none() {
        assert!(anon >= 1573 && calls >= 45186 && unit >= 32541, "parity: too few records (anon={anon} calls={calls} unit={unit})");
    }
    assert_eq!(run.mismatches, 0, "parity mismatches");
    changed
}
