//! Issue #63: the name of a participant typed without its marks (`Demiroğlu` -> `demiroglu`) and glued to other text goes
//! out readable in a web round. The leak check of the round (tab.rs) knew a name by its bare letters only in a text with
//! a combining mark (`Form::Bare`); now it reads them in the text of every message (`LeakInput::spelled`). Invented names
//! only. The check with and without this reading is compared here (`as_before`: the test hook of the reading), also on
//! generated chats; the shared only-adds test of #61 (not yet on main) has a line for it as well.

mod common;

use common::call;
use serde_json::{json, Value};

const PACKS: [&[&str]; 3] = [&["tr"], &["en"], &["tr", "en"]];

/// A web round of a group: every one of `people` says `tamam`, then the first one says `text`. -> the whole reply
fn round(people: &[&str], text: &str, packs: &[&str]) -> Value {
    round_of(people, "Deneme Grubu", &[text], packs, false)
}

/// A web round of the group `title`: every one of `people` says `tamam`, then the first one says each of `texts`. With
/// `media` the last message has a saved photo, whose key (`media-1`) goes out with the round. -> the whole reply
fn round_of(people: &[&str], title: &str, texts: &[&str], packs: &[&str], media: bool) -> Value {
    let said: Vec<(&str, &str)> = people.iter().map(|p| (*p, "tamam")).chain(texts.iter().map(|t| (people[0], *t))).collect();
    let rows: Vec<Value> = said.iter().enumerate().map(|(i, (who, t))| {
        let saved = if media && i + 1 == said.len() { json!([{"kind": "image", "key": "media-1"}]) } else { json!([]) };
        json!({"id": format!("3EB0{i:012}"), "system": null, "out": false, "stamp": format!("[10:{i:02}, 20.12.2026] {who}: "),
               "meta": format!("10:{i:02}"), "author": who, "text": t, "quote": null, "deleted": false, "forwarded": false,
               "media": saved, "divider": null})
    }).collect();
    let conf = call(json!({"op": "config", "lang": packs[0], "packs": packs, "pinned": null, "missing": []}));
    assert!(conf["error"].is_null(), "{conf}");
    let r = call(json!({"op": "tab_round", "rows": rows, "chat": title, "today": "2026-12-21", "lang": packs[0],
                        "packs": packs, "opts": {"media": media}, "select": {}}));
    assert!(r["error"].is_null(), "{texts:?}: {r}");
    r
}

/// What the check answered before it read a name typed without its marks (the hook of the reading: the check as it is on
/// main), for the same call
fn as_before<T>(f: impl FnOnce() -> T) -> T {
    wa2md_core::tab::spelled_names_off_for_test(true);
    let r = f();
    wa2md_core::tab::spelled_names_off_for_test(false);
    r
}

/// The last text of a round that went out; None when it was refused
fn last(r: &Value) -> Option<String> {
    if r["state"] != "new" {
        return None;
    }
    r["chat"]["msgs"].as_array().and_then(|a| a.last()).and_then(|m| m["parts"][0][1].as_str()).map(|t| t.to_string())
}

/// Every text of `texts` in a round with `people`, with each pack selection: the rounds in which one of `names` (lower
/// case) is readable. A refused round shows nothing.
fn readable(people: &[&str], texts: &[&str], names: &[&str]) -> Vec<String> {
    let mut bad = Vec::new();
    for packs in PACKS {
        for text in texts {
            if let Some(out) = last(&round(people, text, packs)) {
                let low = out.to_lowercase();
                if names.iter().any(|n| low.contains(n)) {
                    bad.push(format!("[{}] {text:?} -> {out:?}", packs.join("+")));
                }
            }
        }
    }
    bad
}

const DEMIROGLU: [&str; 2] = ["Naime Xandor", "Şölen Demiroğlu"];

