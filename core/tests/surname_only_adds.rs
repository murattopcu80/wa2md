//! Issue #58: the rule for lower-case surnames and family forms only adds masks. Chats are masked with the rule and without
//! it, as the phone export (`mask_chat`) and as a round of the web page (`tab_round`, with its leak check): a word that is
//! masked without the rule is never readable with it, and no label gets another number from a digit glued to a surname.
//! Env SURNAME_SEED=<n> for other chats.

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

/// The texts of a round of the web page over the same messages, one row each; None when the round shows no chat.
fn round(chat: &Chat, packs: &[&str]) -> Option<Vec<String>> {
    let rows: Vec<Value> = chat.iter().enumerate().map(|(i, (s, t))| {
        json!({"id": format!("3EB0{i:012}"), "system": null, "out": false, "stamp": format!("[10:{i:02}, 20.12.2026] {s}: "),
               "meta": format!("10:{i:02}"), "author": s, "text": t, "quote": null, "deleted": false, "forwarded": false,
               "media": [], "divider": null})
    }).collect();
    let r = call(json!({"op": "tab_round", "rows": rows, "chat": "Deneme Grubu", "today": "2026-12-21", "lang": "tr", "packs": packs,
                        "opts": {}, "select": {}}));
    let msgs = r["chat"]["msgs"].as_array()?;
    Some(msgs.iter().map(|m| {
        let parts = m["parts"].as_array().map(|p| p.iter().filter_map(|x| x[1].as_str()).collect::<Vec<_>>());
        parts.unwrap_or_default().join("\n")
    }).collect())
}

/// A character of a word: letters, digits, `_`, and every other sign that is no blank and no punctuation (marks, hidden
/// characters, letters in circles).
fn tok(x: char) -> bool {
    x.is_alphanumeric() || x == '_' || !x.is_ascii() && !x.is_whitespace() && !"’‘“”…·–—？«»".contains(x)
}

/// The readable words and numbers of a masked text, and the numbers of its labels. Left out of the words: labels, and what
/// follows a label after an apostrophe (its suffix). A label is `Kişi <digits>` with no word character behind the digits.
/// A hidden character or a mark alone is no word.
fn read(s: &str) -> (Vec<String>, Vec<u64>) {
    let c: Vec<char> = s.chars().collect();
    let (mut out, mut numbers, mut i, mut label) = (Vec::new(), Vec::new(), 0, false);
    while i < c.len() {
        if c[i] == '[' {
            // a mask such as [telefon]
            if let Some(n) = c[i..].iter().position(|x| *x == ']') {
                (i, label) = (i + n + 1, true);
                continue;
            }
        }
        if !tok(c[i]) {
            label = label && c[i] == '\'';
            i += 1;
            continue;
        }
        let n = c[i..].iter().take_while(|x| tok(**x)).count();
        // marks and hidden characters at the ends of a word show nothing
        let w = c[i..i + n].iter().collect::<String>().trim_matches(|x: char| !(x.is_alphanumeric() || x == '_')).to_string();
        i += n;
        if w.is_empty() {
            continue;
        }
        if w == "Kişi" && matches!(c.get(i), Some(' ' | '-')) {
            let d = c[i + 1..].iter().take_while(|x| x.is_ascii_digit() || **x == '?').count();
            if d > 0 && !c.get(i + 1 + d).map_or(false, |x| tok(*x)) {
                numbers.extend(c[i + 1..i + 1 + d].iter().collect::<String>().parse::<u64>().ok());
                (i, label) = (i + 1 + d, true);
                continue;
            }
        }
        if !label {
            out.push(w);
        }
        label = false;
    }
    (out, numbers)
}

/// Are the words of `a` those of `b` with some taken out?
fn only_less(a: &[String], b: &[String]) -> bool {
    let mut rest = b.iter();
    a.iter().all(|x| rest.any(|y| x == y))
}

/// No chat of these tests has this many people: a label with a higher number got digits of the text.
const PEOPLE: u64 = 30;

/// Does the text `with` the rule show more than the text `without` it?
fn worse(with: &str, without: &str) -> bool {
    let ((a, x), (b, y)) = (read(with), read(without));
    !only_less(&a, &b) || x.iter().any(|n| *n >= PEOPLE && !y.contains(n))
}

