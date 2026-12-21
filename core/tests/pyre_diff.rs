//! Differential tests: `pyre` and `uni` against data written by CPython 3.12
//! (written by `core/tools/pyre_cases.py`, removed with the Python engine: frozen data, see NOTES-port.md). Run with `cargo test --release`.

use serde_json::Value;
use std::time::Instant;
use wa2md_core::pyre::{Match, Regex};
use wa2md_core::uni;

fn load(name: &str) -> Value {
    let path = format!("{}/tests/data/{}", env!("CARGO_MANIFEST_DIR"), name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {}", path, e));
    serde_json::from_str(&text).expect("valid JSON")
}

fn fnv<I: IntoIterator<Item = i64>>(vals: I) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for v in vals {
        let mut v = v as u64;
        for _ in 0..8 {
            h ^= v & 0xFF;
            h = h.wrapping_mul(0x100000001b3);
            v >>= 8;
        }
    }
    format!("{:016x}", h)
}

fn flat(m: Option<&Match>, groups: usize) -> Value {
    match m {
        None => Value::Null,
        Some(m) => {
            let mut out = Vec::with_capacity(2 * (groups + 1));
            for g in 0..=groups {
                match m.span(g) {
                    Some((a, b)) => {
                        out.push(Value::from(a as i64));
                        out.push(Value::from(b as i64));
                    }
                    None => {
                        out.push(Value::from(-1));
                        out.push(Value::from(-1));
                    }
                }
            }
            Value::Array(out)
        }
    }
}

fn fi_value(ms: &[Match], groups: usize, expected: &Value) -> Value {
    let lists: Vec<Value> = ms.iter().map(|m| flat(Some(m), groups)).collect();
    if expected.is_object() {
        let vals = lists
            .iter()
            .flat_map(|l| l.as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect::<Vec<_>>());
        let mut o = serde_json::Map::new();
        o.insert("n".into(), Value::from(ms.len() as i64));
        o.insert("h".into(), Value::from(fnv(vals)));
        return Value::Object(o);
    }
    Value::Array(lists)
}

fn text_value(s: &[char], expected: &Value) -> Value {
    if expected.is_object() {
        let mut o = serde_json::Map::new();
        o.insert("len".into(), Value::from(s.len() as i64));
        o.insert("h".into(), Value::from(fnv(s.iter().map(|&c| c as i64))));
        return Value::Object(o);
    }
    Value::from(s.iter().collect::<String>())
}

fn split_value(parts: &[Option<Vec<char>>], expected: &Value) -> Value {
    if expected.is_object() {
        let mut vals = Vec::new();
        for p in parts {
            match p {
                None => vals.push(-2),
                Some(p) => {
                    vals.extend(p.iter().map(|&c| c as i64));
                    vals.push(-1);
                }
            }
        }
        let mut o = serde_json::Map::new();
        o.insert("n".into(), Value::from(parts.len() as i64));
        o.insert("h".into(), Value::from(fnv(vals)));
        return Value::Object(o);
    }
    Value::Array(
        parts
            .iter()
            .map(|p| match p {
                None => Value::Null,
                Some(p) => Value::from(p.iter().collect::<String>()),
            })
            .collect(),
    )
}

fn marker(t: &[char], m: &Match) -> Vec<char> {
    let mut out = vec!['<'];
    out.extend(t[m.start()..m.end()].iter().rev());
    out.push('|');
    out.extend(m.start().to_string().chars());
    out.push('>');
    out
}

fn short(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    if c.len() > 120 {
        format!("{}...({} chars)", c[..120].iter().collect::<String>(), c.len())
    } else {
        s.to_string()
    }
}

