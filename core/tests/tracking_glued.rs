//! Issues #64 and #67: a find of the web round's leak check that the removal of a tracking parameter cuts. The removal
//! ends at the first character that is none of a tracking value, which can stand in the middle of a word
//! (`igsh=abc125DENİZ`) or of a number (`igsh=12 34567`): the head went with the parameter and the rest stayed readable,
//! where the masking alone gives the leak check the whole word or number to clear. The check now reads the text before
//! the removal too. Invented links, names and values only.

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
                    wa2md_core::engine::tracking::before_off_for_test(true);
                } else {
                    wa2md_core::engine::tracking::off_for_test(true);
                }
                let off = round_of(title, lang, packs, &rows);
                wa2md_core::engine::tracking::before_off_for_test(false);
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

/// What the change costs and what it leaves (the docs name these): (text, main's round, the round now), Turkish pack,
/// participant `Şule Öz`
#[test]
fn what_the_second_reading_costs() {
    let rows = [
        // the cost: digits behind a value that ends in digits are one run with them for the round without the removal
        // (seven digits here), so a time and a count behind the link are cleared, which main showed
        ("https://youtu.be/x?si=abC12 18.30 5 olur", "https://youtu.be/x 18.30 5 olur", "https://youtu.be/x[no] olur"),
        // with seven digits of their own they were cleared on main too
        ("https://youtu.be/x?si=abC9 18.30 2026 olur", "https://youtu.be/x [no] olur", "https://youtu.be/x[no] olur"),
        // as on main: a name behind a value that main's round finds whole, a number that a word parts from the value,
        // a rest that is no part of a find, text of the link
        ("https://example.com/s?igsh=abcŞule Öz geldi", "https://example.com/[ad] geldi", "https://example.com/[ad] geldi"),
        ("https://example.com/s?igsh=abc12 geldi 34567", "https://example.com/s geldi 34567", "https://example.com/s geldi 34567"),
        ("https://example.com/s?igsh=abcİZ geldi", "https://example.com/sİZ geldi", "https://example.com/sİZ geldi"),
        ("https://example.com/s?tel=532111&igsh=abc geldi", "https://example.com/s?tel=532111 geldi", "https://example.com/s?tel=532111 geldi"),
    ];
    let mut got = Vec::new();
    for (text, main, now) in rows {
        let chat = [("Şule Öz", "selam"), ("Naime Xandor", text)];
        wa2md_core::engine::tracking::before_off_for_test(true);
        let a = texts(&round("tr", &["tr"], &chat)).remove(1);
        wa2md_core::engine::tracking::before_off_for_test(false);
        let b = texts(&round("tr", &["tr"], &chat)).remove(1);
        if (a.as_str(), b.as_str()) != (main, now) {
            got.push(format!("({text:?}, {a:?}, {b:?}),"));
        }
    }
    assert!(got.is_empty(), "\n{}", got.join("\n"));
}
