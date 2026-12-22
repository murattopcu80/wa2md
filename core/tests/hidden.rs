//! Characters that hide a name from the masking (issue #37): zero-width characters, soft hyphen, combining marks and
//! look-alike letters inside a name, a phone number, an e-mail address or a listed name. The masking and the leak check of
//! the tab round read such a word as a person does; ordinary text and emoji sequences keep every character.
//! Invented names and numbers only.

use serde_json::{json, Value};
use wa2md_core::plain::{plain_str, FORMS};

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
        assert_eq!(t, "dün Kişi 1'e verdim");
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

/// Findings of the first review: raw text in brackets, look-alikes and marks next to hidden characters, decomposed words
#[test]
fn no_word_comes_back_and_no_reading_is_missed() {
    for (text, never) in [("[Mehmet\u{200b}xyz g\u{200b}e\u{200b}l\u{200b}d\u{200b}i ve Xan\u{200b}dor da geldi]", "Mehmet"),
                          ("[0500 000 00 00\u{200b}5 g\u{200b}e\u{200b}l\u{200b}di ve Xan\u{200b}dor da geldi]", "0500"),
                          ("[Meh\u{200b}met Yıl\u{200b}maz, Orhan]", "Mehmet"), ("Ayşe 1\u{fe0f}\u{20e3} Orhan Vexlar 0500 000 00 00", "Vexlar"),
                          ("ⓧ\u{200b}ⓐ\u{200b}ⓝ\u{200b}ⓓ\u{200b}ⓞ\u{200b}ⓡ geldi", "ⓧ"), ("Ⓧ\u{200b}andor geldi", "andor"),
                          ("vexlar＠\u{200b}ornek．com", "vexlar"), ("Xa\u{64e}ndor geldi", "ndor"), ("Xan\u{e31}dor geldi", "dor")] {
        let out = masked("Naime Xandor", &[text.to_string()]);
        assert!(!seen(&out[0]).contains(never), "{text}: {}", out[0]);
    }
    let out = masked("Naime Özvex", &["bizimO\u{308}zve\u{300}xlar geldi".to_string()]);
    assert!(!out[0].contains("zve"), "{}", out[0]);
}

fn chat(msgs: &[(&str, &str)]) -> Vec<String> {
    let msgs: Vec<Value> = msgs.iter().map(|(s, t)| json!({"s": s, "p": [["text", t]]})).collect();
    let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "code": null, "extra": null, "group": true, "no_media": true}));
    assert!(r["error"].is_null(), "{r}");
    r["msgs"].as_array().unwrap().iter().map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect()
}

/// Findings of the second review: a person of the text never gets a participant's label, a participant only their own
#[test]
fn a_label_stays_with_its_person() {
    let z = "\u{200b}";
    call(json!({"op": "config", "lang": "tr", "packs": ["tr"], "pinned": null, "missing": []}));
    let r = chat(&[("Naime Xandor", &format!("Or{z}han Yıl{z}maz Ay{z}şe Yıl{z}maz geldi")), ("Orhan Plimm", &format!("Or{z}han Yıl{z}maz borcunu ödemedi"))]);
    let (a, b) = (r[0].trim_end_matches(" geldi"), r[1].trim_end_matches(" borcunu ödemedi"));
    assert!(a.starts_with(b) && b.starts_with("Kişi "), "{r:?}");
    assert!(!r.concat().contains("Kişi 1") && !r.concat().contains("Kişi 2"), "{r:?}");
    for (first, second) in [("René Vexlar", "Rene Vexlar"), ("Rene Vexlar", "René Vexlar")] {
        for (name, label) in [(first, "Kişi 1"), (second, "Kişi 2")] {
            let text = format!("{} geldi", name.replace("lar", &format!("{z}lar")));
            assert_eq!(chat(&[(first, "selam"), (second, "selam"), ("Naime Xandor", &text)])[2], format!("{label} geldi"));
        }
    }
}

/// Two names next to each other: each keeps its own label, also where the engine itself knows only a part of the first
#[test]
fn neighbours_keep_their_labels() {
    let z = "\u{200b}";
    call(json!({"op": "config", "lang": "tr", "packs": ["tr"], "pinned": null, "missing": []}));
    for t in ["Xandor O|rhan Yıl|maz ORHAN bey", "] Naime N|aime Orhan ORHAN", "Xandor Y|ılmaz Zelvo, PLIMM geldi"] {
        let plain = chat(&[("Naime Xandor", "selam"), ("Orhan Plimm", "selam"), ("Naime Xandor", &t.replace('|', ""))]);
        assert!(plain[2].contains("Kişi 3") && plain[2].contains("Kişi 2"), "{plain:?}");
        // the number of a new person can be another one, the participants keep theirs
        let r = chat(&[("Naime Xandor", "selam"), ("Orhan Plimm", "selam"), ("Naime Xandor", &t.replace('|', z))]);
        assert_eq!(r[2].replace("Kişi 4", "Kişi 3"), plain[2]);
    }
}

/// The reader of the bare form also reads the messages without a mark of their own plainly
#[test]
fn the_bare_form_has_no_hidden_characters() {
    call(json!({"op": "config", "lang": "tr", "packs": null, "pinned": null, "missing": []}));
    let third = |x: &str| format!("abi ve Kony{x}a bey Konya yük Orhan Plimm");
    let plain = chat(&[("Naime Xandor", "selam"), ("Orhan Plimm", "selam"), ("Orhan Plimm", "Konya Konya"), ("Orhan Plimm", &third(""))]);
    assert_eq!(plain[2], "Kişi 3 Kişi 3");
    let r = chat(&[("Naime Xandor", "selam"), ("Orhan Plimm", "selam"), ("Orhan Plimm", "Kony\u{301}a Konya"), ("Orhan Plimm", &third("\u{34f}"))]);
    assert_eq!(r[2], plain[2]);
}

