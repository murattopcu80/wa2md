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

/// The reply of a masked tab round of the chat `title`
fn round_of(title: &str, lang: &str, packs: &[&str], rows: &[(&str, &str)]) -> Value {
    let rows: Vec<Value> = rows.iter().enumerate().map(|(i, (who, t))| {
        json!({"id": format!("3EB0{i:012}"), "system": null, "out": false, "stamp": format!("[10:{i:02}, 20.12.2026] {who}: "),
               "meta": format!("10:{i:02}"), "author": who, "text": t, "quote": null, "deleted": false,
               "forwarded": false, "media": [], "divider": null})
    }).collect();
    call(json!({"op": "tab_round", "rows": rows, "chat": title, "today": "2026-12-21", "lang": lang, "packs": packs,
                "opts": {}, "select": {}}))
}

/// The rows of review round 1 and of issue #67: (chat title, participant who sends `selam`, text of the other participant,
/// what must not be readable, `main`: the round without the change hides it (else: the round without the removal does))
const CUT_FINDS: [(&str, &str, &str, &str, bool); 16] = [
    // finding 1: digits glued behind a name
    ("Deneme Grubu", "Şule Öztürk", "https://example.com/s?igsh=abcŞULE1987 geldi", "1987", false),
    ("Deneme Grubu", "Şule Öztürk", "https://example.com/s?igsh=abcŞule4821", "4821", false),
    ("Deneme Grubu", "Şule1987", "https://example.com/s?igsh=abcŞule1987", "1987", false),
    // finding 2: the second word of a name with two letters, a title with digits
    ("Deneme Grubu", "Şule Öz", "https://example.com/s?igsh=abcŞule Öz geldi", "Öz", false),
    ("Deneme Grubu", "Özlem Ak", "https://example.com/s?igsh=abcÖzlem Ak geldi", "Ak", false),
    ("Deneme Grubu", "Çağ Su", "https://example.com/s?igsh=abcÇağ Su geldi", "Su", false),
    ("Deneme Grubu", "Şu Li", "https://example.com/s?igsh=abcŞu Li geldi", "Li", false),
    ("Çam 34", "Deniz Çelik", "https://example.com/s?igsh=abcÇam 34 geldi", "34", false),
    // finding 3: text of the link that main's round cleared together with the rest of a name
    ("Deneme Grubu", "Şule Öztürk", "https://example.com/s?tel=532111&igsh=abcŞULE", "532111", true),
    ("Deneme Grubu", "Şule Öztürk", "https://example.com/s?ad=zorvan&igsh=abcŞULE", "zorvan", true),
    ("Deneme Grubu", "Şule Öztürk", "https://example.com/532?igsh=abcŞULE 111 2233", "532", true),
    ("Deneme Grubu", "Şule Öztürk", "https://example.com/ilan/48213?igsh=abcŞULE", "48213", true),
    // issue #67: the rest of a digit run behind a removed value
    ("Deneme Grubu", "Deniz Çelik", "https://example.com/a?igsh=12 34567", "34567", false),
    ("Deneme Grubu", "Deniz Çelik", "https://example.com/s?igsh=07700/900/123", "900", false),
    ("Deneme Grubu", "Deniz Çelik", "https://example.com/a?igsh=12\n34567", "34567", false),
    ("Deneme Grubu", "Deniz Çelik", "https://example.com/s?igsh=abc12&fbclid=abc34 07700 9", "07700", false),
];

