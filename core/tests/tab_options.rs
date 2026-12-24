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

fn key_of(q: &Value, i: usize) -> String {
    call(q.clone())["chat"]["msgs"][i]["k"].as_str().unwrap().to_string()
}

/// Invisible characters are taken out of a transcript as they are out of a message text: they hide no number and no name.
#[test]
fn invisible_characters_hide_nothing_in_a_transcript() {
    let mut q = req(json!({"select": {}, "opts": {"attachments": true}}));
    let key = key_of(&q, 3);
    q["transcripts"] = json!({key: {"0": "0532\u{200e}000\u{200e}00\u{200e}00 Nai\u{feff}me Xan\u{202a}dor"}});
    let r = call(q);
    assert_eq!(r["state"], "new", "{r}");
    assert_eq!(r["chat"]["msgs"][3]["parts"][2], json!(["transcript", "[telefon] Kişi 1", 0]));
}

/// Without attachments a key has no hash: two photos of one minute could not be told apart.
#[test]
fn transcripts_need_attachments() {
    let q = req(json!({"select": {}, "opts": {}}));
    let mut q2 = q.clone();
    q2["transcripts"] = json!({key_of(&q, 3): {"0": "x"}});
    assert_eq!(call(q2), json!({"error": "transcripts: only with opts.attachments (the keys of both rounds need it)"}));
}

/// The key of a transcript belongs to its message: when the rows of the second round are others, the text goes to the same
/// message or the round ends with an error, never to a neighbour of the same minute.
#[test]
fn a_transcript_never_moves_to_another_message() {
    let audio = |n: u32| row(n, 20, 3, false, "", json!([{"kind": "audio", "key": null, "mime": null, "label": ""}]));
    let rows = [row(1, 20, 1, true, "ilk", json!([])), audio(2), audio(3), row(4, 20, 4, false, "son", json!([]))];
    let round = |rows: &[Value], tr: Value| call(req(json!({"rows": rows, "select": {}, "opts": {"attachments": true}, "transcripts": tr})));
    let first = round(&rows, Value::Null);
    let key = first["chat"]["msgs"][1]["k"].as_str().unwrap();
    assert!(!first.to_string().contains("3EB0") && !first.to_string().contains("3eb0"), "{first}");
    let tr = json!({key: {"0": "deneme metni"}});
    let has = |r: &Value| r["chat"]["msgs"].as_array().unwrap().iter().map(|m| m["parts"].to_string().contains("deneme")).collect::<Vec<_>>();
    assert_eq!(has(&round(&rows, tr.clone())), [false, true, false, false]);
    assert_eq!(has(&round(&rows[1..], tr.clone())), [true, false, false], "a row above is gone");
    let gone = [rows[0].clone(), rows[2].clone(), rows[3].clone()];
    assert_eq!(round(&gone, tr), json!({"error": "transcripts: no such message or attachment in this round"}));
}

/// `transcripts` (issue #34): text the caller took from an attachment (speech, a PDF) is masked as text of its message and
/// goes through the leak check.
#[test]
fn transcripts_are_masked_as_part_of_their_message() {
    let mut q = req(json!({"select": {}, "opts": {"attachments": true}}));
    let key = &key_of(&q, 3);
    q["transcripts"] = json!({key: {"0": "Naime Xandor aradı\nnumarası 0500 000 00 00, posta naime@example.org\nVexlar bekliyor"}});
    let r = call(q.clone());
    assert_eq!(r["state"], "new", "{r}");
    let m = &r["chat"]["msgs"][3];
    assert_eq!(m["k"], *key);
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
    for bad in [json!({"4-202612201004-document": {"0": "x"}}), json!({key: {"1": "x"}}), json!({key: {"a": "x"}}), json!({key: "x"})] {
        q["transcripts"] = bad;
        assert_eq!(call(q.clone()), json!({"error": "transcripts: no such message or attachment in this round"}));
    }
}

/// Issue #36: `n` messages of one day, a minute apart from 10:00 on.
fn day_rows(day: u32, first: u32, n: u32) -> Vec<Value> {
    (0..n).map(|i| row(first + i, day, i, i % 2 == 1, &format!("mesaj {}", first + i), json!([]))).collect()
}

