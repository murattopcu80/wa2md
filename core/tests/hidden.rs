//! Characters that hide a name from the masking (issue #37): zero-width characters, soft hyphen, combining marks and
//! look-alike letters inside a name, a phone number, an e-mail address or a listed name. The masking and the leak check of
//! the tab round read such a word as a person does; ordinary text and emoji sequences keep every character.
//! Invented names and numbers only.

use serde_json::{json, Value};

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

const HIDDEN: [char; 11] = ['\u{200b}', '\u{200c}', '\u{200d}', '\u{2060}', '\u{feff}', '\u{ad}', '\u{200e}', '\u{202c}', '\u{34f}',
                            '\u{fe0f}', '\u{3164}'];

fn row(n: usize, who: &str, text: &str) -> Value {
    json!({"id": format!("3EB0{n:012}"), "system": null, "out": false, "stamp": format!("[10:{:02}, 19.12.2026] {who}: ", n % 60),
           "meta": format!("10:{:02}", n % 60), "author": who, "text": text, "quote": null, "deleted": false, "forwarded": false,
           "media": [], "divider": null})
}

fn req(who: &str, texts: &[String]) -> Value {
    let mut rows = vec![row(0, who, "ilk mesaj"), row(1, "Orhan Plimm", "ikinci mesaj")];
    rows.extend(texts.iter().enumerate().map(|(i, t)| row(i + 2, "Orhan Plimm", t)));
    json!({"op": "tab_round", "rows": rows, "chat": "Deneme Grubu", "today": "2026-12-21", "lang": "tr", "packs": null,
           "boundary": {"last5": [], "last_iso": "2026-12-01T00:00"}, "opts": {"media": false}})
}

/// The masked texts of a round (after the two first messages)
fn masked(who: &str, texts: &[String]) -> Vec<String> {
    let r = call(req(who, texts));
    assert_eq!((&r["state"], &r["leak"]), (&json!("new"), &json!(0)), "{r}");
    r["chat"]["msgs"].as_array().unwrap()[2..].iter()
        .map(|m| m["parts"].as_array().unwrap().iter().filter_map(|p| p[1].as_str()).collect::<Vec<_>>().join("|")).collect()
}

/// The text as the message rule of the web path leaves it: direction marks and U+FEFF are not part of a message
fn kept(s: &str) -> String {
    s.chars().filter(|c| !matches!(c, '\u{200e}' | '\u{202c}' | '\u{feff}')).collect()
}

/// A text without what cannot be seen
fn seen(s: &str) -> String {
    s.chars().filter(|c| !HIDDEN.contains(c)).collect()
}

fn each(f: impl Fn(char) -> String) -> Vec<String> {
    HIDDEN.iter().map(|c| f(*c)).collect()
}

#[test]
fn a_name_with_a_hidden_character_is_masked() {
    for t in masked("Naime Xandor", &each(|c| format!("Xan{c}dor geldi"))) {
        assert_eq!(t, "Kişi 1 geldi");
    }
    for t in masked("Naime Xandor", &each(|c| format!("dün X{c}a{c}n{c}d{c}o{c}r'a verdim"))) {
        assert_eq!(t, "dün Kişi 1'a verdim");
    }
    for t in masked("Naime Xandor", &each(|c| format!("Naime Xan{c}dor ile Or{c}han"))) {
        assert_eq!(t, "Kişi 1 ile Kişi 2");
    }
}

#[test]
fn a_name_split_and_glued_by_hidden_characters_is_masked() {
    let texts: Vec<String> = each(|c| format!("selam{c}Xan{c}dor{c}geldi"));
    for (t, s) in masked("Naime Xandor", &texts).iter().zip(&texts) {
        // without a character left between the words it is one word around a name (issue #35)
        assert_eq!(seen(t), if kept(s) == seen(s) { "[ad]" } else { "selamKişi 1geldi" });
    }
}

#[test]
fn a_name_with_combining_marks_or_look_alike_letters_is_masked() {
    let texts: Vec<String> = ["Xa\u{335}ndor geldi", "Xando\u{300}r geldi", "X\u{336}a\u{336}n\u{336}d\u{336}o\u{336}r\u{336} geldi", "𝐗𝐚𝐧𝐝𝐨𝐫 geldi",
                              "Ｘａｎｄｏｒ geldi", "ⓧⓐⓝⓓⓞⓡ geldi", "𝒳𝒶𝓃𝒹\u{200b}ℴ𝓇 geldi"].iter().map(|s| s.to_string()).collect();
    for t in masked("Naime Xandor", &texts) {
        assert_eq!(t, "Kişi 1 geldi");
    }
    // the same name composed and decomposed
    assert_eq!(masked("Naime Özvex", &["O\u{308}zvex geldi".to_string()]), ["Kişi 1 geldi"]);
    assert_eq!(masked("Naime O\u{308}zvex", &["Özvex geldi".to_string()]), ["Kişi 1 geldi"]);
}

