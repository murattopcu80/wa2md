//! Issue #58: the rule for lower-case surnames and family forms only adds masks. Generated chats are masked with the rule
//! and without it: a word that is masked without it is never readable with it. Env SURNAME_SEED=<n> for other chats.

use serde_json::{json, Value};
use wa2md_core::engine::patterns::typed_surnames_off_for_test as off;

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

type Chat = Vec<(String, String)>;

fn mask(chat: &Chat, packs: &[&str]) -> Vec<String> {
    assert!(call(json!({"op": "config", "lang": "tr", "packs": packs, "pinned": null, "missing": []}))["error"].is_null());
    let msgs: Vec<Value> = chat.iter().map(|(s, t)| json!({"s": s, "p": [["text", t]]})).collect();
    let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "code": null, "extra": null,
                        "group": true, "no_media": true}));
    assert!(r["error"].is_null(), "{r}");
    r["msgs"].as_array().unwrap().iter().map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect()
}

/// The readable words and numbers of a masked text. Left out: labels, and what follows a label after an apostrophe (its
/// suffix).
fn readable(s: &str) -> Vec<String> {
    let c: Vec<char> = s.chars().collect();
    let word = |x: char| x.is_alphanumeric() || x == '\u{200b}';
    let (mut out, mut i, mut label) = (Vec::new(), 0, false);
    while i < c.len() {
        if c[i] == '[' {
            // a mask such as [telefon]
            if let Some(n) = c[i..].iter().position(|x| *x == ']') {
                (i, label) = (i + n + 1, true);
                continue;
            }
        }
        if !word(c[i]) {
            label = label && c[i] == '\'';
            i += 1;
            continue;
        }
        let n = c[i..].iter().take_while(|x| word(**x)).count();
        let w: String = c[i..i + n].iter().collect();
        i += n;
        if w == "Kişi" && matches!(c.get(i), Some(' ' | '-')) {
            let d = c[i + 1..].iter().take_while(|x| x.is_ascii_digit() || **x == '?').count();
            if d > 0 {
                (i, label) = (i + 1 + d, true);
                continue;
            }
        }
        if !label {
            out.push(w);
        }
        label = false;
    }
    out
}

/// Are the words of `a` those of `b` with some taken out?
fn only_less(a: &[String], b: &[String]) -> bool {
    let mut rest = b.iter();
    a.iter().all(|x| rest.any(|y| x == y))
}

#[test]
fn the_comparison_sees_a_word_that_comes_back() {
    let r = |s: &str| readable(s);
    assert_eq!(r("dün Kişi 2'ye [telefon] sor Kişi ? geldi 0532"), ["dün", "sor", "geldi", "0532"]);
    assert!(only_less(&r("Kişi 2 geldi"), &r("Kişi 2 zorvanoğlu geldi")));
    assert!(!only_less(&r("Kişi 2 Zorvanoğlu geldi"), &r("Kişi 2 geldi")));
}

const FIRST: [&str; 9] = ["Ayşe", "ayşe", "Naime", "naime", "Zelvo", "zelvo", "Deniz", "Selin", "Velmor"];
const LAST: [&str; 14] = ["demiroğlu", "Demiroğlu", "zorvanoğlu", "Zorvanoğlu", "ZORVANOĞLU", "yılmaz", "Yılmaz", "öztürk", "kaya",
                          "akkaya", "velmoroğlu", "zorvan", "Zorvan", "xandor"];
const SUFFIX: [&str; 10] = ["", "", "", "'na", "na", "nun", "yla", "'ya", "ndan", "xq"];
const FAMILY: [&str; 8] = ["demiroğullarından", "zorvanoğullarından", "zorvanoğulları", "Zorvanoğullarına", "demiroğullarıyla",
                           "velmoroğullarının", "zorvanogullarindan", "kardeşoğulları"];