#[test]
fn blocks_of_rows_out_of_date_order_stop_the_round() {
    let mut newer_first = day_rows(10, 6, 5);
    newer_first.extend(day_rows(5, 1, 5));
    let all = json!({"last5": [], "last_iso": "2026-12-01T00:00"});
    // the silent case: a window of the past that starts inside the older block, and a window after everything
    for b in [all.clone(), json!({"last5": [], "last_iso": "2026-12-01T00:00", "until_iso": "2026-12-06T00:00"}),
              json!({"last5": [], "last_iso": "2026-12-05T10:01", "until_iso": "2026-12-11T00:00"}),
              json!({"last5": [], "last_iso": "2026-12-20T00:00"})] {
        let r = call(req(json!({"rows": newer_first, "boundary": b})));
        assert_eq!((r["state"].as_str(), r["reason"].as_str(), r["order_back"].as_u64()), (Some("mismatch"), Some("order"), Some(1)), "{b} {r}");
        assert!(r["chat"].is_null());
    }
    let mut ordered = day_rows(5, 1, 5);
    ordered.extend(day_rows(10, 6, 5));
    let r = call(req(json!({"rows": ordered, "boundary": all})));
    assert_eq!((r["state"].as_str(), r["n_new"].as_u64(), r.get("reason")), (Some("new"), Some(10), None), "{r}");
}

/// A message that arrived late stands a few minutes out of order in WhatsApp itself: no message is lost, the reply is by time.
#[test]
fn a_late_message_is_put_in_time_order_and_not_lost() {
    let mut rs = day_rows(20, 1, 6);            // 10:00 .. 10:05
    rs.swap(1, 4);                              // 10:00 10:04 10:02 10:03 10:01 10:05
    let window = |from: &str, until: &str| call(req(json!({"rows": rs, "boundary": {"last5": [], "last_iso": from, "until_iso": until}})));
    let r = window("2026-12-20T10:00", "2026-12-20T10:04");
    assert_eq!(times(&r), ["2026-12-20T10:01", "2026-12-20T10:02", "2026-12-20T10:03"], "{r}");
    let r = window("2026-12-20T10:03", "2026-12-20T10:30");
    assert_eq!(times(&r), ["2026-12-20T10:04", "2026-12-20T10:05"]);
    // an incremental round: a message that arrived after the known ones is new although its minute is older
    let known = call(req(json!({"rows": day_rows(20, 1, 6), "boundary": {"last5": [], "last_iso": "2026-12-01T00:00"}})));
    let mut later = day_rows(20, 1, 6);
    later.push(row(50, 20, 3, false, "geç gelen", json!([])));
    let r = call(req(json!({"rows": later, "boundary": {"last5": known["last5"], "last_iso": known["last_iso"]}})));
    assert_eq!((times(&r), r["n_new"].as_u64()), (vec!["2026-12-20T10:03".to_string()], Some(1)), "{r}");
    // and it is known in the round after that
    let r = call(req(json!({"rows": later, "boundary": {"last5": r["last5"], "last_iso": r["last_iso"]}})));
    assert_eq!(r["state"], "none", "{r}");
}

/// `gaps`: places where the collector could not see that two runs of rows are neighbours.
#[test]
fn a_gap_in_the_collected_rows_stops_the_round() {
    let r = call(req(json!({"rows": day_rows(20, 1, 6), "gaps": 2, "boundary": {"last5": [], "last_iso": "2026-12-01T00:00"}})));
    assert_eq!((r["state"].as_str(), r["reason"].as_str(), r["gaps"].as_u64()), (Some("mismatch"), Some("gap"), Some(2)), "{r}");
    assert!(r["chat"].is_null());
}

