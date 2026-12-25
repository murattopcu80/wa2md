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

/// All texts of message `i` of a reply, one per line
fn whole(r: &Value, i: usize) -> String {
    let parts = r["chat"]["msgs"][i]["parts"].as_array().unwrap_or_else(|| panic!("no chat: {r}"));
    parts.iter().filter_map(|p| p[1].as_str()).collect::<Vec<_>>().join("\n")
}

/// Is this the text of a message that the round left out as a whole?
fn left_out(t: &str) -> bool {
    t == "[gizlendi]" || t == "[hidden]"
}

/// Review round 2, finding 1: a message that main's round leaves out as a whole is left out. A word of the chat title
/// stands glued behind digits behind a removed value, and the label that main's round writes for it (`[başlık]`,
/// `[title]`) itself holds that title word, so main leaves the message out. The round without the removal reads one
/// number there (`12 3456 78başlık`), writes `[no]` and sends the message, with the unknown name and the digits of its
/// second line. The result takes the stricter of the two: (label language, packs, chat title, title word).
#[test]
fn a_message_that_main_leaves_out_is_left_out() {
    let (mut wrong, mut seen, mut only_main) = (Vec::new(), 0, 0);
    for packs in [&["tr"][..], &["en"], &["tr", "en"]] {
        for lang in ["tr", "en"] {
            for (title, word) in [("Başlık Grubu", "başlık"), ("Title Fight", "title")] {
                let text = format!("https://example.com/s?igsh=abc12 3456 78{word}\nTavro Quell kapıda, dahili 5321");
                let rows = [("Deniz Çelik", "selam"), ("Naime Xandor", text.as_str())];
                wa2md_core::engine::tracking::before_off_for_test(true);
                let main = round_of(title, lang, packs, &rows);
                wa2md_core::engine::tracking::before_off_for_test(false);
                wa2md_core::engine::tracking::off_for_test(true);
                let off = round_of(title, lang, packs, &rows);
                wa2md_core::engine::tracking::off_for_test(false);
                let now = round_of(title, lang, packs, &rows);
                assert_eq!(main["state"], "new", "{main}");
                assert_eq!(off["state"], "new", "{off}");
                assert_eq!(now["state"], "new", "the round goes out on main and without the removal, so now too: {now}");
                let (main, off, now) = (whole(&main, 1), whole(&off, 1), whole(&now, 1));
                if !left_out(&main) {
                    continue;
                }
                seen += 1;
                only_main += !left_out(&off) as usize;
                if !left_out(&now) {
                    wrong.push(format!("{packs:?} {lang} {title:?}\n    main {main:?}\n    removal off {off:?}\n    now {now:?}"));
                }
            }
        }
    }
    // the test sees: main leaves the message out and the round without the removal sends it, in every pack selection
    assert!(seen >= 3 && only_main >= 3, "main leaves the message out in {seen} rounds, {only_main} of which go out without the removal");
    assert!(wrong.is_empty(), "a message that main leaves out goes out in {} of {seen} rounds:\n{}", wrong.len(), wrong.join("\n"));
}

/// The state of the round is the stricter one too: a round that main's round or the round without the removal refuses
/// is refused. The count reads a payload by its letters alone (`Ozvex` for the title word `Özvex`) only when the payload
/// holds a mark written as a character of its own, wherever it stands; the clearing of a rest, or the removal itself, can
/// take the only one out. Chat title `Özvex Grubu`, the row above the link says `Ozvex toplantisi yarin`.
/// Since the follow-up of issue #35 a refused round goes out with messages left out where that brings the count to 0
/// (tests/tab_leave_out.rs); the state compared here is the one before that step (`tab::leave_out_off_for_test`), and
/// with the step such a round goes out without the message that holds the word.
#[test]
fn a_round_that_either_round_refuses_is_refused() {
    use wa2md_core::tab::leave_out_off_for_test as leave_out_off;
    let texts = [
        // the mark stands in the rest of a name: main shows the rest and refuses, the round without the removal clears the name
        "https://example.com/s?igsh=abcDENİZx\u{301} geldi",
        // the mark stands in the removed value: only the round without the removal has it
        "https://example.com/s?igsh=abcx\u{301} geldi",
        "https://example.com/s?igsh=abc\u{301}12 geldi",
    ];
    let (mut wrong, mut only) = (Vec::new(), [0, 0]);
    for packs in [&["tr"][..], &["en"], &["tr", "en"]] {
        for lang in ["tr", "en"] {
            for text in texts {
                let rows = [("Deniz Çelik", "selam"), ("Naime Xandor", "Ozvex toplantisi yarin"), ("Naime Xandor", text)];
                leave_out_off(true);
                wa2md_core::engine::tracking::before_off_for_test(true);
                let main = round_of("Özvex Grubu", lang, packs, &rows);
                wa2md_core::engine::tracking::before_off_for_test(false);
                wa2md_core::engine::tracking::off_for_test(true);
                let off = round_of("Özvex Grubu", lang, packs, &rows);
                wa2md_core::engine::tracking::off_for_test(false);
                let now = round_of("Özvex Grubu", lang, packs, &rows);
                leave_out_off(false);
                let left = round_of("Özvex Grubu", lang, packs, &rows);
                let (main, off) = (main["state"].as_str().unwrap_or("?"), off["state"].as_str().unwrap_or("?"));
                only[0] += (main == "leak" && off == "new") as usize;
                only[1] += (main == "new" && off == "leak") as usize;
                let want = if main == "leak" || off == "leak" { "leak" } else { "new" };
                if now["state"] != want || (want == "leak" && !now["chat"].is_null()) {
                    wrong.push(format!("{packs:?} {lang} {text:?}: main {main}, removal off {off}, now {}", now["state"]));
                }
                // with the step of issue #35: the round goes out, and when it was refused the message with the word is left out
                let marker = ["[gizlendi]", "[hidden]"][(lang == "en") as usize];
                if left["state"] != "new" || (want == "leak" && (whole(&left, 1) != marker || whole(&left, 0) != "selam" || whole(&left, 2).contains("zvex")))
                    || (want == "new" && left != now) {
                    wrong.push(format!("{packs:?} {lang} {text:?}: with messages left out {} {}", left["state"], left["chat"]["msgs"]));
                }
            }
        }
    }
    println!("refused by main's round alone {}, by the round without the removal alone {}", only[0], only[1]);
    // the test sees: each of the two rounds refuses alone
    assert!(only[0] >= 6 && only[1] >= 6, "refused by one round alone: {only:?}");
    assert!(wrong.is_empty(), "the state is not the stricter one in {} rounds:\n{}", wrong.len(), wrong.join("\n"));
}