// ---------------------------------------------------------------- the finding (red before the fix)
/// The rows of the issue: `demiroglu_a burada` with the participant `Şölen Demiroğlu`, with every pack selection
#[test]
fn a_surname_without_its_marks_glued_by_underscore_is_not_readable() {
    let bad = readable(&DEMIROGLU, &["demiroglu_a burada"], &["demiroglu"]);
    assert!(bad.is_empty(), "the surname of a participant is readable:\n{}", bad.join("\n"));
    // the round is not refused for it: the word is replaced by the label of a cleared name
    let r = round(&DEMIROGLU, "demiroglu_a burada", &["tr"]);
    assert_eq!((last(&r).as_deref(), r["leak"].as_u64(), r["cleared"].as_u64()), (Some("[ad] burada"), Some(0), Some(1)), "{r}");
}

/// The same name glued in the other ways: capitals, a word before it, digits, letters, and the given name
#[test]
fn a_name_without_its_marks_glued_to_digits_or_letters_is_not_readable() {
    let texts = ["Demiroglu_a burada", "DEMIROGLU_A burada", "a_demiroglu burada", "demiroglu34 burada", "xdemiroglu burada",
                 "34demiroglu burada", "solen_a burada", "x_solen_1 burada", "solen.demiroglu_a burada"];
    let bad = readable(&DEMIROGLU, &texts, &["demiroglu", "solen"]);
    assert!(bad.is_empty(), "the name of a participant is readable:\n{}", bad.join("\n"));
}

/// With the English pack alone the engine does not know the word without its marks at all: the check does
#[test]
fn a_name_without_its_marks_is_not_readable_with_the_english_pack() {
    let mut bad = Vec::new();
    for text in ["demiroglu burada", "demiroglu.a burada", "ask demiroglunun about it"] {
        let out = last(&round(&DEMIROGLU, text, &["en"]));
        if out.as_deref().map_or(false, |o| o.contains("demiroglu")) {
            bad.push(format!("{text:?} -> {out:?}"));
        }
    }
    assert!(bad.is_empty(), "the surname of a participant is readable:\n{}", bad.join("\n"));
}

/// Open on main since the review of #58: a mask of the engine takes the only combining mark of the text, so the check no
/// longer read the text by its bare letters and `solen_a` beside a participant `Şölen` went out
#[test]
fn a_name_without_its_marks_beside_a_masked_word_with_a_mark_is_not_readable() {
    let bad = readable(&["Naime Yılmaz", "Veli Şölen"], &["dün yılmaz\u{301} geldi, solen_a burada"], &["solen"]);
    assert!(bad.is_empty(), "the name of a participant is readable:\n{}", bad.join("\n"));
}

/// A short name (fewer than five letters) typed without its marks: found where `_` or a digit is glued to it and no
/// letter stands beside it
#[test]
fn a_short_name_without_its_marks_glued_by_underscore_or_digits_is_not_readable() {
    for (people, texts, name) in [
        (["Naime Xandor", "Pelin Gül"], &["gul_a geldi", "gul34 geldi", "a_gul geldi", "GUL_1 geldi"][..], "gul"),
        (["Naime Xandor", "Ömer Dorn"], &["omer_1 geldi", "34omer geldi"][..], "omer"),
        (["Naime Xandor", "Veli Şen"], &["sen_1 geldi"][..], "sen"),
        (["Naime Xandor", "Ayşe Çelik"], &["ayse34 geldi", "ayse_c geldi"][..], "ayse"),
    ] {
        let bad = readable(&people, texts, &[name]);
        assert!(bad.is_empty(), "the name of a participant is readable:\n{}", bad.join("\n"));
    }
    // the everyday words of the review (round 1, finding 1), glued: each is cleared
    for (who, _, glued, name) in SHORT {
        let bad = readable(&["Naime Xandor", who], glued, &[name]);
        assert!(bad.is_empty(), "the name of a participant is readable:\n{}", bad.join("\n"));
    }
}

