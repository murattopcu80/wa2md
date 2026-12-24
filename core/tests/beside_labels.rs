//! Issue #62: in the web round the rest of a raw digit run stays masked when a rule wrote a label over a part of it.
//! The leak check reads every label that stands where digits stood as digits (`tab::digit_labels`, `LeakRx::beside`), so
//! what is left of the run beside the label is a find, as the whole run was one before the rule took its part.
//! The generated comparison of the same class is `phone_rest_6` in tests/only_adds.rs. Invented numbers only.

mod common;

use common::call;
use serde_json::{json, Value};

/// A group of five that greets, then one message of the first member: its quote (a part above the text) and its text
fn round(lang: &str, quote: Option<&str>, text: &str) -> Value {
    let who = ["Naime Xandor", "Pelin Sönmez", "Vexlar Zorblat", "Tavro Kaplo", "Qwyrtle Dorn"];
    let mut rows: Vec<Value> = who.iter().enumerate().map(|(i, w)| {
        json!({"id": format!("3EB0{i:012}"), "system": null, "out": false, "stamp": format!("[10:{i:02}, 20.12.2026] {w}: "), "meta": "10:00",
               "author": w, "text": "selam", "quote": null, "deleted": false, "forwarded": false, "media": [], "divider": null})
    }).collect();
    rows.push(json!({"id": "3EB0000000000005", "system": null, "out": false, "stamp": format!("[10:05, 20.12.2026] {}: ", who[0]),
                     "meta": "10:00", "author": who[0], "text": text, "quote": quote, "deleted": false, "forwarded": false, "media": [],
                     "divider": null}));
    call(json!({"op": "tab_round", "rows": rows, "chat": "Lale Craft", "today": "2026-12-21", "lang": lang, "packs": [lang], "opts": {},
                "select": {}}))
}