/// Review round 2, finding 3: what is left of a name is cleared also when it has no letter and no digit. The participant
/// is called `Ada🌸🌸` (invented); the value takes `xAda`, the flowers stay. Main's round shows them, the round without
/// the removal clears the whole name.
#[test]
fn the_rest_of_a_name_without_a_letter_is_cleared() {
    let (mut wrong, mut seen) = (Vec::new(), 0);
    for packs in [&["tr"][..], &["en"], &["tr", "en"]] {
        for lang in ["tr", "en"] {
            let rows = [("Ada\u{1f338}\u{1f338}", "selam"), ("Naime Xandor", "https://example.com/s?igsh=xAda\u{1f338}\u{1f338} geldi")];
            wa2md_core::engine::tracking::before_off_for_test(true);
            let main = whole(&round(lang, packs, &rows), 1);
            wa2md_core::engine::tracking::before_off_for_test(false);
            wa2md_core::engine::tracking::off_for_test(true);
            let off = whole(&round(lang, packs, &rows), 1);
            wa2md_core::engine::tracking::off_for_test(false);
            let now = whole(&round(lang, packs, &rows), 1);
            // the test sees: main shows the rest, the round without the removal does not
            assert!(main.contains('\u{1f338}') && !off.contains('\u{1f338}'), "{packs:?} {lang}: main {main:?}, removal off {off:?}");
            seen += 1;
            if now.contains('\u{1f338}') || now != ["https://example.com/s[ad] geldi", "https://example.com/s[name] geldi"][(lang == "en") as usize] {
                wrong.push(format!("{packs:?} {lang}\n    main {main:?}\n    removal off {off:?}\n    now {now:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "the rest of a name is readable in {} of {seen} rounds:\n{}", wrong.len(), wrong.join("\n"));
}

/// Review round 2, finding 2: the places of what a removal left are carried only when they fit (`tab::carried`). They
/// always do; this test makes them come in falling order (`before_places_off_for_test`) and shows what the round does
/// then: a find anywhere in the text before the removal takes the whole text, a text without one stays as it is. Every
/// row of this file holds with the places off too: nothing that the round without the removal hides is readable.
#[test]
fn places_that_do_not_fit_take_the_whole_text() {
    use wa2md_core::engine::tracking::before_places_off_for_test as places_off;
    let l = "https://example.com/s?igsh=";
    // (text, the round now, the round with the places off), Turkish pack
    let rows = [
        (format!("{l}12 34567"), "https://example.com/s[no]", "[no]"),
        (format!("bak {l}12 34567 geldi"), "bak https://example.com/s[no] geldi", "[no]"),
        (format!("bak {l}abc125DENİZ ÇELİK geldi"), "bak https://example.com/s[ad] Kişi 1 geldi", "[ad]"),
        // main's own find (a word of the chat title) keeps its label and its place; the rest of the text goes under
        // the label of the other find
        (format!("bak {l}12 34567 Deneme geldi"), "bak https://example.com/s[no] [başlık] geldi", "[no][başlık][no]"),
        // no find before the removal: nothing to carry
        (format!("bak {l}abc geldi"), "bak https://example.com/s geldi", "bak https://example.com/s geldi"),
    ];
    let mut got = Vec::new();
    for (text, now, forced) in &rows {
        let chat = [("Deniz Çelik", "selam"), ("Naime Xandor", text.as_str())];
        let a = whole(&round("tr", &["tr"], &chat), 1);
        places_off(true);
        let b = whole(&round("tr", &["tr"], &chat), 1);
        places_off(false);
        println!("places off: {text:?} -> {b:?} (in order: {a:?})");
        if (a.as_str(), b.as_str()) != (*now, *forced) {
            got.push(format!("({text:?}, {a:?}, {b:?}),"));
        }
    }
    assert!(got.is_empty(), "\n{}", got.join("\n"));
    // the rows of the issues and of the reviews, with the places off
    let (mut wrong, mut seen) = (Vec::new(), 0);
    let all = ROWS.iter().map(|(who, text, rest)| ("Deneme Grubu", *who, *text, *rest)).chain(CUT_FINDS.iter().map(|x| (x.0, x.1, x.2, x.3)));
    for (title, who, text, rest) in all {
        for packs in [&["tr"][..], &["en"], &["tr", "en"]] {
            for lang in ["tr", "en"] {
                let rows = [(who, "selam"), ("Naime Xandor", text)];
                places_off(true);
                let on = round_of(title, lang, packs, &rows);
                places_off(false);
                assert_eq!(on["state"], "new", "{on}");
                seen += 1;
                let on = whole(&on, 1);
                if on.contains(rest) {
                    wrong.push(format!("{packs:?} {lang} {who:?} {text:?}\n    places off {on:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "with the places off a cut find is readable in {} of {seen} rounds:\n{}", wrong.len(), wrong.join("\n"));
}

/// A find that goes over two texts of a message: the number starts in the value of a link in the quote and goes on in the
/// text under it (ten digits, a find whatever the rows hold). The round without the removal clears a piece in each
/// text; of the piece in the quote the removal leaves nothing, the piece in the text is cleared.
#[test]
fn a_number_cut_in_the_quote_is_cleared_in_the_text_under_it() {
    let (mut wrong, mut seen) = (Vec::new(), 0);
    for packs in [&["tr"][..], &["en"], &["tr", "en"]] {
        for lang in ["tr", "en"] {
            let row = |i: usize, who: &str, quote: Value, text: &str| {
                json!({"id": format!("3EB0{i:012}"), "system": null, "out": false, "stamp": format!("[10:{i:02}, 20.12.2026] {who}: "),
                       "meta": format!("10:{i:02}"), "author": who, "text": text, "quote": quote, "deleted": false,
                       "forwarded": false, "media": [], "divider": null})
            };
            let rows = json!([row(0, "Deniz Çelik", Value::Null, "selam"),
                              row(1, "Naime Xandor", json!("https://example.com/s?igsh=12345"), "67890 geldi")]);
            let q = json!({"op": "tab_round", "rows": rows, "chat": "Deneme Grubu", "today": "2026-12-21", "lang": lang, "packs": packs,
                           "opts": {}, "select": {}});
            wa2md_core::engine::tracking::before_off_for_test(true);
            let main = call(q.clone());
            wa2md_core::engine::tracking::before_off_for_test(false);
            wa2md_core::engine::tracking::off_for_test(true);
            let off = call(q.clone());
            wa2md_core::engine::tracking::off_for_test(false);
            let now = call(q);
            let (main, off, now) = (whole(&main, 1), whole(&off, 1), whole(&now, 1));
            // the test sees: main shows the rest of the number, the round without the removal does not
            assert!(main.contains("67890") && !off.contains("67890") && !off.contains("12345"), "{packs:?} {lang}: main {main:?}, removal off {off:?}");
            seen += 1;
            if now.contains("67890") || !now.contains("geldi") {
                wrong.push(format!("{packs:?} {lang}\n    main {main:?}\n    removal off {off:?}\n    now {now:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "the rest of a number is readable under a quote in {} of {seen} rounds:\n{}", wrong.len(), wrong.join("\n"));
}

/// Cost note of review round 2: one word of 32,000 letters behind a removed parameter stopped at the step limit of the
/// round where main sent it. The steps of a round do not depend on the machine: the heaviest shape measured (a name
/// glued to the value and to the word, so that the removal cuts a find in it) goes out as on main, with the rest cleared.
#[test]
fn a_long_word_behind_a_removed_parameter_goes_out() {
    let text = format!("https://example.com/s?igsh=abc125DENİZ{}", "a".repeat(32_000));
    let rows = [("Deniz Çelik", "selam"), ("Naime Xandor", text.as_str())];
    wa2md_core::engine::tracking::before_off_for_test(true);
    let main = round("tr", &["tr"], &rows);
    wa2md_core::engine::tracking::before_off_for_test(false);
    let now = round("tr", &["tr"], &rows);
    assert_eq!(main["state"], "new", "main: {}", main["error"]);
    assert_eq!(now["state"], "new", "now: {}", now["error"]);
    assert_eq!(whole(&now, 1), "https://example.com/s[ad]");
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
