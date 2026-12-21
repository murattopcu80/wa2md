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
                                                             ["file", "IMG-20261114-WA0001.jpg"]]}));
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
    assert_eq!(call(json!({"op": "anon_free", "id": id}))["r"], true);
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
