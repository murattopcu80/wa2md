//! Issue #64 (and #67), the property: a find of the web round's leak check that the removal of a tracking parameter cuts
//! is cleared as a whole. Generated chats through `mask_chat` and `tab_round`, packs tr, en, tr+en, the label language
//! crossed with the pack, compared with BOTH: the masking alone (`tracking::off_for_test`) and the round as it was before
//! the issue (`main_for_test`: exactly main). Nothing that either of them hides is readable; a message that either of
//! them leaves out as a whole is left out; a round that either of them refuses is refused, a round that both send is
//! sent; and a chat without a link gives a byte-identical reply. Invented links, names and values only.

use serde_json::{json, Value};
use wa2md_core::engine::tracking;
use wa2md_core::engine::tracking::before_off_for_test as main_for_test;

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

type Rows = Vec<(String, String)>;

/// The file path: the masked texts
fn chat(title: &str, lang: &str, packs: &[&str], rows: &Rows) -> Vec<String> {
    assert!(call(json!({"op": "config", "lang": lang, "packs": packs, "pinned": null, "missing": []}))["error"].is_null());
    let msgs: Vec<Value> = rows.iter().map(|(who, t)| json!({"s": who, "p": [["text", t]]})).collect();
    let r = call(json!({"op": "mask_chat", "chat": title, "msgs": msgs, "chat_no": 1, "code": null, "extra": null,
                        "group": true, "no_media": true}));
    assert!(r["error"].is_null(), "{r}");
    r["msgs"].as_array().unwrap().iter().map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect()
}

/// The web round: the reply as it is, and its texts when it went out
fn round(title: &str, lang: &str, packs: &[&str], rows: &Rows) -> (String, Option<Vec<String>>) {
    let rows: Vec<Value> = rows.iter().enumerate().map(|(i, (who, t))| {
        json!({"id": format!("3EB0{i:012}"), "system": null, "out": false, "stamp": format!("[10:{i:02}, 20.12.2026] {who}: "),
               "meta": format!("10:{i:02}"), "author": who, "text": t, "quote": null, "deleted": false,
               "forwarded": false, "media": [], "divider": null})
    }).collect();
    let reply = wa2md_core::api::call(&json!({"op": "tab_round", "rows": rows, "chat": title, "today": "2026-12-21", "lang": lang,
                                              "packs": packs, "opts": {}, "select": {}}).to_string());
    let r: Value = serde_json::from_str(&reply).expect("reply is JSON");
    let texts = (r["state"] == "new").then(|| r["chat"]["msgs"].as_array().expect("msgs").iter()
        .map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect());
    (reply, texts)
}

/// What of an output is readable text of the chat: the output without its labels (`[...]`, the word of a person or chat
/// label), without the `?` / `&` that a removal leaves or takes (issue #47) and without blanks. Every letter and every
/// digit that is not in a `[...]` label counts, the number behind a label word too.
fn readable(s: &str) -> Vec<char> {
    read(s, false)
}

/// `readable`; with `words` the word of a person or chat label counts too. For the side that a text with a label that
/// somebody typed (`Kişi 3`) is compared WITH: a removal can take the head of the typed word with a value
/// (`igsh=abKişi 3` gives `şi 3`), and `şi` is text that this side shows as well, inside the word.
fn read(s: &str, words: bool) -> Vec<char> {
    let c: Vec<char> = s.chars().collect();
    // The WORD of a person or chat label only: its number stays in the comparison, because a label that somebody typed
    // (`Kişi 3` with the English pack) is text of the chat, and the removal can take its word and leave its number.
    let label_words: Vec<Vec<char>> = ["Ki\u{15f}i", "Person", "Sohbet", "Chat"].iter().map(|w| w.chars().collect()).collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < c.len() {
        if c[i] == '[' {
            if let Some(n) = c[i..].iter().position(|x| *x == ']') {
                i += n + 1;
                continue;
            }
        }
        if let Some(w) = label_words.iter().find(|w| !words && c[i..].starts_with(w.as_slice())) {
            i += w.len();
            continue;
        }
        // a suffix behind an apostrophe is rewritten to fit a label before it (issue #38): `'e` or `'a` is no text of its own
        if matches!(c[i], '\'' | '\u{2019}') {
            i += 1 + c[i + 1..].iter().take(5).take_while(|x| x.is_alphabetic()).count();
            continue;
        }
        // a blank shows nothing: the leak check takes the blank between two words of a name into its label or not
        if !matches!(c[i], '?' | '&' | '\u{ff1f}' | '\u{fe56}') && !c[i].is_whitespace() {
            out.push(c[i]);
        }
        i += 1;
    }
    out
}

