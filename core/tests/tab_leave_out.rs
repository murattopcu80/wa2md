//! Issue #35, the follow-up: a web round whose last count is not 0 after the clearing step was refused as a whole, and a
//! refused round is read again and refused again, so a chat could stand still. Now more messages are left out, in the
//! one form of a left-out message (`[gizlendi]` / `[hidden]`), until the same count is 0; a round that cannot reach 0 is
//! refused as before. Through `tab_round`, packs tr, en, tr+en, both label languages. Invented names and texts only.
//!
//! What makes such a round (the only way known): a mark written as a character of its own (`a` + U+0301) makes the
//! count read the WHOLE round by its letters alone, and then a word of another message, of a sender label or of the
//! marker is a name or title word (`Ozvex` for the title word `Özvex`). The step that clears a message reads that
//! message alone and sees nothing.

use serde_json::{json, Value};

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

const PACKS: [&[&str]; 3] = [&["tr"], &["en"], &["tr", "en"]];
const LANGS: [&str; 2] = ["tr", "en"];

fn marker(lang: &str) -> &'static str {
    if lang == "en" { "[hidden]" } else { "[gizlendi]" }
}

/// Row `i` of a round: one message a minute
fn row(i: usize, who: &str, text: &str) -> Value {
    let (h, mi) = ((i / 60) % 24, i % 60);
    json!({"id": format!("3EB0{i:012}"), "system": null, "out": false, "stamp": format!("[{h:02}:{mi:02}, 20.12.2026] {who}: "),
           "meta": format!("{h:02}:{mi:02}"), "author": who, "text": text, "quote": null, "deleted": false,
           "forwarded": false, "media": [], "divider": null})
}

fn request(title: &str, lang: &str, packs: &[&str], rows: &[(&str, &str)]) -> Value {
    let rows: Vec<Value> = rows.iter().enumerate().map(|(i, (who, t))| row(i, who, t)).collect();
    json!({"op": "tab_round", "rows": rows, "chat": title, "today": "2026-12-21", "lang": lang, "packs": packs,
           "opts": {}, "select": {}})
}

/// The reply of a masked tab round of the chat `title`: one row per (author, text)
fn round(title: &str, lang: &str, packs: &[&str], rows: &[(&str, &str)]) -> Value {
    call(request(title, lang, packs, rows))
}

/// The parts of every message of a round that went out
fn parts(r: &Value) -> Vec<Value> {
    assert_eq!(r["state"], "new", "the round does not go out: {}", brief(r));
    r["chat"]["msgs"].as_array().expect("msgs").iter().map(|m| m["parts"].clone()).collect()
}

/// A reply without its chat (for a message of a failed assertion)
fn brief(r: &Value) -> String {
    let mut r = r.clone();
    if let Some(o) = r.as_object_mut() {
        for k in ["chat", "last5", "stats"] {
            o.remove(k);
        }
    }
    r.to_string()
}

/// The numbers of the messages that are left out
fn left_out(r: &Value, lang: &str) -> Vec<usize> {
    parts(r).iter().enumerate().filter(|(_, p)| **p == json!([["text", marker(lang)]])).map(|(i, _)| i).collect()
}

const A: &str = "Deniz Çelik";
const B: &str = "Naime Xandor";
/// a word with a mark written as a character of its own, and the same word without it
const MARK: &str = "tama\u{301}m";
const PLAIN: &str = "tamam";

/// A round with `MARK` in its rows goes out with exactly the messages `want` left out, and every other message is the
/// message of the same round without the mark (`PLAIN` in its place), which goes out as it is.
fn goes_out_without(what: &str, title: &str, rows: &[(&str, &str)], want: &[usize], only_lang: Option<&str>) {
    let mut seen = 0;
    for packs in PACKS {
        for lang in LANGS.into_iter().filter(|l| only_lang.map_or(true, |o| o == *l)) {
            let r = round(title, lang, packs, rows);
            let plain: Vec<(&str, String)> = rows.iter().map(|(who, t)| (*who, t.replace(MARK, PLAIN))).collect();
            let plain: Vec<(&str, &str)> = plain.iter().map(|(who, t)| (*who, t.as_str())).collect();
            let reference = round(title, lang, packs, &plain);
            assert_eq!(r["state"], "new", "{what}, {packs:?} {lang}: the round is refused: {}", brief(&r));
            assert_eq!(r["leak"], 0, "{what}, {packs:?} {lang}");
            assert_eq!(left_out(&r, lang), want, "{what}, {packs:?} {lang}: {}", r["chat"]["msgs"]);
            for (i, (now, then)) in parts(&r).iter().zip(parts(&reference)).enumerate() {
                if !want.contains(&i) {
                    assert_eq!(*now, then, "{what}, {packs:?} {lang}, message {i}");
                }
            }
            seen += 1;
        }
    }
    assert!(seen >= 3, "{what}: {seen} rounds");
}