#[test]
fn the_comparison_sees_a_word_that_comes_back() {
    let r = |s: &str| read(s).0;
    assert_eq!(r("dün Kişi 2'ye [telefon] sor Kişi ? geldi 0532"), ["dün", "sor", "geldi", "0532"]);
    assert!(!worse("Kişi 2 geldi", "Kişi 2 zorvanoğlu geldi"));
    assert!(worse("Kişi 2 Zorvanoğlu geldi", "Kişi 2 geldi"));
    // text glued to the surname, and digits that make another label of the label
    assert!(worse("Kişi 3_velmor geldi", "Kişi 3 [ad] geldi"));
    assert!(worse("Kişi 3\u{200b}x geldi", "Kişi 3 [ad] geldi"));
    assert!(worse("Kişi 2Kişi 3 geldi", "Kişi 2 Kişi 3 geldi"));
    // a hidden character alone shows nothing
    assert!(!worse("\u{200b}Kişi 9 geldi", "[ad] geldi"));
    assert!(worse("Kişi 334 geldi", "Kişi 3 yılmaz34 geldi"));
    assert!(worse("Kişi 11985", "[ad]"));
    assert!(!worse("Kişi 234 geldi", "Kişi 234 geldi"));
    assert!(!worse("Kişi 3 geldi", "Kişi 2 yılmaz34 geldi"));
    // a tracking value that stays
    assert!(worse("https://example.com/s？igsh=abcdef-Kişi 2 bak", "https://example.com/s？Kişi 2 bak"));
}

