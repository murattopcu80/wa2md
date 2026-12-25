//! Parity replay of the tab round (issue #26): `tab_round` against the Python reference of the reader round
//! (core/tools/reader_ref.py on today's wa_web.py / wa2md.py; recorded by core/tools/record_tab.py), in recording order
//! from a fresh engine (the pack state of a round is the starting state of the next, as in the Python process).
//! The recorded `leak` is the reader's count over the Markdown FILE; `tab_round` counts over the payload (`leak_text`):
//! the generic comparison below holds the two equal for every record. Then the Markdown that wa2md_masked.py (the one
//! writer) writes from each returned masked chat must equal the Markdown the recorded path wrote. Env: PARITY_SHOW=<n> prints the first n differences; PYTHON=<interpreter> (default python3).

mod common;
use common::{call, records, Run};
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

/// the output must not carry anything of the raw rows next to the masked chat
fn only_known_fields(got: &Value) -> bool {
    const TOP: &[&str] = &["state", "n_new", "first_iso", "last_iso", "boundary_kind", "last5", "leak", "review_count", "stats", "chat",
                           "collected", "n_real", "pack"];
    const MSG: &[&str] = &["dt", "s", "own", "mk", "k", "parts"];
    got.as_object().map_or(false, |o| o.keys().all(|k| TOP.contains(&k.as_str())))
        && got["chat"]["msgs"].as_array().map_or(true, |a| {
            a.iter().all(|m| m.as_object().map_or(false, |o| o.keys().all(|k| MSG.contains(&k.as_str()))))
        })
}

/// The reply without what the core adds to it on purpose since issue #36, after a check of its form: the row hashes `rid` (and
/// `above` of the first entry) in `last5`.
fn without_additions(mut got: Value) -> Value {
    let hex = |v: &Value| v.as_str().map_or(false, |s| s.len() == 16 && s.bytes().all(|c| c.is_ascii_hexdigit()));
    let all = got["collected"].as_u64().unwrap_or(0) as usize;
    for (i, x) in got["last5"].as_array_mut().into_iter().flatten().enumerate() {
        let o = x.as_object_mut().expect("last5 entry");
        assert!(o.remove("rid").map_or(false, |v| hex(&v)), "rid of entry {i}");
        let above = o.remove("above").map(|v| v.as_array().expect("above").clone());
        assert_eq!(above.as_ref().map(|a| a.len()), if i == 0 && all > 5 { Some((all - 5).min(10)) } else { None }, "above of entry {i}");
        assert!(above.iter().flatten().all(hex), "above of entry {i}");
    }
    got
}

/// Issue #62 (deliberate difference from the recorded reader): the full round of a recorded chat without a hit may
/// differ from the check alone in ONE way. In a message that holds a label in brackets, digits are replaced by the
/// number label of the clearing step (the digits beside a label that stands for digits: `tab::digit_labels`); every
/// other character of every text and every other field is as the check alone gives it, and no message is left out.
fn only_digits_beside_a_label(check: &Value, full: &Value) -> bool {
    const NUMBER: [&str; 2] = ["[no]", "[number]"];
    if !(full["state"] == "new" && full["leak"] == 0 && full["cleared"].as_u64() > Some(0) && full["hidden"] == 0) {
        return false;
    }
    let bare = |t: &str| NUMBER.iter().fold(t.to_string(), |t, l| t.replace(l, "")).chars().filter(|c| !c.is_ascii_digit()).collect::<String>();
    let (mut a, mut b) = (check.clone(), full.clone());
    if let Some(o) = b.as_object_mut() {
        o.remove("cleared");
        o.remove("hidden");
    }
    let (was, now) = (a["chat"]["msgs"].as_array_mut(), b["chat"]["msgs"].as_array_mut());
    for (m, n) in was.into_iter().flatten().zip(now.into_iter().flatten()) {
        if m == n {
            continue;
        }
        // only a message with a label can change, and only by its digits
        if !m["parts"].as_array().into_iter().flatten().any(|p| p[1].as_str().map_or(false, |t| t.contains('[') && t.contains(']'))) {
            return false;
        }
        for (p, q) in m["parts"].as_array_mut().into_iter().flatten().zip(n["parts"].as_array_mut().into_iter().flatten()) {
            if let (Some(x), Some(y)) = (p[1].as_str().map(|t| t.to_string()), q[1].as_str().map(|t| t.to_string())) {
                if x != y && NUMBER.iter().any(|l| y.contains(l)) && bare(&x) == bare(&y) {
                    q[1] = p[1].clone();
                }
            }
        }
    }
    a == b
}

