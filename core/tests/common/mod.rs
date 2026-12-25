//! Shared by the parity replays of the tab path: the JSON call, the recorded-file reader and the pack configuration.
//! Also the clock of the linear-time tests (`clock`).
#![allow(dead_code)]

pub mod clock;
pub mod only_adds;

use flate2::read::GzDecoder;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};

pub fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

pub fn records(name: &str) -> Vec<Value> {
    let path = format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
    let rd = BufReader::new(GzDecoder::new(std::fs::File::open(&path).unwrap_or_else(|e| panic!("{path}: {e}"))));
    rd.lines().map(|l| serde_json::from_str(&l.expect("line")).expect("record")).collect()
}

/// Pin the pack set a record was made with (`pack`: set key such as 'tr+en@tr', 'pack:tr' or a custom pack's key).
pub fn pin(key: &str, packs: &HashMap<String, Value>) -> Value {
    let lang = key.split('@').nth(1).unwrap_or("en");
    let mut q = json!({"op": "config", "lang": lang, "packs": "auto", "pinned": key, "missing": []});
    if let Some(p) = packs.get(key) {
        q["pack"] = p.clone();
    }
    call(q)
}

pub struct Run {
    pub show: usize,
    pub mismatches: usize,
}

impl Run {
    pub fn new() -> Run {
        Run { show: std::env::var("PARITY_SHOW").ok().and_then(|s| s.parse().ok()).unwrap_or(0), mismatches: 0 }
    }

    pub fn diff(&mut self, idx: usize, what: &str, exp: &Value, got: &Value) -> bool {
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