/// A photo without a stamp takes its day from a neighbour: a wrong guess is no disorder (the day heading is not on the page).
#[test]
fn a_borrowed_date_is_no_disorder() {
    let mut photo = row(1, 19, 0, false, "", json!([{"kind": "image", "key": null, "mime": null, "label": ""}]));
    photo["stamp"] = Value::Null;
    photo["meta"] = json!("18:00");
    let mut rs = vec![photo];
    rs.extend(day_rows(20, 2, 5));
    let r = call(req(json!({"rows": rs, "gaps": 0, "boundary": {"last5": [], "last_iso": "2026-12-20T10:02"}})));
    assert_eq!((r["state"].as_str(), r.get("reason")), (Some("new"), None), "{r}");
    let r = call(req(json!({"rows": rs, "gaps": 0, "boundary": {"last5": [], "last_iso": "2026-12-01T00:00"}})));
    assert_eq!((r["state"].as_str(), r["n_new"].as_u64(), r["n_dated"].as_u64()), (Some("new"), Some(6), Some(5)), "{r}");
}

/// A late message that stands between the known ones is new; an edited known message is not.
#[test]
fn a_late_message_between_the_known_ones_is_new() {
    let first = day_rows(20, 1, 6);
    let known = call(req(json!({"rows": first, "boundary": {"last5": [], "last_iso": "2026-12-01T00:00"}})));
    let boundary = json!({"last5": known["last5"], "last_iso": known["last_iso"]});
    let mut rs = first.clone();
    rs.insert(4, row(50, 20, 3, false, "geç gelen", json!([])));
    let r = call(req(json!({"rows": rs, "boundary": boundary})));
    assert_eq!((r["state"].as_str(), r["n_new"].as_u64(), times(&r)), (Some("new"), Some(1), vec!["2026-12-20T10:03".to_string()]), "{r}");
    rs.push(row(51, 20, 9, false, "sonraki", json!([])));
    let r = call(req(json!({"rows": rs, "boundary": boundary})));
    assert_eq!(times(&r), ["2026-12-20T10:03", "2026-12-20T10:09"], "{r}");
    let mut edited = first.clone();
    edited[4]["text"] = json!("düzeltildi");
    assert_eq!(call(req(json!({"rows": edited, "boundary": boundary})))["state"], "none");
}

/// A photo without a stamp of its own: `mm` is its own minute, its day is borrowed.
fn photo(i: u32, h: u32, mm: u32) -> Value {
    let mut p = row(i, 20, 0, false, "", json!([{"kind": "image", "key": null, "mime": null, "label": ""}]));
    p["stamp"] = Value::Null;
    p["meta"] = json!(format!("{h:02}:{mm:02}"));
    p
}

/// Sorting, the time boundary and `until_iso` use one time per message: no message is lost or repeated around a photo.
#[test]
fn a_photo_without_a_stamp_does_not_move_the_cut() {
    let text = |i: u32, mm: u32| row(i, 20, mm, false, "satır", json!([]));
    let run = |rows: &[Value], b: Value| { let r = call(req(json!({"rows": rows, "gaps": 0, "boundary": b}))); (r["state"].as_str().unwrap().to_string(), times(&r)) };
    let t = |mm: &[&str]| ("new".to_string(), mm.iter().map(|m| format!("2026-12-20T{m}")).collect::<Vec<_>>());
    let rs = [text(1, 0), text(2, 3), photo(3, 10, 1), text(4, 4)];
    let (_, got) = run(&rs, json!({"last5": [], "last_iso": "2026-12-20T10:02"}));
    assert!(got.contains(&"2026-12-20T10:03".to_string()) && got.contains(&"2026-12-20T10:04".to_string()), "{got:?}");
    let mut rs = vec![photo(1, 18, 0)];
    rs.extend((0..6).map(|k| text(k + 2, k)));
    let (state, got) = run(&rs, json!({"last5": [], "last_iso": "2026-12-19T23:59", "until_iso": "2026-12-20T12:00"}));
    assert_eq!((state.as_str(), got.len()), ("new", 7), "{got:?}");
    assert_eq!(run(&rs, json!({"last5": [], "last_iso": "2026-12-20T10:02"})), t(&["10:03", "10:04", "10:05"]));
    // a photo after the last known message is new
    assert_eq!(run(&[text(1, 1), text(2, 2), photo(3, 10, 5)], json!({"last5": [], "last_iso": "2026-12-20T10:02"})), t(&["10:05"]));
    assert_eq!(run(&[text(1, 1), text(2, 2), photo(3, 10, 5), text(4, 9)], json!({"last5": [], "last_iso": "2026-12-20T10:02", "until_iso": "2026-12-20T10:06"})), t(&["10:05"]));
}

