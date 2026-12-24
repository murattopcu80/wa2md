//! Issue #59: a Turkish mobile number with a time or a count behind it is masked with every pack selection, also with the
//! English pack alone. That the shape only adds masks is compared in tests/uk_mobile.rs. All numbers are invented.

use serde_json::{json, Value};

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

/// One message with this text in a chat of the selection (labels in English) -> the masked text
fn masked(packs: &[&str], text: &str) -> String {
    assert!(call(json!({"op": "config", "lang": "en", "packs": packs, "pinned": null, "missing": []}))["error"].is_null());
    let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": [{"s": "Orhan Plimm", "l": [text]}],
                        "chat_no": 1, "group": true, "no_media": true}));
    assert!(r["error"].is_null(), "{r}");
    r["msgs"][0]["parts"][0][1].as_str().expect("text part").to_string()
}

const SELECTIONS: [&[&str]; 3] = [&["en"], &["tr"], &["tr", "en"]];

/// Every wrong line of (text, wanted) for the selections
fn check(selections: &[&[&str]], table: &[(&str, &str)]) {
    let mut wrong = Vec::new();
    for packs in selections {
        for (text, want) in table {
            let got = masked(packs, text);
            if got != *want {
                wrong.push(format!("{packs:?} {text:?}: {got:?}, expected {want:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn a_turkish_mobile_before_a_time_is_masked_with_every_selection() {
    check(&SELECTIONS, &[
        ("0532 111 22 33 15:00", "[phone] 15:00"),
        ("05321112233 15:00", "[phone] 15:00"),
        ("(0532) 111 22 33 15:00", "[phone] 15:00"),
        ("0532-111-22-33 9:30", "[phone] 9:30"),
        ("0532 111 22 33 15.00 olur", "[phone] 15.00 olur"),
        ("15:00 0532 111 22 33 16:00", "15:00 [phone] 16:00"),
    ]);
}

#[test]
fn a_turkish_mobile_before_a_count_is_masked_with_every_selection() {
    check(&SELECTIONS, &[("0532 111 22 33 5 kişi", "[phone] 5 kişi"), ("0532 111 22 33 250 koli", "[phone] 250 koli")]);
}

/// What stands beside the number is a label by the time the shape is read: another phone, a person with a number
#[test]
fn a_turkish_mobile_beside_a_label_is_masked() {
    check(&[&["en"]], &[("0532 111 22 33 +44 7911 234568", "[phone] [phone]")]);
    for packs in SELECTIONS {
        let got = masked(packs, "John Zorvan 0532 111 22 33 15:00");
        assert!(got.ends_with(" [phone] 15:00") && !got.contains("Zorvan"), "{packs:?}: {got:?}");
    }
}

/// No phone today, no phone with the shape
#[test]
fn other_numbers_before_a_time_stay() {
    let same = ["0532 TL 15:00", "saat 15:00 0532", "tutar 0532 15:00", "sipariş 0532 111 22 15:00", "sipariş no 10532 111 22 33 15:00",
                "ref SP-05321112233 15:00", "takip #05321112233 15:00", "oran 3.05321112233 15:00", "tutar 1500 TL 15:00",
                "kod A05321112233 15:00"];
    check(&[&["en"]], &same.map(|t| (t, t)));
    check(&[&["tr"], &["tr", "en"]], &same[..4].iter().map(|t| (*t, *t)).collect::<Vec<_>>());
}

/// The UK shape is read in the same pass: a Turkish number that ends inside a UK one must not take its head and leave its
/// last digits
#[test]
fn the_uk_number_behind_keeps_its_tail() {
    for (text, tail) in [("0532 077 0090 0123 mi", "0123"), ("0532 111 0770 090 0123 mi", "090 0123")] {
        let got = masked(&["en"], text);
        assert!(!got.contains(tail), "{text:?}: {got:?}");
    }
}