#[test]
fn pyre_diff() {
    let doc = load("pyre_cases.json");
    let subjects: Vec<Vec<char>> = doc["subjects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap().chars().collect())
        .collect();
    let patterns = doc["patterns"].as_array().unwrap();
    let started = Instant::now();
    let mut cases = 0usize;
    let mut checks = 0usize;
    let mut mismatches = 0usize;
    let mut shown = 0usize;
    let mut unsupported: Vec<String> = Vec::new();
    let mut engine_patterns = 0usize;
    let mut report = |what: &str, p: &str, s: &[char], got: &Value, want: &Value, mm: &mut usize| {
        *mm += 1;
        if shown < 40 || what == "compile" {
            shown += 1;
            eprintln!(
                "MISMATCH {}\n  pattern: {:?}\n  subject: {:?}\n  got:  {}\n  want: {}",
                what,
                short(p),
                short(&s.iter().collect::<String>()),
                short(&got.to_string()),
                short(&want.to_string())
            );
        }
    };
    for pat in patterns {
        let p = pat["p"].as_str().unwrap();
        let flags = pat["f"].as_u64().unwrap() as u32;
        let engine = pat["engine"].as_bool().unwrap_or(true);
        let rx = match Regex::new(p, flags) {
            Ok(r) => r,
            Err(e) if !engine && e.starts_with("unsupported") => {
                // compiled by test code or the stdlib, not by the masking engine
                unsupported.push(format!("{:?} ({}): {}", short(p), pat["origin"].as_str().unwrap_or("?"), e));
                continue;
            }
            Err(e) => {
                report("compile", p, &[], &Value::from(e), &Value::from("ok"), &mut mismatches);
                continue;
            }
        };
        if engine {
            engine_patterns += 1;
        }
        let groups = pat["groups"].as_u64().unwrap() as usize;
        checks += 1;
        if rx.groups() != groups {
            report("groups", p, &[], &Value::from(rx.groups()), &pat["groups"], &mut mismatches);
            continue;
        }
        for nv in pat["names"].as_array().unwrap() {
            checks += 1;
            let name = nv[0].as_str().unwrap();
            let idx = nv[1].as_u64().unwrap() as usize;
            if rx.group_index(name) != Some(idx) {
                report("group name", p, &[], &Value::from(name), &nv[1], &mut mismatches);
            }
        }
        for case in pat["cases"].as_array().unwrap() {
            let case = case.as_array().unwrap();
            let t = &subjects[case[0].as_u64().unwrap() as usize];
            let n = t.len();
            cases += 1;
            // finditer
            let ms = rx.find_iter(t, 0, n);
            let got = fi_value(&ms, groups, &case[1]);
            checks += 1;
            if got != case[1] {
                report("finditer", p, t, &got, &case[1], &mut mismatches);
            }
            // match / fullmatch
            let got = flat(rx.match_at(t, 0, n).as_ref(), groups);
            checks += 1;
            if got != case[2] {
                report("match", p, t, &got, &case[2], &mut mismatches);
            }
            let got = flat(rx.fullmatch(t, 0, n).as_ref(), groups);
            checks += 1;
            if got != case[3] {
                report("fullmatch", p, t, &got, &case[3], &mut mismatches);
            }
            // search and finditer with pos/endpos
            let se = case[4].as_array().unwrap();
            let pos = se[0].as_u64().unwrap() as usize;
            let endpos = se[1].as_u64().unwrap() as usize;
            let got = flat(rx.search(t, pos, endpos).as_ref(), groups);
            checks += 1;
            if got != se[2] {
                report(&format!("search pos={} endpos={}", pos, endpos), p, t, &got, &se[2], &mut mismatches);
            }
            let ms = rx.find_iter(t, pos, endpos);
            let got = fi_value(&ms, groups, &se[3]);
            checks += 1;
            if got != se[3] {
                report(&format!("finditer pos={} endpos={}", pos, endpos), p, t, &got, &se[3], &mut mismatches);
            }
            // sub with a marker function
            if !case[5].is_null() {
                let out = rx.sub(t, |m| marker(t, m));
                let got = text_value(&out, &case[5]);
                checks += 1;
                if got != case[5] {
                    report("sub", p, t, &got, &case[5], &mut mismatches);
                }
            }
            // split
            if case.len() > 6 {
                let parts = rx.split(t);
                let got = split_value(&parts, &case[6]);
                checks += 1;
                if got != case[6] {
                    report("split", p, t, &got, &case[6], &mut mismatches);
                }
            }
        }
    }
    let secs = started.elapsed().as_secs_f64();
    for u in &unsupported {
        println!("not supported (outside the engine): {}", u);
    }
    println!(
        "pyre diff: {} engine patterns; {} patterns from tests/stdlib use unsupported constructs",
        engine_patterns,
        unsupported.len()
    );
    println!(
        "pyre diff: {} cases, {} patterns, {} mismatches ({} checks, {:.2}s)",
        cases,
        patterns.len() - unsupported.len(),
        mismatches,
        checks,
        secs
    );
    println!("pyre max steps: {} (limit {})", wa2md_core::pyre::max_steps_seen(), wa2md_core::pyre::step_limit());
    // the comparison cannot pass empty: the frozen data has 34589 cases of 3456 supported patterns
    assert!(cases >= 34589 && patterns.len() - unsupported.len() >= 3456 && checks >= cases,
            "pyre diff: too few cases ({cases} cases, {} patterns, {checks} checks)", patterns.len() - unsupported.len());
    assert_eq!(mismatches, 0, "pyre differs from CPython re");
}

#[test]
fn uni_all_code_points() {
    let doc = load("uni_expected.json");
    let started = Instant::now();
    let mut mismatches = 0usize;
    let mut checks = 0usize;
    let mut points = 0usize;
    let bad = |what: &str, c: u32, got: String, want: String, mm: &mut usize| {
        if *mm < 40 {
            eprintln!("MISMATCH {} U+{:04X}: got {:?} want {:?}", what, c, got, want);
        }
        *mm += 1;
    };
    type Pred = fn(char) -> bool;
    let preds: [(&str, Pred); 8] = [
        ("isalpha", uni::is_alpha),
        ("isdecimal", uni::is_decimal),
        ("isdigit", uni::is_digit),
        ("isnumeric", uni::is_numeric),
        ("isalnum", uni::is_alnum),
        ("isspace", uni::is_space),
        ("isupper", uni::is_upper),
        ("islower", uni::is_lower),
    ];
    let maps = |key: &str| -> std::collections::HashMap<u32, String> {
        doc[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| (r[0].as_u64().unwrap() as u32, r[1].as_str().unwrap().to_string()))
            .collect()
    };
    let lower = maps("lower");
    let upper = maps("upper");
    let fold = maps("casefold");
    let sre_lower: std::collections::HashMap<u32, u32> = doc["sre_lower"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r[0].as_u64().unwrap() as u32, r[1].as_u64().unwrap() as u32))
        .collect();
    let runs: Vec<Vec<u32>> = preds
        .iter()
        .map(|(k, _)| {
            doc["predicates"][*k]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap() as u32)
                .collect()
        })
        .collect();
    let mut idx = vec![0usize; preds.len()];
    for cp in 0u32..0x110000 {
        for (k, run) in runs.iter().enumerate() {
            while idx[k] < run.len() && run[idx[k]] <= cp {
                idx[k] += 1;
            }
        }
        let c = match char::from_u32(cp) {
            Some(c) => c,
            None => continue,
        };
        points += 1;
        for (k, (name, f)) in preds.iter().enumerate() {
            let want = idx[k] % 2 == 1;
            checks += 1;
            if f(c) != want {
                bad(name, cp, f(c).to_string(), want.to_string(), &mut mismatches);
            }
        }
        let one = [c];
        for (name, table, f) in [
            ("lower", &lower, uni::py_lower as fn(&[char]) -> Vec<char>),
            ("upper", &upper, uni::py_upper),
            ("casefold", &fold, uni::py_casefold),
        ] {
            let got: String = f(&one).into_iter().collect();
            let want = table.get(&cp).cloned().unwrap_or_else(|| c.to_string());
            checks += 1;
            if got != want {
                bad(name, cp, got, want, &mut mismatches);
            }
        }
        let want = *sre_lower.get(&cp).unwrap_or(&cp);
        checks += 1;
        if uni::sre_lower(cp) != want {
            bad("sre_lower", cp, uni::sre_lower(cp).to_string(), want.to_string(), &mut mismatches);
        }
    }
    for row in doc["context"].as_array().unwrap() {
        let s: Vec<char> = row[0].as_str().unwrap().chars().collect();
        for (k, f) in [uni::py_lower as fn(&[char]) -> Vec<char>, uni::py_upper, uni::py_casefold]
            .into_iter()
            .enumerate()
        {
            let got: String = f(&s).into_iter().collect();
            let want = row[k + 1].as_str().unwrap();
            checks += 1;
            if got != want {
                bad("context", s[0] as u32, got, want.to_string(), &mut mismatches);
            }
        }
    }
    println!(
        "uni diff: {} code points, {} checks, {} mismatches ({:.2}s)",
        points,
        checks,
        mismatches,
        started.elapsed().as_secs_f64()
    );
    // every code point outside the surrogates, and the recorded number of checks
    assert!(points >= 1_112_064 && checks >= 13_344_819, "uni diff: too few checks ({points} code points, {checks} checks)");
    assert_eq!(mismatches, 0, "uni differs from CPython str");
}
