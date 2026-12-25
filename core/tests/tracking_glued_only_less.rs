//! Issue #64, the property: with the glued word going with a tracking value, nothing is readable that is masked without
//! it. Generated chats through `mask_chat` and `tab_round`, packs tr, en, tr+en, the label language crossed with the pack,
//! compared with BOTH: the masking alone (`tracking::off_for_test`) and the removal as it was before the issue
//! (`tracking::glued_word_off_for_test`: exactly main). A round that goes out before goes out now, and a chat that the
//! change does not concern gives a byte-identical reply. Invented links, names and values only.

use serde_json::{json, Value};
use wa2md_core::engine::tracking;

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

type Rows = Vec<(String, String)>;

/// The file path: the masked texts
fn chat(lang: &str, packs: &[&str], rows: &Rows) -> Vec<String> {
    assert!(call(json!({"op": "config", "lang": lang, "packs": packs, "pinned": null, "missing": []}))["error"].is_null());
    let msgs: Vec<Value> = rows.iter().map(|(who, t)| json!({"s": who, "p": [["text", t]]})).collect();
    let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "code": null, "extra": null,
                        "group": true, "no_media": true}));
    assert!(r["error"].is_null(), "{r}");
    r["msgs"].as_array().unwrap().iter().map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect()
}

/// The web round: the reply as it is, and its texts when it went out
fn round(lang: &str, packs: &[&str], rows: &Rows) -> (String, Option<Vec<String>>) {
    let rows: Vec<Value> = rows.iter().enumerate().map(|(i, (who, t))| {
        json!({"id": format!("3EB0{i:012}"), "system": null, "out": false, "stamp": format!("[10:{i:02}, 20.12.2026] {who}: "),
               "meta": format!("10:{i:02}"), "author": who, "text": t, "quote": null, "deleted": false,
               "forwarded": false, "media": [], "divider": null})
    }).collect();
    let reply = wa2md_core::api::call(&json!({"op": "tab_round", "rows": rows, "chat": "Deneme Grubu", "today": "2026-12-21", "lang": lang,
                                              "packs": packs, "opts": {}, "select": {}}).to_string());
    let r: Value = serde_json::from_str(&reply).expect("reply is JSON");
    let texts = (r["state"] == "new").then(|| r["chat"]["msgs"].as_array().expect("msgs").iter()
        .map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect());
    (reply, texts)
}