/// One offending message: all others come out. The clearing step leaves message 1 out (its label holds a title word),
/// and the mark of message 3 makes the count read the round by its letters alone: then the marker of message 1 is a
/// title word (`gizlendi` for `Gîzlendi`, `hidden` for `Hîdden`). Only message 3 can take that find away, so exactly
/// that message goes. (When the find is the label of the message's own sender, `Person` for a title word `Pérson`, the
/// clearing step leaves the message out itself, as before.)
#[test]
fn one_offending_message_is_left_out_and_all_others_come_out() {
    goes_out_without("marker", "Gîzlendi Başlık", &[(A, "selam"), (B, "yeni başlık"), (A, "olur"), (B, MARK), (B, "peki")], &[1, 3], Some("tr"));
    goes_out_without("marker", "Hîdden Title", &[(A, "selam"), (B, "new title"), (A, "olur"), (B, MARK), (B, "peki")], &[1, 3], Some("en"));
    goes_out_without("own sender", "Pérson Club", &[(A, "selam"), (B, "yarin gelirim"), (B, MARK), (A, "olur"), (B, "peki")], &[2], Some("en"));
}

/// A find across two neighbouring messages: one holds the word (`Ozvex`, the title word `Özvex` by its letters alone),
/// the other the mark that makes the count read it so. Either of them alone takes the find away, and the count cannot
/// say which of the two holds the word: both go, in either order, and also when they are no neighbours.
#[test]
fn a_find_that_two_messages_make_leaves_out_both() {
    let t = "Özvex Grubu";
    goes_out_without("word above", t, &[(A, "selam"), (B, "Ozvex toplantisi yarin"), (B, MARK), (A, "olur"), (B, "peki")], &[1, 2], None);
    goes_out_without("word below", t, &[(A, "selam"), (B, MARK), (B, "Ozvex toplantisi yarin"), (A, "olur"), (B, "peki")], &[1, 2], None);
    goes_out_without("apart", t, &[(B, "Ozvex toplantisi yarin"), (A, "selam"), (A, "olur"), (B, "peki"), (B, MARK)], &[0, 4], None);
    // one mark and three messages with the word
    goes_out_without("three words", t, &[(B, "Ozvex toplantisi yarin"), (A, "selam"), (B, MARK), (B, "ozvex kim"), (A, "olur"), (B, "OZVEX burada")],
                     &[0, 2, 3, 5], None);
}

/// Every message offends: the round goes out with markers only.
#[test]
fn a_round_in_which_every_message_offends_gives_only_markers() {
    let rows = [(A, "Ozvex geldi"), (B, MARK), (B, "Ozvex toplantisi yarin"), (A, "oldu\u{301}"), (B, "ozvex kim"), (A, "pe\u{301}ki")];
    for packs in PACKS {
        for lang in LANGS {
            let r = round("Özvex Grubu", lang, packs, &rows);
            assert_eq!(left_out(&r, lang), [0, 1, 2, 3, 4, 5], "{packs:?} {lang}");
            assert_eq!((r["leak"].as_u64(), r["hidden"].as_u64(), r["cleared"].as_u64(), r["n_real"].as_u64()), (Some(0), Some(6), Some(0), Some(6)),
                       "{packs:?} {lang}: {}", brief(&r));
        }
    }
}

/// No raw text in the reply or in an error: nothing of a left-out message (its words, its mark) and no name is in the
/// reply of a round that goes out, and a round that cannot reach 0 (the find is the label of every sender) has no chat.
#[test]
fn no_raw_text_is_in_the_reply_or_in_an_error() {
    let raw = ["Ozvex", "ozvex", "OZVEX", "toplantisi", "burada", "\u{301}", "Deniz", "Çelik", "Naime", "Xandor", "Özvex"];
    for packs in PACKS {
        for lang in LANGS {
            let r = round("Özvex Grubu", lang, packs, &[(B, "Ozvex toplantisi yarin"), (A, "selam"), (B, MARK), (B, "ozvex kim"), (A, "olur"), (B, "OZVEX burada")]);
            assert_eq!(r["state"], "new", "{packs:?} {lang}: {}", brief(&r));
            let reply = r.to_string();
            for x in raw {
                assert!(!reply.contains(x), "{packs:?} {lang}: {x:?} is in the reply {reply}");
            }
            // the label of every sender is a title word: leaving messages out cannot help
            let title = if lang == "en" { "Person Listesi" } else { "Kişi Listesi" };
            let r = round(title, lang, packs, &[(A, "selam"), (B, "Ozvex toplantisi yarin"), (B, MARK)]);
            assert_eq!(r["state"], "leak", "{packs:?} {lang}: {}", brief(&r));
            assert!(r["leak"].as_u64() > Some(0) && r["chat"].is_null() && r["error"].is_null(), "{packs:?} {lang}: {}", brief(&r));
            let reply = r.to_string();
            for x in raw.iter().chain(&["selam"]) {
                assert!(!reply.contains(x), "{packs:?} {lang}: {x:?} is in the reply {reply}");
            }
        }
    }
}

/// The rows of a long round: `n` messages of two senders, with `text(i)` as the text of message i
fn long_rows(n: usize, text: &dyn Fn(usize) -> Option<&'static str>) -> Vec<(&'static str, &'static str)> {
    const WORDS: [&str; 5] = ["selam", "olur", "peki", "geldim", "yarin gelirim"];
    (0..n).map(|i| (if i % 3 == 0 { A } else { B }, text(i).unwrap_or(WORDS[i % WORDS.len()]))).collect()
}

/// A long round: 500 messages, one of them with the word and one with the mark. Those two are left out and the 498
/// others come out.
#[test]
fn a_long_round_loses_only_the_messages_of_the_find() {
    let rows = long_rows(500, &|i| match i {
        137 => Some("Ozvex toplantisi yarin"),
        402 => Some(MARK),
        _ => None,
    });
    goes_out_without("500 messages", "Özvex Grubu", &rows, &[137, 402], Some("tr"));
}