/// Is `a` the text `b` with characters taken out?
fn only_less(a: &[char], b: &[char]) -> bool {
    let mut rest = b.iter();
    a.iter().all(|x| rest.any(|y| x == y))
}

/// (chat title, participant, forms of the name and the title in a text). Review round 1, finding 4: a second word of
/// two letters (the check knows it only through the full name), a name with digits glued to it, digits glued behind a
/// name in capitals, a short title with digits. Review round 2, finding 1: a title whose word is a word of the label that
/// the round writes for it (`[başlık]`, `[title]`: main's round leaves such a message out as a whole), glued behind
/// digits that the round without the removal reads as one number with the digits of the value (`12 3456 78başlık`); and
/// a title word of value characters, which the removal takes whole (`igsh=grubu`). And two titles with the word of the
/// label that stands for a message left out (`[gizlendi]`, `[hidden]`): a round that leaves a message out is refused
/// there, so the state of the round is compared too.
const PEOPLE: [(&str, &str, &[&str]); 11] = [
    ("Deneme Grubu", "Deniz Çelik", &["DENİZ", "ÇELİK", "Deniz", "çelik", "DENİZ ÇELİK", "C\u{327}ELİK", "DENİZ1987", "Çelik 34"]),
    ("Deneme Grubu", "Ayşe Yılmaz", &["AYŞE", "YILMAZ", "Ayşe", "yılmaz", "AYŞE YILMAZ", "Ays\u{327}e", "AYŞE4821 geldi"]),
    ("Deneme Grubu", "Şule Öztürk", &["ŞULE", "ÖZTÜRK", "Şule", "öztürk", "SULE ÖZTÜRK", "O\u{308}ZTÜRK", "ŞULE1987", "Şule4821"]),
    ("Deneme Grubu", "Şule Öz", &["Şule Öz", "ŞULE ÖZ", "Şule Öz geldi", "şule öz", "Şule", "ŞULE1987 Öz"]),
    ("Deneme Grubu", "Özlem Ak", &["Özlem Ak", "ÖZLEM AK", "Özlem Ak geldi", "Özlem", "özlem ak 12"]),
    ("Deneme Grubu", "Şule1987", &["Şule1987", "ŞULE1987", "şule1987 geldi", "Şule19871"]),
    ("Çam 34", "Çağ Su", &["Çam 34", "ÇAM 34", "Çam 34 geldi", "Çağ Su", "ÇAĞ SU geldi", "çam 345"]),
    ("Başlık Grubu", "Deniz Çelik", &["3456 78başlık", "78başlık", "3456 78BAŞLIK geldi", "başlık", "grubu", "Başlık Grubu", "34 56 78başlık", "DENİZ"]),
    ("Title Fight", "Ayşe Yılmaz", &["3456 78title", "78title", "3456 78TITLE geldi", "title", "fight", "Title Fight", "34 56 78title", "AYŞE"]),
    ("Gizlendi Başlık", "Deniz Çelik", &["3456 78başlık", "geldi", "3456 78BAŞLIK geldi", "gizlendi", "DENİZ", "34 56 78başlık"]),
    ("Hidden Title", "Ayşe Yılmaz", &["3456 78title", "geldi", "3456 78TITLE geldi", "hidden", "AYŞE", "34 56 78title"]),
];

/// Is this the text of a message that the round left out as a whole?
fn left_out(t: &str) -> bool {
    t == "[gizlendi]" || t == "[hidden]"
}