/// What of an output is readable text of the chat: the output without its labels (`[...]`, a person or chat label with
/// its number), without the `?` / `&` that a removal leaves or takes (issue #47) and without blanks
fn readable(s: &str) -> Vec<char> {
    let c: Vec<char> = s.chars().collect();
    // The WORD of a person or chat label only: its number stays in the comparison, because a label that somebody typed
    // (`Kişi 3` with the English pack) is text of the chat, and the removal can take its word and leave its number.
    let words: Vec<Vec<char>> = ["Ki\u{15f}i", "Person", "Sohbet", "Chat"].iter().map(|w| w.chars().collect()).collect();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < c.len() {
        if c[i] == '[' {
            if let Some(n) = c[i..].iter().position(|x| *x == ']') {
                i += n + 1;
                continue;
            }
        }
        if let Some(w) = words.iter().find(|w| c[i..].starts_with(w.as_slice())) {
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

/// The numbers that belong to the links of this test themselves (two paths, one ordinary parameter). On main the rest of
/// a name glued to one took it along (`/48213ŞULE` gave `/[ad]`, `?a=1ÇELİK` gave `?a=[ad]`); the rest is gone now and
/// the link's own part stays, as the masking alone shows it.
const PATHS: [&str; 3] = ["example.com/5", "ilan/48213", "a=1"];

/// The digits of an output that are text of the chat: without `PATHS`, without the labels and without the
/// number behind a person or chat label (one digit: a chat of this test has at most a few people)
fn digits(s: &str) -> Vec<char> {
    let mut t = PATHS.iter().fold(s.to_string(), |t, p| t.replace(p, "[]"));
    for w in ["Ki\u{15f}i", "Person", "Sohbet", "Chat"] {
        for n in 0..10 {
            t = t.replace(&format!("{w} {n}"), "[]").replace(&format!("{w}-{n}"), "[]");
        }
    }
    readable(&t).into_iter().filter(|x| x.is_numeric()).collect()
}

/// For the web round against main: there the leak check can clear the last word of the link with the rest of a name
/// (`.../sİZ` is no find, `.../sçelik` is one), which the change gives back as the link was. Lower-case ASCII letters and
/// the signs of a link are no part of this comparison; capitals, letters outside ASCII and digits all are.
fn marked(c: &[char]) -> Vec<char> {
    c.iter().copied().filter(|x| !(x.is_ascii_lowercase() || "/:.".contains(*x))).collect()
}

#[test]
fn a_glued_word_that_goes_with_a_value_opens_nothing() {
    let people = [("Deniz Çelik", ["DENİZ", "ÇELİK", "Deniz", "çelik", "DENİZ ÇELİK", "C\u{327}ELİK"]),
                  ("Ayşe Yılmaz", ["AYŞE", "YILMAZ", "Ayşe", "yılmaz", "AYŞE YILMAZ", "Ays\u{327}e"]),
                  ("Şule Öztürk", ["ŞULE", "ÖZTÜRK", "Şule", "öztürk", "SULE ÖZTÜRK", "O\u{308}ZTÜRK"])];
    let links = ["https://www.example.com/a", "https://example.com/s", "https://youtu.be/x", "www.example.com/5",
                 "https://example.com/ilan/48213", "https://example.org/Xandor"];
    let marks = ["?", "?", "\u{ff1f}"];
    let params = ["igsh=abc125", "igsh=abc12-", "igsh=", "fbclid=x1", "si=abc", "gclid=12_", "a=1&igsh=ab", "igsh=abc&b=2", "igsh=AB"];
    let glue = ["", "", "", "\u{200b}", "\u{ad}", " ", "-", ",", "\n", "\u{2013}"];
    let tails = ["\u{15f}ifre: Zorlu61ab", "\u{130}Z0532 000 00 00", "\u{11f}0532 000 00 00", "\u{f6}\u{11f}le 12.30", "Ki\u{15f}i 3", "Person 2",
                 "\u{15e}E 020 7946 0123", "g\u{fc}zel", "Fiyat 500 TL", "0532 000 00 00", "\u{130}Znaime@ornek.com", "\u{e7}ok TR33 0006 1005 1978 6457 8413 26",
                 "\u{130}ZXandor", "\u{15f}Naime Xandor", "\u{130}Zhttps://example.org/x?fbclid=y", "\u{ff11}\u{ff12}\u{ff13}45678",
                 // a number that starts in the glued word and goes on behind it
                 "\u{130}12 34567", "\u{15f}1-234567", "\u{130}Z1\u{200b}2 345 67", "\u{e7}123.4567", "\u{130}12\u{301} 34567", "\u{15f}\u{663}\u{664} 34567"];
    let after = ["", "", " bak", " 41.0082, 28.9784", "\n0532 111 22 33", "'e sor", " \u{130}Z"];
    let plain_texts = ["selam", "Deniz geldi", "0532 000 00 00 ara", "yar\u{131}n 12.30 olur mu", "DEN\u{130}Z \u{c7}EL\u{130}K arad\u{131}", "Ay\u{15f}e'ye sor",
                       "\u{15f}ifre: Zorlu61ab", "34 ABC 123 geldi"];
    let mut seed = std::env::var("TRACKING_SEED").ok().and_then(|x| x.parse().ok()).unwrap_or(64u64);
    let mut below = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        ((seed.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) % n as u64) as usize
    };
    let chats = 160;
    let (mut wrong, mut same_reply, mut with_digits) = (Vec::new(), 0, 0);
    // [compared on the file path, compared in the web round, changed by the change, sent before and now, refused only with the
    //  change, sent only with the change, chats without a link, chats without a word outside ASCII behind a value]
    let mut n = [0usize; 8];
    for k in 0..chats {
        let (who, forms) = people[below(people.len())];
        // every fifth chat has no link at all; in the others each text has a link, and `concerned` says whether a word
        // with a letter outside ASCII can stand glued to a value
        let (mut rows, mut concerned): (Rows, bool) = (vec![(who.to_string(), "selam".to_string())], false);
        for _ in 0..5 {
            let mut t = String::new();
            if k % 5 == 0 {
                t += plain_texts[below(plain_texts.len())];
            } else {
                for _ in 0..1 + below(2) {
                    t += ["", "bak ", "(", "12 "][below(4)];
                    t += links[below(links.len())];
                    t += marks[below(marks.len())];
                    t += params[below(params.len())];
                    // every fifth chat has links and nothing glued to a value
                    let g = if k % 5 == 1 { [" ", ",", "\n", "\u{2013}"][below(4)] } else { glue[below(glue.len())] };
                    let tail = if below(2) == 0 { forms[below(forms.len())] } else { tails[below(tails.len())] };
                    // `-` is a character of a value, so what follows it is glued to the value
                    concerned |= ["", "\u{200b}", "\u{ad}", "-"].contains(&g) && !tail.is_ascii();
                    t = t + g + tail + after[below(after.len())] + " ";
                }
            }
            rows.push((["Naime Xandor", who][below(2)].to_string(), t.trim_end().to_string()));
        }
        n[6] += (k % 5 == 0) as usize;
        n[7] += (k % 5 != 0 && !concerned) as usize;
        for packs in [&["tr"][..], &["en"], &["tr", "en"]] {
            for lang in ["tr", "en"] {
                let at = format!("chat {k} {packs:?} {lang}");
                tracking::off_for_test(true);
                let (alone, (_, alone_web)) = (chat(lang, packs, &rows), round(lang, packs, &rows));
                tracking::off_for_test(false);
                tracking::glued_word_off_for_test(true);
                let (main, (main_reply, main_web)) = (chat(lang, packs, &rows), round(lang, packs, &rows));
                tracking::glued_word_off_for_test(false);
                let (now, (now_reply, now_web)) = (chat(lang, packs, &rows), round(lang, packs, &rows));
                n[2] += (now != main || now_reply != main_reply) as usize;
                if !concerned {
                    if now != main || now_reply != main_reply {
                        wrong.push(format!("{at}: a chat that the change does not concern differs: {rows:?}\n    main {main:?}\n    now  {now:?}"));
                    }
                    same_reply += 1;
                }
                // the file path: the masking alone with characters taken out, and main's output with characters taken out
                for (i, (_, t)) in rows.iter().enumerate() {
                    n[0] += 1;
                    if !only_less(&readable(&now[i]), &readable(&alone[i])) {
                        wrong.push(format!("{at} file path, against the masking alone: {t:?}\n    alone {:?}\n    now   {:?}", alone[i], now[i]));
                    }
                    if !only_less(&readable(&now[i]), &readable(&main[i])) {
                        wrong.push(format!("{at} file path, against main: {t:?}\n    main {:?}\n    now  {:?}", main[i], now[i]));
                    }
                }
                // the web round
                n[3] += (main_web.is_some() && now_web.is_some()) as usize;
                n[4] += (main_web.is_some() && now_web.is_none()) as usize;
                n[5] += (main_web.is_none() && now_web.is_some()) as usize;
                if main_web.is_some() && now_web.is_none() {
                    wrong.push(format!("{at}: the round is refused only with the change: {rows:?}\n    {now_reply}"));
                }
                if alone_web.is_some() && now_web.is_none() {
                    wrong.push(format!("{at}: the round goes out with the masking alone and not now: {rows:?}\n    {now_reply}"));
                }
                let now_web = match now_web {
                    Some(x) => x,
                    None => continue,
                };
                for (i, (_, t)) in rows.iter().enumerate() {
                    n[1] += 1;
                    if let Some(alone) = &alone_web {
                        // every character but the digits: the rest of a digit run behind a removed value is issue #67,
                        // open on main, and no part of this change
                        let letters = |s: &str| readable(s).into_iter().filter(|x| !x.is_numeric()).collect::<Vec<char>>();
                        if !only_less(&letters(&now_web[i]), &letters(&alone[i])) {
                            wrong.push(format!("{at} web round, against the masking alone: {t:?}\n    alone {:?}\n    now   {:?}", alone[i], now_web[i]));
                        }
                    }
                    if let Some(main) = &main_web {
                        // the digits: what main's round clears stays cleared. Not in a chat with a typed label
                        // (`Kişi 3`), whose number is cleared or kept by what stands beside it (#62)
                        if !rows.iter().any(|(_, t)| t.contains("Ki\u{15f}i 3") || t.contains("Person 2")) {
                            with_digits += 1;
                            // a path that main cleared is shown only where the masking alone shows it
                            let paths = |s: &str| PATHS.map(|p| s.matches(p).count());
                            let (p_now, p_main) = (paths(&now_web[i]), paths(&main[i]));
                            let p_alone = alone_web.as_ref().map_or([0; 3], |a| paths(&a[i]));
                            let path_opened = (0..3).any(|k| p_now[k] > p_main[k].max(p_alone[k]));
                            if path_opened || !only_less(&digits(&now_web[i]), &digits(&main[i])) {
                                wrong.push(format!("{at} web round digits, against main: {t:?}\n    main {:?}\n    now  {:?}", main[i], now_web[i]));
                            }
                        }
                        // what main's round hides and this one shows must be what the masking alone shows too: on main the
                        // leak check clears a kept part of the link with the rest of a name glued to it (`?a=1ÇELİK`
                        // gives `?a=[ad]`), and the change gives that part back as the link has it (`?a=1`)
                        // Letters only, as against the masking alone: in the web round the number of a label is cleared or
                        // kept by what stands beside it (#62), on both sides; the digits are compared above.
                        let letters = |s: &str| readable(s).into_iter().filter(|x| !x.is_numeric()).collect::<Vec<char>>();
                        let as_alone = alone_web.as_ref().map_or(false, |alone| only_less(&letters(&now_web[i]), &letters(&alone[i])));
                        if !only_less(&marked(&letters(&now_web[i])), &marked(&letters(&main[i]))) && !as_alone {
                            wrong.push(format!("{at} web round, against main: {t:?}\n    main {:?}\n    now  {:?}", main[i], now_web[i]));
                        }
                    }
                }
            }
        }
    }
    println!("glued words: {chats} chats x 3 pack selections x 2 label languages, {} texts compared on the file path, {} in the web round, \
              {} comparisons changed by the change, {} rounds sent before and now, {} refused only with the change, {} sent only with it, \
              {} chats without a link, {} with links that the change does not concern, {same_reply} byte-identical replies, {with_digits} texts with their digits compared in the web round, wrong {}",
             n[0], n[1], n[2], n[3], n[4], n[5], n[6], n[7], wrong.len());
    let mut kinds = std::collections::BTreeMap::new();
    for w in &wrong {
        let kind = w.split(':').next().unwrap_or("").splitn(5, ' ').last().unwrap_or("").to_string();
        *kinds.entry(kind).or_insert(0) += 1;
    }
    let step = (wrong.len() / 40).max(1);
    assert!(wrong.is_empty(), "{} wrong {kinds:?}:\n{}", wrong.len(), wrong.iter().step_by(step).take(40).cloned().collect::<Vec<_>>().join("\n"));
    assert_eq!(n[4], 0, "rounds refused only with the change");
    assert!(n[2] * 10 > chats * 6, "the change acts in {} of {} comparisons only", n[2], chats * 6);
    assert!(n[3] * 2 > chats * 6, "{} rounds went out", n[3]);
    assert!(with_digits * 4 > n[1], "digits compared in {with_digits} of {} texts only", n[1]);
    assert!(n[6] > 0 && n[7] > 0, "no chat that the change does not concern");
}