/// The sender's own name holds the character, the text does not
#[test]
fn a_sender_name_with_a_hidden_character_is_known_by_its_plain_form() {
    for c in HIDDEN {
        assert_eq!(masked(&format!("Naime Xan{c}dor"), &["Xandor geldi".to_string()]), ["Kişi 1 geldi"], "{:x}", c as u32);
    }
    assert_eq!(masked("Naime 𝐗𝐚𝐧𝐝𝐨𝐫", &["Xandor geldi".to_string()]), ["Kişi 1 geldi"]);
}

#[test]
fn phones_mails_and_listed_names_with_a_hidden_character_are_masked() {
    for t in masked("Naime Xandor", &each(|c| format!("ara 0500{c}000{c}00 0{c}0 bekle"))) {
        assert_eq!(t, "ara [telefon] bekle");
    }
    for t in masked("Naime Xandor", &each(|c| format!("yaz vex{c}lar@orn{c}ek-posta.com bekle"))) {
        assert_eq!(t, "yaz [e-posta] bekle");
    }
    let plain = masked("Naime Xandor", &["dün Mehmet Yılmaz geldi".to_string()]);
    assert_eq!(plain, ["dün Kişi 3 geldi"]);
    for t in masked("Naime Xandor", &each(|c| format!("dün Meh{c}met Yıl{c}maz geldi"))) {
        assert_eq!(t, plain[0]);
    }
    assert_eq!(masked("Naime Xandor", &["yaz vexlar＠ornekposta．com, ara ０５００ ０００ ００ ００".to_string()]), ["yaz [e-posta], ara [telefon]"]);
}

/// The check alone: the same rounds with the message text left unmasked must be refused
#[test]
fn the_leak_check_counts_what_a_hidden_character_splits() {
    let leak = |who: &str, t: String| wa2md_core::tab::round_unmasked_for_test(&req(who, &[t])).unwrap()["leak"].as_u64().unwrap();
    assert_eq!(leak("Naime Xandor", "bugün geldi".into()), 0);
    for c in HIDDEN {
        let u = c as u32;
        assert!(leak("Naime Xandor", format!("Xan{c}dor geldi")) > 0, "name {u:x}");
        assert!(leak(&format!("Naime Xan{c}dor"), "Xandor geldi".into()) > 0, "sender {u:x}");
        assert!(leak("Naime Xandor", format!("ara 0500{c}000{c}00{c}00")) > 0, "phone {u:x}");
        assert!(leak("Naime Xandor", format!("yaz vex{c}lar@orn{c}ek{c}.com")) > 0, "mail {u:x}");
    }
    for t in ["Xa\u{335}ndor geldi", "Xando\u{300}r geldi", "𝐗𝐚𝐧𝐝𝐨𝐫 geldi", "Ｘａｎｄｏｒ geldi"] {
        assert!(leak("Naime Xandor", t.into()) > 0, "{t}");
    }
}

/// What the check counts in the plain form is masked by the round (issue #35), not refused: a name inside another word
#[test]
fn what_only_the_check_finds_is_masked() {
    for c in HIDDEN {
        let r = call(req("Naime Xandor", &[format!("bizimxan{c}dorlar geldi")]));
        assert_eq!((&r["state"], &r["leak"], &r["cleared"], &r["hidden"]), (&json!("new"), &json!(0), &json!(1), &json!(0)), "{r}");
        assert_eq!(r["chat"]["msgs"][2]["parts"][0][1], "[ad] geldi");
    }
}

/// Text without a name keeps every character
#[test]
fn ordinary_text_and_emoji_sequences_stay_as_they_are() {
    let mut texts: Vec<String> = ["aile 👨\u{200d}👩\u{200d}👧\u{200d}👦 geldi", "tamam ❤\u{fe0f}\u{200d}🔥", "1\u{fe0f}\u{20e3} numara", "5 m² alan, 1½ kat…",
                                  "👩🏽\u{200d}🚒 ve 🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}", "\u{0641}\u{064e}\u{0631}\u{200c}\u{0647}", "ka\u{301}pı açık"]
        .iter().map(|s| s.to_string()).collect();
    texts.extend(each(|c| format!("yük{c}ler tes{c}lim edildi")));
    for (t, s) in masked("Naime Xandor", &texts).iter().zip(&texts) {
        assert_eq!(*t, kept(s));
    }
    // and next to a masked name
    assert_eq!(masked("Naime Xandor", &["yük\u{200b}ler 👨\u{200d}👩\u{200d}👧 Xan\u{200b}dor ❤\u{fe0f}".to_string()]),
               ["yük\u{200b}ler 👨\u{200d}👩\u{200d}👧 Kişi 1 ❤\u{fe0f}"]);
}

/// A long text with a hidden character and many names: masked, also when there are too many places to compare
#[test]
fn a_long_text_is_masked() {
    let t = format!("tes\u{200b}lim {}Xan\u{200b}dor", "Xandor ile Orhan geldi, ".repeat(900));
    let out = masked("Naime Xandor", &[t]);
    assert!(!seen(&out[0]).contains("Xandor") && !out[0].contains("Orhan"));
}