/// Both ways of masking the chat, with the rule and without it: (what it is, with, without) per text. A round that is
/// refused without the rule and goes out with it is compared with the phone export without the rule.
fn both(c: &Chat, packs: &[&str]) -> Vec<(&'static str, String, String)> {
    off(true);
    let (phone0, web0) = (mask(c, packs), round(c, packs));
    off(false);
    let (phone1, web1) = (mask(c, packs), round(c, packs));
    assert_eq!(phone1.len(), phone0.len());
    let mut all: Vec<(&'static str, String, String)> = phone1.into_iter().zip(phone0.clone()).map(|(a, b)| ("mask_chat", a, b)).collect();
    match (web1, web0) {
        (Some(a), Some(b)) => {
            assert_eq!(a.len(), b.len(), "{c:?}");
            all.extend(a.into_iter().zip(b).map(|(a, b)| ("tab_round", a, b)));
        }
        // a round that is refused shows nothing
        (None, _) => {}
        // Without the rule the leak check found a name that it could not clear and refused the round; with the rule that
        // name is a label and the round goes out. It shows nothing that the phone export shows without the rule.
        (Some(a), None) => {
            assert_eq!(a.len(), phone0.len(), "{c:?}");
            all.extend(a.into_iter().zip(phone0).map(|(a, b)| ("tab_round that is refused without the rule, against mask_chat", a, b)));
        }
    }
    all
}

/// The lines of the review, each said by somebody else and by the people whose surnames stand in them, and in a chat where
/// nobody has such a name. `true`: the line holds a link and stays exactly as it is without the rule.
#[test]
fn glued_text_links_and_typed_labels() {
    wa2md_core::suffix::off_for_test(true);
    let cases: &[(&str, bool)] = &[
        // text glued to the surname: `_`, digits, a hidden character, a combining mark, a letter in a circle
        ("Selin yılmaz_velmor geldi", false),
        ("Selin yılmaz34 geldi", false),
        ("velmoroğulları1985", false),
        ("zorvanoğulları_1985 geldi", false),
        ("Selin yılmaz_ geldi", false),
        ("Selin yılmaz\u{200b}34 geldi", false),
        ("Selin yılmaz\u{301}34 geldi", false),
        ("Selin yılmaz\u{200b}velmor geldi", false),
        ("Selin yılmazⓋelmor geldi", false),
        ("Ⓥzorvanoğulları geldi", false),
        ("x\u{200b}zorvanoğulları geldi", false),
        ("velmor_zorvanoğulları geldi", false),
        ("34zorvanoğulları geldi", false),
        // labels as somebody typed them
        ("Kişi 3 demiroğlu", false),
        ("Kişi 234 geldi", false),
        ("Kişi 2 yılmaz34", false),
        ("Kişi 2 zorvanoğulları1985", false),
        ("Kişi 2 velmoroğullarının\u{301}", false),
        ("Kişi 3 demiroğluna\u{301} sor", false),
        ("\u{200b}xzorvanoğulları geldi", false),
        // a no-break space between the names
        ("Ayşe\u{a0}demiroğlu aradı", false),
        ("Selin\u{a0}yılmaz34 aradı", false),
        // links: path and query, the full-width question mark, a query in a query, a name as the host
        ("https://example.com/s？igsh=abcdef-zorvanoğulları bak", true),
        ("https://example.com/s?igsh=abcdef-zorvanoğulları bak", true),
        ("https://example.com/zorvanogullari/s?igsh=abcdef?fbclid=qwerty", true),
        ("https://example.com/zorvanoğulları/s?igsh=abcdef?fbclid=qwerty", true),
        ("https://example.com/zorvanoğulları/s", true),
        ("example.com/zorvanoğulları?fbclid=qwerty&x=1", true),
        ("https://example.com/a?u=https://example.org/zorvanoğulları?igsh=abc123&v=2", true),
        ("https://Ayşe/s?igsh=abc-Selin yılmaz", true),
        ("https://example.com/s?igsh=abc-Selin yılmaz bak", true),
        ("https://example.com/s？fbclid=abc-Selin yılmaz34", true),
        ("Selin yılmaz şunu attı https://example.com/s?igsh=abcdef", true),
    ];
    let people = ["Veli Yılmaz", "Selin Velmoroğulları", "Emre Zorvanoğulları", "Ayşe Demiroğlu"];
    let (mut wrong, mut texts) = (Vec::new(), 0);
    for (text, link) in cases {
        let known: Chat = ["Naime Xandor"].iter().chain(&people).map(|p| (p.to_string(), "selam".to_string()))
            .chain(["Naime Xandor"].iter().chain(&people).map(|p| (p.to_string(), text.to_string()))).collect();
        let nobody: Chat = [("Naime Xandor", "selam"), ("Pelin Sönmez", "selam"), ("Naime Xandor", *text), ("Pelin Sönmez", *text)]
            .iter().map(|(p, t)| (p.to_string(), t.to_string())).collect();
        for (chat, c) in [("known", known), ("nobody", nobody)] {
            let all = both(&c, &["tr"]);
            let said = all.iter().filter(|x| x.2 != "selam").collect::<Vec<_>>();
            if let Some(x) = said.iter().find(|x| x.0 == "mask_chat") {
                println!("{chat} {text:?}: mask_chat {:?} (without the rule {:?})", x.1, x.2);
            }
            if let Some(x) = said.iter().find(|x| x.0 != "mask_chat") {
                println!("{chat} {text:?}: {} {:?} (without the rule {:?})", x.0, x.1, x.2);
            }
            for (host, with, without) in &all {
                texts += 1;
                if worse(with, without) || *link && with != without {
                    wrong.push(format!("{host}, {chat}, {text:?}\n    without {without:?}\n    with    {with:?}"));
                }
            }
        }
    }
    println!("surname rule, review lines: {texts} texts compared, {} show more with the rule", wrong.len());
    assert!(wrong.is_empty(), "{} of {texts}:\n{}", wrong.len(), wrong.join("\n"));
}

const FIRST: [&str; 9] = ["Ayşe", "ayşe", "Naime", "naime", "Zelvo", "zelvo", "Deniz", "Selin", "Velmor"];
const LAST: [&str; 14] = ["demiroğlu", "Demiroğlu", "zorvanoğlu", "Zorvanoğlu", "ZORVANOĞLU", "yılmaz", "Yılmaz", "öztürk", "kaya",
                          "akkaya", "velmoroğlu", "zorvan", "Zorvan", "xandor"];
const SUFFIX: [&str; 10] = ["", "", "", "'na", "na", "nun", "yla", "'ya", "ndan", "xq"];
const FAMILY: [&str; 9] = ["demiroğullarından", "zorvanoğullarından", "zorvanoğulları", "Zorvanoğullarına", "demiroğullarıyla",
                           "velmoroğullarının", "zorvanogullarindan", "kardeşoğulları", "velmoroğulları"];
/// What can stand glued to a word
const GLUED: [&str; 10] = ["_velmor", "34", "1985", "\u{200b}34", "\u{301}", "\u{301}34", "_", "\u{200b}x", "Ⓥelmor", "_34"];
const SENDER: [&str; 9] = ["Naime Xandor", "Ayşe Demiroğlu", "Zorvan Yılmaz", "Velmor", "Selin Zorvanoğulları", "Deniz Kaya", "~zorvanoğlu",
                           "Veli Yılmaz", "Selin Velmoroğulları"];
/// F first name, L surname with a suffix, l surname, G family form, H a character that shows nothing, J glued text
const LINE: &[&str] = &[
    "dün F L ile konuştum", "F L aradı", "F L", "G biri", "F G biri", "bugün G geldi", "F l G", "F L F L", "l F L", "F l l geldi",
    "l Bey aradı", "F Bey geldi", "F l Bey geldi", "l Hanım aradı", "Sayın l merhaba", "Sayın F l", "Sn. l", "Sn. F L", "G Bey",
    "İrtibat: F l 0532 000 00 00", "0532 000 00 00 F l", "F l 0532 000 00 00", "İrtibat: l", "Tel: 0532 000 00 00 G",
    "Nakliye yapılır 0532 000 00 00\n🪪 F l", "🪪 F l\nİrtibat 0532 000 00 00", "l Nakliyat", "G Nakliyat Ltd. Şti.", "F l Caddesi",
    "G Caddesi", "@F l", "F'nin l", "l nerede", "F geldi", "FHl aradı", "FH l aradı", "zorHvanoğullarından biri",
    "https://example.com/s?igsh=abc-F l bak", "https://example.com/s?a=1&igsh=abc-G bak", "şifre: F1l23 G",
    // text glued to the surname
    "F lJ geldi", "F LJ", "GJ geldi", "bugün GJ", "JG geldi", "F l lJ aradı", "F lJ\nG",
    // a no-break space between the names, labels as somebody typed them
    "F\u{a0}l aradı", "F\u{a0}lJ", "Kişi 3 l", "Kişi 3 L geldi", "Kişi 234 geldi", "Kişi 2 lJ", "Kişi 2 GJ",
    // links: path and query, the full-width question mark, a query in a query, a name as the host
    "https://example.com/G/s?igsh=abcdef?fbclid=qwerty", "https://example.com/s？igsh=abcdef-G bak", "https://F/s?igsh=abc-F l",
    "example.com/l?fbclid=abcdef&x=1 F l", "https://example.com/a?u=https://example.org/G?igsh=abc123&v=2",
    "F l https://example.com/s?igsh=abcdef", "www.example.com/F-l?igsh=abcdef&fbclid=xyz G", "https://example.com/s？fbclid=abc-F lJ",
    "F l\nhttps://example.com/G?igsh=abcdef",
];

fn fill(line: &str, below: &mut impl FnMut(usize) -> usize) -> String {
    let c: Vec<char> = line.chars().collect();
    let mut out = String::new();
    for (i, x) in c.iter().enumerate() {
        // a slot stands alone: no letter of a word next to it, but for the H and the J that are glued to a slot
        let glued = |y: Option<&char>| y.map_or(false, |y| y.is_alphabetic() && !"FLlGHJ".contains(*y));
        let slot = *x == 'H' || !glued(i.checked_sub(1).and_then(|k| c.get(k))) && !glued(c.get(i + 1));
        match x {
            'F' if slot => out += FIRST[below(FIRST.len())],
            'L' if slot => {
                out += LAST[below(LAST.len())];
                out += SUFFIX[below(SUFFIX.len())];
            }
            'l' if slot => out += LAST[below(LAST.len())],
            'G' if slot => out += FAMILY[below(FAMILY.len())],
            'J' if slot => out += GLUED[below(GLUED.len())],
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
    let (mut chats, mut rounds, mut refused, mut texts, mut more, mut wrong) = (0, 0, 0, 0, 0, Vec::new());
    for n in 0..1000 {
        let one: Chat = (0..3 + below(4)).map(|_| {
            (SENDER[below(SENDER.len())].to_string(), fill(LINE[below(LINE.len())], &mut below))
        }).collect();
        // the same messages in both orders of appearance
        let back: Chat = one.iter().rev().cloned().collect();
        for c in [one, back] {
            let packs: &[&str] = if n % 4 == 0 { &["tr", "en"] } else { &["tr"] };
            let all = both(&c, packs);
            chats += 1;
            rounds += all.iter().any(|x| x.0 == "tab_round") as usize;
            let let_out = all.iter().any(|x| x.0.starts_with("tab_round that"));
            rounds += let_out as usize;
            refused += let_out as usize;
            for (host, with, without) in &all {
                texts += 1;
                more += (read(with).0.len() < read(without).0.len()) as usize;
                if worse(with, without) {
                    wrong.push(format!("{host} in {c:?}\n    without {without:?}\n    with    {with:?}"));
                }
            }
        }
    }
    println!("surname rule: {chats} chats and {rounds} web rounds ({refused} of them refused without the rule), {texts} texts compared, \
              {more} with more masked, {} with a word readable again", wrong.len());
    assert!(wrong.is_empty(), "{} of {texts}:\n{}", wrong.len(), wrong[..wrong.len().min(60)].join("\n"));
    assert!(chats == 2000 && rounds * 2 > chats && more * 10 > texts, "{chats} chats, {rounds} rounds, {more} of {texts}");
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