// ---------------------------------------------------------------- the review of round 1 (red on c23c0b7)
/// (participant, texts with the short name on its own, texts with it glued to `_` or a digit, the name without its marks)
const SHORT: [(&str, &[&str], &[&str], &str); 7] = [
    ("Veli Şen", &["bunu sen yap", "sen", "Sen gel", "SEN mi", "sen, gel", "sen.", "(sen)", "sen-de gel", "sen'in işin", "ben\nsen\no"],
     &["sen_1 geldi", "x_sen geldi", "7sen geldi"], "sen"),
    ("Veli Çam", &["cam kırıldı", "bu cam temiz"], &["cam34 geldi", "cam_a geldi"], "cam"),
    ("Veli Baş", &["bas git", "frene bas"], &["_bas geldi", "bas7 geldi"], "bas"),
    ("Veli Taş", &["bir tas çorba", "tas getir"], &["tas_a geldi", "5tas geldi"], "tas"),
    ("Veli Çan", &["can sıkıntısı", "bu can yanar"], &["_can geldi", "9can geldi"], "can"),
    ("Veli Şan", &["san ki öyle", "öyle san"], &["san_2 geldi", "san34 geldi"], "san"),
    ("Pelin Gül", &["gul geldi", "bana gul"], &["gul34 geldi", "gul_a geldi"], "gul"),
];