/// A late message is new also when a known one is edited or gone in the same round.
#[test]
fn a_late_message_is_new_next_to_an_edited_or_deleted_one() {
    let first = day_rows(20, 1, 6);
    let known = call(req(json!({"rows": first, "boundary": {"last5": [], "last_iso": "2026-12-01T00:00"}})));
    let boundary = json!({"last5": known["last5"], "last_iso": known["last_iso"]});
    for (change, k) in [("edit", 1), ("edit", 2), ("edit", 4), ("delete", 1), ("delete", 2), ("delete", 4)] {
        let mut rs = first.clone();
        if change == "edit" { rs[k]["text"] = json!("düzeltildi"); }
        rs.insert(if k == 1 { 2 } else { 4 }, row(50, 20, 3, false, "geç gelen", json!([])));
        if change == "delete" { rs.remove(if k == 4 { 5 } else { k }); }
        let r = call(req(json!({"rows": rs, "boundary": boundary})));
        assert_eq!(times(&r), ["2026-12-20T10:03"], "{change} {k}: {r}");
    }
    // hashes without a minute cannot tell an edited message from a late one: it comes again, nothing is lost
    let hashes: Vec<Value> = known["last5"].as_array().unwrap().iter().map(|x| x["sha256"].clone()).collect();
    let mut rs = first.clone();
    rs[4]["text"] = json!("düzeltildi");
    assert_eq!(times(&call(req(json!({"rows": rs, "boundary": {"last5": hashes, "last_iso": known["last_iso"]}})))).len(), 1);
}

/// `day_rows(20, 1, n)` as the known messages: (rows, the boundary their round gives).
fn known_day(n: u32) -> (Vec<Value>, Value) {
    let rows = day_rows(20, 1, n);
    let r = call(req(json!({"rows": rows, "boundary": {"last5": [], "last_iso": "2026-12-01T00:00"}})));
    (rows, json!({"last5": r["last5"], "last_iso": r["last_iso"]}))
}

/// Round 3, finding A: also in the minute of the edited or deleted one, the message above the five included.
#[test]
fn a_late_message_in_the_minute_of_an_edited_or_deleted_one_is_new() {
    let (first, boundary) = known_day(8);       // 10:00 .. 10:07, last5 = 10:03 .. 10:07
    for change in ["edit", "delete"] {
        for k in 3..8 {
            for below in [0, 1] {
                let mut rs = first.clone();
                rs.insert(k + below, row(50, 20, k as u32, false, "geç gelen", json!([])));
                let old = k + 1 - below;
                if change == "edit" { rs[old]["text"] = json!("düzeltildi"); } else { rs.remove(old); }
                let r = call(req(json!({"rows": rs, "boundary": boundary})));
                assert!(r["chat"].to_string().contains("geç gelen"), "{change} {k} {below}: {r}");
                // the edited newest message comes again, as before; no other known one does
                let again = (change == "edit" && k == 7) as u64;
                assert_eq!(r["n_new"].as_u64(), Some(1 + again), "{change} {k} {below}: {r}");
            }
        }
    }
    // ... and among those above the five
    let mut rs = first.clone();
    rs.insert(1, row(50, 20, 0, false, "geç gelen", json!([])));
    let r = call(req(json!({"rows": rs, "boundary": boundary})));
    assert_eq!((r["boundary_kind"].as_str(), times(&r)), (Some("hash"), vec!["2026-12-20T10:00".to_string()]), "{r}");
    // all five are gone: the messages above them still mark the place
    let mut rs = first[..3].to_vec();
    rs.push(row(50, 20, 2, false, "geç gelen", json!([])));
    let r = call(req(json!({"rows": rs, "boundary": boundary})));
    assert_eq!((r["boundary_kind"].as_str(), times(&r)), (Some("hash"), vec!["2026-12-20T10:02".to_string()]), "{r}");
    // all known ones are gone: the time of the oldest of the five decides, a message of that minute is new
    let rs = [row(60, 20, 2, false, "daha eski", json!([])), row(50, 20, 3, false, "geç gelen", json!([]))];
    let r = call(req(json!({"rows": rs, "boundary": boundary})));
    assert_eq!((r["boundary_kind"].as_str(), times(&r)), (Some("time"), vec!["2026-12-20T10:03".to_string()]), "{r}");
}

