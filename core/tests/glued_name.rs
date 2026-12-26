//! Issue #66: on the file path (`mask_chat`, a phone export; nothing checks the text after the engine there) the name of a
//! participant that is glued to `_` or to digits is masked, in its own spelling and typed without its marks, with every
//! pack selection. The rows of the issue, its guards, and the same texts in a round of the web page. Invented names only.

use serde_json::{json, Value};
use wa2md_core::engine::patterns::glued_names_off_for_test as off;

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

type Chat = Vec<(String, String)>;

const PACKS: [&[&str]; 3] = [&["tr"], &["en"], &["tr", "en"]];
const LANGS: [&str; 2] = ["tr", "en"];

/// The label word of a person in the labels of `lang`
fn person(lang: &str) -> &'static str {
    if lang == "tr" { "Kişi" } else { "Person" }
}

/// The chat of the issue with `texts` written by the first participant, then one message of every other participant
fn chat(people: &[&str], texts: &[&str]) -> Chat {
    let mut c: Chat = texts.iter().map(|t| (people[0].to_string(), t.to_string())).collect();
    c.extend(people[1..].iter().map(|p| (p.to_string(), "tamam".to_string())));
    c
}

/// The texts of the chat as the file path masks them
fn mask(chat: &Chat, packs: &[&str], lang: &str) -> Vec<String> {
    mask_in(chat, "Deneme Grubu", packs, lang)
}

/// `mask` in a chat with this title
fn mask_in(chat: &Chat, title: &str, packs: &[&str], lang: &str) -> Vec<String> {
    assert!(call(json!({"op": "config", "lang": lang, "packs": packs, "pinned": null, "missing": []}))["error"].is_null());
    let msgs: Vec<Value> = chat.iter().map(|(s, t)| json!({"s": s, "p": [["text", t]]})).collect();
    let r = call(json!({"op": "mask_chat", "chat": title, "msgs": msgs, "chat_no": 1, "code": null, "extra": null,
                        "group": true, "no_media": true}));
    assert!(r["error"].is_null(), "{r}");
    r["msgs"].as_array().unwrap().iter().map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect()
}

/// A round of the web page over the same messages, one row each; `quote`: the last message quotes this text.
fn reply(chat: &Chat, quote: Option<&str>, packs: &[&str], lang: &str) -> Value {
    reply_in(chat, "Deneme Grubu", quote, packs, lang)
}

/// `reply` in a chat with this title
fn reply_in(chat: &Chat, title: &str, quote: Option<&str>, packs: &[&str], lang: &str) -> Value {
    let rows: Vec<Value> = chat.iter().enumerate().map(|(i, (s, t))| {
        let q = if i + 1 == chat.len() { quote } else { None };
        json!({"id": format!("3EB0{i:012}"), "system": null, "out": false, "stamp": format!("[10:{i:02}, 20.12.2026] {s}: "),
               "meta": format!("10:{i:02}"), "author": s, "text": t, "quote": q, "deleted": false, "forwarded": false,
               "media": [], "divider": null})
    }).collect();
    call(json!({"op": "tab_round", "rows": rows, "chat": title, "today": "2026-12-21", "lang": lang, "packs": packs,
                "opts": {}, "select": {}}))
}

/// The texts of a reply, one per message (its parts under each other); None when it shows no chat.
fn texts(r: &Value) -> Option<Vec<String>> {
    let msgs = r["chat"]["msgs"].as_array()?;
    Some(msgs.iter().map(|m| {
        let parts = m["parts"].as_array().map(|p| p.iter().filter_map(|x| x[1].as_str()).collect::<Vec<_>>());
        parts.unwrap_or_default().join("\n")
    }).collect())
}

/// Every pack selection crossed with both label languages
fn every(mut f: impl FnMut(&[&str], &str)) {
    for packs in PACKS {
        for lang in LANGS {
            f(packs, lang);
        }
    }
}

const ISSUE: [&str; 2] = ["Naime Xandor", "Şölen Demiroğlu"];

