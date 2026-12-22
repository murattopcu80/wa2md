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

/// Issue #35: what the leak check would count is masked, the round is not refused. A group of five; every line is invented.
fn group_round(title: &str, texts: &[&str]) -> Value {
    let who = ["Naime Xandor", "Pelin Sönmez", "Vexlar Zorblat", "Tavro Kaplo", "Qwyrtle Dorn"];
    let rows: Vec<Value> = who.iter().map(|w| (w, "selam")).chain(texts.iter().map(|t| (&who[0], *t))).enumerate().map(|(i, (w, t))| {
        json!({"id": format!("3EB0{i:012}"), "system": null, "out": false, "stamp": format!("[10:{i:02}, 20.12.2026] {w}: "), "meta": "10:00",
               "author": w, "text": t, "quote": null, "deleted": false, "forwarded": false, "media": [], "divider": null})
    }).collect();
    json!({"op": "tab_round", "rows": rows, "chat": title, "today": "2026-12-21", "lang": "tr", "packs": null, "opts": {}, "select": {}})
}

fn text_of(r: &Value, i: usize) -> &str {
    r["chat"]["msgs"][5 + i]["parts"][0][1].as_str().unwrap_or("")
}

#[test]
fn what_the_leak_check_would_count_is_masked() {
    let cases = [
        ("https://www.shopier.com/41234567", "https://www.shopier.com/[no]"),
        ("https://www.example.com/urun-adi-p-41234567 aldım", "https://www.example.com/urun-adi-p-[no] aldım"),
        ("https://www.example.com/urun-p-1234567890", "https://www.example.com/urun-p-[no]"),
        ("sipariş no 412345678", "sipariş no [no]"),
        ("barkod 8691234567890", "barkod [no]"),
        ("pelinsu geldi", "[ad] geldi"),
        ("aircraft ve HANDCRAFT", "[başlık] ve [başlık]"),
        ("https://www.example.com/aircraft-41234567", "https://www.example.com/[başlık]-[no]"),
        ("yeni craft hazır", "yeni [başlık] hazır"),
    ];
    for (text, want) in cases {
        let r = call(group_round("Lale Craft", &[text]));
        assert_eq!(r["state"], "new", "{text}: {r}");
        assert_eq!((text_of(&r, 0), r["leak"].as_u64(), r["hidden"].as_u64()), (want, Some(0), Some(0)), "{text}");
        assert!(r["cleared"].as_u64() >= Some(1), "{text}: {r}");
    }
    // the check itself is unchanged: without the new step each of these rounds is refused
    for (text, _) in cases {
        let r = wa2md_core::tab::round_uncleared_for_test(&group_round("Lale Craft", &[text])).unwrap();
        assert!(r["state"] == "leak" && r["leak"].as_u64() > Some(0), "{text}: {r}");
    }
    // a round without a hit is what it was: no new field, short numbers stay
    let r = call(group_round("Lale Craft", &["41 palet, 2500 kg"]));
    assert_eq!((r["state"].as_str(), text_of(&r, 0)), (Some("new"), "41 palet, 2500 kg"));
    assert!(r.get("cleared").is_none() && r.get("hidden").is_none());
}

/// What cannot be masked in place (a title word that is also in the label put there) hides that one message, not the chat;
/// a hit in the senders still refuses the round.
#[test]
fn a_message_that_cannot_be_cleared_is_left_out_alone() {
    let r = call(group_round("Başlık Atölyesi", &["yeni başlık", "atölye açık", "tamam"]));
    assert_eq!(r["state"], "new", "{r}");
    assert_eq!((text_of(&r, 0), text_of(&r, 1), text_of(&r, 2)), ("[gizlendi]", "atölye açık", "tamam"));
    assert_eq!((r["leak"].as_u64(), r["cleared"].as_u64(), r["hidden"].as_u64(), r["n_real"].as_u64()), (Some(0), Some(0), Some(1), Some(8)));
    let r = call(group_round("Kişi Listesi", &["tamam"]));
    assert_eq!(r["state"], "leak", "the title word is a label of every sender: {r}");
    assert!(r["chat"].is_null());
}

/// A number split over two lines (or over the time and the first line) is one number: no piece of it stays.
#[test]
fn a_number_over_two_lines_is_masked_in_both() {
    for text in ["0532 123\n45 67", "4543 60\n12 3456 7890", "tamam\n0532 123\n45 67\n8 kod"] {
        let r = call(group_round("Lale Craft", &[text, "barkod 05123456"]));
        assert_eq!(r["state"], "new", "{text}: {r}");
        for p in r["chat"]["msgs"][5]["parts"].as_array().unwrap() {
            let digits = p[1].as_str().unwrap().chars().filter(|c| c.is_ascii_digit()).count();
            assert!(digits == 0, "{text}: {p}");
        }
    }
}

/// Combining marks and zero width characters do not end a word: nothing of it is left next to the label.
#[test]
fn a_word_is_masked_with_its_marks_and_invisible_characters() {
    for (text, want) in [("pelins\u{327}ah geldi", "[ad] geldi"), ("pelinsu\u{200b}gil geldi", "[ad] geldi"), ("pelinsu\u{2019}ya sor", "[ad]\u{2019}ya sor")] {
        let r = call(group_round("Lale Craft", &[text]));
        assert_eq!((r["state"].as_str(), text_of(&r, 0)), (Some("new"), want), "{text:?}");
    }
}

/// The writer's own fixed strings are no hit: a date in a text that is also the day of a message, a participant whose name
/// is a part of a header label ("Tarih aralığı"), a title with the word of the chat code.
#[test]
fn the_fixed_strings_of_the_output_do_not_refuse_a_round() {
    let r = call(group_round("Lale Craft", &["IMG-20261220-WA0001.jpg", "tamam"]));
    assert_eq!((r["state"].as_str(), r["hidden"].as_u64(), text_of(&r, 1)), (Some("new"), Some(0), "tamam"), "{r}");
    assert!(!text_of(&r, 0).contains("20261220"), "{r}");
    let mut q = group_round("Lale Craft", &["alinin işi", "tamam"]);
    q["rows"][1]["author"] = json!("Ali");
    q["rows"][1]["stamp"] = json!("[10:01, 20.12.2026] Ali: ");
    let r = call(q);
    assert_eq!((r["state"].as_str(), text_of(&r, 0), text_of(&r, 1)), (Some("new"), "[ad] işi", "tamam"), "{r}");
    let r = call(group_round("Sohbet Grubu 2026", &["tamam"]));
    assert_eq!(r["state"], "new", "{r}");
}