/// Third review: a message that is one long run of such characters takes no noticeable time
#[test]
fn a_long_run_takes_no_time() {
    let t = std::time::Instant::now();
    for (a, b) in [("1", "\u{fe0f}\u{20e3}"), ("x", "\u{fe0f}\u{20e3}"), ("1", "\u{200b}"), ("a", "\u{301}"), ("", "1\u{fe0f}\u{20e3}")] {
        for form in FORMS {
            plain_str(&format!("{a}{} Xandor", b.repeat(100_000)), form);
        }
    }
    assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
}

/// Second review: hidden characters change the language packs that are selected; the plain form selects its own
#[test]
fn the_plain_form_selects_its_own_packs() {
    let z = "\u{200b}";
    call(json!({"op": "config", "lang": "tr", "packs": null, "pinned": null, "missing": []}));
    let r = chat(&[("Naime Xandor", "0500 000 00 00 kod 482913 Dorin Zelvo Xandor"), ("Orhan Plimm", &format!("05{z}00 00{z}0 00 00 Xand{z}or"))]);
    assert!(!r[0].contains("482913"), "{r:?}");
    let r = chat(&[("Naime Xandor", &format!("Vexlar kod 482913 A{z}nkara'd{z}an"))]);
    assert!(!r[0].contains("482913"), "{r:?}");
}

/// Invented chats with hidden characters, marks, keycaps, brackets and phones: (1) every word that the engine masks without the
/// plain forms (the behaviour before) is masked, (2) so is every word that it masks in the text as a person reads it.
#[test]
fn nothing_is_masked_less_than_before_nor_than_in_the_plain_text() {
    use wa2md_core::engine::anonymizer::plain_forms_off_for_test as off;
    let words = ["Xandor", "Naime", "orhan", "Plimm", "Mehmet", "Yılmaz", "Ayşe", "Vexlar", "Kestel", "Nakliyat", "Ltd", "Yetkili:", "Sayın", "kod", "482913", "the", "invoice",
                 "geldi", "ve", "aradı,", "yük", "[", "]", "0500 000 00 00", "vex@ornek.com", "1\u{fe0f}\u{20e3}", "👨\u{200d}👩", "Bey", "\n", "-"];
    let mut seed = 11u32;
    let mut next = move |n: usize| -> usize {
        seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
        (seed >> 16) as usize % n
    };
    let label = |t: &str| -> Vec<String> {
        // the words that are left readable: letters of a run that is no label
        let t = seen(t).replace("Kişi-", "Kişi ").replace("[kod]", " ");
        let mut v: Vec<String> = t.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| w.chars().count() > 2)
            .map(|w| w.trim_end_matches("Kişi").to_string()).filter(|w| !w.is_empty()).collect();
        v.sort();
        v
    };
    let mask = |texts: &[String], plain_off: bool| -> Vec<String> {
        off(plain_off);
        let msgs: Vec<Value> = texts.iter().enumerate().map(|(i, t)| json!({"s": (["Naime Xandor", "Orhan Plimm"][i % 2]), "p": [["text", t]]})).collect();
        let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "code": null, "extra": null, "group": true, "no_media": true}));
        off(false);
        assert!(r["error"].is_null(), "{r}");
        r["msgs"].as_array().unwrap().iter().map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect()
    };
    for chat in 0..200 {
        // one pack, and the automatic selection
        call(json!({"op": "config", "lang": "tr", "packs": if chat % 2 == 0 { json!(["tr"]) } else { Value::Null }, "pinned": null, "missing": []}));
        let plain: Vec<String> = (0..1 + next(6)).map(|_| (0..1 + next(9)).map(|_| words[next(words.len())]).collect::<Vec<_>>().join(" ")).collect();
        let hidden: Vec<String> = plain.iter().map(|t| {
            let c: Vec<char> = t.chars().collect();
            let mut s = String::new();
            for (i, x) in c.iter().enumerate() {
                s.push(*x);
                if x.is_alphanumeric() && c.get(i + 1).map_or(false, |y| y.is_alphanumeric() || *y == '@') && next(5) == 0 {
                    s.push(HIDDEN[next(HIDDEN.len())]);
                }
            }
            s
        }).collect();
        let (new, before, read) = (mask(&hidden, false), mask(&hidden, true), mask(&plain, true));
        for i in 0..plain.len() {
            let now = label(&new[i]);
            for (old, what) in [(label(&before[i]), "before"), (label(&read[i]), "plain")] {
                // a word of the text that is readable now was readable there as often
                for w in label(&plain[i]) {
                    let n = |v: &[String]| v.iter().filter(|x| **x == w).count();
                    if what == "before" && n(&label(&hidden[i])) != n(&label(&plain[i])) {
                        continue;
                    }
                    assert!(n(&now) <= n(&old), "chat {chat} {what} {w:?}\n text {:?}\n now  {:?}\n then {:?}", hidden[i], new[i],
                            if what == "plain" { &read[i] } else { &before[i] });
                }
            }
        }
    }
}

/// A long text with a hidden character and many names: masked, also when there are too many places to compare
#[test]
fn a_long_text_is_masked() {
    let t = format!("tes\u{200b}lim {}Xan\u{200b}dor", "Xandor ile Orhan geldi, ".repeat(900));
    let out = masked("Naime Xandor", &[t]);
    assert!(!seen(&out[0]).contains("Xandor") && !out[0].contains("Orhan"));
}