/// Round 3, finding B: the oldest of the five is itself a late one with an old minute, and is edited or deleted.
#[test]
fn known_messages_do_not_come_again_when_the_oldest_one_was_late() {
    let mut first = day_rows(20, 1, 20);
    first.insert(16, row(50, 20, 2, false, "geç gelen", json!([])));
    let r = call(req(json!({"rows": first, "boundary": {"last5": [], "last_iso": "2026-12-01T00:00"}})));
    let boundary = json!({"last5": r["last5"], "last_iso": r["last_iso"]});
    assert_eq!(boundary["last5"][0]["iso"], "2026-12-20T10:02");
    let mut edited = first.clone();
    edited[16]["text"] = json!("düzeltildi");
    let mut deleted = first.clone();
    deleted.remove(16);
    for rs in [edited, deleted] {
        let r = call(req(json!({"rows": rs, "boundary": boundary})));
        assert_eq!((r["state"].as_str(), r["n_new"].as_u64()), (Some("none"), Some(0)), "{r}");
    }
}

/// Round 3, finding C: a photo after midnight above a late text of the day before.
#[test]
fn a_photo_after_midnight_above_a_late_text_does_not_refuse_the_round() {
    let text = |i: u32, day: u32, hm: &str| {
        let mut r = row(i, day, 0, false, &format!("satır {i}"), json!([]));
        r["stamp"] = json!(format!("[{hm}, {day}.12.2026] Naime Xandor: "));
        r["meta"] = json!(hm);
        r
    };
    let known = [text(1, 19, "23:50"), text(2, 19, "23:55")];
    let first = call(req(json!({"rows": known, "boundary": {"last5": [], "last_iso": "2026-12-01T00:00"}})));
    let mut night = photo(3, 0, 5);
    night["divider"] = json!("20.12.2026");
    let rs = [known[0].clone(), known[1].clone(), night, text(4, 19, "23:58")];
    for b in [json!({"last5": first["last5"], "last_iso": first["last_iso"]}), json!({"last5": [], "last_iso": "2026-12-19T23:55"})] {
        let r = call(req(json!({"rows": rs, "boundary": b})));
        assert_eq!((r["state"].as_str(), r["n_new"].as_u64(), r["n_real"].as_u64()), (Some("new"), Some(2), Some(2)), "{r}");
        assert_eq!(times(&r), ["2026-12-20T00:05", "2026-12-19T23:58"], "{r}");
    }
}

/// Round 3, finding D: only photos and no day heading: no row has a date. Without a message to show there is nothing to refuse.
#[test]
fn rows_without_any_date_refuse_the_round() {
    let rs = [photo(1, 10, 1), photo(2, 10, 2)];
    for q in [json!({"boundary": {"last5": [], "last_iso": "2026-12-20T10:00"}}), json!({"select": {}})] {
        let mut q = req(q);
        q["rows"] = json!(rs);
        let r = call(q.clone());
        assert_eq!((r["state"].as_str(), r["reason"].as_str()), (Some("mismatch"), Some("undated")), "{r}");
        assert!(r["chat"].is_null());
        let mut notice = photo(1, 10, 1);
        (notice["system"], notice["media"]) = (json!("Mesajlar uçtan uca şifrelidir"), json!([]));
        for rows in [json!([]), json!([notice])] {
            q["rows"] = rows;
            let r = call(q.clone());
            assert_eq!((r["state"].as_str(), r.get("reason")), (Some("none"), None), "{r}");
        }
    }
}

