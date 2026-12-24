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
    let same = ["0532 TL 15:00", "saat 15:00 0532", "tutar 0532 15:00", "sipariş 0532 111 15:00", "sipariş no 10532 111 22 33 15:00",
                "ref SP-05321112233 15:00", "takip #05321112233 15:00", "fiyat 3.05321112233 15:00", "tutar 1500 TL 15:00",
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

/// One message (its quote, its text) as a web round with the English pack alone -> (state, the text parts, one per line)
fn web_en(quote: Option<&str>, text: &str) -> (String, String) {
    let row = json!({"id": "3EB0000000000001", "system": null, "out": false, "stamp": "[10:01, 20.12.2026] Orhan Plimm: ",
                     "meta": "10:01", "author": "Orhan Plimm", "text": text, "quote": quote, "deleted": false, "forwarded": false,
                     "media": [], "divider": null});
    let r = call(json!({"op": "tab_round", "rows": [row], "chat": "Deneme Grubu", "today": "2026-12-21", "lang": "en",
                        "packs": ["en"], "opts": {}, "select": {}}));
    assert!(r["error"].is_null(), "{quote:?} {text:?}: {r}");
    let out = r["chat"]["msgs"][0]["parts"].as_array()
        .map(|a| a.iter().filter_map(|p| p[1].as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default();
    println!("web59 {quote:?} {text:?} -> {} {out:?}", r["state"]);
    (r["state"].as_str().unwrap_or("").to_string(), out)
}

/// Digits in front of the number that the shape's own guard does not see (a hidden character, a mark, six and more blanks,
/// the line or the quote above): the leak check reads the phone label as digits (issue #62) and clears them with it.
#[test]
fn a_web_round_clears_the_digits_in_front_that_the_guard_does_not_see() {
    let cases = [
        (None, "1234567\u{200b} 0532 111 22 33 15:00"),
        (None, "1234567      0532 111 22 33 15:00"),
        (None, "1234567       0532 111 22 33 15:00"),
        (None, "1234567\u{301} 0532 111 22 33 15:00"),
        (None, "1234567\u{fe0f} 0532 111 22 33 15:00"),
        (None, "123456\n\u{200b}0532 111 22 33 15:00"),
        (Some("123456"), "\u{200b}0532 111 22 33 15:00"),
    ];
    let mut wrong = Vec::new();
    for (quote, text) in cases {
        let (state, out) = web_en(quote, text);
        // up to the last label nothing but labels: a digit there is one of the run in front (or of the number)
        let clear = out.rsplit_once(']').map_or(false, |(front, _)| !front.chars().any(|c| c.is_numeric()));
        if state != "new" || !clear {
            wrong.push(format!("{quote:?} {text:?}: {state} {out:?}"));
        }
    }
    assert!(wrong.is_empty(), "digits in front of the number readable:\n{}", wrong.join("\n"));
}

/// The cost in a web round with the English pack, as it is: the digits directly beside the number are cleared with it
/// (issue #62), so a count goes whole, also one that can be sensitive; of a time only the part away from the number stays,
/// and digits behind a word or a sign that no digit run crosses stay (`ABC-123`)
#[test]
fn a_web_round_clears_a_count_beside_the_number() {
    for (text, want) in [("0532 111 22 33 123 cvv", "[phone] [number] cvv"), ("0532 111 22 33 34 ABC-123", "[phone] [number] ABC-123"),
                         ("0532 111 22 33 15:00", "[phone] [number]:00"), ("0532 111 22 33 5 kişi", "[phone] [number] kişi"),
                         ("0532 111 22 33 250 koli", "[phone] [number] koli"), ("15:00 0532 111 22 33", "15:[number] [phone]"),
                         ("15:00 0532 111 22 33 16:00", "15:[number] [phone] [number]:00")] {
        assert_eq!(web_en(None, text), ("new".to_string(), want.to_string()), "{text:?}");
    }
}