#[test]
fn tab_parity() {
    // the recorded Markdown is older than the suffix rewrite (issue #38), which tests/suffix.rs and tab_options.rs cover
    wa2md_core::suffix::off_for_test(true);
    let mut run = Run::new();
    let recs = records("tab.jsonl.gz");
    let (mut n, mut states) = (0usize, std::collections::BTreeMap::new());
    let mut beside = 0usize;      // full rounds that differ from the check alone only by digits cleared beside a label
    let mut left_out: Vec<String> = Vec::new();   // recorded rounds that go out only with the step of issue #35 (the follow-up)
    let mut rendered: Vec<(usize, String, Value)> = Vec::new();   // record, expected Markdown, {lang, chat}
    for (idx, r) in recs.iter().enumerate() {
        if r["t"] != "tab" {
            continue;
        }
        n += 1;
        let raw = r["raw"] == true;
        let got = if raw {
            wa2md_core::tab::round_unmasked_for_test(&r["q"]).unwrap_or_else(|e| json!({"error": e}))
        } else {
            // the recorded reader refuses a chat with a hit; since issue #35 the core masks the hit first. The recorded
            // behaviour is that of the check alone; the full round differs from it only where the check counted something.
            let check = wa2md_core::tab::round_uncleared_for_test(&r["q"]).unwrap_or_else(|e| json!({"error": e}));
            let full = call(r["q"].clone());
            if check["state"] == "leak" {
                // nothing masked: only allowed when the hit was a word of the title in the output's own fixed strings
                let shown = full["chat"]["msgs"].as_array().into_iter().flatten().flat_map(|m| {
                    m["parts"].as_array().into_iter().flatten().filter_map(|p| p[1].as_str()).chain(m["s"].as_str())
                }).collect::<Vec<_>>().join("\n").to_lowercase();
                let only_fixed = r["q"]["chat"].as_str().unwrap_or("").to_lowercase().split_whitespace().all(|w| !shown.contains(w));
                let fine = full["state"] == "leak" && full["chat"].is_null()
                    || full["state"] == "new" && full["leak"] == 0 && full["cleared"].as_u64().unwrap_or(0) + full["hidden"].as_u64().unwrap_or(0) > 0
                    || full["state"] == "new" && full["leak"] == 0 && only_fixed;
                run.diff(idx, "cleared or still refused", &json!(true), &json!(fine));
                *states.entry(format!("leak->{}", full["state"].as_str().unwrap_or("?"))).or_insert(0usize) += 1;
                // the follow-up of issue #35: a recorded round that the full round refused and that goes out now, with
                // more messages left out (tests/tab_leave_out.rs). Each one is named with what it loses.
                wa2md_core::tab::leave_out_off_for_test(true);
                let before = call(r["q"].clone());
                wa2md_core::tab::leave_out_off_for_test(false);
                if before != full {
                    let hidden = |x: &Value| x["hidden"].as_u64().unwrap_or(0);
                    run.diff(idx, "refused before the step of #35, sent with it", &json!(["leak", "new", 0]), &json!([before["state"], full["state"], full["leak"]]));
                    left_out.push(format!("{}: {} of {} messages left out by the step", r["name"].as_str().unwrap_or(""),
                                          hidden(&full).saturating_sub(hidden(&before)), full["n_real"]));
                }
            } else if check != full && only_digits_beside_a_label(&check, &full) {
                // issue #62: the one allowed difference of a round without a hit
                beside += 1;
            } else {
                run.diff(idx, "full round", &check, &full);
            }
            check
        };
        let name = r["name"].as_str().unwrap_or("");
        let exp = &r["r"];
        if !got["error"].is_null() {
            run.diff(idx, name, exp, &got);
            continue;
        }
        let got = without_additions(got);
        *states.entry(format!("{}{}", exp["state"].as_str().unwrap_or(""), if raw { "-raw" } else { "" })).or_insert(0usize) += 1;
        if exp["state"] == "mismatch" {
            // the reader took the day of the first new message as the start day and lost the ones of an earlier day; since
            // issue #36 the start day is the earliest one: the same round, with every message
            let msgs = got["chat"]["msgs"].as_array().map_or(0, |a| a.iter().filter(|m| !m["s"].is_null()).count());
            run.diff(idx, &format!("{name} complete"), &json!(["new", exp["n_new"], exp["n_new"], exp["n_new"], 0]),
                     &json!([got["state"], got["n_new"], got["n_real"], msgs, got["leak"]]));
            for k in ["boundary_kind", "collected", "first_iso", "last_iso", "last5"] {
                run.diff(idx, &format!("{name} {k}"), &exp[k], &got[k]);
            }
            run.diff(idx, &format!("{name} fields"), &json!(true), &json!(only_known_fields(&got)));
            continue;
        }
        for (k, v) in exp.as_object().unwrap() {
            run.diff(idx, &format!("{name} {k}"), v, &got[k]);
        }
        run.diff(idx, &format!("{name} fields"), &json!(true), &json!(only_known_fields(&got)));
        if exp["state"] != "new" {
            // nothing of the chat leaves the core without new messages or with a leak
            run.diff(idx, &format!("{name} chat absent"), &json!([null, null]), &json!([got["chat"], got["md"]]));
        }
        if exp["state"] != "new" {
            continue;
        }
        let real: Vec<Value> = got["chat"]["msgs"].as_array().unwrap().iter().filter(|m| !m["s"].is_null())
            .map(|m| json!({"dt": m["dt"], "own": m["own"], "s": m["s"], "mk": m["mk"]})).collect();
        run.diff(idx, &format!("{name} meta"), &r["meta"], &json!(real));
        rendered.push((idx, r["md"].as_str().unwrap_or("").to_string(), json!({"lang": r["q"]["lang"], "chat": got["chat"]})));
    }
    println!("tab parity: records={n} mismatches={} ({})", run.mismatches,
             states.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(", "));
    println!("tab parity: {beside} full rounds without a hit differ from the check alone only by digits cleared beside a label (#62)");
    println!("tab parity: {} recorded rounds go out only with messages left out by the follow-up of #35{}", left_out.len(),
             left_out.iter().map(|l| format!("\n  {l}")).collect::<String>());
    println!("pyre max steps: {} (limit {}), max steps of a request: {}", wa2md_core::pyre::max_steps_seen(),
             wa2md_core::pyre::step_limit(), wa2md_core::pyre::max_request_steps_seen());
    // the replay cannot pass empty: the recorded file has 115 rounds, of every state
    assert!(n >= 115, "tab parity: only {n} records read");
    for (state, least) in [("new", 67), ("none", 31), ("leak", 8), ("leak-raw", 7), ("mismatch", 1)] {
        assert!(states.get(state).copied().unwrap_or(0) >= least, "tab parity: too few {state:?} records: {states:?}");
    }
    assert_eq!(run.mismatches, 0, "tab parity mismatches");

    // render parity: wa2md_masked.py on the returned payloads
    let py = std::env::var("PYTHON").unwrap_or_else(|_| "python3".to_string());
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/../wa2md_masked.py");
    let mut child = Command::new(&py).arg(script).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()
        .unwrap_or_else(|e| panic!("render parity needs a Python interpreter ({py}): {e}"));
    let input: String = rendered.iter().map(|(_, _, q)| format!("{q}\n")).collect();
    let mut stdin = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()).expect("write to wa2md_masked.py"));
    let out = child.wait_with_output().expect("wa2md_masked.py");
    writer.join().unwrap();
    assert!(out.status.success(), "wa2md_masked.py failed");
    let lines: Vec<Value> = String::from_utf8(out.stdout).expect("utf-8").lines().map(|l| serde_json::from_str(l).expect("json")).collect();
    let mut run = Run::new();
    run.diff(0, "render count", &json!(rendered.len()), &json!(lines.len()));
    for ((idx, md, _), got) in rendered.iter().zip(&lines) {
        run.diff(*idx, "wa2md_masked.py", &json!(md), &got["md"]);
    }
    println!("render parity: records={} mismatches={}", rendered.len(), run.mismatches);
    assert!(rendered.len() >= 68, "render parity: only {} payloads rendered", rendered.len());
    assert!(rendered.iter().all(|(_, md, _)| md.len() > 20), "render parity: a record without recorded Markdown");
    assert_eq!(run.mismatches, 0, "render parity mismatches");
}