#[test]
fn a_find_that_a_removal_cuts_opens_nothing() {
    let links = ["https://www.example.com/a", "https://example.com/s", "https://youtu.be/x", "www.example.com/5",
                 "https://example.com/ilan/48213", "https://example.org/Xandor", "https://example.com/s?tel=532111",
                 "https://example.com/s?ad=zorvan", "https://example.com/532"];
    let marks = ["?", "?", "\u{ff1f}"];
    let params = ["igsh=abc125", "igsh=abc12-", "igsh=", "fbclid=x1", "si=abc", "gclid=12_", "a=1&igsh=ab", "igsh=abc&b=2", "igsh=AB",
                  "igsh=12", "igsh=07700", "igsh=abc12&fbclid=abc34"];
    let glue = ["", "", "", "\u{200b}", "\u{ad}", " ", "-", ",", "\n", "\u{2013}", "/"];
    let tails = ["\u{15f}ifre: Zorlu61ab", "\u{130}Z0532 000 00 00", "\u{11f}0532 000 00 00", "\u{f6}\u{11f}le 12.30", "Ki\u{15f}i 3", "Person 2",
                 "\u{15e}E 020 7946 0123", "g\u{fc}zel", "Fiyat 500 TL", "0532 000 00 00", "\u{130}Znaime@ornek.com", "\u{e7}ok TR33 0006 1005 1978 6457 8413 26",
                 "\u{130}ZXandor", "\u{15f}Naime Xandor", "\u{130}Zhttps://example.org/x?fbclid=y", "\u{ff11}\u{ff12}\u{ff13}45678",
                 // a number that starts in the glued word and goes on behind it
                 "\u{130}12 34567", "\u{15f}1-234567", "\u{130}Z1\u{200b}2 345 67", "\u{e7}123.4567", "\u{130}12\u{301} 34567", "\u{15f}\u{663}\u{664} 34567",
                 // issue #67: a number that starts in the value
                 "34567", "900/123", "07700 900", "111 2233"];
    let after = ["", "", " bak", " 41.0082, 28.9784", "\n0532 111 22 33", "'e sor", " \u{130}Z", " 111 2233", "\n34567",
                 // an unknown name and digits that no rule masks: readable unless the message is left out
                 "\nTavro Quell kap\u{131}da, dahili 5321"];
    let plain_texts = ["selam", "Deniz geldi", "0532 000 00 00 ara", "yar\u{131}n 12.30 olur mu", "DEN\u{130}Z \u{c7}EL\u{130}K arad\u{131}", "Ay\u{15f}e'ye sor",
                       "\u{15f}ifre: Zorlu61ab", "34 ABC 123 geldi", "\u{15e}ule \u{d6}z geldi", "\u{c7}am 34 nerede"];
    let mut seed = std::env::var("TRACKING_SEED").ok().and_then(|x| x.parse().ok()).unwrap_or(64u64);
    let mut below = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        ((seed.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) % n as u64) as usize
    };
    let chats = 210;
    let (mut wrong, mut same_reply, mut typed_texts, mut file_same) = (Vec::new(), 0, 0, 0);
    // [compared on the file path, compared in the web round, changed by the change, sent before and now, refused only with the
    //  change, sent only with the change, chats without a link, texts that the round without the removal changes more than
    //  the masking does, texts in which the change clears more than main]
    let mut n = [0usize; 9];
    // messages left out as a whole: [on main and not without the removal, without the removal and not on main, by both, now];
    // rounds refused: [on main, without the removal, now]
    let (mut out, mut refused) = ([0usize; 4], [0usize; 3]);
    // rounds refused [on main and not without the removal, without the removal and not on main]
    let mut only = [0usize; 2];
    for k in 0..chats {
        let (title, who, forms) = PEOPLE[k % PEOPLE.len()];
        // every fifth chat has no link at all; in the others each text has a link
        let mut rows: Rows = vec![(who.to_string(), "selam".to_string())];
        for _ in 0..5 {
            let mut t = String::new();
            if k % 5 == 0 {
                t += plain_texts[below(plain_texts.len())];
            } else {
                for _ in 0..1 + below(2) {
                    t += ["", "bak ", "(", "12 "][below(4)];
                    t += links[below(links.len())];
                    let link = t.split(' ').last().unwrap_or("").contains('?');
                    t += if link { "&" } else { marks[below(marks.len())] };
                    t += params[below(params.len())];
                    let g = glue[below(glue.len())];
                    let tail = if below(2) == 0 { forms[below(forms.len())] } else { tails[below(tails.len())] };
                    t = t + g + tail + after[below(after.len())] + " ";
                }
            }
            rows.push((["Naime Xandor", who][below(2)].to_string(), t.trim_end().to_string()));
        }
        n[6] += (k % 5 == 0) as usize;
        for packs in [&["tr"][..], &["en"], &["tr", "en"]] {
            for lang in ["tr", "en"] {
                let at = format!("chat {k} {packs:?} {lang}");
                tracking::off_for_test(true);
                let (alone, (_, alone_web)) = (chat(title, lang, packs, &rows), round(title, lang, packs, &rows));
                tracking::off_for_test(false);
                main_for_test(true);
                let (main, (main_reply, main_web)) = (chat(title, lang, packs, &rows), round(title, lang, packs, &rows));
                main_for_test(false);
                let (now, (now_reply, now_web)) = (chat(title, lang, packs, &rows), round(title, lang, packs, &rows));
                n[2] += (now != main || now_reply != main_reply) as usize;
                // the file path has no leak check: the change is none there
                if now != main {
                    wrong.push(format!("{at} file path: differs from main: {rows:?}\n    main {main:?}\n    now  {now:?}"));
                }
                file_same += 1;
                if k % 5 == 0 {
                    if now != main || now_reply != main_reply {
                        wrong.push(format!("{at}: a chat without a link differs: {rows:?}\n    main {main:?}\n    now  {now:?}"));
                    }
                    same_reply += 1;
                }
                // the file path: the masking alone with characters taken out, and main's output with characters taken out
                for (i, (_, t)) in rows.iter().enumerate() {
                    n[0] += 1;
                    let typed = t.contains("Ki\u{15f}i 3") || t.contains("Person 2");
                    if !only_less(&readable(&now[i]), &read(&alone[i], typed)) {
                        wrong.push(format!("{at} file path, against the masking alone: {t:?}\n    alone {:?}\n    now   {:?}", alone[i], now[i]));
                    }
                    if !only_less(&readable(&now[i]), &read(&main[i], typed)) {
                        wrong.push(format!("{at} file path, against main: {t:?}\n    main {:?}\n    now  {:?}", main[i], now[i]));
                    }
                }
                // the web round
                n[3] += (main_web.is_some() && now_web.is_some()) as usize;
                n[4] += (main_web.is_some() && alone_web.is_some() && now_web.is_none()) as usize;
                n[5] += (main_web.is_none() && now_web.is_some()) as usize;
                for (k, x) in [&main_web, &alone_web, &now_web].iter().enumerate() {
                    refused[k] += x.is_none() as usize;
                }
                only[0] += (main_web.is_none() && alone_web.is_some()) as usize;
                only[1] += (main_web.is_some() && alone_web.is_none()) as usize;
                // the state of the round: refused on main or without the removal, refused now; sent by both, sent now
                if main_web.is_some() && alone_web.is_some() && now_web.is_none() {
                    wrong.push(format!("{at}: the round is refused only with the change: {rows:?}\n    {now_reply}"));
                }
                if (main_web.is_none() || alone_web.is_none()) && now_web.is_some() {
                    wrong.push(format!("{at}: the round goes out, and it is refused {}: {rows:?}\n    {now_reply}",
                                       if main_web.is_none() { "on main" } else { "without the removal" }));
                }
                let now_web = match now_web {
                    Some(x) => x,
                    None => continue,
                };
                for (i, (_, t)) in rows.iter().enumerate() {
                    n[1] += 1;
                    let typed = t.contains("Ki\u{15f}i 3") || t.contains("Person 2");
                    typed_texts += typed as usize;
                    // the decision to leave the message out: taken by main's round or by the round without the removal,
                    // taken now
                    let (by_main, by_alone) = (main_web.as_ref().map_or(false, |x| left_out(&x[i])), alone_web.as_ref().map_or(false, |x| left_out(&x[i])));
                    if main_web.is_some() && alone_web.is_some() {
                        out[0] += (by_main && !by_alone) as usize;
                        out[1] += (by_alone && !by_main) as usize;
                        out[2] += (by_alone && by_main) as usize;
                    }
                    out[3] += left_out(&now_web[i]) as usize;
                    if (by_main || by_alone) && !left_out(&now_web[i]) {
                        wrong.push(format!("{at} web round, a message left out {} goes out: {t:?}\n    now {:?}",
                                           if by_main { "on main" } else { "without the removal" }, now_web[i]));
                    }
                    // every letter and every digit: what the round without the removal hides is not readable
                    if let Some(alone_web) = &alone_web {
                        n[7] += (alone_web[i] != alone[i]) as usize;
                        if !only_less(&readable(&now_web[i]), &read(&alone_web[i], typed)) {
                            wrong.push(format!("{at} web round, against the masking alone: {t:?}\n    alone {:?}\n    now   {:?}", alone_web[i], now_web[i]));
                        }
                    }
                    // and what main's round hides is not readable
                    if let Some(main_web) = &main_web {
                        n[8] += (main_web[i] != now_web[i]) as usize;
                        if !only_less(&readable(&now_web[i]), &read(&main_web[i], typed)) {
                            wrong.push(format!("{at} web round, against main: {t:?}\n    main {:?}\n    now  {:?}", main_web[i], now_web[i]));
                        }
                    }
                }
            }
        }
    }
    println!("cut finds: {chats} chats x 3 pack selections x 2 label languages, {} texts compared on the file path, {} in the web round, \
              {} comparisons changed by the change, {} rounds sent before and now, {} refused only with the change, {} sent only with it, \
              {} chats without a link, {same_reply} byte-identical replies, {} texts that the round clears without the removal, \
              {} texts that differ from main's round, {typed_texts} texts with a typed label (compared with the label words of the other side), \
              {file_same} chats byte-identical with main on the file path, messages left out {out:?} (on main only, without the \
              removal only, by both, now), rounds refused {refused:?} (on main, without the removal, now; {only:?} by one of the two alone), wrong {}",
             n[0], n[1], n[2], n[3], n[4], n[5], n[6], n[7], n[8], wrong.len());
    let mut kinds = std::collections::BTreeMap::new();
    for w in &wrong {
        let kind = w.split(':').next().unwrap_or("").splitn(5, ' ').last().unwrap_or("").to_string();
        *kinds.entry(kind).or_insert(0) += 1;
    }
    let step = (wrong.len() / 40).max(1);
    assert!(wrong.is_empty(), "{} wrong {kinds:?}:\n{}", wrong.len(), wrong.iter().step_by(step).take(40).cloned().collect::<Vec<_>>().join("\n"));
    assert_eq!(n[4], 0, "rounds refused only with the change");
    // the test sees: both decisions are taken by one side alone (review round 2, finding 1, and its mirror)
    assert!(out[0] >= 10 && out[1] >= 10, "messages left out by one side only: {out:?}");
    // rounds that main's round refuses alone; a round that only the round without the removal refuses is not generated
    // here (in these chats main refuses for another text): tests/tracking_glued.rs,
    // `a_round_that_either_round_refuses_is_refused`, has both
    assert!(only[0] > 0 && refused[1] > 0, "rounds refused: {refused:?}, by one side only: {only:?}");
    assert!(n[2] * 10 > chats * 6, "the change acts in {} of {} comparisons only", n[2], chats * 6);
    assert!(typed_texts * 4 < n[1], "{typed_texts} of {} texts have a typed label", n[1]);
    assert!(n[3] * 2 > chats * 6, "{} rounds went out", n[3]);
    assert!(n[7] * 10 > n[1], "the round without the removal clears something in {} of {} texts only", n[7], n[1]);
    assert!(n[6] > 0 && same_reply > 0, "no chat without a link");
}
