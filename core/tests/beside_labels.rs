//! Issue #62: in the web round the rest of a raw digit run stays masked when a rule wrote a label over a part of it.
//! The leak check reads every label that stands where digits stood as digits (`tab::digit_labels`, `LeakRx::beside`), so
//! what is left of the run beside the label is a find, as the whole run was one before the rule took its part.
//! The generated comparison of the same class is the shared only-adds test of #61 (not yet on main). Invented numbers only.

mod common;

use common::call;
use serde_json::{json, Value};

/// A group of five that greets, then one message of the first member: its quote (a part above the text) and its text
fn round(lang: &str, quote: Option<&str>, text: &str) -> Value {
    round_then(lang, quote, text, &[])
}

/// `round`, and after it further messages of the second member (each a message of its own)
fn round_then(lang: &str, quote: Option<&str>, text: &str, then: &[&str]) -> Value {
    let who = ["Naime Xandor", "Pelin Sönmez", "Vexlar Zorblat", "Tavro Kaplo", "Qwyrtle Dorn"];
    let mut rows: Vec<Value> = who.iter().enumerate().map(|(i, w)| {
        json!({"id": format!("3EB0{i:012}"), "system": null, "out": false, "stamp": format!("[10:{i:02}, 20.12.2026] {w}: "), "meta": "10:00",
               "author": w, "text": "selam", "quote": null, "deleted": false, "forwarded": false, "media": [], "divider": null})
    }).collect();
    rows.push(json!({"id": "3EB0000000000005", "system": null, "out": false, "stamp": format!("[10:05, 20.12.2026] {}: ", who[0]),
                     "meta": "10:00", "author": who[0], "text": text, "quote": quote, "deleted": false, "forwarded": false, "media": [],
                     "divider": null}));
    for (i, t) in then.iter().enumerate() {
        rows.push(json!({"id": format!("3EB0{:012}", 6 + i), "system": null, "out": false, "stamp": format!("[10:{:02}, 20.12.2026] {}: ", 6 + i, who[1]),
                         "meta": "10:00", "author": who[1], "text": t, "quote": null, "deleted": false, "forwarded": false, "media": [],
                         "divider": null}));
    }
    call(json!({"op": "tab_round", "rows": rows, "chat": "Lale Craft", "today": "2026-12-21", "lang": lang, "packs": [lang], "opts": {},
                "select": {}}))
}

/// The text parts of the sixth message, one per line
fn shown(r: &Value) -> String {
    shown_at(r, 5)
}