const SENDER: [&str; 7] = ["Naime Xandor", "Ayşe Demiroğlu", "Zorvan Yılmaz", "Velmor", "Selin Zorvanoğulları", "Deniz Kaya", "~zorvanoğlu"];
/// F first name, L surname with a suffix, l surname, G family form, H a character that shows nothing
const LINE: [&str; 40] = [
    "dün F L ile konuştum", "F L aradı", "F L", "G biri", "F G biri", "bugün G geldi", "F l G", "F L F L", "l F L", "F l l geldi",
    "l Bey aradı", "F Bey geldi", "F l Bey geldi", "l Hanım aradı", "Sayın l merhaba", "Sayın F l", "Sn. l", "Sn. F L", "G Bey",
    "İrtibat: F l 0532 000 00 00", "0532 000 00 00 F l", "F l 0532 000 00 00", "İrtibat: l", "Tel: 0532 000 00 00 G",
    "Nakliye yapılır 0532 000 00 00\n🪪 F l", "🪪 F l\nİrtibat 0532 000 00 00", "l Nakliyat", "G Nakliyat Ltd. Şti.", "F l Caddesi",
    "G Caddesi", "@F l", "F'nin l", "l nerede", "F geldi", "FHl aradı", "FH l aradı", "zorHvanoğullarından biri",
    "https://example.com/s?igsh=abc-F l bak", "https://example.com/s?a=1&igsh=abc-G bak", "şifre: F1l23 G",
];

fn fill(line: &str, below: &mut impl FnMut(usize) -> usize) -> String {
    let c: Vec<char> = line.chars().collect();
    let mut out = String::new();
    for (i, x) in c.iter().enumerate() {
        // a slot stands alone: no letter of a word next to it, but for the H that glues two slots
        let glued = |y: Option<&char>| y.map_or(false, |y| y.is_alphabetic() && !"FLlGH".contains(*y));
        let slot = *x == 'H' || !glued(i.checked_sub(1).and_then(|k| c.get(k))) && !glued(c.get(i + 1));
        match x {
            'F' if slot => out += FIRST[below(FIRST.len())],
            'L' if slot => {
                out += LAST[below(LAST.len())];
                out += SUFFIX[below(SUFFIX.len())];
            }
            'l' if slot => out += LAST[below(LAST.len())],
            'G' if slot => out += FAMILY[below(FAMILY.len())],
            'H' if !c.get(i + 1).map_or(false, |y| *y == 'a') => out.push('\u{200b}'),
            _ => out.push(*x),
        }
    }
    out
}

#[test]
fn no_word_is_readable_that_was_masked_without_the_rule() {
    wa2md_core::suffix::off_for_test(true);
    let mut seed = std::env::var("SURNAME_SEED").ok().and_then(|x| x.parse().ok()).unwrap_or(58u64);
    let mut below = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        ((seed.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) % n as u64) as usize
    };
    let (mut chats, mut texts, mut more, mut wrong) = (0, 0, 0, Vec::new());
    for n in 0..1500 {
        let one: Chat = (0..3 + below(4)).map(|_| {
            (SENDER[below(SENDER.len())].to_string(), fill(LINE[below(LINE.len())], &mut below))
        }).collect();
        // the same messages in both orders of appearance
        let back: Chat = one.iter().rev().cloned().collect();
        for c in [one, back] {
            let packs: &[&str] = if n % 4 == 0 { &["tr", "en"] } else { &["tr"] };
            off(true);
            let without = mask(&c, packs);
            off(false);
            let with = mask(&c, packs);
            chats += 1;
            for ((m, a), b) in c.iter().zip(&with).zip(&without) {
                texts += 1;
                let (x, y) = (readable(a), readable(b));
                more += (x.len() < y.len()) as usize;
                if !only_less(&x, &y) {
                    wrong.push(format!("{:?} in {c:?}\n    without {b:?}\n    with    {a:?}", m.1));
                }
            }
        }
    }
    println!("surname rule: {chats} chats, {texts} texts compared, {more} with more masked, {} with a word readable again", wrong.len());
    assert!(wrong.is_empty(), "{} of {texts}:\n{}", wrong.len(), wrong[..wrong.len().min(8)].join("\n"));
    assert!(chats == 3000 && more * 5 > texts, "{chats} chats, {more} of {texts}");
}

/// The rule off leaves the engine as it was: the lines of the issue
#[test]
fn the_hook_turns_the_rule_off() {
    off(true);
    let c: Chat = vec![("Naime Xandor".into(), "Ayşe zorvanoğlu aradı, zorvanoğullarından biri".into())];
    let r = mask(&c, &["tr"]);
    off(false);
    assert_eq!(r, ["Kişi 2 zorvanoğlu aradı, zorvanoğullarından biri"]);
    assert_eq!(mask(&c, &["tr"]), ["Kişi 2 aradı, Kişi 3'ten biri"]);
}
