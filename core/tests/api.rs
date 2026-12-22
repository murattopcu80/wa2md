//! Self-test of the JSON API (`mask_chat`, C ABI round trip). Parity with Python is tests/parity.rs.

use serde_json::{json, Value};

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

#[test]
fn mask_chat_makes_the_calls_of_render() {
    let cfg = json!({"op": "config", "lang": "tr", "packs": ["tr"], "pinned": null, "missing": []});
    assert!(call(cfg.clone())["error"].is_null());
    let msgs = json!([
        {"s": null, "l": ["Naime Xandor grubu oluşturdu"]},
        {"s": "Naime Xandor", "l": ["Merhaba, numaram 0500 000 00 00", "IMG-20261114-WA0001.jpg (dosya ekli)"]},
        {"s": "Orhan Plimm", "p": [["quote", "Naime yazdı"], ["text", "Tamam Naime"], ["omitted", null]]},
    ]);
    let chat = json!({"chat": "Deneme Grubu", "msgs": msgs, "chat_no": 3, "code": null, "extra": null, "group": true});
    let mut q = chat.clone();
    q["op"] = json!("mask_chat");
    q["no_media"] = json!(true);
    let r = call(q);
    assert!(r["error"].is_null(), "{r}");
    assert_eq!(r["code"], "Sohbet-3");
    assert_eq!(r["people"], json!(["Kişi 1", "Kişi 2"]));
    assert_eq!(r["msgs"][0], json!({"s": null, "parts": [["text", "Kişi 1 grubu oluşturdu"]]}));
    assert_eq!(r["msgs"][1], json!({"s": "Kişi 1", "parts": [["text", "Merhaba, numaram [telefon]"],
                                                             ["file", "IMG-20261114-WA0001.jpg"]], "fk": ["image"]}));
    assert_eq!(r["msgs"][2], json!({"s": "Kişi 2", "parts": [["quote", "Kişi 1 yazdı"], ["text", "Tamam Kişi 1"],
                                                             ["omitted", null]]}));
    assert_eq!(r["stats"]["phone"], 1);
    // the same calls one by one give the same results and the same final state
    call(cfg);
    let mut q = chat.clone();
    q["op"] = json!("anon_new");
    let a = call(q);
    let id = a["id"].clone();
    let t = |s: &str, m: Value, title: bool| {
        call(json!({"op": "anon_text", "id": id, "s": s, "m": m, "title": title, "cred": true, "count": true}))["r"].clone()
    };
    assert_eq!(t("Naime Xandor grubu oluşturdu", json!(0), true), r["msgs"][0]["parts"][0][1]);
    assert_eq!(t("Merhaba, numaram 0500 000 00 00", json!(1), false), r["msgs"][1]["parts"][0][1]);
    assert_eq!(call(json!({"op": "anon_media_name", "id": id, "s": "IMG-20261114-WA0001.jpg"}))["r"], "IMG-20261114-WA0001.jpg");
    assert_eq!(t("Naime yazdı", Value::Null, false), r["msgs"][2]["parts"][0][1]);
    assert_eq!(t("Tamam Naime", json!(2), false), r["msgs"][2]["parts"][1][1]);
    assert_eq!(call(json!({"op": "anon_state", "id": id}))["stats"], r["stats"]);
    // mask_chat on that handle (what the Python host's render() does): same parts, the handle stays and keeps counting
    let mut q = chat.clone();
    q["op"] = json!("mask_chat");
    q["id"] = id.clone();
    q["no_media"] = json!(true);
    let again = call(q);
    assert_eq!(again["msgs"], r["msgs"]);
    assert_eq!(call(json!({"op": "anon_state", "id": id}))["stats"]["phone"], 2);
    assert_eq!(call(json!({"op": "anon_free", "id": id}))["r"], true);
}

/// File parts: the host says which file of the export a part names (`f`); the kind comes back in `fk`.
#[test]
fn mask_chat_file_parts() {
    assert!(call(json!({"op": "config", "lang": "en", "packs": ["en"], "pinned": null, "missing": []}))["error"].is_null());
    let msgs = json!([{"s": "Brin Tamsel", "p": [["file", "sub/Brin Tamsel notes.PDF"], ["file", "gone.jpg"], ["text", "see above"]]}]);
    let q = |no_media: bool| json!({"op": "mask_chat", "chat": "Brin Tamsel", "msgs": msgs, "chat_no": 1, "group": false,
                                    "no_media": no_media, "f": [["Brin Tamsel notes.mp4", null]]});
    let r = call(q(false));
    assert!(r["error"].is_null(), "{r}");
    // the real name decides the neutral name's extension and the kind; an absent file keeps its own
    assert_eq!(r["msgs"][0]["parts"], json!([["file", "media-1.mp4"], ["file", "gone.jpg"], ["text", "see above"]]));
    assert_eq!(r["msgs"][0]["fk"], json!(["video", "image"]));
    assert_eq!(call(q(true))["msgs"][0]["fk"], json!(["pdf", "image"]));
}