/// Review round 1 (findings 1 to 3) and issue #67: a find of the leak check that a removal cuts is cleared as a whole.
/// What the round without the removal hides, and what the round before this change hid, is not readable.
#[test]
fn a_find_that_a_removal_cuts_is_cleared_as_a_whole() {
    let (mut wrong, mut seen) = (Vec::new(), 0);
    for packs in [&["tr"][..], &["en"], &["tr", "en"]] {
        for lang in ["tr", "en"] {
            for (title, who, text, rest, main) in CUT_FINDS {
                let rows = [(who, "selam"), ("Naime Xandor", text)];
                if main {
                    wa2md_core::engine::tracking::glued_word_off_for_test(true);
                } else {
                    wa2md_core::engine::tracking::off_for_test(true);
                }
                let off = round_of(title, lang, packs, &rows);
                wa2md_core::engine::tracking::glued_word_off_for_test(false);
                wa2md_core::engine::tracking::off_for_test(false);
                let on = round_of(title, lang, packs, &rows);
                assert_eq!(off["state"], "new", "{off}");
                assert_eq!(on["state"], "new", "the round goes out without the change, so with it too: {on}");
                let (off, on) = (texts(&off).remove(1), texts(&on).remove(1));
                // the test sees: the other side leaves nothing of it
                assert!(!off.contains(rest), "{packs:?} {lang} {text:?}: the other side shows {off:?}");
                seen += 1;
                if on.contains(rest) {
                    wrong.push(format!("{packs:?} {lang} {who:?} {text:?}\n    {} {off:?}\n    now {on:?}", if main { "main" } else { "removal off" }));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "a cut find is readable in {} of {seen} rounds:\n{}", wrong.len(), wrong.join("\n"));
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
        // the digits at its end stay: a number can go on behind them
        ("https://example.com/s?igsh=abc\u{130}12 bak", "https://example.com/s12 bak"),
        ("https://example.com/5?igsh=abc\u{130}12 bak", "https://example.com/5?12 bak"),
        ("https://example.com/s?igsh=abc\u{130}1\u{15f} bak", "https://example.com/s bak"),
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

/// The end of the link that main's round masked with the rest of a name glued to it is the link's own text: it stays, as
/// the masking alone shows it, and nothing of the name does
#[test]
fn the_link_keeps_its_path_and_its_other_parameters() {
    for (text, main_has, want) in [("https://example.com/ilan/48213?igsh=abc\u{15e}ULE", "/ilan/[ad]", "https://example.com/ilan/48213"),
                                   ("https://example.com/s?a=1&igsh=ab\u{d6}ZT\u{dc}RK", "?a=[ad]", "https://example.com/s?a=1")] {
        let rows = [("\u{15e}ule \u{d6}zt\u{fc}rk", "selam"), ("Naime Xandor", text)];
        wa2md_core::engine::tracking::glued_word_off_for_test(true);
        let main = texts(&round("tr", &["tr"], &rows)).remove(1);
        wa2md_core::engine::tracking::glued_word_off_for_test(false);
        assert!(main.ends_with(main_has), "{text:?}: {main:?}");
        assert_eq!(texts(&round("tr", &["tr"], &rows)).remove(1), want, "{text:?}");
    }
}

/// Digits at the end of the glued word can be the head of a number that goes on behind the word (`İ12 34567`). The leak
/// check of the web round clears such a number as a whole; it must not lose its head with the word, or the rest is too
/// short for the check and readable. The two sides are the removal without and with the glued word, so the digits of the
/// value itself (#67) are the same on both.
#[test]
fn a_number_that_starts_in_the_glued_word_keeps_its_head() {
    let texts_in = ["https://example.com/s?igsh=abc\u{130}12 34567", "https://example.com/s?igsh=abc\u{ff11}\u{ff12} 34567",
                    "https://example.com/s?igsh=abc\u{130}12-34567", "https://example.com/s?igsh=abc\u{130}12\n34567 bak",
                    "https://example.com/s?igsh=abc\u{130}1\u{200b}2\u{200b} 34567", "https://example.com/s?igsh=abc\u{130}12\u{301} 34567",
                    "https://example.com/5?igsh=abc\u{130}12 34567", "https://example.com/s?a=1&igsh=abc\u{130}12 34567"];
    let digits = |s: &str| s.chars().filter(|x| x.is_numeric()).collect::<String>();
    let (mut wrong, mut cleared) = (Vec::new(), 0);
    for packs in [&["tr"][..], &["en"], &["tr", "en"]] {
        for lang in ["tr", "en"] {
            for text in texts_in {
                let rows = [("Deniz Çelik", "selam"), ("Naime Xandor", text)];
                wa2md_core::engine::tracking::glued_word_off_for_test(true);
                let main = round(lang, packs, &rows);
                wa2md_core::engine::tracking::glued_word_off_for_test(false);
                let now = round(lang, packs, &rows);
                assert_eq!((&main["state"], &now["state"]), (&json!("new"), &json!("new")), "{text:?}");
                let (main, now) = (texts(&main).remove(1), texts(&now).remove(1));
                cleared += !main.contains("34567") as usize;
                let (a, b) = (digits(&now), digits(&main));
                let mut rest = b.chars();
                if !a.chars().all(|x| rest.any(|y| x == y)) {
                    wrong.push(format!("{packs:?} {lang} {text:?}\n    without the word {main:?}\n    with it          {now:?}"));
                }
            }
        }
    }
    assert!(cleared > 0, "the test sees nothing: no number is cleared without the change");
    assert!(wrong.is_empty(), "{} rounds show digits that the old removal had masked:\n{}", wrong.len(), wrong.join("\n"));
}