/// The table of the issue and the shapes of its "Expected": each is the label of the participant and the rest of the text.
#[test]
fn the_rows_of_the_issue_are_masked_on_the_file_path() {
    let rows = ["demiroglu_a burada", "demiroğlu_a burada", "demiroglu34 burada", "demiroğlu34 burada", "a_demiroglu burada",
                "34demiroğlu burada", "DEMİROĞLU_A burada", "Demiroglu_34 burada", "solen_demiroglu burada", "şölen34 burada",
                "DEMİROĞLU_1 burada", "solen_1 burada", "DEMIROGLU_2 burada", "x_demiroğlu_y burada"];
    let mut bad = Vec::new();
    every(|packs, lang| {
        let out = mask(&chat(&ISSUE, &rows), packs, lang);
        for (row, got) in rows.iter().zip(&out) {
            if *got != format!("{} 2 burada", person(lang)) {
                bad.push(format!("packs {packs:?} labels {lang}: {row:?} -> {got:?}"));
            }
        }
    });
    assert!(bad.is_empty(), "{} rows are not masked:\n{}", bad.len(), bad.join("\n"));
}

/// The comment of the issue: since #65 the rule for typed surnames leaves a word with a digit alone, and a participant's
/// own surname with a glued digit was readable again.
#[test]
fn a_participants_surname_with_a_glued_digit_is_masked_again() {
    let people = ["Naime Xandor", "Veli Kaplo", "Selin Yılmaz"];
    let mut bad = Vec::new();
    every(|packs, lang| {
        for text in ["Selin yılmaz34 geldi", "Selin yilmaz34 geldi", "Selin yılmaz_34 geldi"] {
            let got = &mask(&chat(&people, &[text]), packs, lang)[0];
            let low = got.to_lowercase();
            if low.contains("lmaz") || low.contains("34") || !got.ends_with(" geldi") || !got.contains(&format!("{} 3", person(lang))) {
                bad.push(format!("packs {packs:?} labels {lang}: {text:?} -> {got:?}"));
            }
        }
    });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

const SHORT: [&str; 5] = ["Naime Xandor", "Şölen Demiroğlu", "Elif Şen", "Arda Çam", "Nur Gül"];

/// The guards of the issue: everyday words with `_`, file names, a short name typed without its marks when it stands alone,
/// and the letters of a short name inside another word stay as they are.
#[test]
fn everyday_words_stay_readable() {
    let stay = ["rapor_son.pdf geldi", "toplanti_notu hazır", "dosya_2026_v2 nerede", "bunu sen yap", "cam kırıldı", "gul geldi",
                "insan_1 yazdı", "uygulama_a bak", "customer_1 burada", "sensin_1", "x_camlar_2", "gulmek_3"];
    let mut bad = Vec::new();
    every(|packs, lang| {
        let out = mask(&chat(&SHORT, &stay), packs, lang);
        for (text, got) in stay.iter().zip(&out) {
            if got != text {
                bad.push(format!("packs {packs:?} labels {lang}: {text:?} -> {got:?}"));
            }
        }
    });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// A short name typed without its marks is a find where `_` or a digit is glued to it.
#[test]
fn a_short_name_glued_to_a_digit_is_masked() {
    let mut bad = Vec::new();
    every(|packs, lang| {
        let rows = [("sen_1 yazdı", 3, "yazdı"), ("gul34 geldi", 5, "geldi"), ("1_cam burada", 4, "burada")];
        let out = mask(&chat(&SHORT, &rows.map(|r| r.0)), packs, lang);
        for ((text, n, rest), got) in rows.iter().zip(&out) {
            if *got != format!("{} {n} {rest}", person(lang)) {
                bad.push(format!("packs {packs:?} labels {lang}: {text:?} -> {got:?}"));
            }
        }
    });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// A handle keeps its own label.
#[test]
fn a_handle_keeps_its_label() {
    every(|packs, lang| {
        let out = mask(&chat(&ISSUE, &["@demiroglu_a burada", "bana @demiroglu_a yazdı"]), packs, lang);
        let user = if lang == "tr" { "[kullanıcı]" } else { "[user]" };
        assert_eq!(out[..2], [format!("{user} burada"), format!("bana {user} yazdı")], "packs {packs:?} labels {lang}");
    });
}

/// A name that two people of the chat share has the label of a shared name, as it has when it stands alone.
#[test]
fn a_shared_name_has_the_label_of_a_shared_name() {
    let people = ["Naime Xandor", "Şölen Demiroğlu", "Veli Demiroğlu"];
    every(|packs, lang| {
        let out = mask(&chat(&people, &["demiroglu_a burada"]), packs, lang);
        assert_eq!(out[0], format!("{} ? burada", person(lang)), "packs {packs:?} labels {lang}");
    });
}

/// Run `f` with the rule off
fn without<T>(f: impl FnOnce() -> T) -> T {
    off(true);
    let r = f();
    off(false);
    r
}

/// The letters and digits of a text that are no part of a label (`[...]`, the label word of a person and its number)
fn readable(s: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for w in s.split_inclusive(|x: char| !(x.is_alphanumeric() || x == '_' || x == '[' || x == ']' || x == '?')) {
        let t = w.trim_end_matches(|x: char| !(x.is_alphanumeric() || x == '_' || x == '[' || x == ']' || x == '?'));
        if t.starts_with('[') || t == "Kişi" || t == "Person" {
            inside = t == "Kişi" || t == "Person";
            continue;
        }
        if inside && (t == "?" || t.chars().all(|x| x.is_ascii_digit())) {
            inside = false;
            continue;
        }
        inside = false;
        out.extend(t.chars().filter(|x| x.is_alphanumeric()));
        out.push(' ');
    }
    out
}

/// The rows of the issue in a round of the web page: the round goes out, and nothing of the name is readable.
#[test]
fn the_rows_of_the_issue_in_a_round_of_the_web_page() {
    let rows = ["demiroglu_a burada", "demiroğlu_a burada", "demiroglu34 burada", "demiroğlu34 burada", "a_demiroglu burada",
                "34demiroğlu burada"];
    every(|packs, lang| {
        for row in rows {
            let r = reply(&chat(&ISSUE, &[row]), None, packs, lang);
            assert_eq!(r["state"], "new", "packs {packs:?} labels {lang}: {row:?} -> {r}");
            let got = &texts(&r).unwrap()[0];
            let low = got.to_lowercase();
            assert!(!low.contains("demiro") && !low.contains("34") && got.ends_with(" burada"), "packs {packs:?} labels {lang}: {row:?} -> {got:?}");
        }
    });
}

/// Issue #65 must stay closed: glued digits can be the head (or the tail) of a digit run that the leak check of the web
/// round clears as a whole, also over a line break and across the quote boundary. A label over the word would leave the
/// rest too short to be a run. So the word is left to the check there, and what the round shows with the rule is what it
/// shows without it: no digit and no letter more.
#[test]
fn digits_that_run_on_behind_the_word_are_still_cleared_in_a_round() {
    let texts_of = |packs: &[&str], lang: &str, text: &str, quote: Option<&str>| {
        let c: Chat = [(ISSUE[1], "tamam"), (ISSUE[0], "selam"), (ISSUE[0], text)].map(|(s, t)| (s.to_string(), t.to_string())).into();
        let r = reply(&c, quote, packs, lang);
        (r["state"].clone(), texts(&r))
    };
    let cases: [(&str, Option<&str>); 9] = [
        ("demiroglu12 34567 geldi", None), ("demiroglu12\n34567 geldi", None), ("90demiroglu geldi", Some("ara 12345678")),
        ("12345 67demiroğlu geldi", None), ("demiroglu_12 345 67 geldi", None), ("demiroglu12 \u{200b}34567 geldi", None),
        ("demiroglu12\u{200b} 34567", None), ("12345\n67_demiroglu", None), ("demiroğlu12 (345) 67-89", None),
    ];
    every(|packs, lang| {
        for (text, quote) in cases {
            let (state, with) = texts_of(packs, lang, text, quote);
            let (state_off, before) = without(|| texts_of(packs, lang, text, quote));
            assert_eq!(state, state_off, "packs {packs:?} labels {lang}: {text:?}");
            assert_eq!(state, "new", "packs {packs:?} labels {lang}: {text:?}");
            let (with, before) = (with.unwrap(), before.unwrap());
            let got = with.last().unwrap();
            assert_eq!(with, before, "packs {packs:?} labels {lang}: {text:?} differs from the round without the rule");
            let shown = readable(got);
            // the name typed without its marks is no find of the check on main (issue #63, not merged): it stays there
            let own = text.contains("demiroğlu");
            assert!(!shown.chars().any(|x| x.is_ascii_digit()) && !(own && shown.to_lowercase().contains("demiro")),
                    "packs {packs:?} labels {lang}: {text:?} -> {got:?}");
        }
    });
}

/// The words of a text that are readable (`readable`), in lower case
fn words(s: &str) -> Vec<String> {
    readable(s).split(' ').filter(|w| !w.is_empty()).map(|w| w.to_lowercase()).collect()
}

/// Review round 1, remark: the file path has no check after the engine, so no run of the check can lose its head there.
/// The word is masked whatever follows its digits (`demiroğlu34 5 kişi` and the rows that give way in a round), and what
/// is readable with the rule is readable without it.
#[test]
fn the_file_path_masks_a_word_whose_digits_run_on() {
    let rows = ["demiroğlu34 5 kişi", "demiroglu12 34567 geldi", "12345 67demiroğlu geldi", "demiroglu12\n34567", "5 34demiroglu geldi"];
    every(|packs, lang| {
        let c = chat(&ISSUE, &rows);
        let (with, before) = (mask(&c, packs, lang), without(|| mask(&c, packs, lang)));
        for ((row, got), was) in rows.iter().zip(&with).zip(&before) {
            assert!(!got.to_lowercase().contains("demiro") && got.contains(&format!("{} 2", person(lang))),
                    "packs {packs:?} labels {lang}: {row:?} -> {got:?}");
            let (now, then) = (words(got), words(was));
            assert!(now.iter().all(|w| then.contains(w)), "packs {packs:?} labels {lang}: {row:?} -> {got:?}, without the rule {was:?}");
        }
        assert_eq!(with[0], format!("{} 2 5 kişi", person(lang)), "packs {packs:?} labels {lang}");
    });
}

/// (participants, title of the chat, the text of the first one, what of it must not be readable in a round)
type Phrase = (&'static [&'static str], &'static str, &'static str, &'static str);

/// Review round 1, findings 1 and 2: what the leak check of a round finds as ONE phrase and clears whole. A full name or
/// a chat title with a part of one or two letters or of digits (the check never searches such a part alone), and a
/// handle of a raw row with a head before its `@` (the check clears the word on both sides of `@`).
const PHRASES: [Phrase; 15] = [
    (&["Naime Xandor", "Ayşe Er"], "Deneme Grubu", "_Ayşe Er_ geldi", "er"),
    (&["Naime Xandor", "Şölen Öz"], "Deneme Grubu", "34şölen öz geldi", "öz"),
    (&["Naime Xandor", "M Demiroğlu"], "Deneme Grubu", "m demiroğlu34 geldi", "m"),
    (&["Naime Xandor", "Demiroğlu 34"], "Deneme Grubu", "a_demiroğlu 34 geldi", "34"),
    (&ISSUE, "Demiroğlu Su", "a_demiroğlu su geldi", "su"),
    (&ISSUE, "Su 7 Demiroğlu", "su 7 demiroğlu_a geldi", "su"),
    (&ISSUE, "Deneme Grubu", "zelvo@demiroglu_a geldi", "zelvo"),
    (&ISSUE, "Deneme Grubu", "5551234@demiroglu_a geldi", "5551234"),
    (&ISSUE, "Deneme Grubu", "zelvo@demiroğlu34 geldi", "zelvo"),
    (&ISSUE, "Deneme Grubu", "x@şölen_1 geldi", "x"),
    (&["Naime Xandor", "Zorvan K 7"], "Deneme Grubu", "1_zorvan k 7 geldi", "k"),
    (&["Naime Xandor", "Zorvan K 7"], "Deneme Grubu", "bak 34zorvan k 7", "k"),
    // fix round 2: the word stands beside the label of another rule (a phone that is glued to it)
    (&["Naime Xandor", "Ayşe Er"], "Deneme Grubu", "07700 900 123ayşe er geldi", "er"),
    (&ISSUE, "Demiroğlu Su", "0532 111 22 33demiroğlu su geldi", "su"),
    (&["Naime Xandor", "M Demiroğlu"], "Deneme Grubu", "m demiroğlu0532 111 22 33 geldi", "m"),
];

/// In a round the rule gives way for a word of such a phrase: the reply is the reply without the rule, byte for byte,
/// and the short part is not readable.
#[test]
fn a_word_of_a_longer_find_of_the_leak_check_is_left_to_the_check_in_a_round() {
    let mut bad = Vec::new();
    every(|packs, lang| {
        for (people, title, text, short) in PHRASES {
            let c = chat(people, &[text]);
            let with = reply_in(&c, title, None, packs, lang);
            let before = without(|| reply_in(&c, title, None, packs, lang));
            let at = format!("packs {packs:?} labels {lang}: {people:?} in {title:?}, {text:?}");
            if with != before {
                bad.push(format!("{at}: without the rule {:?} {:?}, with it {:?} {:?}", before["state"], texts(&before), with["state"], texts(&with)));
            } else if let Some(t) = texts(&with) {
                if words(&t[0]).iter().any(|w| w == short) {
                    bad.push(format!("{at}: {short:?} is readable in {:?}", t[0]));
                }
            }
        }
    });
    assert!(bad.is_empty(), "{} rounds show more than without the rule:\n{}", bad.len(), bad.join("\n"));
}

/// On the file path, which has no check, the same words are masked: what is readable with the rule is readable without it.
#[test]
fn a_word_of_such_a_phrase_is_masked_on_the_file_path() {
    every(|packs, lang| {
        for (people, title, text, _) in PHRASES {
            let c = chat(people, &[text]);
            let (with, before) = (mask_in(&c, title, packs, lang), without(|| mask_in(&c, title, packs, lang)));
            let at = format!("packs {packs:?} labels {lang}: {people:?} in {title:?}, {text:?} -> {:?}, without the rule {:?}", with[0], before[0]);
            // `unlabelled`: a person label can stand glued to the mask of another rule (`[telefon]Kişi 2 er`)
            let (now, then) = (words(&unlabelled(&with[0])), words(&unlabelled(&before[0])));
            assert!(now.iter().all(|w| then.contains(w)), "{at}");
            let low = with[0].to_lowercase();
            assert!(!["demiro", "ayşe", "şölen", "quell", "zorvan"].iter().any(|n| low.contains(n)), "{at}");
        }
    });
}

/// Digits that do not touch the word's own digits are no run with them: the word is masked, on both paths.
#[test]
fn digits_apart_from_the_word_do_not_keep_it() {
    every(|packs, lang| {
        let rows = ["demiroglu_a 5 kişi", "3 demiroglu34 geldi", "demiroglu34, 5 dk", "saat 5 a_demiroglu 7"];
        let out = mask(&chat(&ISSUE, &rows), packs, lang);
        let label = format!("{} 2", person(lang));
        let want = [format!("{label} 5 kişi"), format!("3 {label} geldi"), format!("{label}, 5 dk"), format!("saat 5 {label} 7")];
        assert_eq!(out[..4], want, "packs {packs:?} labels {lang}");
    });
}

/// What the rule leaves alone, as the rule for typed surnames does: a line with a link and a text with a combining mark.
#[test]
fn a_line_with_a_link_and_a_text_with_a_mark_stay_as_without_the_rule() {
    every(|packs, lang| {
        let c = chat(&ISSUE, &["https://example.com/s?igsh=abc demiroglu_a", "de\u{301}miroglu_a burada demiroglu_b"]);
        assert_eq!(mask(&c, packs, lang), without(|| mask(&c, packs, lang)), "packs {packs:?} labels {lang}");
    });
}

/// The hook switches the rule: without it the rows of the issue are what they are on main.
#[test]
fn the_hook_switches_the_rule_off() {
    let c = chat(&ISSUE, &["demiroglu_a burada", "demiroğlu34 burada"]);
    let out = without(|| mask(&c, &["en"], "en"));
    assert_eq!(out[..2], ["demiroglu_a burada", "demiroğlu34 burada"]);
}

/// What follows from the rule beside the other rules: the surname of the comment has its own label behind the label of the
/// first name, a suffix behind the word stays behind the label, and the rest of a file name stays.
#[test]
fn the_label_beside_other_text() {
    let people = ["Naime Xandor", "Şölen Demiroğlu", "Selin Yılmaz"];
    let out = mask(&chat(&people, &["Selin yılmaz34 geldi", "demiroglu34'e sor", "demiroglu_34.pdf geldi", "bana @demiroglu34 yazdı"]), &["tr"], "tr");
    println!("{out:?}");
    assert_eq!(out[0], "Kişi 3 Kişi 3 geldi");
    assert!(out[1].starts_with("Kişi 2'") && out[1].ends_with(" sor"), "{:?}", out[1]);
    assert_eq!(out[2], "Kişi 2.pdf geldi");
    assert!(!out[3].contains("demiro"), "{:?}", out[3]);
}

/// A name part with a suffix or other letters glued to it is no find of this rule: the text is what it is without the rule.
#[test]
fn letters_glued_to_the_name_part_are_no_find() {
    every(|packs, lang| {
        let c = chat(&ISSUE, &["demiroglunun_a burada", "xdemiroglu_a burada", "demiroglux34 burada"]);
        let out = mask(&c, packs, lang);
        assert_eq!(out, without(|| mask(&c, packs, lang)), "packs {packs:?} labels {lang}");
        assert_eq!(out[1..3], ["xdemiroglu_a burada", "demiroglux34 burada"], "packs {packs:?} labels {lang}");
    });
}

const KOWAL: [&str; 2] = ["Naime Xandor", "John Kowalczyk"];

/// Fix round 2: the glue can be the LABEL of another rule. A phone glued to the name of a participant is masked by the
/// phone rules, and what was a name glued to digits (`07700 900 123Kowalczyk`, a find of this rule while the digits stand)
/// is a name glued to a label (`[telefon]Kowalczyk`). The first row is the row of the shared comparison (`phone_rest_6`
/// in tests/only_adds.rs: masked with the rule of issue #6 off, readable with it on); the others are its mirror shapes:
/// the label behind the word, a hidden character inside the word and between label and word, a suffix, upper case.
const BESIDE_A_LABEL: [&str; 10] = [
    "07700 900 123Kowal\u{200e}czyk", "07700 900 123Kowalczyk geldi", "07700 900 123\u{200e}Kowalczyk geldi",
    "07700 900 123kowalczyk'e sor", "ara 0532 111 22 33kowalczyk", "kowalczyk0532 111 22 33 geldi",
    "Kowalczyk\u{200b}0532 111 22 33 geldi", "kowalczyk07700 900123", "+90 532 111 22 33KOWALCZYK burada",
    "bak 0532 111 22 33kowal\u{ad}czyk0532 111 22 44",
];

/// A text without its labels (`[...]`, and the label word of a person with its number), each as a blank: the helper
/// `readable` reads a label that is glued to a word (`Kişi 2[telefon]`) as text. The suffix behind a label goes with
/// it: the Turkish pack writes it in the form that fits the label (`kowalczyk'e` -> `Kişi 2'ye`, `[ad]'a`; issue #38).
fn unlabelled(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let (mut out, mut i) = (String::new(), 0);
    while i < c.len() {
        let mut n = 0;
        if c[i] == '[' {
            n = c[i..].iter().position(|x| *x == ']').map_or(0, |n| n + 1);
        }
        let word = ["Kişi ", "Person "].iter().map(|w| w.chars().collect::<Vec<char>>()).find(|w| c[i..].starts_with(w));
        if let Some(w) = word {
            let d = usize::from(c.get(i + w.len()) == Some(&'?')).max(c[i + w.len()..].iter().take_while(|x| x.is_ascii_digit()).count());
            n = if d > 0 { w.len() + d } else { n };
        }
        if n == 0 {
            out.push(c[i]);
            i += 1;
            continue;
        }
        out.push(' ');
        i += n;
        if matches!(c.get(i), Some('\'' | '\u{2019}')) {
            i += 1 + c[i + 1..].iter().take_while(|x| x.is_alphabetic()).count();
        }
    }
    out
}

/// The letters and digits of a text in lower case, without what shows nothing
fn letters(s: &str) -> String {
    s.to_lowercase().chars().filter(|x| x.is_alphanumeric()).collect()
}

/// On the file path the name is masked with every pack selection, whichever rule took the digits beside it, and what is
/// readable with the rule is readable without it.
/// Red on 8cc4835 (the rule knew `_` and digits as glue only): 40 rows, the first
/// `packs ["tr"] labels tr: "07700 900 123Kowal\u{200e}czyk" -> "[telefon]Kowal\u{200e}czyk"`.
#[test]
fn a_name_glued_to_the_label_of_another_rule_is_masked_on_the_file_path() {
    let mut bad = Vec::new();
    every(|packs, lang| {
        let c = chat(&KOWAL, &BESIDE_A_LABEL);
        let (with, before) = (mask(&c, packs, lang), without(|| mask(&c, packs, lang)));
        for ((row, got), was) in BESIDE_A_LABEL.iter().zip(&with).zip(&before) {
            let (now, then) = (words(&unlabelled(got)), words(&unlabelled(was)));
            let (shown, open) = (letters(&unlabelled(got)), letters(&unlabelled(was)));
            // where the name is readable without the rule, the rule writes the label of the person (elsewhere another
            // rule masked the word, under its own label)
            let labelled = !(open.contains("kowal") || open.contains("czyk")) || got.contains(&format!("{} 2", person(lang)));
            if shown.contains("kowal") || shown.contains("czyk") || !labelled || !now.iter().all(|w| then.contains(w)) {
                bad.push(format!("packs {packs:?} labels {lang}: {row:?} -> {got:?}, without the rule {was:?}"));
            }
        }
    });
    assert!(bad.is_empty(), "{} rows show the name:\n{}", bad.len(), bad.join("\n"));
}

/// The same rows in a round of the web page: the round goes out as without the rule, the name is not readable, and no
/// word or digit is readable that the round without the rule does not show.
#[test]
fn a_name_glued_to_the_label_of_another_rule_in_a_round() {
    let mut bad = Vec::new();
    every(|packs, lang| {
        for row in BESIDE_A_LABEL {
            let c = chat(&KOWAL, &[row]);
            let (with, before) = (reply(&c, None, packs, lang), without(|| reply(&c, None, packs, lang)));
            let at = format!("packs {packs:?} labels {lang}: {row:?}");
            if with["state"] != before["state"] || with["state"] != "new" {
                bad.push(format!("{at}: state {:?}, without the rule {:?}", with["state"], before["state"]));
                continue;
            }
            let (got, was) = (texts(&with).unwrap()[0].clone(), texts(&before).unwrap()[0].clone());
            let (now, then) = (words(&unlabelled(&got)), words(&unlabelled(&was)));
            let shown = letters(&unlabelled(&got));
            if shown.contains("kowal") || shown.contains("czyk") || !now.iter().all(|w| then.contains(w)) {
                bad.push(format!("{at} -> {got:?}, without the rule {was:?}"));
            }
        }
    });
    assert!(bad.is_empty(), "{} rounds:\n{}", bad.len(), bad.join("\n"));
}

/// Fix round 2, found by the probe against main's module (a name part that two people share, so the label is `Kişi ?`):
/// a word that reads differently in a plain form (a hidden character inside it) is masked by the readers of the plain
/// forms too, and there another rule can take it first (`Demiroglu_velmor34567` is a password for the engine). The
/// label of the person stood over the same place and won (`plain::unite`: of two over one place the first, when neither
/// names fewer people), and the digit before the word, which the check of the round clears beside the label of a
/// password, stayed: main `saat [no] [parola]`, the branch `saat 5 Kişi ?`. In a round such a word is the readers',
/// where the rules run in their order; what the round shows with the rule is in what it shows without it.
#[test]
fn a_word_that_reads_differently_in_a_plain_form_is_left_to_the_readers_in_a_round() {
    let people = ["Naime Xandor", "Şölen Demiroğlu", "Veli Demiroğlu"];
    let mut bad = Vec::new();
    every(|packs, lang| {
        for text in ["saat 5 Demiroglu_velmor\u{200b}34567", "saat 5 Demiroglu_velmor\u{200b}34567 geldi", "5 Demiroglu\u{ad}_velmor34567",
                     "saat 5 DEMIROGLU_velmor\u{200e}34567x"] {
            let c = chat(&people, &[text]);
            let (with, before) = (reply(&c, None, packs, lang), without(|| reply(&c, None, packs, lang)));
            let at = format!("packs {packs:?} labels {lang}: {text:?}");
            if with["state"] != before["state"] || with["state"] != "new" {
                bad.push(format!("{at}: state {:?}, without the rule {:?}", with["state"], before["state"]));
                continue;
            }
            let (got, was) = (texts(&with).unwrap()[0].clone(), texts(&before).unwrap()[0].clone());
            let (now, then) = (words(&unlabelled(&got)), words(&unlabelled(&was)));
            if !now.iter().all(|w| then.contains(w)) {
                bad.push(format!("{at} -> {got:?}, without the rule {was:?}"));
            }
        }
        // the readers still mask such a word in a round
        let r = reply(&chat(&ISSUE, &["demiroglu_a\u{200b} geldi", "a_\u{200e}demiroğlu geldi"]), None, packs, lang);
        let got = texts(&r).unwrap_or_default();
        if r["state"] != "new" || got[..2].iter().any(|t| letters(t).contains("demiro")) {
            bad.push(format!("packs {packs:?} labels {lang}: the name is readable in {got:?}"));
        }
    });
    assert!(bad.is_empty(), "{} rounds:\n{}", bad.len(), bad.join("\n"));
}

/// Review round 2: a round in which a message holds a mark on a letter. The check reads the names by their bare letters in
/// the whole round, and the leave-out step (issue #35) hides the message with the mark and the message with the name. A
/// label over the glued name alone took that find away, and both messages were shown with the rest of their text. The
/// rule is off in such a round: the reply is the reply without it, byte for byte.
/// Red on ed2d30f: `["tamám", "Kişi 2 ve öz geldi", ..]`, without the rule `["[gizlendi]", "[gizlendi]", ..]`.
#[test]
fn a_round_with_a_mark_on_a_letter_is_the_round_without_the_rule() {
    let mut bad = Vec::new();
    every(|packs, lang| {
        let hidden = if lang == "tr" { "[gizlendi]" } else { "[hidden]" };
        for (people, text) in [(["Naime Xandor", "Şölen Öz"], "solen_1 ve öz geldi"), (["Naime Xandor", "Şölen Öz"], "solen_1 kapı 4821, dosya 77120"),
                               (ISSUE, "Demiroglu_a burada"), (ISSUE, "demiroglu34 5 kişi"), (ISSUE, "demiroglu12 34567 geldi"),
                               (ISSUE, "demiroğlu_a burada"), (ISSUE, "07700 900 123demiroglu geldi"),
                               (ISSUE, "https://example.com/a demiroglu_a")] {
            let c = chat(&people, &["tama\u{301}m", text]);
            let (with, before) = (reply(&c, None, packs, lang), without(|| reply(&c, None, packs, lang)));
            if with != before || with["state"] != "new" {
                bad.push(format!("packs {packs:?} labels {lang}: {text:?} -> {:?}, without the rule {:?}", texts(&with), texts(&before)));
            }
            if text.starts_with("solen") && texts(&before).unwrap()[..2] != [hidden, hidden] {
                bad.push(format!("packs {packs:?} labels {lang}: {text:?} does not reach the leave-out step"));
            }
        }
        // the same words on the file path, and in the next call after such a round, are masked
        let out = mask(&chat(&ISSUE, &["tama\u{301}m", "Demiroglu_a burada"]), packs, lang);
        if !out[1].starts_with(person(lang)) {
            bad.push(format!("packs {packs:?} labels {lang}: file path {out:?}"));
        }
    });
    assert!(bad.is_empty(), "{} rounds:\n{}", bad.len(), bad.join("\n"));
}

/// The letters decide beside a mask as they do beside `_` and digits: the letters of a short name inside a longer run of
/// letters are no find, and the text is what it is without the rule.
#[test]
fn letters_beside_a_mask_that_are_no_name_part_stay() {
    every(|packs, lang| {
        let c = chat(&SHORT, &["0532 111 22 33sensin", "07700 900 123camlar geldi", "gulmek0532 111 22 33"]);
        let out = mask(&c, packs, lang);
        assert_eq!(out, without(|| mask(&c, packs, lang)), "packs {packs:?} labels {lang}");
        assert!(out[0].ends_with("]sensin") && out[1].ends_with("]camlar geldi") && out[2].starts_with("gulmek"), "packs {packs:?} labels {lang}: {out:?}");
    });
}

/// The cost: an everyday word that is a name part of a participant is masked when `_` or a digit is glued to it.
#[test]
fn an_everyday_word_that_is_a_name_part_is_masked_when_glued() {
    let people = ["Naime Xandor", "Deniz Çelik"];
    every(|packs, lang| {
        let out = mask(&chat(&people, &["deniz_1 dosyası", "celik34 geldi"]), packs, lang);
        let label = format!("{} 2", person(lang));
        assert_eq!(out[..2], [format!("{label} dosyası"), format!("{label} geldi")], "packs {packs:?} labels {lang}");
    });
}
