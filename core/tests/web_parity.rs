//! Parity replay of the rows -> messages code (issue #26): every call recorded from wa_web.py by
//! the former core/tools/record_web.py (frozen data, see NOTES-port.md) must give the identical result in core/src/web.rs.
//! Env: PARITY_SHOW=<n> prints the first n differing records; PARITY_F=<function> filters.

mod common;
use common::{call, pin, records, Run};
use serde_json::{json, Value};
use std::collections::HashMap;

#[test]
fn web_parity() {
    let only_f = std::env::var("PARITY_F").ok();
    let mut run = Run::new();
    let mut packs: HashMap<String, Value> = HashMap::new();
    let mut n = 0usize;
    for (idx, r) in records("web.jsonl.gz").iter().enumerate() {
        match r["t"].as_str().unwrap_or("") {
            "pack" => {
                packs.insert(r["key"].as_str().unwrap().to_string(), r["pack"].clone());
                continue;
            }
            "web" => {}
            _ => continue,
        }
        if only_f.as_deref().map_or(false, |x| r["f"].as_str() != Some(x)) {
            continue;
        }
        n += 1;
        let c = pin(r["pack"].as_str().unwrap_or(""), &packs);
        if !c["error"].is_null() {
            run.diff(idx, "config", &json!("ok"), &c);
            continue;
        }
        let got = call(json!({"op": "web", "f": r["f"], "a": r["a"], "labels": r["labels"]}));
        let what = format!("{} pack={} a={}", r["f"], r["pack"], r["a"]);
        if !got["error"].is_null() {
            run.diff(idx, &what, &r["r"], &got);
        } else {
            run.diff(idx, &what, &r["r"], &got["r"]);
        }
    }
    println!("web parity: records={n} mismatches={}", run.mismatches);
    println!("pyre max steps: {} (limit {}), max steps of a request: {}", wa2md_core::pyre::max_steps_seen(),
             wa2md_core::pyre::step_limit(), wa2md_core::pyre::max_request_steps_seen());
    if only_f.is_none() {
        assert!(n >= 3807, "web parity: only {n} records read");   // the recorded file has 3807 calls
    }
    assert!(n > 0, "no records");
    assert_eq!(run.mismatches, 0, "web parity mismatches");
}