/// The hash of the row id is a short digest, and a boundary of an earlier version (without it) gives what it gave.
#[test]
fn a_boundary_without_row_hashes_still_works() {
    let (first, boundary) = known_day(8);
    let last5 = boundary["last5"].as_array().unwrap();
    for (i, x) in last5.iter().enumerate() {
        let hex = |v: &Value| v.as_str().map_or(false, |s| s.len() == 16 && s.bytes().all(|c| c.is_ascii_hexdigit()));
        let above: Vec<&Value> = x["above"].as_array().into_iter().flatten().collect();
        assert!(hex(&x["rid"]) && above.len() == if i == 0 { 3 } else { 0 } && above.iter().all(|a| hex(a)), "{x}");
    }
    let plain: Vec<Value> = last5.iter().map(|x| x["sha256"].clone()).collect();
    let dated: Vec<Value> = last5.iter().map(|x| json!({"iso": x["iso"], "sha256": x["sha256"]})).collect();
    let mut late = first.clone();
    late.insert(6, row(50, 20, 5, false, "geç gelen", json!([])));
    let mut edited = first.clone();
    edited[5]["text"] = json!("düzeltildi");
    for (l5, after_edit) in [(plain, 1), (dated, 0), (last5.clone(), 0)] {
        let n = |rows: &[Value]| call(req(json!({"rows": rows, "boundary": {"last5": l5, "last_iso": boundary["last_iso"]}})))["n_new"].as_u64();
        assert_eq!((n(&first), n(&late), n(&edited)), (Some(0), Some(1), Some(after_edit)), "{l5:?}");
    }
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

/// Issue #57: cards, IBANs and the numbers a keyword names have their own label before the leak check runs, which knows
/// digit runs only: it left the bank code of an IBAN, and numbers of six digits (`12-34-56`) altogether.
#[test]
fn cards_ibans_and_named_numbers_are_masked_in_the_tab() {
    let cases = [
        ("Kart no: 4111 1111 1111 1111", "Kart no: [kart]"),
        ("4111 1111 1111 1112 ile öde", "[kart] ile öde"),
        ("IBAN: de89370400440532013000", "IBAN: [iban]"),
        ("IBAN: NL91-ABNA-0417-1643-00", "IBAN: [iban]"),
        ("IBAN: DE90370400440532013000", "IBAN: [iban]"),
        ("TC kimlik no: 100 000 000 78", "TC kimlik no: [tckn]"),
        ("Vergi no: 1234567890", "Vergi no: [no]"),
        ("SSN: 536-22-8145", "SSN: [tckn]"),
        ("National Insurance number: AB 12 34 56 C", "National Insurance number: [tckn]"),
        ("Sort code: 12-34-56", "Sort code: [no]"),
        ("Hesap no: 41270863", "Hesap no: [no]"),
    ];
    for (text, want) in cases {
        let r = call(group_round("Lale Craft", &[text]));
        assert_eq!((r["state"].as_str(), text_of(&r, 0), r["leak"].as_u64()), (Some("new"), want, Some(0)), "{text}: {r}");
        assert!(r.get("cleared").is_none() && r.get("hidden").is_none(), "masked by the rules, not by the check: {text}: {r}");
    }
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

/// Issue #54: short numbers that stand alone on their lines are a column of amounts, not one long number.
#[test]
fn short_numbers_on_separate_lines_stay() {
    for text in ["120\n150\n180", "120\n150\n180\n200", "95\n120\n150", "1200\n1500", "fiyatlar\n120\n150\n180\ntamam", "120\n\n150\n\n180"] {
        let r = call(group_round("Lale Craft", &[text]));
        let want: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
        assert_eq!((r["state"].as_str(), lines_of(&r, 0), r["leak"].as_u64()), (Some("new"), want, Some(0)), "{text:?}: {r}");
        assert!(r.get("cleared").is_none() && r.get("hidden").is_none(), "{text:?}: {r}");
        // the check alone: nothing counted
        let r = wa2md_core::tab::round_uncleared_for_test(&group_round("Lale Craft", &[text])).unwrap();
        assert_eq!((r["state"].as_str(), r["leak"].as_u64()), (Some("new"), Some(0)), "{text:?}: {r}");
    }
}

/// Issue #54, the other side: a phone, identity or card number split over lines stays one number, also when every piece
/// stands alone on its line. Where a column can be either (ten digits or more in pieces of different length, a local
/// number in 3-2-2 or 3-4, a piece with a leading zero or a plus sign, a line with anything else on it), it is masked.
#[test]
fn a_number_split_over_lines_is_still_masked() {
    let cases = ["0532\n123\n45\n67", "532\n123\n45\n67", "532\n123\n4567", "+90\n532\n123\n45\n67", "90\n532\n123\n45\n67",
                 "905\n321\n234\n567", "444\n12\n34", "212\n4567", "4543\n6012\n3456\n7890", "123\n456\n789\n01", "12\n34\n56\n78\n91",
                 "120.\n150.\n180.", "120\n150\n180 4567", "0532 123\n120\n150\n180", "12345\n6789", "95\n120\n150\n1800",
                 // a line above or below a short number changes nothing; the country code anywhere in a column of threes
                 "5\n212\n4567", "1\n444\n12\n34", "444\n12\n34\n5", "444\n1\n234", "123\n45\n6789", "250\n905\n321\n234\n567"];
    for text in cases {
        let r = call(group_round("Lale Craft", &[text]));
        assert_eq!(r["state"], "new", "{text:?}: {r}");
        let digits = lines_of(&r, 0).concat().chars().filter(|c| c.is_ascii_digit()).count();
        assert!(digits == 0 && r["cleared"].as_u64() >= Some(1), "{text:?}: {r}");
    }
}

/// every text line of message `i` after the five greetings (a message has one part per line)
fn lines_of(r: &Value, i: usize) -> Vec<&str> {
    r["chat"]["msgs"][5 + i]["parts"].as_array().into_iter().flatten().filter_map(|p| p[1].as_str()).filter(|t| !t.is_empty()).collect()
}

/// Combining marks and zero width characters do not end a word: nothing of it is left next to the label.
#[test]
fn a_word_is_masked_with_its_marks_and_invisible_characters() {
    for (text, want) in [("pelins\u{327}ah geldi", "[ad] geldi"), ("pelinsu\u{200b}gil geldi", "[ad] geldi"), ("pelinsu\u{2019}ya sor", "[ad]\u{2019}a sor")] {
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

/// A title word without letters is replaced like any other, the rest of the message stays.
#[test]
fn a_title_of_signs_does_not_hide_the_message() {
    let r = call(group_round("🔥🔥🔥 İndirim", &["yarın 10 palet geliyor 🔥🔥🔥"]));
    assert_eq!((r["state"].as_str(), text_of(&r, 0), r["hidden"].as_u64()), (Some("new"), "yarın 10 palet geliyor [başlık]", Some(0)), "{r}");
}

/// Text for a message that is not in the round is an error, also when nothing is new.
#[test]
fn transcripts_without_a_new_message_are_an_error() {
    let q = req(json!({"opts": {"attachments": true}, "boundary": {"last5": [], "last_iso": "2026-12-30T00:00"}, "transcripts": {"1-202612201004-document": {"0": "x"}}}));
    assert_eq!(call(q), json!({"error": "transcripts: no such message or attachment in this round"}));
}

/// What the leak check counts in a transcript is masked like in any text (issue #35).
#[test]
fn a_transcript_is_cleared_too() {
    let mut q = group_round("Lale Craft", &["belge"]);
    q["rows"][5]["media"] = json!([{"kind": "document", "key": null, "mime": "application/pdf", "label": ""}]);
    q["opts"] = json!({"attachments": true});
    let key = key_of(&q, 5);
    q["transcripts"] = json!({key: {"0": "handcraft teklifi\nhttps://www.example.com/p-41234567"}});
    let r = call(q);
    assert_eq!(r["state"], "new", "{r}");
    let parts = r["chat"]["msgs"][5]["parts"].as_array().unwrap();
    assert_eq!(parts.last().unwrap(), &json!(["transcript", "[başlık] teklifi\nhttps://www.example.com/p-[no]", 0]));
}
