//! The options of `tab_round` that the page wiring uses and the reader records do not (issue #26, step R5b):
//! `select` (the selection of an export), `boundary.until_iso` (a window of the past), `extra`, `chat_no`, the neutral
//! join key `k` of a message and the neutral media keys `mf`. Invented rows only.

use serde_json::{json, Value};

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

fn row(n: u32, day: u32, minute: u32, own: bool, text: &str, media: Value) -> Value {
    let who = if own { "Vexlar Zorblat" } else { "Naime Xandor" };
    json!({"id": format!("3EB0{n:012}"), "system": null, "out": own, "stamp": format!("[10:{minute:02}, {day}.12.2026] {who}: "),
           "meta": format!("10:{minute:02}"), "author": if own { Value::Null } else { json!(who) }, "text": text, "quote": null,
           "deleted": false, "forwarded": false, "media": media, "divider": null})
}

fn rows() -> Value {
    json!([
        row(1, 19, 1, false, "ilk mesaj", json!([])),
        row(2, 19, 2, true, "ikinci mesaj", json!([])),
        row(3, 20, 3, false, "", json!([{"kind": "image", "key": "media-1", "mime": "image/jpeg", "label": ""},
                                        {"kind": "image", "key": null, "mime": null, "label": ""}])),
        row(4, 20, 4, true, "belge", json!([{"kind": "document", "key": "A1B2C3D4-1", "mime": null, "label": "\"gizli ad.pdf\""}])),
        row(5, 21, 5, false, "son mesaj", json!([])),
    ])
}

fn req(extra: Value) -> Value {
    let mut q = json!({"op": "tab_round", "rows": rows(), "chat": "Naime Xandor", "today": "2026-12-21", "lang": "tr", "packs": null,
                       "opts": {"media": true}});
    for (k, v) in extra.as_object().unwrap() {
        q[k] = v.clone();
    }
    q
}

fn times(r: &Value) -> Vec<String> {
    r["chat"]["msgs"].as_array().unwrap().iter().map(|m| m["dt"].as_str().unwrap().to_string()).collect()
}

#[test]
fn select_is_the_selection_of_an_export() {
    let r = call(req(json!({"select": {}})));
    assert_eq!((r["state"].as_str(), r["boundary_kind"].as_str(), r["n_new"].as_u64()), (Some("new"), Some("select"), Some(5)), "{r}");
    assert_eq!(r["pack"].as_str().map(|p| p.ends_with("@tr")), Some(true));
    let r = call(req(json!({"select": {"from": "2026-12-20", "to": "2026-12-20"}})));
    assert_eq!(times(&r), ["2026-12-20T10:03", "2026-12-20T10:04"]);
    assert_eq!((r["first_iso"].as_str(), r["last_iso"].as_str()), (Some("2026-12-20T10:03"), Some("2026-12-20T10:04")));
    let r = call(req(json!({"select": {"max": 2}})));
    assert_eq!(times(&r), ["2026-12-20T10:04", "2026-12-21T10:05"]);
    let r = call(req(json!({"select": {"from": "2027-01-01"}})));
    assert_eq!((r["state"].as_str(), r["n_new"].as_u64(), r["chat"].is_null()), (Some("none"), Some(0), true));
    assert_eq!(call(req(json!({"select": {"from": "20.12.2026"}})))["error"], "select.from malformed (YYYY-MM-DD)");
}

#[test]
fn until_iso_ends_the_round_before_that_minute() {
    let b = |until: Value| json!({"boundary": {"last5": [], "last_iso": "2026-12-19T10:01", "until_iso": until}});
    let r = call(req(b(json!("2026-12-21T10:05"))));
    assert_eq!(times(&r), ["2026-12-19T10:02", "2026-12-20T10:03", "2026-12-20T10:04"]);
    assert_eq!(r["n_new"], 3);
    // the boundary of the next round still describes everything that was collected
    assert_eq!(r["last5"].as_array().unwrap().last().unwrap()["iso"], "2026-12-21T10:05");
    let r = call(req(b(json!("2026-12-19T10:02"))));
    assert_eq!((r["state"].as_str(), r["n_new"].as_u64()), (Some("none"), Some(0)));
    assert_eq!(call(req(b(json!("yarin"))))["error"], "boundary.until_iso malformed (YYYY-MM-DDTHH:MM)");
}

#[test]
fn join_key_and_media_keys_are_neutral() {
    let r = call(req(json!({"select": {}})));
    let m = r["chat"]["msgs"].as_array().unwrap();
    let keys: Vec<&str> = m.iter().map(|x| x["k"].as_str().unwrap()).collect();
    assert_eq!(keys, ["1-202612191001-0", "2-202612191002-0", "3-202612201003-image+image", "4-202612201004-document", "5-202612211005-0"]);
    assert_eq!(m[2]["mf"], json!(["media-1", null]));
    assert_eq!(m[3]["mf"], json!([null]), "a key that is not media-<n> (built from a row id) is not passed on");
    let text = r.to_string();
    for raw in ["3EB0", "A1B2C3D4", "gizli", "Naime", "Xandor", "Vexlar", "Zorblat"] {
        assert!(!text.contains(raw), "{raw} in the reply");
    }
    // without opts.media the reply has no media keys; the same boundary gives the same join keys again
    let mut q = req(json!({"select": {}}));
    q["opts"] = json!({});
    let r2 = call(q);
    let m2 = r2["chat"]["msgs"].as_array().unwrap();
    assert!(m2.iter().all(|x| x.get("mf").is_none()));
    assert_eq!(m2.iter().map(|x| x["k"].as_str().unwrap()).collect::<Vec<_>>(), keys);
}