/// Finding 1: a short name typed without its marks that stands on its own is an everyday word (`sen` beside a
/// participant `Şen`, `cam` beside `Çam`): the round is what it was before the reading, in every pack selection. A miss
/// that stays, as before: `gul geldi` beside a participant `Gül`.
#[test]
fn a_short_name_without_its_marks_on_its_own_is_an_everyday_word() {
    let mut bad = Vec::new();
    for (who, alone, _, _) in SHORT {
        let people = ["Naime Xandor", who];
        for packs in PACKS {
            for text in alone {
                let (was, now) = (as_before(|| round(&people, text, packs)), round(&people, text, packs));
                if now != was {
                    bad.push(format!("[{}] {who}: {text:?} -> {:?}, before {:?}", packs.join("+"), last(&now), last(&was)));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} rounds differ from the check as it was:\n{}", bad.len(), bad.join("\n"));
    // the row of the review, as it is on main: readable, nothing cleared
    for packs in PACKS {
        let r = round(&["Naime Xandor", "Veli Şen"], "bunu sen yap", packs);
        assert_eq!(last(&r).as_deref(), Some("bunu sen yap"), "[{}] {r}", packs.join("+"));
        assert!(r.get("cleared").is_none() && r.get("hidden").is_none(), "{r}");
    }
}

/// Finding 2: the bare letters of a participant's name or of a title word are those of a string the round writes itself
/// (the key of a saved file `media-1`, the label of a person `Person 2`, the label of a hidden message): the reading
/// counted them where the clearing step cannot change anything, and the chat was refused for good. Such a round is what
/// it was before the reading.
#[test]
fn a_name_whose_bare_letters_the_round_writes_itself_refuses_no_round() {
    let mut bad = Vec::new();
    for (who, title, media, text) in [
        ("Veli Média", "Deneme Grubu", true, "merhaba"),
        ("Veli Dorn", "Média Grubu", true, "merhaba"),
        ("Veli Pérson", "Deneme Grubu", false, "merhaba"),
        ("Veli Dorn", "Pérson Grubu", false, "merhaba"),
        ("Veli Pérson", "Deneme Grubu", false, "Zorvan Quell aradı, Kelly Harrison da"),
        ("Veli Phöne", "Deneme Grubu", false, "ara: 0532 111 22 33"),
        ("Veli Hídden", "Deneme Grubu", true, "yeni deneme_2 hazır"),
        ("Veli Dorn", "Chát Odası", true, "merhaba"),
    ] {
        let people = ["Naime Xandor", who];
        for packs in PACKS {
            let was = as_before(|| round_of(&people, title, &[text], packs, media));
            let now = round_of(&people, title, &[text], packs, media);
            if was["state"] != "new" || now != was {
                bad.push(format!("[{}] {who} in {title:?}, {text:?}: {} leak {} -> {} leak {}", packs.join("+"), was["state"], was["leak"],
                                 now["state"], now["leak"]));
            }
        }
    }
    assert!(bad.is_empty(), "{} rounds are not what they were:\n{}", bad.len(), bad.join("\n"));
}

/// Every string of the labels of both packs, and the key of a saved file
fn label_strings() -> Vec<String> {
    fn strings(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::String(s) => out.push(s.clone()),
            Value::Array(a) => a.iter().for_each(|x| strings(x, out)),
            Value::Object(o) => o.values().for_each(|x| strings(x, out)),
            _ => {}
        }
    }
    let data: Value = serde_json::from_str(include_str!("../data/packs.json")).expect("packs.json");
    let mut out = vec!["media-1".to_string()];
    for (_, pack) in data["packs"].as_object().expect("packs") {
        strings(&pack["labels"], &mut out);
    }
    out
}

const MARKED: [(char, char); 20] = [('a', 'á'), ('e', 'é'), ('i', 'í'), ('o', 'ó'), ('u', 'ú'), ('c', 'ç'), ('s', 'ş'), ('g', 'ğ'),
    ('n', 'ñ'), ('y', 'ý'), ('A', 'Á'), ('E', 'É'), ('I', 'Í'), ('O', 'Ó'), ('U', 'Ú'), ('C', 'Ç'), ('S', 'Ş'), ('G', 'Ğ'),
    ('N', 'Ñ'), ('Y', 'Ý')];
const TURKISH: [(char, char); 12] = [('c', 'ç'), ('g', 'ğ'), ('i', 'ı'), ('o', 'ö'), ('s', 'ş'), ('u', 'ü'), ('C', 'Ç'), ('G', 'Ğ'),
    ('I', 'İ'), ('O', 'Ö'), ('S', 'Ş'), ('U', 'Ü')];

/// A word in ASCII letters: the Turkish letters and the letters of `MARKED` by their base letter
fn ascii(w: &str) -> String {
    w.chars().map(|c| TURKISH.iter().chain(MARKED.iter()).find(|x| x.1 == c).map_or(c, |x| x.0)).collect()
}

/// A word with a mark that its bare letters do not have: on its first letter that takes one
fn marked(w: &str) -> Option<String> {
    let at = w.chars().position(|c| MARKED.iter().any(|x| x.0 == c))?;
    Some(w.chars().enumerate().map(|(i, c)| if i == at { MARKED.iter().find(|x| x.0 == c).map_or(c, |x| x.1) } else { c }).collect())
}

/// The words (two letters or more) of the strings the round writes itself, each as it is, in ASCII letters and with a
/// mark: `Kişi`, `Kisi`, `Kíşi`; `Person`, `Pérson`; `media`, `média`; `konum`, `kónum`; the words of the header labels.
fn label_words() -> Vec<String> {
    let mut out = Vec::new();
    for s in label_strings() {
        for w in s.split(|c: char| !c.is_alphabetic()).filter(|w| w.chars().count() >= 2) {
            out.extend([Some(w.to_string()), Some(ascii(w)), marked(w), marked(&ascii(w))].into_iter().flatten());
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The general property behind finding 2, on generated chats: a round that goes out with the check as it was goes out
/// with the reading too (it may gain cleared words, it is never refused for them). The chats: a participant or a title
/// word is a word of the labels and fixed strings of a pack, as it is written, in ASCII letters and with a mark; the
/// texts hold that word typed in ASCII letters (glued and on its own), another participant's name typed without its
/// marks, names and numbers that the engine labels, a number and a title word that the check clears, and a saved photo.
#[test]
fn a_round_that_goes_out_without_the_reading_goes_out_with_it() {
    let words = label_words();
    for known in ["Kişi", "Kisi", "Person", "Pérson", "Sohbet", "Chat", "Çhat", "konum", "kónum", "telefon", "media", "média", "ad",
                  "no", "Katılımcılar", "Katilimcilar", "Participants", "gizlendi", "hídden", "başlık", "baslik", "ñame", "títle"] {
        assert!(words.iter().any(|w| w == known), "{known} is a form of a label word: {} words", words.len());
    }
    let mut threads = Vec::new();
    for packs in PACKS {
        let words = words.clone();
        threads.push(std::thread::spawn(move || {
            // (rounds, of them sent before, of them changed by the reading, the refused ones)
            let (mut rounds, mut sent, mut changed, mut bad) = (0usize, 0usize, 0usize, Vec::new());
            for w in &words {
                let typed = ascii(w).to_lowercase();
                let texts = [format!("{typed}_1 geldi, {typed} de"), "demiroglu_a burada, solen34 de".to_string(),
                             format!("Zorvan Quell aradı, {typed}7 ve deneme_2"), "kod 918273645509 tamam, ara 0532 111 22 33".to_string(),
                             "merhaba".to_string()];
                let texts: Vec<&str> = texts.iter().map(|t| t.as_str()).collect();
                let (member, title) = (format!("Veli {w}"), format!("{w} Grubu"));
                for (who, title) in [(member.as_str(), "Deneme Grubu"), ("Veli Dorn", title.as_str())] {
                    let people = ["Naime Xandor", who, "Şölen Demiroğlu"];
                    let was = as_before(|| round_of(&people, title, &texts, packs, true));
                    let now = round_of(&people, title, &texts, packs, true);
                    rounds += 1;
                    sent += (was["state"] == "new") as usize;
                    changed += (now != was) as usize;
                    if was["state"] == "new" && now["state"] != "new" {
                        bad.push(format!("[{}] {who} in {title:?}: new -> {} leak {}", packs.join("+"), now["state"], now["leak"]));
                    }
                }
            }
            (rounds, sent, changed, bad)
        }));
    }
    let (mut rounds, mut sent, mut changed, mut bad) = (0usize, 0usize, 0usize, Vec::new());
    for t in threads {
        let (r, s, c, b) = t.join().expect("round thread");
        (rounds, sent, changed) = (rounds + r, sent + s, changed + c);
        bad.extend(b);
    }
    println!("never a refusal: {} forms of label words, {rounds} rounds compared (participant and title word, 3 pack selections), \
              {sent} sent before, {changed} changed by the reading, {} refused only with it", words.len(), bad.len());
    assert!(sent * 2 > rounds && changed > 0, "the comparison compares: {sent} of {rounds} rounds sent before, {changed} changed");
    assert!(bad.is_empty(), "{} rounds that went out are refused with the reading:\n{}", bad.len(), bad[..bad.len().min(20)].join("\n"));
}

// ---------------------------------------------------------------- the review of round 2 (red on 4715473)
/// The label that takes the place of a find of the reading holds a name of the round itself (`nam` of a participant `Nam`
/// in `[name]`): the check as it was counts that label, so the message became `[hidden]`, and with a second name in
/// that label (`den` of `van den Berg`) the round was refused, though it goes out without the reading. Such a find gets
/// the neutral label `[-]`.
#[test]
fn a_find_whose_label_holds_a_name_of_the_round_gets_the_neutral_label() {
    for (people, title, text, want, name) in [
        (["Nam Nguyễn", "Jan van den Berg"], "Deneme Grubu", "ask nguyen about it", "ask [-] about it", "nguyen"),
        (["Naime Xandor", "Şölen Demiroğlu"], "Hidden Name Club", "demiroglu_a burada", "[-] burada", "demiroglu"),
        // one such name alone: the message is not left out
        (["Nam Nguyễn", "Naime Xandor"], "Deneme Grubu", "ask nguyen about it", "ask [-] about it", "nguyen"),
    ] {
        let was = as_before(|| round_of(&people, title, &[text], &["en"], false));
        assert_eq!(was["state"], "new", "the round goes out with the check as it was: {was}");
        let now = round_of(&people, title, &[text], &["en"], false);
        assert_eq!((now["state"].as_str(), last(&now).as_deref(), now["cleared"].as_u64(), now["hidden"].as_u64()),
                   (Some("new"), Some(want), Some(1), Some(0)), "{people:?} in {title:?}: {now}");
        // every pack selection: sent as before, no message left out, the name typed without its marks not readable
        for packs in PACKS {
            let was = as_before(|| round_of(&people, title, &[text], packs, false));
            let now = round_of(&people, title, &[text], packs, false);
            let out = last(&now).unwrap_or_default().to_lowercase();
            assert!(was["state"] == "new" && now["state"] == "new" && now["hidden"].as_u64().unwrap_or(0) == 0 && !out.contains(name),
                    "[{}] {people:?} in {title:?}: {} -> {now}", packs.join("+"), was["state"]);
        }
    }
}

/// The runs of letters of a label (`[başlık]`: `başlık`) and every piece of three letters or more of each
fn pieces(label: &str) -> Vec<String> {
    let mut out = Vec::new();
    for w in label.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()) {
        let c: Vec<char> = w.chars().collect();
        out.push(w.to_string());
        for n in 3..c.len() {
            for i in 0..=c.len() - n {
                out.push(c[i..i + n].iter().collect());
            }
        }
    }
    out
}

/// A participant's name typed without its marks, glued and on its own, and a title word typed so
const LABEL_TEXTS: [&str; 4] = ["demiroglu_a burada", "ask demiroglu about it", "kosesi7 de geldi", "merhaba"];

/// A name part as a name is written: its first letter a capital
fn cap(w: &str) -> String {
    let mut c = w.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// The same property on the chats that the review of round 2 names: two name parts of the chat stand in the labels the
/// clearing step writes, the first in the label of a name, a title word or a number (`Nam`, `Ame`, `Tit`, `Ad`, `Baş`,
/// `Lık`), the second in the label of a message that is left out (`Den`, `Hid`, `Giz`, `Len`), each as it is written, in
/// ASCII letters and with a mark, for the labels of both packs. They are two participants (of four), the two parts of
/// one participant's name (of three), or two words of the title; the texts hold another participant's name typed
/// without its marks, glued and on its own, and a title word typed so. A round that goes out with the check as it was
/// goes out with the reading, and no message of it is left out only with the reading.
#[test]
fn a_round_whose_names_stand_in_the_cleared_labels_goes_out_as_before() {
    let data: Value = serde_json::from_str(include_str!("../data/packs.json")).expect("packs.json");
    let mut pairs: Vec<(String, String)> = Vec::new();
    for (_, pack) in data["packs"].as_object().expect("packs") {
        let label = |k: &str| pack["labels"][k].as_str().expect("a cleared label").to_string();
        let mut written = Vec::new();
        for w in ["cleared_name", "cleared_group", "cleared_number"].iter().flat_map(|k| pieces(&label(k))) {
            written.extend([Some(w.clone()), Some(ascii(&w)), marked(&w)].into_iter().flatten());
        }
        let whole = pieces(&label("cleared_message"));
        let mut left_out = Vec::new();
        for w in whole.iter().filter(|w| w.chars().count() == 3 || **w == whole[0]) {
            left_out.extend([w.clone(), ascii(w)]);
        }
        for a in &written {
            for b in &left_out {
                pairs.push((a.clone(), b.clone()));
            }
        }
    }
    pairs.sort();
    pairs.dedup();
    for (a, b) in [("nam", "den"), ("ame", "hid"), ("name", "hidden"), ("tit", "idd"), ("ad", "giz"), ("lık", "len"), ("lik", "gizlendi")] {
        assert!(pairs.contains(&(a.to_string(), b.to_string())), "{a} and {b} are pieces of the cleared labels: {} pairs", pairs.len());
    }
    let mut threads = Vec::new();
    for packs in PACKS {
        let pairs = pairs.clone();
        threads.push(std::thread::spawn(move || {
            // (rounds, of them sent before, refused only with the reading, with a message left out only with the reading)
            let (mut rounds, mut sent, mut refused, mut hidden) = (0usize, 0usize, Vec::new(), Vec::new());
            for (a, b) in pairs.iter() {
                let (a, b) = (cap(a), cap(b));
                let (one, two, both, club) = (format!("Veli {a}"), format!("Orhan {b}"), format!("{a} {b}"), format!("{a} {b} Köşesi"));
                let chats: [(Vec<&str>, &str); 3] = [
                    (vec!["Naime Xandor", one.as_str(), two.as_str(), "Şölen Demiroğlu"], "Deneme Köşesi"),
                    (vec!["Naime Xandor", both.as_str(), "Şölen Demiroğlu"], "Deneme Köşesi"),
                    (vec!["Naime Xandor", "Veli Dorn", "Şölen Demiroğlu"], club.as_str()),
                ];
                for (people, title) in &chats {
                    let was = as_before(|| round_of(people, title, &LABEL_TEXTS, packs, false));
                    let now = round_of(people, title, &LABEL_TEXTS, packs, false);
                    rounds += 1;
                    if was["state"] != "new" {
                        continue;
                    }
                    sent += 1;
                    let what = format!("[{}] {people:?} in {title:?}: new -> {} leak {} hidden {}", packs.join("+"), now["state"], now["leak"], now["hidden"]);
                    if now["state"] != "new" {
                        refused.push(what);
                    } else if now["hidden"].as_u64().unwrap_or(0) > was["hidden"].as_u64().unwrap_or(0) {
                        hidden.push(what);
                    }
                }
            }
            (rounds, sent, refused, hidden)
        }));
    }
    let (mut rounds, mut sent, mut refused, mut hidden) = (0usize, 0usize, Vec::new(), Vec::new());
    for t in threads {
        let (r, s, x, h) = t.join().expect("round thread");
        (rounds, sent) = (rounds + r, sent + s);
        refused.extend(x);
        hidden.extend(h);
    }
    println!("names in the cleared labels: {} pairs of name parts, {rounds} rounds compared (two participants, one participant, \
              title; 3 pack selections), {sent} sent before, {} refused only with the reading, {} with a message left out only with it",
             pairs.len(), refused.len(), hidden.len());
    assert!(sent * 2 > rounds, "the comparison compares: {sent} of {rounds} rounds sent before");
    assert!(refused.is_empty(), "{} rounds that went out are refused with the reading:\n{}", refused.len(), refused[..refused.len().min(20)].join("\n"));
    assert!(hidden.is_empty(), "{} rounds have a message left out only with the reading:\n{}", hidden.len(), hidden[..hidden.len().min(20)].join("\n"));
}

/// Not blocking in the review, pinned here: a name of five letters or more typed without its marks is a find inside a
/// longer word, exactly as the name in its own spelling is on main (`gönderdim` beside a participant `Önder` is cleared
/// there, so `gonderdim` is here); a title word typed without its marks has the label of a title word.
#[test]
fn a_long_name_without_its_marks_is_read_as_its_own_spelling_is() {
    for (who, own, typed) in [("Önder Dorn", "dün gönderdim sana", "dün gonderdim sana"), ("Veli Başar", "bunu başarsın diye", "bunu basarsın diye"),
                              ("Veli Aşkın", "çok aşkınsın bugün", "çok askınsın bugün")] {
        for packs in PACKS {
            let label = if packs[0] == "tr" { "[ad]" } else { "[name]" };
            // the name in its own spelling inside a word: cleared before the reading (on main) and now
            let was = as_before(|| round(&["Naime Xandor", who], own, packs));
            assert!(last(&was).map_or(false, |t| t.contains(label)) && was["cleared"] == 1, "[{}] {was}", packs.join("+"));
            assert_eq!(round(&["Naime Xandor", who], own, packs), was);
            // the same word typed without the marks: the same label in the same place
            let now = round(&["Naime Xandor", who], typed, packs);
            assert_eq!((last(&now), now["cleared"].as_u64()), (last(&was), Some(1)), "[{}] {now}", packs.join("+"));
        }
    }
    for packs in PACKS {
        let label = if packs[0] == "tr" { "[başlık]" } else { "[title]" };
        let people = ["Naime Xandor", "Veli Dorn"];
        // a title word in its own spelling has the label of a title word (as on main); typed without its marks too
        let own = round_of(&people, "Ölçüm Köşesi", &["ölçüm_1 burada"], packs, false);
        assert_eq!(last(&own), Some(format!("{label} burada")), "[{}] {own}", packs.join("+"));
        let typed = round_of(&people, "Ölçüm Köşesi", &["olcum_1 burada, kosesi7 de"], packs, false);
        assert_eq!(last(&typed), Some(format!("{label} burada, {label} de")), "[{}] {typed}", packs.join("+"));
        // a short title word on its own is an everyday word, as a short name is
        let alone = round_of(&people, "Köşe Ekibi", &["kose başında, kose_1 de"], packs, false);
        assert_eq!(last(&alone), Some(format!("kose başında, {label} de")), "[{}] {alone}", packs.join("+"));
    }
}

// ---------------------------------------------------------------- guards (the same before and after the fix)
/// The letters of a short name inside another word are no find: the word stays, the round has no cleared place
#[test]
fn a_word_that_only_holds_the_letters_of_a_short_name_stays() {
    for (people, text) in [
        (["Naime Xandor", "Pelin Gül"], "uygulama_a hazır, regular iş"),
        (["Naime Xandor", "Ömer Dorn"], "customer_1 listesi"),
        (["Naime Xandor", "Veli Şen"], "insan_1 ve sende kalsın"),
        (["Naime Xandor", "Ayşe Dorn"], "paysera_2 hesabı"),
    ] {
        for packs in PACKS {
            let r = round(&people, text, packs);
            assert_eq!(last(&r).as_deref(), Some(text), "[{}] {r}", packs.join("+"));
            assert!(r.get("cleared").is_none() && r.get("hidden").is_none(), "{r}");
        }
    }
}

/// What the check did before with a name in its own spelling, from three letters on, it still does: the whole word around
/// it is cleared (`Ali` in `kalite_a`, `Can` in `scan_1`). Not changed here, in either direction.
#[test]
fn a_name_in_its_own_spelling_inside_a_word_is_cleared_as_before() {
    for (people, text, tr, en) in [
        (["Naime Xandor", "Ali Dorn"], "kalite_a raporu", "[ad] raporu", "[name] raporu"),
        (["Naime Xandor", "Can Dorn"], "scan_1 dosyası", "[ad] dosyası", "[name] dosyası"),
        (["Naime Xandor", "Şölen Demiroğlu"], "demiroğlu_a burada", "[ad] burada", "[name] burada"),
    ] {
        for packs in PACKS {
            let r = round(&people, text, packs);
            assert_eq!(last(&r).as_deref(), Some(if packs[0] == "tr" { tr } else { en }), "[{}] {r}", packs.join("+"));
        }
    }
}

/// Everyday words with `_` and file names beside a participant with marks in the name stay; a handle is masked by its
/// own rule, with its own label
#[test]
fn everyday_words_with_an_underscore_stay() {
    for packs in PACKS {
        let text = "rapor_son.pdf ve toplanti_notu hazir, dosya_2026_v2 de";
        let r = round(&DEMIROGLU, text, packs);
        assert_eq!(last(&r).as_deref(), Some(text), "[{}] {r}", packs.join("+"));
        assert!(r.get("cleared").is_none(), "{r}");
        let r = round(&DEMIROGLU, "@demiroglu_a yazdı", packs);
        assert_eq!(last(&r).as_deref(), Some(if packs[0] == "tr" { "[kullanıcı] yazdı" } else { "[user] yazdı" }), "{r}");
        assert!(r.get("cleared").is_none(), "{r}");
    }
}

/// Where the engine knows the word (Turkish pack), its label stays: the check has nothing to clear
#[test]
fn a_name_the_engine_masks_keeps_its_label() {
    for packs in [&["tr"][..], &["tr", "en"][..]] {
        let r = round(&DEMIROGLU, "demiroglu burada", packs);
        let out = last(&r).unwrap_or_default();
        assert!(out.starts_with("Kişi ") && out.ends_with(" burada") && r.get("cleared").is_none(), "[{}] {r}", packs.join("+"));
    }
}
