//! Issue #35, the follow-up: a web round whose last count is not 0 after the clearing step was refused as a whole, and a
//! refused round is read again and refused again, so a chat could stand still. Now more messages are left out, in the
//! one form of a left-out message (`[gizlendi]` / `[hidden]`), until the same count is 0; a round that cannot reach 0 is
//! refused as before. Through `tab_round`, packs tr, en, tr+en, both label languages. Invented names and texts only.
//!
//! What makes such a round (the only way known): a mark written as a character of its own (`a` + U+0301) makes the
//! count read the WHOLE round by its letters alone, and then a word of another message, of a sender label or of the
//! marker is a name or title word (`Ozvex` for the title word `Özvex`). The step that clears a message reads that
//! message alone and sees nothing.
//!
//! What goes: the message that holds the word AND the message with the mark (when in doubt mask: both messages of such
//! a find). The step reads every round the way the count reads a round with such a mark, whatever the round holds and
//! whichever messages it leaves out (the names by their bare letters as well, a word with a mark of its own without
//! its marks, also when the mark stands on a digit), so that it finds the message with the word and leaving out the
//! mark alone cannot make a word of another message readable. Where the find is no message's (a sender label, the
//! marker itself), the round is refused as before. The oracle of review round 1 (`oracle`) asks main's check, with a
//! mark added, about every round of this file that goes out only with the step.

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

/// A round that is refused without the step goes out with exactly the messages `want` left out, in every pack selection
/// and label language (`only_lang`: in that label language only). Every other message is the message of the refused
/// round, part by part: with the step off the same round is refused (`is_the_refused_round_but_for_the_left_out`).
fn goes_out_without(what: &str, title: &str, rows: &[(&str, &str)], want: &[usize], only_lang: Option<&str>) {
    let mut seen = 0;
    for packs in PACKS {
        for lang in LANGS.into_iter().filter(|l| only_lang.map_or(true, |o| o == *l)) {
            let q = request(title, lang, packs, rows);
            let what = format!("{what}, {packs:?} {lang}");
            assert_eq!(is_the_refused_round_but_for_the_left_out(&q, lang, &what), want, "{what}");
            let r = call(q.clone());
            assert_eq!(left_out(&r, lang), want, "{what}: {}", r["chat"]["msgs"]);
            shows_no_find(&q, &r, lang, &what);
            seen += 1;
        }
    }
    assert!(seen >= 3, "{what}: {seen} rounds");
}

/// One find in a round: all other messages come out. Message 1 holds a word of the chat title by its bare letters
/// (`Ozvex` for `Özvex`), which the count reads as that word because message 3 has a mark written as a character of
/// its own. The message with the word goes, and the message with the mark with it (when in doubt mask); the three
/// others are the messages of the refused round. (Exactly one message for one offender: the search on a made-up count,
/// `the_search_leaves_out_exactly_the_offenders_in_bounded_steps`. Through `tab_round` the message with the word and
/// the one with the mark are never the same: the clearing step reads a message with a mark by its bare letters itself
/// and clears the word.)
#[test]
fn one_find_loses_its_two_messages_and_all_others_come_out() {
    let t = "Özvex Grubu";
    goes_out_without("word above", t, &[(A, "selam"), (B, "Ozvex toplantisi yarin"), (A, "olur"), (B, MARK), (B, "peki")], &[1, 3], None);
    goes_out_without("word below", t, &[(A, "selam"), (B, MARK), (A, "olur"), (B, "Ozvex toplantisi yarin"), (B, "peki")], &[1, 3], None);
    goes_out_without("inside a word", t, &[(A, "selam"), (B, "yarin ozvexte bulusalim"), (A, "olur"), (B, MARK), (B, "peki")], &[1, 3], None);
}

/// A find across two neighbouring messages: one holds the word (`Ozvex`, the title word `Özvex` by its letters alone),
/// the one beside it the mark that makes the count read it so. Both go, in either order, and also when they are no
/// neighbours; one mark with three messages that hold the word loses all four.
#[test]
fn a_find_that_two_messages_make_leaves_out_both() {
    let t = "Özvex Grubu";
    goes_out_without("word above", t, &[(A, "selam"), (B, "Ozvex toplantisi yarin"), (B, MARK), (A, "olur"), (B, "peki")], &[1, 2], None);
    goes_out_without("word below", t, &[(A, "selam"), (B, MARK), (B, "Ozvex toplantisi yarin"), (A, "olur"), (B, "peki")], &[1, 2], None);
    goes_out_without("apart", t, &[(B, "Ozvex toplantisi yarin"), (A, "selam"), (A, "olur"), (B, "peki"), (B, MARK)], &[0, 4], None);
    goes_out_without("three words", t, &[(B, "Ozvex toplantisi yarin"), (A, "selam"), (B, MARK), (B, "ozvex kim"), (A, "olur"), (B, "OZVEX burada")],
                     &[0, 2, 3, 5], None);
}

/// Every message offends (each holds the word, or the mark that makes the count read it): the round goes out with
/// markers only.
#[test]
fn a_round_in_which_every_message_offends_gives_only_markers() {
    let rows = [(A, "Ozvex geldi"), (B, "ozvexe sor"), (B, "Ozvex toplantisi yarin"), (A, MARK), (B, "ozvex kim"), (A, "oldu\u{301}")];
    for packs in PACKS {
        for lang in LANGS {
            let r = round("Özvex Grubu", lang, packs, &rows);
            assert_eq!(left_out(&r, lang), [0, 1, 2, 3, 4, 5], "{packs:?} {lang}");
            assert_eq!((r["leak"].as_u64(), r["hidden"].as_u64(), r["cleared"].as_u64(), r["n_real"].as_u64()), (Some(0), Some(6), Some(0), Some(6)),
                       "{packs:?} {lang}: {}", brief(&r));
        }
    }
}