fn shown_at(r: &Value, i: usize) -> String {
    r["chat"]["msgs"][i]["parts"].as_array().map(|a| a.iter().filter_map(|p| p[1].as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default()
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
    // (a word between them keeps it: `3 koli`)
    for (text, want) in [("0532 111 22 33 150", "[telefon] [no]"), ("150 0532 111 22 33", "[no] [telefon]"),
                         ("3 koli 0532 111 22 33", "3 koli [telefon]"), ("1. 0532 111 22 33", "[no]. [telefon]"),
                         ("0532 111 22 33 / 150 TL", "[telefon] / [no] TL"), ("0532 111 22 33\n120\n150\n180", "[telefon]\n[no]\n[no]\n[no]"),
                         ("18:30 0532 111 22 33", "18:[no] [telefon]")] {
        let r = round("tr", None, text);
        println!("cost62 {text:?} -> {} {:?} cleared {} hidden {}", r["state"], shown(&r), r["cleared"], r["hidden"]);
        assert_eq!((r["state"].as_str(), shown(&r).as_str()), (Some("new"), want), "{text:?}: {r}");
    }
}

/// A phone in one message and a column of amounts in the next: a run does not cross from one message into another
#[test]
fn a_column_of_amounts_in_the_message_after_a_phone_stays() {
    for phone in ["0532 111 22 33", "07700 900123"] {
        let r = round_then("tr", None, phone, &["120\n150\n180", "150"]);
        println!("apart62 {phone:?} -> {} {:?} {:?} {:?} cleared {}", r["state"], shown_at(&r, 5), shown_at(&r, 6), shown_at(&r, 7), r["cleared"]);
        assert_eq!((r["state"].as_str(), shown_at(&r, 5).as_str(), shown_at(&r, 6).as_str(), shown_at(&r, 7).as_str()),
                   (Some("new"), "[telefon]", "120\n150\n180", "150"), "{phone:?}: {r}");
        assert!(r.get("cleared").is_none() && r.get("hidden").is_none(), "{phone:?}: {r}");
    }
}

/// Every other label of the list: the digits of the run beside it are cleared (pack tr)
#[test]
fn the_rest_of_a_run_beside_each_label_of_the_list_is_masked() {
    for (text, label) in [("TR12 0006 2000 0001 2345 6789 01 150", "[iban]"), ("34 ABC 123 2019", "[plaka]"), ("10000000146 55", "[tckn]"),
                          ("doğrulama kodu: 482193 55", "[kod]"), ("şifre: 4821 123456", "[parola]")] {
        let r = round("tr", None, text);
        let out = shown(&r);
        println!("label62 {text:?} -> {} {out:?} cleared {} hidden {}", r["state"], r["cleared"], r["hidden"]);
        assert!(r["state"] == "new" && out.contains(label) && !out.chars().any(|c| c.is_ascii_digit()), "{text:?} ({label}): {out:?}");
    }
}

/// A removed tracking parameter between digits and a label (review round 2): no digit is readable that main (35325ae)
/// masks. Beside a location main clears the digits, so the removal leaves no sign between them that would end the run.
/// Beside the other labels main shows the digits; there the `?` of the parameter may stay, and nothing else differs.
#[test]
fn a_removed_parameter_before_a_label_opens_no_digit() {
    let mut bad = Vec::new();
    for (behind, main, sign) in [("41.0082, 28.9784", "https://ornek.com/ilan/[no] [konum]", false),
                                 ("0532 111 22 33", "https://ornek.com/ilan/48213 [telefon]", true),
                                 ("10000000146", "https://ornek.com/ilan/48213 [tckn]", true),
                                 ("34 ABC 123", "https://ornek.com/ilan/48213 [plaka]", true)] {
        let text = format!("https://ornek.com/ilan/48213?fbclid=abc {behind}");
        let r = round("tr", None, &text);
        let out = shown(&r);
        println!("param62 {text:?} -> {} {out:?} main {main:?}", r["state"]);
        if r["state"] != "new" || out != main && !(sign && out == main.replace("48213 ", "48213? ")) {
            bad.push(format!("{text:?} -> {out:?}, main {main:?}"));
        }
    }
    assert!(bad.is_empty(), "less is masked than on main:\n{}", bad.join("\n"));
}

/// The password label stands for digits too: a token of digits is taken as a password, the digits behind it are the rest
/// of the run (review round 1)
#[test]
fn the_rest_of_a_run_beside_a_password_is_masked() {
    all_masked(&[(None, "şifre: 4821 123456".to_string()), (None, "password: 482193 1234".to_string()),
                 (None, "şifre: 4821\n123456".to_string())]);
}

/// Is `line` a person label of the engine with its number, then the phone label and nothing else?
fn label_and_phone(line: &str) -> bool {
    line.strip_prefix("Kişi ").and_then(|x| x.strip_suffix(" [telefon]")).map_or(false, |n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// The number of a person label that the engine wrote is no digit of the chat: it stays beside a phone (review round
/// 1), for a participant and for a name of the dictionary that is no participant, in a list of contacts too
#[test]
fn the_number_of_a_label_the_engine_wrote_stays_beside_a_phone() {
    for text in ["Pelin 0532 111 22 33", "Mehmet 0532 111 22 33", "Pelin 0532 111 22 33\nTavro 0533 222 33 44\nVexlar 0544 333 44 55",
                 "Pelin 07700 900123\nMehmet 0533 222 33 44\nZeynep 0544 333 44 55"] {
        let r = round("tr", None, text);
        let out = shown(&r);
        println!("person62 {text:?} -> {} {out:?} cleared {}", r["state"], r["cleared"]);
        assert!(r["state"] == "new" && out.lines().count() == text.lines().count() && out.lines().all(label_and_phone), "{text:?}: {out:?}");
        assert!(r.get("cleared").is_none() && r.get("hidden").is_none(), "{text:?}: {r}");
    }
    let r = round("tr", None, "Pelin'in numarası 0532 111 22 33");
    let out = shown(&r);
    println!("person62 suffix -> {} {out:?} cleared {}", r["state"], r["cleared"]);
    assert!(r["state"] == "new" && out.starts_with("Kişi ") && out.ends_with(" numarası [telefon]") && !out.contains("[no]"), "{out:?}");
    // the number stays, the digits of the chat beside it go
    let r = round("tr", None, "Pelin 150 0532 111 22 33");
    let out = shown(&r);
    println!("person62 amount -> {} {out:?} cleared {}", r["state"], r["cleared"]);
    assert!(r["state"] == "new" && out.starts_with("Kişi ") && out.ends_with(" [no] [telefon]") && !out.contains("150"), "{out:?}");
}

/// A number that somebody TYPED behind the label word is a number of the chat: no number the engine gave (it numbers its
/// labels from 1 without a gap), so it is cleared beside a phone as it is beside a location (#56, review round 1)
#[test]
fn a_typed_number_behind_the_label_word_is_cleared_beside_a_phone() {
    // the label word of the pack (with the other pack's word the engine takes `Person` for a name beside a phone and
    // gives it a label of its own)
    let mut bad = Vec::new();
    for (lang, words) in [("tr", ["Kişi ", "Kişi-"]), ("en", ["Person ", "Person-"])] {
        for word in words {
            // (`3` and `1` are numbers the engine gives in this chat of five; typed, they are numbers of the chat)
            for n in ["5550147", "555014", "99", "07", "0", "3", "1"] {
                bad.extend(nothing_readable(lang, None, &format!("{word}{n} 0532 111 22 33")).err());
                bad.extend(nothing_readable(lang, None, &format!("{word}{n}\n07700 900123")).err());
            }
        }
    }
    assert!(bad.is_empty(), "a typed number behind the label word is readable beside a phone:\n{}", bad.join("\n"));
}

