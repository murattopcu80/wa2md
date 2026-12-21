//! Native line filter over the core's JSON API: one request per input line, one reply per output line; the time of
//! every call goes to stderr as `us=<microseconds>`. Used by tests/wasm_smoke.py to compare the wasm build with the
//! native one: `cargo run --release --example call < requests.jsonl`.

use std::io::{BufRead, Write};

fn main() {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line.expect("utf-8 line");
        if line.trim().is_empty() {
            continue;
        }
        let t0 = std::time::Instant::now();
        let reply = wa2md_core::api::call(&line);
        eprintln!("us={}", t0.elapsed().as_micros());
        writeln!(out, "{reply}").expect("stdout");
    }
}