/// The text parts of the sixth message, one per line
fn shown(r: &Value) -> String {
    r["chat"]["msgs"][5]["parts"].as_array().map(|a| a.iter().filter_map(|p| p[1].as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default()
}

/// The round goes out and no digit of the message is readable
fn nothing_readable(lang: &str, quote: Option<&str>, text: &str) -> Result<(), String> {
    let r = round(lang, quote, text);
    let out = shown(&r);
    println!("beside62 [{lang}] {quote:?} {text:?} -> {} {out:?} cleared {} hidden {}", r["state"], r["cleared"], r["hidden"]);
    if r["state"] == "new" && !out.is_empty() && !out.chars().any(|c| c.is_ascii_digit()) {
        return Ok(());
    }
    Err(format!("[{lang}] {quote:?} {text:?} -> {} {out:?}", r["state"]))
}

fn all_masked(cases: &[(Option<&str>, String)]) {
    let bad: Vec<String> = ["tr", "en"].iter().flat_map(|lang| cases.iter().filter_map(|(q, t)| nothing_readable(lang, *q, t).err())).collect();
    assert!(bad.is_empty(), "digits of a raw run readable beside a label:\n{}", bad.join("\n"));
}

/// The lines of the issue: the UK mobile takes its part of the run, the rest was readable
#[test]
fn the_rest_of_a_run_beside_a_uk_mobile_is_masked() {
    all_masked(&[(None, "07700 900123 0532".to_string()), (None, "0123 07700 900123".to_string())]);
}

/// One to six digits behind a UK mobile: too few to be a number on their own
#[test]
fn one_to_six_digits_behind_a_uk_mobile_are_masked() {
    let cases: Vec<(Option<&str>, String)> = (1..=6).map(|n| (None, format!("07700 900123 {}", &"539146"[..n]))).collect();
    all_masked(&cases);
}

/// The same behind a Turkish mobile (pack tr; with pack en the leak check clears the whole run)
#[test]
fn one_to_six_digits_behind_a_turkish_mobile_are_masked() {
    let cases: Vec<(Option<&str>, String)> = (1..=6).map(|n| (None, format!("0532 111 22 33 {}", &"539146"[..n]))).collect();
    all_masked(&cases);
}

/// The run goes on in the next line: a line is a text of its own for the engine, one run for the check
#[test]
fn digits_on_the_line_under_a_phone_are_masked() {
    all_masked(&[(None, "07700 900123\n0532 11".to_string()), (None, "0532 111 22 33\n4417".to_string()),
                 (None, "0532 11\n07700 900123".to_string())]);
}

/// A zero-width space between the phone and the digits hides nothing
#[test]
fn digits_behind_a_hidden_character_and_a_phone_are_masked() {
    all_masked(&[(None, "07700 900123 \u{200b}0532".to_string()), (None, "07700 900123\u{200b} 0532".to_string()),
                 (None, "0532 111 22 33 \u{200b}4417".to_string())]);
}

/// The phone in the quote above the text, the digits in the text, and the other way round
#[test]
fn digits_under_a_quoted_phone_are_masked() {
    all_masked(&[(Some("07700 900123"), "0532 11".to_string()), (Some("0532 11"), "07700 900123".to_string()),
                 (Some("0532 111 22 33"), "4417".to_string())]);
}

/// What the wider reading costs, and what it leaves alone. Printed for the log; the asserted part is what must hold.
#[test]
fn what_the_reading_costs_and_what_it_leaves() {
    // a column of amounts (issue #54) without a label: the reply of main, no clearing step at all
    for text in ["120\n150\n180", "120\n150\n180\n200", "95\n120\n150", "1200\n1500", "fiyatlar\n120\n150\n180\ntamam"] {
        let r = round("tr", None, text);
        println!("amounts54 {text:?} -> {} {:?} leak {} cleared {} hidden {}", r["state"], shown(&r), r["leak"], r["cleared"], r["hidden"]);
        assert_eq!((r["state"].as_str(), shown(&r).as_str(), r["leak"].as_u64()), (Some("new"), text, Some(0)), "{text:?}");
        assert!(r.get("cleared").is_none() && r.get("hidden").is_none(), "{text:?}: {r}");
    }
    // a phone label with nothing of a run beside it: the message is what it was
    for (text, kept) in [("ara 0532 111 22 33 hemen", ""), ("0532 111 22 33", ""), ("0532 111 22 33 hemen ara, 150 TL geldi", "150"),
                         ("saat 18:30 gibi ara: 0532 111 22 33", "18:30")] {
        let r = round("tr", None, text);
        println!("alone62 {text:?} -> {} {:?} cleared {}", r["state"], shown(&r), r["cleared"]);
        assert!(r["state"] == "new" && shown(&r).contains("[telefon]") && shown(&r).contains(kept), "{text:?}: {r}");
        assert!(r.get("cleared").is_none() && r.get("hidden").is_none(), "{text:?}: {r}");
    }
    // the cost: a short number that only blanks or signs part from a phone is taken for the rest of its run
    for text in ["0532 111 22 33 150", "150 0532 111 22 33", "3 koli 0532 111 22 33", "1. 0532 111 22 33", "0532 111 22 33 / 150 TL",
                 "0532 111 22 33\n120\n150\n180", "Pelin 0532 111 22 33", "18:30 0532 111 22 33", "TR12 0006 2000 0001 2345 6789 01 150"] {
        let r = round("tr", None, text);
        println!("cost62 {text:?} -> {} {:?} cleared {} hidden {}", r["state"], shown(&r), r["cleared"], r["hidden"]);
        assert_eq!(r["state"], "new", "{text:?}: {r}");
    }
}

/// The generated chats of #61 for the phone shapes of #6, with no finding left out
#[test]
fn phone_rest_only_adds_also_beside_its_label() {
    use common::only_adds::{only_adds, Seeds, PHONE07};
    only_adds("phone_rest (#6) without the filter of #62", wa2md_core::engine::patterns::phone_rest_off_for_test, Seeds::new(&[
        "07700 900123", "07700900123", "07700 900 123", "0770 090 0123", "077 0090 0123", "(07700) 900123", "07911\u{2013}234568",
        "07700\u{a0}900123", "071 {}", "0730 {}", "0712 {}", "07700 {}", "(0771) {}", "07700 900 {}", "{} 07700 900123",
        "07700 900123 {}", "Sipariş {} 07700 900123", "Ref {} 07700900123",
    ], PHONE07));
}