#[test]
fn chat_no_and_extra_names_reach_the_anonymizer() {
    let mut rs = rows();
    rs[4]["text"] = json!("bunu Qwyrtle söyledi");
    let mut q = req(json!({"select": {}, "chat_no": 4}));
    q["rows"] = rs.clone();
    let r = call(q.clone());
    assert_eq!(r["chat"]["code"], "Sohbet-4");
    assert!(r["chat"]["msgs"].to_string().contains("Qwyrtle"));
    q["extra"] = json!(["Qwyrtle"]);
    let r = call(q);
    assert_eq!(r["state"], "new", "{r}");
    assert!(!r["chat"]["msgs"].to_string().contains("Qwyrtle"));
    assert_eq!(r["stats"]["extra_name"], 1);
}

/// `opts.attachments` (issue #34): per media item the extension (`mx`, known extensions only) and the reason why it was
/// not saved (`mr`, fixed words only). Off by default.
#[test]
fn attachments_report_extension_and_reason_without_the_file_name() {
    let mut q = req(json!({"select": {}}));
    q["rows"] = json!([
        row(1, 19, 1, false, "", json!([{"kind": "document", "key": "media-1", "mime": "application/octet-stream", "label": "\"gizli ad.PDF\"", "ext": "PDF"}])),
        row(2, 19, 2, false, "", json!([{"kind": "document", "key": "media-2", "mime": "application/pdf", "label": "teklif.naime", "ext": "naime"}])),
        row(3, 19, 3, false, "", json!([{"kind": "document", "key": "media-3", "mime": "", "label": "teklif.xandor", "ext": "xandor"}])),
        row(4, 19, 4, false, "", json!([{"kind": "video", "key": null, "mime": null, "label": "", "skip": "too_large"},
                                        {"kind": "audio", "key": null, "mime": null, "label": "", "skip": "Naime Xandor"},
                                        {"kind": "sticker", "key": "media-4", "mime": "image/webp", "label": ""},
                                        {"kind": "Vexlar", "key": null, "mime": null, "label": "", "skip": "off"}])),
    ]);
    let plain = call(q.clone());
    assert!(plain["chat"]["msgs"].as_array().unwrap().iter().all(|m| m.get("mx").is_none() && m.get("mr").is_none()), "{plain}");
    q["opts"] = json!({"media": true, "attachments": true});
    let r = call(q);
    assert_eq!(r["state"], "new", "{r}");
    let m = r["chat"]["msgs"].as_array().unwrap();
    assert_eq!((&m[0]["mx"], &m[0]["mr"]), (&json!(["pdf"]), &json!([null])));
    assert_eq!(m[1]["mx"], json!(["pdf"]), "an unknown ending could be a name: the media type decides");
    assert_eq!(m[2]["mx"], json!(["bin"]));
    assert_eq!(m[3]["mk"], json!(["video", "audio", "sticker", "other"]));
    assert_eq!(m[3]["mx"], json!([null, null, "webp", null]));
    assert_eq!(m[3]["mr"], json!(["too_large", "failed", null, "off"]), "a reason outside the list is 'failed', never its text");
    assert_eq!(m[3]["mf"], json!([null, null, "media-4", null]));
    let text = r.to_string();
    for raw in ["gizli", "naime", "Naime", "xandor", "Xandor", "Vexlar"] {
        assert!(!text.contains(raw), "{raw} in the reply");
    }
}

/// `transcripts` (issue #34): text the caller took from an attachment (speech, a PDF) is masked as text of its message and
/// goes through the leak check.
#[test]
fn transcripts_are_masked_as_part_of_their_message() {
    let mut q = req(json!({"select": {}, "opts": {}}));
    let key = "4-202612201004-document";
    q["transcripts"] = json!({key: {"0": "Naime Xandor aradı\nnumarası 0500 000 00 00, posta naime@example.org\nVexlar bekliyor"}});
    let r = call(q.clone());
    assert_eq!(r["state"], "new", "{r}");
    let m = &r["chat"]["msgs"][3];
    assert_eq!(m["k"], key);
    let parts = m["parts"].as_array().unwrap();
    assert_eq!(parts.iter().map(|p| p[0].as_str().unwrap()).collect::<Vec<_>>(), ["omitted", "text", "transcript"]);
    assert_eq!(parts[2], json!(["transcript", "Kişi 1 aradı\nnumarası [telefon], posta [e-posta]\nKişi 2 bekliyor", 0]));
    // the leak check sees it: with the masking switched off (test hook) the planted name and number are counted
    let raw = wa2md_core::tab::round_unmasked_for_test(&q).unwrap();
    let mut without = q.clone();
    without["transcripts"] = Value::Null;
    let base = wa2md_core::tab::round_unmasked_for_test(&without).unwrap();
    assert_eq!(raw["state"], "leak", "{raw}");
    assert!(raw["leak"].as_u64() > base["leak"].as_u64(), "{raw} {base}");
    // a key or item the round does not have is an error, not a silent loss
    for bad in [json!({"9-202612201004-document": {"0": "x"}}), json!({key: {"1": "x"}}), json!({key: {"a": "x"}}), json!({key: "x"})] {
        q["transcripts"] = bad;
        assert_eq!(call(q.clone()), json!({"error": "transcripts: no such message or attachment in this round"}));
    }
}