/// Step budget of the regex engine: a request during which a pattern runs out of steps is an error without any text.
#[test]
fn step_budget_fails_closed() {
    let cfg = |steps: u64| json!({"op": "config", "lang": "tr", "packs": ["tr"], "pinned": null, "missing": [], "regex_steps": steps});
    let msgs = json!([{"s": "Naime Xandor", "l": ["Merhaba, numaram 0500 000 00 00"]}, {"s": "Orhan Plimm", "l": ["Tamam Naime"]}]);
    let chat = json!({"chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "group": true});
    let with_op = |op: &str, extra: Value| {
        let mut q = chat.clone();
        q["op"] = json!(op);
        for (k, v) in extra.as_object().unwrap() {
            q[k] = v.clone();
        }
        call(q)
    };
    assert!(call(cfg(0))["error"].is_null());
    let a = with_op("anon_new", json!({}));
    assert!(a["error"].is_null(), "{a}");
    // a budget far too small for the engine's own patterns on this line
    let c = call(cfg(40));
    assert!(c["error"].is_null() || c["error"] == "regex step limit exceeded", "{c}");
    let line = "Merhaba, numaram 0500 000 00 00 ve e-posta brin.tamsel@example.com ".repeat(20);
    let r = call(json!({"op": "anon_text", "id": a["id"], "s": line, "m": 0, "title": false, "cred": true, "count": true}));
    assert_eq!(r, json!({"error": "regex step limit exceeded", "reset": true}), "anon_text must fail closed");
    // the engine was dropped with everything it held: the handle is void
    assert!(call(cfg(0))["error"].is_null());
    assert!(!call(json!({"op": "anon_state", "id": a["id"]}))["error"].is_null());
    call(cfg(40));
    let r = with_op("mask_chat", json!({"no_media": true}));
    assert_eq!(r, json!({"error": "regex step limit exceeded", "reset": true}), "mask_chat must fail closed");
    call(cfg(40));
    let row = json!({"id": "3EB0000000000001", "system": null, "out": false, "stamp": "[10:01, 19.12.2026] Naime Xandor: ", "meta": "10:01",
                     "author": "Naime Xandor", "text": line, "quote": null, "deleted": false, "forwarded": false, "media": [], "divider": null});
    let r = call(json!({"op": "tab_round", "rows": [row], "chat": "Naime Xandor", "today": "2026-12-21", "lang": "tr", "packs": null,
                        "select": {"from": null, "to": null, "max": null}, "opts": {"regex_steps": 40}}));
    assert_eq!(r, json!({"error": "regex step limit exceeded", "reset": true}), "tab_round must fail closed: no state, no chat");
    // the round has a budget of its own and leaves the host's as it was
    assert_eq!(wa2md_core::pyre::step_limit(), 40);
    // with the default budget the same requests answer
    assert!(call(cfg(0))["error"].is_null());
    let r = with_op("mask_chat", json!({"no_media": true}));
    assert_eq!(r["msgs"][0]["parts"][0][1], "Merhaba, numaram [telefon]");
}

/// The cost of ordinary chat text in regex steps per byte of the request (issue #8): a count, so it does not depend on
/// the machine. Every line passes the pattern of all names, phones and links, which must not enter each of its
/// alternatives at each character.
#[test]
fn ordinary_text_stays_cheap() {
    let tr = ["Fatura 1204 hazır, yarın öğleden sonra teslim edilecek", "Naime Hanım numarası 0500 000 11 22, akşam arayın",
              "tamam abi sorun değil, ben hallederim", "Brin Tamsel Nakliyat ile konuştum, 3 palet var",
              "https://example.com/liste?id=33 burada", "Ankara - İzmir 24 ton yük, 45.000 TL"];
    let en = ["Invoice 1204 is ready, delivery tomorrow afternoon", "Please call Brin on 07700 900123 after six",
              "ok no problem, I will sort it out", "Spoke to Tamsel Logistics Ltd, 3 pallets left",
              "see https://example.com/list?id=33", "London to Leeds, 24 tonnes, 450 pounds"];
    for (lang, lines, most) in [("tr", tr, 100), ("en", en, 100)] {
        // a thread of its own: the largest request is counted per thread
        let per_byte = std::thread::spawn(move || {
            assert!(call(json!({"op": "config", "lang": lang, "packs": "auto", "pinned": null, "missing": []}))["error"].is_null());
            let senders = ["Naime Xandor", "Orhan Plimm", "Brin Tamsel"];
            let msgs: Vec<Value> = (0..1200).map(|i| {
                let (sender, line) = (senders[i % 3], format!("{} {}", lines[i % 6], i % 97));
                json!({"s": sender, "l": [line]})
            }).collect();
            let q = json!({"op": "mask_chat", "chat": "Deneme", "msgs": msgs, "chat_no": 1, "group": true, "no_media": true});
            assert!(call(q.clone())["error"].is_null());
            wa2md_core::pyre::max_request_steps_seen() / q.to_string().len() as u64
        }).join().unwrap();
        println!("ordinary text ({lang}): {per_byte} steps per byte");
        assert!(per_byte <= most, "{lang}: {per_byte} steps per byte, at most {most}");
    }
}

/// A segment that makes a pattern rescan (quadratic in its length) and then ends in a match: the next segment starts a
/// new match attempt with a fresh attempt budget.
fn rescan_segment(letters: usize, pairs: usize) -> String {
    format!("{}{} brin.tamsel@example.com ", "a".repeat(letters), "1 ".repeat(pairs))
}

/// The budget holds for the whole request, not only for each match attempt (issue #30): a line of several segments,
/// each within the attempt budget, must fail closed.
#[test]
fn request_budget_sums_the_attempts() {
    const ATTEMPT: u64 = 4_000_000;
    let round = |k: usize| {
        let row = json!({"id": "3EB0000000000001", "system": null, "out": false, "stamp": "[10:01, 19.12.2026] Naime Xandor: ", "meta": "10:01",
                         "author": "Naime Xandor", "text": rescan_segment(2000, 1000).repeat(k), "quote": null, "deleted": false,
                         "forwarded": false, "media": [], "divider": null});
        call(json!({"op": "tab_round", "rows": [row], "chat": "Naime Xandor", "today": "2026-12-21", "lang": "tr", "packs": null,
                    "select": {"from": null, "to": null, "max": null}, "opts": {"regex_steps": ATTEMPT}}))
    };
    let failed = json!({"error": "regex step limit exceeded", "reset": true});
    let one = round(1);
    assert!(one["error"].is_null(), "one segment stays within the budgets: {one}");
    assert_eq!(round(10), failed, "ten segments must run out of the request budget");
    // the account is per request: the next round starts with a full one
    assert!(round(1)["error"].is_null());
}

/// A 200,000-character line through `tab_round` with the round's default budget (`tab::TAB_STEP_LIMIT` per match
/// attempt): the round answers (masked) or fails closed.
#[test]
fn long_line_through_tab_round() {
    let unit = "bugün 0500 000 11 22 numarasından brin.tamsel@example.com yazdı, IBAN TR00 0000 0000 0000 0000 0000 00 ";
    let mut line = String::new();
    while line.chars().count() < 200_000 {
        line.push_str(unit);
    }
    let adversarial: String = "a".repeat(100_000) + &"1 ".repeat(50_000);
    for (name, text) in [("ordinary", line), ("adversarial", adversarial)] {
        let row = json!({"id": "3EB0000000000001", "system": null, "out": false, "stamp": "[10:01, 19.12.2026] Naime Xandor: ", "meta": "10:01",
                         "author": "Naime Xandor", "text": text, "quote": null, "deleted": false, "forwarded": false, "media": [], "divider": null});
        let t0 = std::time::Instant::now();
        let r = call(json!({"op": "tab_round", "rows": [row], "chat": "Naime Xandor", "today": "2026-12-21", "lang": "tr", "packs": null,
                            "select": {"from": null, "to": null, "max": null}, "opts": {}}));
        let secs = t0.elapsed().as_secs_f64();
        let outcome = r["state"].as_str().or(r["error"].as_str()).unwrap_or("?").to_string();
        println!("long line ({name}, {} chars): {outcome} in {secs:.2}s, pyre max steps {}, request {}", text.chars().count(),
                 wa2md_core::pyre::max_steps_seen(), wa2md_core::pyre::max_request_steps_seen());
        if r["error"].is_null() {
            assert!(["new", "leak"].contains(&outcome.as_str()), "{outcome}");
            if outcome == "new" {
                let shown = r["chat"].to_string();
                assert!(!shown.contains("0500 000 11 22") && !shown.contains("brin.tamsel"), "raw text in the reply");
            } else {
                assert!(r["chat"].is_null());
            }
        } else {
            assert_eq!(r, json!({"error": "regex step limit exceeded", "reset": true}));
        }
        assert!(secs < 120.0, "the round must end within the budget ({secs:.1}s)");
    }
}

#[test]
fn c_abi_round_trip() {
    let req = json!({"op": "unit", "f": "_key", "a": ["ÇĞİ ı"]}).to_string();
    unsafe {
        let p = wa2md_core::wa2md_alloc(req.len());
        std::ptr::copy_nonoverlapping(req.as_ptr(), p, req.len());
        let packed = wa2md_core::wa2md_call(p, req.len());
        wa2md_core::wa2md_free(p, req.len());
        let (rp, rl) = ((packed >> 32) as usize, (packed & 0xffff_ffff) as usize);
        if std::mem::size_of::<usize>() == 4 {
            let reply = std::str::from_utf8(std::slice::from_raw_parts(rp as *const u8, rl)).unwrap().to_string();
            wa2md_core::wa2md_free(rp as *mut u8, rl);
            assert_eq!(reply, "{\"r\":\"cgi i\"}");
        }
    }
    assert_eq!(call(json!({"op": "unit", "f": "_key", "a": ["ÇĞİ ı"]}))["r"], "cgi i");
    assert!(!call(json!({"op": "nope"}))["error"].is_null());
}

/// The ops the Python host uses besides the recorded oracles (issue #26, step R4).
#[test]
fn host_ops() {
    let unit = |f: &str, a: Value| call(json!({"op": "unit", "f": f, "a": a}));
    assert!(call(json!({"op": "config", "lang": "en", "packs": "auto", "pinned": "en@en", "missing": []}))["error"].is_null());
    // _after_words: strings of one length share a lookbehind, shortest first, alternatives sorted and escaped
    assert_eq!(unit("_after_words", json!([["call", "tel"], [" ", ": "]]))["r"],
               r"(?:(?<=(?i:tel\ ))|(?<=(?i:call\ |tel:\ ))|(?<=(?i:call:\ )))");
    assert_eq!(unit("_after_words", json!([[], [" "]]))["r"], "(?!)");
    assert!(unit("_dl", json!([5]))["r"].as_str().unwrap().contains("[5\u{ff15}"));
    // _dominant: >= 3/4 of at least 6 voting messages, only for a set of several packs
    assert_eq!(unit("_dominant", json!([["tr", "en"], [8, 2]]))["r"], "tr");
    assert!(unit("_dominant", json!([["tr", "en"], [5, 0]]))["r"].is_null());
    assert!(unit("_dominant", json!([["tr"], [9, 0]]))["r"].is_null());
    assert_eq!(unit("_value", json!(["_SEL_FLOOR"]))["r"], 0.10);
    assert!(!unit("_value", json!(["no_such_value"]))["error"].is_null());
    assert_eq!(unit("media_kind", json!(["a.PDF"]))["r"], "pdf");
    assert_eq!(unit("message_parts", json!([{"s": "A", "l": ["hello", "<Media omitted>"]}]))["r"],
               json!([["text", "hello"], ["omitted", null]]));
    assert_eq!(unit("is_title_line", json!(["notes list.pdf", []]))["r"], true);
    // select_packs reports the pack set; the pin holds against the chat text
    let tr = json!([{"s": "A", "l": ["merhaba abi yarın gelir misin"]}, {"s": "B", "l": ["tamam ben de geliyorum, çok iyi olur"]}]);
    assert_eq!(call(json!({"op": "select_packs", "msgs": tr}))["pack"], "en@en");
    // reset without a pin: back to the default pack until the next chat selects
    assert!(call(json!({"op": "config", "lang": "en", "packs": "auto", "pinned": null, "missing": []}))["error"].is_null());
    assert_eq!(call(json!({"op": "select_packs", "msgs": tr}))["pack"], "tr@en");
    let c = call(json!({"op": "config", "lang": "en", "packs": "auto", "pinned": null, "missing": [], "reset": true}));
    assert_eq!(c["pack"], "pack:tr");
    // anon_state keeps the insertion order next to the JSON objects
    let a = call(json!({"op": "anon_new", "chat": "Deneme", "msgs": tr, "chat_no": 1, "group": true}));
    let s = call(json!({"op": "anon_state", "id": a["id"]}));
    assert_eq!(s["labels"], json!([["A", "Person 1"], ["B", "Person 2"]]));
    assert_eq!(s["people"], json!(["Person 1", "Person 2"]));
    assert!(s["order"]["stats"].is_array() && s["order"]["review"].is_array());
    call(json!({"op": "anon_free", "id": a["id"]}));
}