/// The marker itself is a find (the point of the review): the chat title holds a word that reads `gizlendi` / `hidden`
/// by its bare letters, the clearing step leaves message 1 out, and a mark makes the count read the marker as that
/// title word. Leaving out the message with the mark would bring the unchanged count to 0, and a name by its bare
/// letters in another message (`Celik`) would go out with it. The step reads every payload as the refused round was
/// read, so the marker stays a find whatever is left out: the round is refused with the reply of before, after one
/// count (all messages left out).
#[test]
fn a_round_whose_marker_is_a_find_is_refused_as_before() {
    for packs in PACKS {
        for (lang, title, word) in [("tr", "Gîzlendi Başlık", "yeni başlık"), ("en", "Hîdden Title", "new title")] {
            for rows in [vec![(A, "selam"), (B, word), (A, "olur"), (B, MARK), (B, "peki")],
                         vec![(A, "selam"), (B, word), (B, "Celik geldi mi"), (B, MARK), (B, "peki")]] {
                let q = request(title, lang, packs, &rows);
                let (on, off) = both(&q);
                assert_eq!(on, off, "{packs:?} {lang} {rows:?}");
                assert!(on.contains("\"state\":\"leak\"") && !on.contains("\"chat\"") && !on.contains("Celik"), "{packs:?} {lang}: {on}");
                call(q);
                assert_eq!(counts(), 1, "{packs:?} {lang} {rows:?}");
                // the same round without the mark goes out on main as well, the marker in it: what the round shows
                // without a mark is not this step's business
                let plain: Vec<(&str, &str)> = rows.iter().map(|(who, t)| (*who, if *t == MARK { PLAIN } else { *t })).collect();
                let (on, off) = both(&request(title, lang, packs, &plain));
                assert_eq!(on, off, "{packs:?} {lang} {plain:?}");
                assert!(on.contains("\"state\":\"new\"") && on.contains(marker(lang)), "{packs:?} {lang}: {on}");
            }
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

// ---------------------------------------------------------------- against the round as it was (the hook)
use std::collections::BTreeSet;
use wa2md_core::tab::{leave_out_counts_for_test as counts, leave_out_off_for_test as step_off, round_refused_for_test as refused,
                      to_leave_out_for_test as search, to_leave_out_from_for_test as search_from};

/// The reply of a round as a string, with the step on and off
fn both(q: &Value) -> (String, String) {
    let on = wa2md_core::api::call(&q.to_string());
    step_off(true);
    let off = wa2md_core::api::call(&q.to_string());
    step_off(false);
    (on, off)
}

/// A round that goes out after the step is the refused round in everything but the messages left out: the same reply
/// but for `state`, `leak`, `cleared`, `hidden` and `chat` (so the same boundary `last5`: a left-out message is seen and
/// is not read again, like a message that the clearing step leaves out; the same statistics, review count, dates,
/// pack), and its chat is the chat of the refused round (which never left the page: `round_refused_for_test`) with
/// the text of the left-out messages replaced by the marker and nothing else changed: code, people, and of every
/// message its day, sender, direction, media, key and, when it is not left out, every part. -> messages left out
fn is_the_refused_round_but_for_the_left_out(q: &Value, lang: &str, what: &str) -> Vec<usize> {
    let now = call(q.clone());
    let then = refused(q).unwrap_or_else(|e| panic!("{what}: {e}"));
    assert_eq!(then["state"], "leak", "{what}: the round was not refused: {}", brief(&then));
    assert_eq!(now["state"], "new", "{what}: the round is refused: {}", brief(&now));
    assert_eq!(now["leak"], 0, "{what}");
    let (a, b) = (now.as_object().unwrap(), then.as_object().unwrap());
    for (k, v) in b.iter().filter(|(k, _)| !["state", "leak", "cleared", "hidden", "refused_chat"].contains(&k.as_str())) {
        assert_eq!(a.get(k), Some(v), "{what}: {k} of the reply");
    }
    for k in a.keys() {
        assert!(b.contains_key(k) || ["chat", "cleared", "hidden"].contains(&k.as_str()), "{what}: the reply has {k}");
    }
    let (chat, was) = (&now["chat"], &then["refused_chat"]);
    assert_eq!((&chat["code"], &chat["people"]), (&was["code"], &was["people"]), "{what}");
    let (msgs, were) = (chat["msgs"].as_array().unwrap(), was["msgs"].as_array().unwrap());
    assert_eq!(msgs.len(), were.len(), "{what}");
    let (mut out, mut taken) = (Vec::new(), 0);
    let gone = |m: &Value| m["parts"].as_array().unwrap().last() == Some(&json!(["text", marker(lang)]));
    for (i, (m, w)) in msgs.iter().zip(were).enumerate() {
        if m == w {
            continue;
        }
        // left out now: every part with text is gone, the media placeholders stay, the marker is the last part
        assert!(gone(m) && !gone(w), "{what}, message {i}: {m} was {w}");
        let mut want = w.clone();
        let p = want["parts"].as_array_mut().unwrap();
        p.retain(|x| x[1].is_null());
        p.push(json!(["text", marker(lang)]));
        assert_eq!(*m, want, "{what}, message {i}");
        out.push(i);
        taken += 1;
    }
    assert_eq!(now["hidden"].as_u64(), Some(then["hidden"].as_u64().unwrap_or(0) + taken), "{what}: {} {}", brief(&now), brief(&then));
    assert!(now["cleared"].as_u64() <= Some(then["cleared"].as_u64().unwrap_or(0)), "{what}");
    out
}

/// Invariant 1 and the state after the round, on every round of this file that goes out only now, in every pack
/// selection and both label languages.
#[test]
fn a_round_that_goes_out_now_is_the_refused_round_with_messages_left_out() {
    let ozvex = "Özvex Grubu";
    let rounds: [(&str, Vec<(&str, &str)>, Vec<usize>, Option<&str>); 4] = [
        (ozvex, vec![(A, "selam"), (B, "Ozvex toplantisi yarin"), (B, MARK), (A, "olur"), (B, "peki")], vec![1, 2], None),
        (ozvex, vec![(B, "Ozvex toplantisi yarin"), (A, "selam"), (A, "olur"), (B, "peki"), (B, MARK)], vec![0, 4], None),
        // a message with replacements of the clearing step among those left out: its replacements are not counted any more
        (ozvex, vec![(A, "selam"), (B, "Ozvex ve Deniz 0532 111 22 33 4"), (B, "Deniz geldi"), (B, MARK)], vec![1, 3], None),
        // a message that the clearing step left out stays left out, the step adds the two of the find
        ("Özvex Başlık", vec![(A, "selam"), (B, "yeni başlık"), (A, "Ozvex toplantisi yarin"), (B, MARK)], vec![2, 3], Some("tr")),
    ];
    let mut seen = 0;
    for (title, rows, want, only) in &rounds {
        for packs in PACKS {
            for lang in LANGS.into_iter().filter(|l| only.map_or(true, |o| o == *l)) {
                let what = format!("{title:?} {packs:?} {lang} {rows:?}");
                assert_eq!(is_the_refused_round_but_for_the_left_out(&request(title, lang, packs, rows), lang, &what), *want, "{what}");
                seen += 1;
            }
        }
    }
    println!("{seen} rounds go out only now");
    assert_eq!(seen, 21);
}

/// The count that decides is the count of the round in ALL its readings (issue #64): in a round from which the removal
/// of a tracking parameter took something, main's round and the round without the removal are counted too, each with
/// the same messages left out. The rows of tests/tracking_glued.rs (`a_round_that_either_round_refuses_is_refused`):
/// the mark stands in what main's round shows and this round clears (main's round alone refuses), or in the removed
/// value (only the round without the removal refuses). This round's own payload has no mark and no hit in either:
/// a search on its count alone would leave out nothing. The message with the word goes, and the message with the link
/// with it: one of the two other rounds shows it with the mark.
#[test]
fn a_round_that_one_reading_alone_refuses_goes_out_without_the_messages_of_the_find() {
    use wa2md_core::engine::tracking::{before_off_for_test as main_alone, off_for_test as removal_off};
    let texts = ["https://example.com/s?igsh=abcDENİZx\u{301} geldi", "https://example.com/s?igsh=abcx\u{301} geldi",
                 "https://example.com/s?igsh=abc\u{301}12 geldi"];
    let (mut only, mut seen) = ([0, 0], 0);
    for packs in PACKS {
        for lang in LANGS {
            for text in texts {
                let rows = [(A, "selam"), (B, "Ozvex toplantisi yarin"), (A, "olur"), (B, text), (A, "peki")];
                let q = request("Özvex Grubu", lang, packs, &rows);
                // which reading refuses the round as it was before the change
                step_off(true);
                main_alone(true);
                let main = call(q.clone());
                main_alone(false);
                removal_off(true);
                let off = call(q.clone());
                removal_off(false);
                let then = call(q.clone());
                step_off(false);
                let refused = |r: &Value| r["state"] == "leak";
                assert_eq!(refused(&then), refused(&main) || refused(&off), "{packs:?} {lang} {text:?}");
                only[0] += (refused(&main) && !refused(&off)) as usize;
                only[1] += (!refused(&main) && refused(&off)) as usize;
                if refused(&then) {
                    let what = format!("{packs:?} {lang} {text:?}");
                    assert_eq!(is_the_refused_round_but_for_the_left_out(&q, lang, &what), [1, 3], "{what}");
                    assert!(!call(q).to_string().contains("zvex"), "{what}");
                    seen += 1;
                } else {
                    let (on, off) = both(&q);
                    assert_eq!(on, off, "{packs:?} {lang} {text:?}");
                }
            }
        }
    }
    println!("refused by main's round alone {}, by the round without the removal alone {}: {seen} go out now", only[0], only[1]);
    assert!(only[0] >= 6 && only[1] >= 6 && seen >= 12, "{only:?} {seen}");
}

/// With the step off the round is the round before the change: every round of this file that goes out only now is
/// refused then, with no chat; and a round that goes out anyway (nothing to clear, something cleared, a message left
/// out by the clearing step, a mark and the word in the SAME message, a removal) is byte for byte the same reply with
/// the step on and off, and the step takes no count in it.
#[test]
fn with_the_step_off_the_round_is_the_round_before_the_change() {
    for packs in PACKS {
        for lang in LANGS {
            let (on, off) = both(&request("Özvex Grubu", lang, packs, &[(A, "selam"), (B, "Ozvex toplantisi yarin"), (B, MARK)]));
            let (on, off): (Value, Value) = (serde_json::from_str(&on).unwrap(), serde_json::from_str(&off).unwrap());
            assert_eq!((on["state"].as_str(), off["state"].as_str(), off["chat"].is_null()), (Some("new"), Some("leak"), true), "{packs:?} {lang}");
            assert!(off["leak"].as_u64() > Some(0) && off.get("refused_chat").is_none(), "{packs:?} {lang}: {}", brief(&off));
            let same: [(&str, Vec<(&str, &str)>); 9] = [
                ("Özvex Grubu", vec![(A, "selam"), (B, "olur"), (B, PLAIN)]),
                ("Özvex Grubu", vec![(A, "selam"), (B, "Ozvex toplantisi yarin"), (B, PLAIN)]),
                ("Özvex Grubu", vec![(A, "selam"), (B, "Özvex toplantısı, Deniz 0532 111 22 33 4"), (B, MARK)]),
                ("Özvex Grubu", vec![(A, "selam"), (B, "Ozvex toplantisi tama\u{301}m"), (B, "olur")]),
                ("Başlık Atölyesi", vec![(A, "yeni başlık"), (B, "atölye açık"), (B, MARK)]),
                ("Title Fight", vec![(A, "new title"), (B, "fight club"), (B, MARK)]),
                ("Deneme Grubu", vec![(A, "selam"), (B, "https://example.com/s?igsh=abc125DENİZ ÇELİK"), (B, "https://example.com/a?igsh=12 34567")]),
                ("Deneme Grubu", vec![(A, "0532 111 22 33 150"), (B, "Kişi 3 12345678"), (B, "Person 5550147 geldi")]),
                // refused, and leaving messages out cannot help: the reply is the one before the change
                (if lang == "en" { "Person Listesi" } else { "Kişi Listesi" }, vec![(A, "selam"), (B, "Ozvex toplantisi yarin"), (B, MARK)]),
            ];
            let mut sent = 0;
            for (n, (title, rows)) in same.iter().enumerate() {
                let (on, off) = both(&request(title, lang, packs, rows));
                assert_eq!(on, off, "{packs:?} {lang} {title:?} {rows:?}");
                assert!(!on.contains("\"error\""), "{on}");
                sent += on.contains("\"state\":\"new\"") as usize;
                assert!(n < 8 || on.contains("\"state\":\"leak\""), "{packs:?} {lang} {title:?}: {on}");
            }
            // the test sees: these rounds go out
            assert!(sent >= 7, "{packs:?} {lang}: {sent} of 8 rounds go out");
            // refused, with messages that could be left out: the marker itself is a title word as it is written, so every
            // message left out adds a find. One count (all of them left out), then the reply of before.
            let (title, word) = if lang == "en" { ("Hidden Title", "new title") } else { ("Gizlendi Başlık", "yeni başlık") };
            let q = request(title, lang, packs, &[(A, "selam"), (B, word), (A, "olur")]);
            let (on, off) = both(&q);
            assert_eq!(on, off, "{packs:?} {lang} {title:?}");
            assert!(on.contains("\"state\":\"leak\"") && !on.contains("\"chat\""), "{packs:?} {lang} {title:?}: {on}");
            call(q);
            assert_eq!(counts(), 1, "{packs:?} {lang}: all messages left out and the count is not 0: nothing more is tried");
        }
    }
    // the step takes no count in a round that goes out anyway
    call(request("Özvex Grubu", "tr", &["tr"], &[(A, "selam"), (B, "Özvex toplantısı, Deniz 0532 111 22 33 4"), (B, MARK)]));
    assert_eq!(counts(), 0);
    // every message is left out by the clearing step already (the label of its own sender is the find): nothing to try
    call(request("Kişi Listesi", "tr", &["tr"], &[(A, "selam"), (B, "Ozvex toplantisi yarin"), (B, MARK)]));
    assert_eq!(counts(), 0);
}

/// A left-out message keeps what a message that the clearing step leaves out keeps (its place, sender, media and join
/// key), and nothing of its text is anywhere: not its caption, not its quote of another message, not its transcript.
/// A message that QUOTES a left-out one is a message like any other: the quote is its own text, masked and counted
/// with it, so it goes too when the quote holds the word, and stays when it does not.
#[test]
fn captions_quotes_and_transcripts_of_a_left_out_message_are_gone() {
    for packs in PACKS {
        for lang in LANGS {
            let mut rows: Vec<Value> = [(A, "selam"), (B, "Ozvex toplantisi yarin"), (A, "saat kacta"), (B, MARK), (A, "olur"), (B, "peki"), (A, "tamam o zaman")]
                .iter().enumerate().map(|(i, (who, t))| row(i, who, t)).collect();
            // the word under a photo (a caption), the mark above a quote of an ordinary message
            rows[1]["media"] = json!([{"kind": "image", "key": "media-1"}]);
            rows[3]["quote"] = json!("saat kacta");
            // message 4 quotes the message with the word, message 5 the one with the mark, message 6 an ordinary one
            rows[4]["quote"] = json!("Ozvex toplantisi yarin");
            rows[5]["quote"] = json!(MARK);
            rows[6]["quote"] = json!("saat kacta");
            let q = json!({"op": "tab_round", "rows": rows, "chat": "Özvex Grubu", "today": "2026-12-21", "lang": lang, "packs": packs,
                           "opts": {"media": true, "attachments": true}, "select": {}});
            let what = format!("{packs:?} {lang}");
            // the caption with the word and the message that quotes it go, and so do the message with the mark and the
            // message that quotes the mark
            assert_eq!(is_the_refused_round_but_for_the_left_out(&q, lang, &what), [1, 3, 4, 5], "{what}");
            let r = call(q);
            let reply = r.to_string();
            for x in ["Ozvex", "toplantisi", "\u{301}"] {
                assert!(!reply.contains(x), "{what}: {x:?} is in the reply {reply}");
            }
            let m = &r["chat"]["msgs"];
            // the photo keeps its place and its key, the caption is the marker
            assert_eq!((&m[1]["parts"], &m[1]["mf"], &m[1]["mk"]), (&json!([["omitted", null], ["text", marker(lang)]]), &json!(["media-1"]), &json!(["image"])), "{what}");
            // the message that quoted the word: quote and text are gone
            assert_eq!(m[4]["parts"], json!([["text", marker(lang)]]), "{what}");
            assert_eq!((m[6]["parts"][0][0].as_str(), m[6]["parts"].as_array().map(|p| p.len())), (Some("quote"), Some(2)), "{what}: {}", m[6]);

            // a transcript with the word: the first round gives the key of the voice message, the second one brings its text
            let mut rows: Vec<Value> = [(A, "selam"), (B, "olur"), (A, ""), (B, MARK)].iter().enumerate().map(|(i, (who, t))| row(i, who, t)).collect();
            rows[2]["media"] = json!([{"kind": "audio", "key": "media-1"}]);
            let mut q = json!({"op": "tab_round", "rows": rows, "chat": "Özvex Grubu", "today": "2026-12-21", "lang": lang, "packs": packs,
                               "opts": {"media": true, "attachments": true}, "select": {}});
            let first = call(q.clone());
            assert_eq!(first["state"], "new", "{what}: {}", brief(&first));
            let k = first["chat"]["msgs"][2]["k"].as_str().unwrap().to_string();
            q["transcripts"] = json!({k: {"0": "evet Ozvex toplantisina gelirim"}});
            assert_eq!(is_the_refused_round_but_for_the_left_out(&q, lang, &what), [2, 3], "{what}");
            let r = call(q);
            let reply = r.to_string();
            for x in ["Ozvex", "toplantisina", "gelirim", "transcript", "\u{301}"] {
                assert!(!reply.contains(x), "{what}: {x:?} is in the reply {reply}");
            }
            assert_eq!(r["chat"]["msgs"][2]["parts"], json!([["omitted", null], ["text", marker(lang)]]), "{what}");
        }
    }
}

// ---------------------------------------------------------------- the search: how many messages, how many counts
/// The search on a count that the test makes up: `offends` are messages each of which keeps the count above 0 as long
/// as it is shown, whatever else is left out. -> (left out, counting steps)
fn search_alone(n: usize, offends: &[usize]) -> (Option<BTreeSet<usize>>, u64) {
    search(n, &mut |out: &BTreeSet<usize>| offends.iter().all(|i| out.contains(i)))
}

/// The most counting steps of the search for a round of 500 messages (`tab::count_limit` + its first and its last
/// count); a round takes one more, the count of the round as it goes out.
const LIMIT_500: u64 = 16 * 2 * 9 + 2;

/// As few as possible, in bounded steps: exactly the messages that offend are left out, and the search for one of them
/// takes at most two counts per halving of the round (nine halvings for 500 messages); one count at the start and one
/// at the end.
#[test]
fn the_search_leaves_out_exactly_the_offenders_in_bounded_steps() {
    let ten = [3, 77, 78, 131, 250, 251, 252, 399, 498, 499];
    for offends in [&[137][..], &[0], &[499], &[20, 402], &[255, 256], &ten] {
        let (out, steps) = search_alone(500, offends);
        let d = offends.len() as u64;
        println!("500 messages, {d} offending: {} left out, {steps} counting steps (at most {})", out.as_ref().map_or(0, |o| o.len()), d * 18 + 2);
        assert_eq!(out, Some(offends.iter().copied().collect()), "{offends:?}");
        assert!(steps <= d * 18 + 2 && steps <= LIMIT_500, "{offends:?}: {steps} counting steps");
    }
    // every message offends: all of them go, within the limit of the round
    let all: Vec<usize> = (0..500).collect();
    let (out, steps) = search_alone(500, &all);
    println!("500 messages, all offending: {} left out, {steps} counting steps (limit {LIMIT_500})", out.as_ref().map_or(0, |o| o.len()));
    assert_eq!(out.map(|o| o.len()), Some(500));
    assert!(steps <= LIMIT_500, "{steps}");
    // more offenders than the limit can find one by one: the ranges not searched yet go as a whole, the count decides
    let many: Vec<usize> = (0..500).step_by(11).collect();
    let (out, steps) = search_alone(500, &many);
    let out = out.expect("all left out is enough");
    println!("500 messages, {} offending: {} left out, {steps} counting steps (limit {LIMIT_500})", many.len(), out.len());
    assert!(many.iter().all(|i| out.contains(i)) && steps <= LIMIT_500, "{steps}");
    // leaving out cannot help: one count, nothing left out
    assert_eq!(search(500, &mut |_: &BTreeSet<usize>| false), (None, 1));
    // one message of two
    assert_eq!(search_alone(2, &[1]).0, Some([1].into_iter().collect()));
    assert_eq!(search_alone(1, &[0]), (Some([0].into_iter().collect()), 1));
}

/// What the search does NOT decide, and what the count cannot decide. With a made-up count that either of two messages
/// alone brings to 0 (the message with the word, or the message whose mark makes the count read that word as a name)
/// the search leaves out ONE of them, a smallest set: that the message with the mark is no such set is the business of
/// the count of the round (`tab::leak_count_read`; the rounds of this file show it through `tab_round`). And when
/// leaving out more RAISES the count (it never does: a test count that does), the set handed over is still one that
/// the count allowed.
#[test]
fn the_search_hands_over_only_what_the_count_allows() {
    for (a, b) in [(137, 138), (137, 402), (0, 499), (255, 256)] {
        let (out, steps) = search(500, &mut |out: &BTreeSet<usize>| out.contains(&a) || out.contains(&b));
        println!("500 messages, a count that either of two messages brings to 0 ({a}, {b}): {steps} counting steps");
        let out = out.expect("all left out is enough");
        assert!(out.len() == 1 && (out.contains(&a) || out.contains(&b)), "{out:?}");
        assert!(steps <= 18 + 2, "{steps}");
    }
    // counts that leaving out more can raise: exactly one of two must go; only a set of even size is enough
    let mut one_of_two = |out: &BTreeSet<usize>| out.len() == 8 || (out.contains(&2) != out.contains(&5));
    let mut even = |out: &BTreeSet<usize>| out.len() == 8 || (out.contains(&6) && out.len() % 2 == 0);
    for zero in [&mut one_of_two as &mut dyn FnMut(&BTreeSet<usize>) -> bool, &mut even] {
        let (out, steps) = search(8, zero);
        let out = out.expect("all left out is enough");
        assert!(zero(&out) && steps <= 2 * 3 * 8 + 2, "{out:?} {steps}");
    }
}

/// The messages that the round knows have a find of their own (`own`) are taken without being looked for: when the
/// count is 0 with them left out, they are the set, after two counts, however many they are (no range is lost at the
/// limit). When it is not (a find that no message has alone, on a made-up count), the others are found by halving with
/// those left out; and whatever `own` says, the set handed over is one that the count allowed.
#[test]
fn the_search_takes_the_messages_with_a_find_of_their_own_without_looking_for_them() {
    let many: Vec<usize> = (0..500).step_by(11).collect();
    let set = |x: &[usize]| -> Option<BTreeSet<usize>> { Some(x.iter().copied().collect()) };
    assert_eq!(search_from(500, &many, &mut |out: &BTreeSet<usize>| many.iter().all(|i| out.contains(i))), (set(&many), 2));
    assert_eq!(search_from(500, &[137], &mut |out: &BTreeSet<usize>| out.contains(&137)), (set(&[137]), 2));
    let all: Vec<usize> = (0..500).collect();
    assert_eq!(search_from(500, &all, &mut |out: &BTreeSet<usize>| out.len() == 500), (set(&all), 1));
    // leaving out cannot help: one count, nothing left out
    assert_eq!(search_from(500, &many, &mut |_: &BTreeSet<usize>| false), (None, 1));
    // one more message is needed that has no find of its own
    for other in [0, 6, 300, 499] {
        let (out, steps) = search_from(500, &[5, 77], &mut |out: &BTreeSet<usize>| [5, 77, other].iter().all(|i| out.contains(i)));
        assert_eq!(out, set(&[5, 77, other]), "{other}");
        assert!(steps <= 18 + 3, "{other}: {steps} counting steps");
    }
    // a message of `own` that the count does not need goes all the same: the caller counted a find in it
    assert_eq!(search_from(500, &[5, 9], &mut |out: &BTreeSet<usize>| out.contains(&5)).0, set(&[5, 9]));
    // a count that does not allow `own` (it never does that): the set handed over is one it allowed
    let mut one_of_two = |out: &BTreeSet<usize>| out.len() == 8 || (out.contains(&2) != out.contains(&5));
    let (out, steps) = search_from(8, &[2, 5], &mut one_of_two);
    let out = out.expect("all left out is enough");
    assert!(one_of_two(&out) && steps <= 2 * 3 * 8 + 3, "{out:?} {steps}");
}

/// The reading of the step (`plain::bare_among_marks`) is the `Bare` form that a text has inside a longer text with a
/// mark on a letter in another line: the count of the step reads what is left of a round as the count of every round
/// reads it while a message with such a mark is in the round. And for a text with a `Bare` form of its own it is
/// that form.
#[test]
fn the_reading_of_the_step_is_the_bare_form_of_a_text_among_marks() {
    use wa2md_core::plain::{bare_among_marks_str as among_marks, plain_str, Form};
    let texts = ["", "selam", "Özvex toplantısı", "1\u{fe0f}\u{20e3}Özvex toplantisi", "Özvex1\u{301} geldi", "2\u{20e3}Cèlik", "1\u{fe0f}\u{20e3} Özvex",
                 "tama\u{301}m Özvex", "O\u{308}zve\u{300}x Şölen", "ⓧⓐⓝ\u{200b}dor １２", "0\u{fe0f}\u{20e3}5\u{fe0f}\u{20e3}", "👨\u{200d}👩 geldi",
                 "olur\u{200b}", "\u{200b}Çelik5\u{301}", "a\nb\u{200b}\nÖ5\u{301}x", "Kişi 1\n10:02\n[gizlendi]", "\u{301}Özvex", "İs 5\u{301}Şölen"];
    let bare = |t: &str| plain_str(t, Form::Bare).unwrap_or(t.to_string());
    for s in texts {
        let alone = among_marks(s).unwrap_or(s.to_string());
        for (before, after) in [("", "\na\u{301}"), ("a\u{301}\n", ""), ("o\u{308}k\n\u{0}\n", "\n\u{0}\nne\u{301} zaman")] {
            let whole = plain_str(&format!("{before}{s}{after}"), Form::Bare).expect("a mark on a letter");
            assert_eq!(whole, format!("{}{alone}{}", bare(before), bare(after)), "{s:?} between {before:?} and {after:?}");
        }
        if let Some(own) = plain_str(s, Form::Bare) {
            assert_eq!(alone, own, "{s:?}");
        }
    }
    // what the review found: the word behind a keycap has no `Bare` form of its own, and one among marks
    assert_eq!((plain_str("1\u{fe0f}\u{20e3}Özvex", Form::Bare), among_marks("1\u{fe0f}\u{20e3}Özvex").as_deref()), (None, Some("1Ozvex")));
}

/// A long round through `tab_round`: 500 messages in the chat `Özvex Grubu`, one of them with a mark, and 1, 2, 10 and
/// all 499 others with the title word by its bare letters. Exactly those and the one with the mark go, however many
/// they are: each has a find of its own, so the round is counted three times (all messages left out, those left out,
/// the round as it goes out) and nothing is searched; the bound of the search holds as before. One counting step is
/// one count of the whole round.
#[test]
fn a_long_round_takes_a_bounded_number_of_counting_steps() {
    const MARKED: usize = 250;
    for words in [vec![137], vec![20, 402], vec![3, 77, 78, 131, 249, 251, 252, 399, 498, 499], (0..500).filter(|i| *i != MARKED).collect::<Vec<_>>()] {
        let rows: Vec<(&str, &str)> = long_rows(500, &|_| None).into_iter().enumerate()
            .map(|(i, (who, t))| (who, if i == MARKED { MARK } else if words.contains(&i) { "Ozvex toplantisi yarin" } else { t })).collect();
        let start = std::time::Instant::now();
        let r = round("Özvex Grubu", "tr", &["tr"], &rows);
        let (steps, took) = (counts(), start.elapsed().as_secs_f64());
        step_off(true);
        let start = std::time::Instant::now();
        let off = round("Özvex Grubu", "tr", &["tr"], &rows);
        step_off(false);
        let (d, out) = (words.len() as u64, left_out(&r, "tr"));
        println!("a round of 500 messages, {d} with the word: {} left out, {steps} counting steps, {took:.2} s (refused before: {:.2} s)",
                 out.len(), start.elapsed().as_secs_f64());
        assert_eq!(off["state"], "leak");
        assert_eq!(r["hidden"].as_u64(), Some(out.len() as u64));
        if d <= 16 {
            let mut want = words.clone();
            want.push(MARKED);
            want.sort();
            assert_eq!(out, want);
            assert!(steps <= d * 18 + 3, "{steps} counting steps");
        } else {
            assert!(words.iter().all(|i| out.contains(i)), "{out:?}");
        }
        assert!(steps <= LIMIT_500 + 1, "{steps} counting steps");
        // review round 1: the messages with a find of their own are not looked for
        assert_eq!((out.len(), steps), (words.len() + 1, 3), "{d} with the word");
    }
}

/// A pattern that runs out of steps inside the new step ends the step, not the round: whatever the step limit of a
/// request, a round that was refused is refused with the same reply or goes out, and never ends with an error that it
/// did not end with before.
#[test]
fn the_step_limit_inside_the_step_refuses_the_round_as_before() {
    let rows = [(A, "selam"), (B, "Ozvex toplantisi yarin"), (B, MARK), (A, "olur 0532 111 22 33"), (B, "peki")];
    let (mut out, mut refused, mut errors) = (0, 0, 0);
    let mut steps = 200u64;
    while steps < 40_000_000 {
        let mut q = request("Özvex Grubu", "tr", &["tr"], &rows);
        q["opts"]["regex_steps"] = json!(steps);
        let (on, off) = both(&q);
        if off.contains("\"error\"") {
            errors += 1;
            assert_eq!(on, off, "regex_steps {steps}");
        } else if on.contains("\"state\":\"new\"") {
            out += 1;
        } else {
            refused += 1;
            assert_eq!(on, off, "regex_steps {steps}: the round is refused, but not with the reply it had");
        }
        steps += steps / 16 + 1;
    }
    println!("step limits: {errors} end with the error they ended with, {refused} are refused as before, {out} go out");
    assert!(errors > 0 && out > 0, "{errors} {out}");
}

// ---------------------------------------------------------------- the oracle (review round 1)
/// The oracle of the review; it uses nothing of the step. The rows of a round that went out, with the text and quote of
/// every message that is left out replaced by an ordinary word, and one more message that holds a mark written as a
/// character of its own, go through the round as it was before the change (the step off: main's check). With that
/// message main's count reads every name by its bare letters as well and every word with a mark of its own without
/// its marks, so main refuses that round exactly when a message that is SHOWN still holds a find in that reading.
/// -> the reply of that round
fn oracle(q: &Value, now: &Value, lang: &str) -> Value {
    let mut rows = q["rows"].as_array().expect("rows").clone();
    let msgs = now["chat"]["msgs"].as_array().expect("the round went out");
    assert_eq!(msgs.len(), rows.len(), "one message a row");
    for (r, m) in rows.iter_mut().zip(msgs) {
        if m["parts"].as_array().unwrap().last() == Some(&json!(["text", marker(lang)])) {
            r["text"] = json!(PLAIN);
            r["quote"] = Value::Null;
        }
    }
    let who = rows.last().unwrap()["author"].as_str().unwrap().to_string();
    rows.push(row(rows.len(), &who, MARK));
    let mut q = q.clone();
    q["rows"] = json!(rows);
    step_off(true);
    let r = call(q);
    step_off(false);
    r
}

/// No message that a round shows holds a find in the reading of `oracle`: main sends the round of the oracle.
fn shows_no_find(q: &Value, now: &Value, lang: &str, what: &str) {
    let r = oracle(q, now, lang);
    assert_eq!(r["state"], "new", "{what}: main finds {} in what the round shows: {}", r["leak"], now["chat"]["msgs"]);
}

/// The rows of review round 1. A mark on a DIGIT (a keycap `1` + U+FE0F + U+20E3 glued to a word, `Özvex1` + U+0301)
/// does not make the count read a round by its bare letters, but in a round that IS read so (a mark on a letter in
/// another message) the word it is glued to is read without its marks: the keycap and `Özvex` are `1Ozvex`, the title
/// word of the chat `Ozvex Grubu`, and the keycap and `Cèlik` the name of a sender `Deniz Celik`. With the message of
/// the letter mark left out the count stopped reading that word so, and it went out. Now the step reads every round
/// the way a round with a mark is read, whatever is left out: the message with the word goes (and the one with the
/// mark), in either order, in a quote, with the mark in the removed value of a link, and for a sender's name.
#[test]
fn a_word_with_a_mark_on_a_digit_does_not_go_out_when_the_message_with_the_mark_is_left_out() {
    const KEY: &str = "1\u{fe0f}\u{20e3}";
    let (word, behind, name) = (format!("{KEY}Özvex toplantisi"), "Özvex1\u{301} toplantisi".to_string(), format!("{KEY}Cèlik geldi"));
    let link = "https://example.com/s?igsh=abcx\u{301} geldi";
    let t = "Ozvex Grubu";
    // the rows of the review: both messages go, in either order
    goes_out_without("keycap, mark above", t, &[(A, "selam"), (B, MARK), (A, "olur"), (B, &word), (A, "peki")], &[1, 3], None);
    goes_out_without("keycap, mark below", t, &[(A, "selam"), (B, &word), (A, "olur"), (B, MARK), (A, "peki")], &[1, 3], None);
    goes_out_without("digit with a mark, mark above", t, &[(A, "selam"), (B, MARK), (A, "olur"), (B, &behind), (A, "peki")], &[1, 3], None);
    goes_out_without("digit with a mark, mark below", t, &[(A, "selam"), (B, &behind), (A, "olur"), (B, MARK), (A, "peki")], &[1, 3], None);
    // (what, title, rows: (sender, text, quote), what must not be readable)
    let (c, d) = ("Deniz Celik", B);
    let cases: [(&str, &str, Vec<(&str, &str, Option<&str>)>, &str); 6] = [
        ("in a quote", t, vec![(A, "selam", None), (B, MARK, None), (A, "olur", Some(&word)), (B, "peki", None)], "zvex"),
        ("in a quote, mark below", t, vec![(A, "selam", None), (A, "olur", Some(&word)), (B, MARK, None), (B, "peki", None)], "zvex"),
        ("the mark in the removed value of a link", t, vec![(A, "selam", None), (B, link, None), (A, "olur", None), (B, &word, None)], "zvex"),
        ("the mark in the removed value of a link, below", t, vec![(A, "selam", None), (B, &word, None), (A, "olur", None), (B, link, None)], "zvex"),
        ("the name of a sender", "Deneme Grubu", vec![(c, "selam", None), (d, MARK, None), (c, "olur", None), (d, &name, None)], "èlik"),
        ("the name of a sender, mark below", "Deneme Grubu", vec![(c, "selam", None), (d, &name, None), (c, "olur", None), (d, MARK, None)], "èlik"),
    ];
    let mut sent = 0;
    for (what, title, rows, word) in &cases {
        for packs in PACKS {
            for lang in LANGS {
                let rows: Vec<Value> = rows.iter().enumerate().map(|(i, (who, text, quote))| {
                    let mut r = row(i, who, text);
                    r["quote"] = json!(quote);
                    r
                }).collect();
                let q = json!({"op": "tab_round", "rows": rows, "chat": title, "today": "2026-12-21", "lang": lang, "packs": packs,
                               "opts": {}, "select": {}});
                let what = format!("{what}, {packs:?} {lang}");
                let then = refused(&q).unwrap_or_else(|e| panic!("{what}: {e}"));
                let now = call(q.clone());
                if then["state"] != "leak" {
                    // the round goes out without the step (the English pack alone masks the sender's name behind the
                    // keycap): the same reply with it
                    assert_eq!(now, then, "{what}: a round that goes out without the step differs with it");
                    assert!(!now.to_string().contains(word), "{what}: {word:?} goes out: {}", now["chat"]["msgs"]);
                    continue;
                }
                if now["state"] == "new" {
                    assert!(!now.to_string().contains(word), "{what}: {word:?} goes out: {}", now["chat"]["msgs"]);
                    shows_no_find(&q, &now, lang, &what);
                    is_the_refused_round_but_for_the_left_out(&q, lang, &what);
                    sent += 1;
                } else {
                    assert_eq!(now["state"], "leak", "{what}: {}", brief(&now));
                }
            }
        }
    }
    println!("rows of review round 1: {sent} of {} rounds go out only with the step, none with the word", cases.len() * 6);
    assert!(sent >= cases.len() * 4, "{sent}");
}

// ---------------------------------------------------------------- the time of a long round (review round 1, remark)
#[allow(dead_code)]
#[path = "common/clock.rs"]
mod clock;

/// The round of the review's remark: 500 messages of about 440 characters, every eleventh with the title word by its
/// bare letters (46 messages), one with a mark. CPU time of the round with the step and of the same round refused
/// (the step off). Exactly the 46 messages and the one with the mark are left out: each has a find of its own, so
/// none of them is looked for. The round with the step takes less than twice the time of its refusal.
#[test]
fn a_long_round_of_long_messages_takes_little_longer_than_its_refusal() {
    const FILLER: &str = "yarin sabah erkenden yola cikariz, malzeme listesi bende, saat 15:30 gibi orada oluruz. ";
    let texts: Vec<String> = (0..500).map(|i| {
        if i == 250 { MARK.to_string() } else { format!("{}{}", if i % 11 == 0 { "Ozvex toplantisi " } else { "olur " }, FILLER.repeat(5)) }
    }).collect();
    let rows: Vec<(&str, &str)> = texts.iter().enumerate().map(|(i, t)| (if i % 3 == 0 { A } else { B }, t.as_str())).collect();
    let q = request("Özvex Grubu", "tr", &["tr"], &rows);
    call(request("Özvex Grubu", "tr", &["tr"], &rows[..3]));       // the engine is loaded
    let (r, on) = clock::timed(|| call(q.clone()));
    let steps = counts();
    step_off(true);
    let (then, off) = clock::timed(|| call(q.clone()));
    step_off(false);
    assert_eq!(then["state"], "leak");
    let out = left_out(&r, "tr");
    println!("a round of 500 messages of {} characters, 46 with the word: {} left out, {steps} counting steps, {:.2} s (refused before: {:.2} s)",
             texts[0].chars().count(), out.len(), on.as_secs_f64(), off.as_secs_f64());
    let want: Vec<usize> = (0..500).filter(|i| i % 11 == 0 || *i == 250).collect();
    assert_eq!(out, want);
    shows_no_find(&q, &r, "tr", "500 long messages");
    assert!(on.as_secs_f64() < 2.0 * off.as_secs_f64(), "{on:?} with the step, {off:?} refused");
}

// ---------------------------------------------------------------- generated rounds
/// Generated rounds (the same seed gives the same rounds): three senders, titles with and without a word that has a
/// bare form, texts that are ordinary, hold a mark written as a character of its own, a name or title word by its bare
/// letters, a name as written, a number, a word that the clearing step cannot clear, a link with a tracking parameter
/// (with the mark in the removed value or behind it), alone, two in one message, or as a quote. For every round, in a
/// pack selection and label language that change with the round:
/// - it goes out without the step: the reply with the step is the same reply;
/// - it is refused without the step and still refused with it: the same reply;
/// - it is refused without the step and goes out with it: it is the refused round but for the messages left out
///   (`is_the_refused_round_but_for_the_left_out`), and no message that is shown holds a word of the chat title or of a
///   sender's name by its bare letters, in any title (the count of the refused round read the round that way: what it
///   counted there does not go out because the message with the mark went instead).
/// The titles `Gîzlendi Başlık` and `Hîdden Title` make the marker itself a find in a round with a mark: such a round is
/// refused with and without the step once the marker of its label language is in it.
#[test]
fn generated_rounds_go_out_only_without_every_message_of_a_find() {
    let titles = ["Özvex Grubu", "Deneme Grubu", "Gîzlendi Başlık", "Hîdden Title", "Çelik Yapı", "Şölen Ekibi", "Gizlendi Başlık", "Özvex Grubu",
                  "Ozvex Grubu", "Ozvex Grubu"];
    let senders = ["Deniz Çelik", "Naime Xandor", "Şölen Demiroğlu", "Deniz Celik"];
    // a mark on a digit that is glued to a word (review round 1): a keycap, a digit with an accent, U+20E3 alone
    let digit_marks = ["\u{fe0f}\u{20e3}", "5\u{301}", "1\u{301}", "2\u{20e3}"];
    // (a word of a title or of a sender, the same by its bare letters in lower case)
    let bare = [("Özvex", "ozvex"), ("Çelik", "celik"), ("Şölen", "solen"), ("Demiroğlu", "demiroglu")];
    let texts = [
        "selam", "olur", "peki", "yarin gelirim", "tamam", "saat kacta", "olur", "peki",
        MARK, "oldu\u{301}", "gu\u{308}zel", MARK,
        "Ozvex toplantisi", "ozvex kim", "Celik geldi", "Solen aradi", "Demiroglu_a burada", "DENIZ CELIK", "Ozvex toplantisi",
        "Deniz geldi", "Şölen", "Özvex toplantısı", "0532 111 22 33", "sipariş 12345678", "yeni başlık", "new title",
        "https://example.com/s?igsh=abcx\u{301} geldi", "https://example.com/s?igsh=abcDENİZx\u{301} geldi",
        "https://example.com/a?igsh=12 34567", "Ozvex tama\u{301}m",
        "1\u{fe0f}\u{20e3}Özvex toplantisi", "Özvex1\u{301} geldi", "2\u{20e3}Cèlik geldi", "Çelik5\u{301} burada", "1\u{fe0f}\u{20e3}Òzvex",
        "Özvex2\u{fe0f}\u{20e3} toplantisi", "1\u{fe0f}\u{20e3}Çelik geldi", "5\u{301}Şölen aradi", "1\u{fe0f}\u{20e3} Özvex toplantisi",
    ];
    let mut seed = 0x35_2026u64;
    let mut below = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        ((seed.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) % n as u64) as usize
    };
    let chats = 600;
    // [go out without the step, refused with and without it, go out only with it, messages left out by the step]
    let mut n = [0usize; 4];
    let (mut most, mut unmarked, mut on_digits) = (0, 0, 0);
    for k in 0..chats {
        let (title, packs, lang) = (titles[below(titles.len())], PACKS[k % 3], LANGS[(k / 3) % 2]);
        let rows: Vec<Value> = (0..3 + below(6)).map(|i| {
            let mut text = texts[below(texts.len())].to_string();
            if below(4) == 0 {
                text = text + [" ", "\n"][below(2)] + texts[below(texts.len())];
            }
            let mut r = row(i, senders[below(senders.len())], &text);
            if below(5) == 0 {
                r["quote"] = json!(texts[below(texts.len())]);
            }
            r
        }).collect();
        let q = json!({"op": "tab_round", "rows": rows, "chat": title, "today": "2026-12-21", "lang": lang, "packs": packs,
                       "opts": {}, "select": {}});
        let what = format!("round {k} {title:?} {packs:?} {lang} {}", q["rows"].as_array().unwrap().iter()
            .map(|r| format!("{:?}/{:?}", r["text"].as_str().unwrap_or(""), r["quote"].as_str().unwrap_or(""))).collect::<Vec<_>>().join(" | "));
        let mut then = refused(&q).unwrap_or_else(|e| panic!("{what}: {e}"));
        let now = call(q.clone());
        assert!(now["error"].is_null(), "{what}: {now}");
        if then["state"] != "leak" {
            assert_eq!(now, then, "{what}: a round that goes out without the step differs with it");
            n[0] += 1;
            continue;
        }
        if now["state"] == "leak" {
            then.as_object_mut().unwrap().remove("refused_chat");
            assert_eq!(now, then, "{what}: a round that is refused with the step has another reply");
            n[1] += 1;
            continue;
        }
        let out = is_the_refused_round_but_for_the_left_out(&q, lang, &what);
        n[2] += 1;
        n[3] += out.len();
        most = most.max(out.len());
        // the oracle, on every round that goes out only with the step: main finds nothing in what it shows
        shows_no_find(&q, &now, lang, &what);
        on_digits += digit_marks.iter().any(|d| q["rows"].to_string().contains(d)) as usize;
        // The count reads the names by their bare letters only in a round with a mark written as a character of its own
        // (also on main, in a round that goes out): the question below is asked of those rounds, the others are counted.
        let rows = q["rows"].to_string();
        if !(rows.contains('\u{301}') || rows.contains('\u{308}')) {
            unmarked += 1;
            continue;
        }
        // the words that the count knows in this round: of the title and of the senders who wrote
        let authors: Vec<&str> = q["rows"].as_array().unwrap().iter().filter_map(|r| r["author"].as_str()).collect();
        let known: Vec<&str> = bare.iter().filter(|(w, _)| title.contains(*w) || authors.iter().any(|a| a.contains(*w))).map(|(_, b)| *b).collect();
        for (i, m) in now["chat"]["msgs"].as_array().unwrap().iter().enumerate().filter(|(i, _)| !out.contains(i)) {
            if m["parts"].as_array().unwrap().last() == Some(&json!(["text", marker(lang)])) {
                continue;       // left out by the clearing step
            }
            let shown = m["parts"].as_array().unwrap().iter().filter_map(|p| p[1].as_str()).collect::<Vec<_>>().join("\n").to_lowercase();
            for b in &known {
                assert!(!shown.contains(*b), "{what}: message {i} goes out with {b:?}: {shown:?} (left out: {out:?})");
            }
        }
    }
    println!("generated rounds: {chats}, {} go out without the step, {} refused with and without it, {} go out only with it: {} messages \
              left out by the step, at most {most} in a round; {unmarked} of them have neither U+0301 nor U+0308 in their rows, {on_digits} \
              have a mark on a digit; main finds nothing in what any of the {} shows (the oracle)", n[0], n[1], n[2], n[3], n[2]);
    // the test sees: all three kinds, and rounds with a mark on a digit among those that go out only now
    assert!(n[0] >= 50 && n[1] >= 1 && n[2] >= 20 && on_digits >= 10, "{n:?} {on_digits}");
}
