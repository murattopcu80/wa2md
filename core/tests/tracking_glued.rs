//! Issue #64: a word glued to the value of a tracking parameter goes with the value. The removal ended at the first
//! character that is none of such a value, which can stand in the middle of a word (`igsh=abc125DENİZ`): the ASCII head of
//! the word went with the parameter, and its rest stayed readable, where the masking alone gives the leak check of the web
//! round the whole word to clear. Invented links, names and values only.

use serde_json::{json, Value};

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

/// The reply of a masked tab round: one row per (author, text)
fn round(lang: &str, packs: &[&str], rows: &[(&str, &str)]) -> Value {
    let rows: Vec<Value> = rows.iter().enumerate().map(|(i, (who, t))| {
        json!({"id": format!("3EB0{i:012}"), "system": null, "out": false, "stamp": format!("[10:{i:02}, 20.12.2026] {who}: "),
               "meta": format!("10:{i:02}"), "author": who, "text": t, "quote": null, "deleted": false,
               "forwarded": false, "media": [], "divider": null})
    }).collect();
    call(json!({"op": "tab_round", "rows": rows, "chat": "Deneme Grubu", "today": "2026-12-21", "lang": lang, "packs": packs,
                "opts": {}, "select": {}}))
}

fn texts(r: &Value) -> Vec<String> {
    let msgs = r["chat"]["msgs"].as_array().unwrap_or_else(|| panic!("no chat: {r}"));
    msgs.iter().map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect()
}

/// One message on the file path with the Turkish pack
fn one(text: &str) -> String {
    assert!(call(json!({"op": "config", "lang": "tr", "packs": ["tr"], "pinned": null, "missing": []}))["error"].is_null());
    let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": [{"s": "Naime Xandor", "p": [["text", text]]}], "chat_no": 1,
                        "code": null, "extra": null, "group": true, "no_media": true}));
    assert!(r["error"].is_null(), "{r}");
    r["msgs"][0]["parts"][0][1].as_str().unwrap().to_string()
}

/// The rows of the issue and of the shared comparison (web round): (participant who sends `selam`, text of the other
/// participant, the rest of the name that was readable)
const ROWS: [(&str, &str, &str); 6] = [
    ("Deniz Çelik", "https://www.example.com/a\u{ff1f}igsh=abc125DENİZ ÇELİK", "İZ"),
    ("Deniz Çelik", "https://www.example.com/a?igsh=DENİZ", "İZ"),
    ("Deniz Çelik", "https://www.example.com/a?igsh=abc12-DENİZ ÇELİK", "İZ"),
    ("Ayşe Yılmaz", "https://example.com/s?igsh=AYŞE YILMAZ", "ŞE"),
    ("Ayşe Yılmaz", "Rev Karako\u{e7} https://example.com/s?gclid=12_Ay\u{15f}\u{ad}e y\u{131}lmaz_velmor", "\u{15f}\u{ad}e"),
    ("Ayşe Yılmaz", "https://example.com/s?igsh=abcAY\u{200b}ŞE geldi", "ŞE"),
];

#[test]
fn the_rest_of_a_name_glued_to_a_value_is_not_readable_in_the_web_round() {
    let mut wrong = Vec::new();
    for packs in [&["tr"][..], &["en"], &["tr", "en"]] {
        for lang in ["tr", "en"] {
            for (who, text, rest) in ROWS {
                let rows = [(who, "selam"), ("Naime Xandor", text)];
                wa2md_core::engine::tracking::off_for_test(true);
                let off = round(lang, packs, &rows);
                wa2md_core::engine::tracking::off_for_test(false);
                let on = round(lang, packs, &rows);
                assert_eq!(off["state"], "new", "{off}");
                assert_eq!(on["state"], "new", "the round goes out without the removal, so with it too: {on}");
                let (off, on) = (texts(&off).remove(1), texts(&on).remove(1));
                // the test sees: the masking alone leaves nothing of the name
                assert!(!off.contains(rest), "{packs:?} {lang} {text:?}: the masking alone shows {off:?}");
                if on.contains(rest) {
                    wrong.push(format!("{packs:?} {lang} {text:?}\n    removal off {off:?}\n    removal on  {on:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "the rest of a name is readable behind a removed parameter in {} rounds:\n{}", wrong.len(), wrong.join("\n"));
}

/// The word goes as a whole, also on the file path; what is no part of the word stays as before, and so does a link that
/// starts in it
#[test]
fn the_glued_word_goes_with_the_value() {
    let cases = [
        ("https://example.com/s?igsh=abc\u{130}Z bak", "https://example.com/s bak"),
        ("https://example.com/s?igsh=abc\u{e7}ar\u{15f}\u{131}: bak", "https://example.com/s: bak"),
        ("https://example.com/s?a=1&igsh=abc\u{e7}ar\u{15f}\u{131}, bak", "https://example.com/s?a=1, bak"),
        ("https://example.com/s?igsh=abc\u{130}Zhttps://example.org/x", "https://example.com/shttps://example.org/x"),
        // no value, or a query that goes on: the parameter stays as before
        ("https://example.com/s?igsh=\u{130}Z bak", "https://example.com/s?igsh=\u{130}Z bak"),
        ("https://example.com/s?igsh=abc\u{130}Z&b=2", "https://example.com/s?igsh=abc\u{130}Z&b=2"),
        // other text than a word stays (tests/tracking.rs, `text_glued_to_the_value_stays`)
        ("https://example.com/s?igsh=abc\u{2013}\u{130}Z bak", "https://example.com/s\u{2013}\u{130}Z bak"),
    ];
    let wrong: Vec<String> = cases.iter().map(|(i, want)| (i, want, one(i))).filter(|(_, want, got)| **want != got)
        .map(|(i, want, got)| format!("{i:?}\n    want {want:?}\n    got  {got:?}")).collect();
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

/// A mask in the glued word stays: the removal ends before it, as it ends before a mask behind the value
#[test]
fn a_mask_in_the_glued_word_stays() {
    for text in ["https://example.com/s?igsh=abc\u{130}Z0532 000 00 00 bak", "https://example.com/s?igsh=abc\u{130}Znaime@ornek.com bak",
                 "https://example.com/s?igsh=abc\u{130}ZXandor bak"] {
        wa2md_core::engine::tracking::off_for_test(true);
        let off = one(text);
        wa2md_core::engine::tracking::off_for_test(false);
        let on = one(text);
        let labels = |s: &str| ["[telefon]", "[e-posta]", "Ki\u{15f}i 1"].iter().map(|l| s.matches(l).count()).collect::<Vec<_>>();
        assert_eq!(labels(&on), labels(&off), "{text:?}: {off:?} -> {on:?}");
        let mut rest = off.chars();
        assert!(on.chars().all(|x| rest.any(|y| x == y)), "not the masked text with characters taken out: {off:?} -> {on:?}");
        assert!(!on.contains("\u{130}Z"), "{text:?}: {on:?}");
    }
}
