//! Issue #58: the rule for lower-case surnames and family forms only adds masks. Chats are masked with the rule and without
//! it, as the phone export (`mask_chat`) and as a round of the web page (`tab_round`, with its leak check): a word that is
//! masked without the rule is never readable with it, and no label gets another number from a digit glued to a surname.
//! Env SURNAME_SEED=<n> for other chats.

use serde_json::{json, Value};
use wa2md_core::engine::patterns::typed_surnames_off_for_test as off;
use wa2md_core::tab::leave_out_off_for_test as as_main;

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

type Chat = Vec<(String, String)>;

fn mask(chat: &Chat, packs: &[&str]) -> Vec<String> {
    mask_in(chat, packs, "tr")
}

/// `mask` with the labels of `lang`
fn mask_in(chat: &Chat, packs: &[&str], lang: &str) -> Vec<String> {
    assert!(call(json!({"op": "config", "lang": lang, "packs": packs, "pinned": null, "missing": []}))["error"].is_null());
    let msgs: Vec<Value> = chat.iter().map(|(s, t)| json!({"s": s, "p": [["text", t]]})).collect();
    let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "code": null, "extra": null,
                        "group": true, "no_media": true}));
    assert!(r["error"].is_null(), "{r}");
    r["msgs"].as_array().unwrap().iter().map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect()
}

/// The whole reply of a round of the web page over the same messages, one row each.
fn reply(chat: &Chat, packs: &[&str]) -> Value {
    reply_in(chat, None, packs, "tr")
}

/// `reply` with the labels of `lang`; `quote`: the last message quotes this text (a part above its own text).
fn reply_in(chat: &Chat, quote: Option<&str>, packs: &[&str], lang: &str) -> Value {
    let rows: Vec<Value> = chat.iter().enumerate().map(|(i, (s, t))| {
        let q = if i + 1 == chat.len() { quote } else { None };
        json!({"id": format!("3EB0{i:012}"), "system": null, "out": false, "stamp": format!("[10:{i:02}, 20.12.2026] {s}: "),
               "meta": format!("10:{i:02}"), "author": s, "text": t, "quote": q, "deleted": false, "forwarded": false,
               "media": [], "divider": null})
    }).collect();
    call(json!({"op": "tab_round", "rows": rows, "chat": "Deneme Grubu", "today": "2026-12-21", "lang": lang, "packs": packs,
                "opts": {}, "select": {}}))
}

/// `reply_in` as the round was before the follow-up of issue #35 (`leave_out_off_for_test`): a round whose last leak count
/// is not 0 is refused, no further message is left out. "Refused without the rule" is read from this round, as it was
/// before that step.
fn reply_main(chat: &Chat, quote: Option<&str>, packs: &[&str], lang: &str) -> Value {
    as_main(true);
    let r = reply_in(chat, quote, packs, lang);
    as_main(false);
    r
}

/// What the step of issue #35 (messages left out so that a round goes out) did in the rounds of a test
#[derive(Default)]
struct Step {
    /// rounds refused without the rule before the step that go out without the rule now
    off: usize,
    /// rounds refused with the rule before the step that go out with the rule now
    on: usize,
    /// messages of the `off` rounds that are left out without the rule and are not with it
    left: usize,
    /// the other texts of the `off` rounds, compared with the round with the rule
    compared: usize,
}

impl Step {
    fn add(&mut self, o: Step) {
        (self.off, self.on, self.left, self.compared) = (self.off + o.off, self.on + o.on, self.left + o.left, self.compared + o.compared);
    }
}

impl std::fmt::Display for Step {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{} rounds refused without the rule before the step of issue #35 go out without it now ({} messages left out \
                   only without the rule, {} other texts compared), {} rounds refused with the rule before the step go out with it now",
               self.off, self.left, self.compared, self.on)
    }
}

/// The marker of a message that is left out as a whole (`cleared_message` of the labels)
fn left_out(t: &str) -> bool {
    t == "[gizlendi]" || t == "[hidden]"
}

/// One round in its four replies: with the rule (`with`) and without it (`without`), each as it goes out now and as it was
/// before the step of issue #35 (`reply_main`). The tests of this file compare the round with the rule with the round
/// without the rule AS IT WAS BEFORE THE STEP, so every comparison runs on the rounds it ran on before. Here is what the
/// step adds:
/// - A round that went out before the step is that round, byte for byte, with the rule and without it.
/// - A round that is refused with the rule before the step and goes out now shows nothing of the raw rows (`readable`).
/// - A round that is refused without the rule before the step and goes out without the rule now: a message that is left
///   out there shows nothing, as the refused round showed nothing, so a text with the rule in its place is no word that
///   comes back (counted in `left`); every other text is compared as in a round that goes out both ways (`worse`).
fn step(c: &Chat, what: &str, with: (&Value, &Value), without: (&Value, &Value), wrong: &mut Vec<String>) -> Step {
    let mut s = Step::default();
    for (rule, (now, main)) in [("with", with), ("without", without)] {
        if texts(main).is_some() && now != main {
            wrong.push(format!("a round that went out before the step of issue #35 differs {rule} the rule, {what}\n    before {main}\n    now    {now}"));
        }
    }
    if let (None, Some(a)) = (texts(with.1), texts(with.0)) {
        s.on += 1;
        let shown = readable(c, &a);
        if !shown.is_empty() {
            wrong.push(format!("a round that goes out with messages left out shows {shown:?}, {what}\n    with    {a:?}"));
        }
    }
    if let (None, Some(b)) = (texts(without.1), texts(without.0)) {
        s.off += 1;
        if let Some(a) = texts(with.0) {
            assert_eq!(a.len(), b.len(), "{c:?}");
            for (x, y) in a.iter().zip(&b) {
                if left_out(y) && !left_out(x) {
                    s.left += 1;
                    continue;
                }
                s.compared += 1;
                if worse(x, y) {
                    wrong.push(format!("tab_round with messages left out without the rule, {what}\n    without {y:?}\n    with    {x:?}"));
                }
            }
        }
    }
    s
}

/// The texts of that round; None when the round shows no chat.
fn round(chat: &Chat, packs: &[&str]) -> Option<Vec<String>> {
    texts(&reply(chat, packs))
}

/// The texts of a reply, one per message; None when it shows no chat.
fn texts(r: &Value) -> Option<Vec<String>> {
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
        let person = w == "Kişi" || w == "Person";
        if person && matches!(c.get(i), Some(' ' | '-')) {
            let d = c[i + 1..].iter().take_while(|x| x.is_ascii_digit() || **x == '?').count();
            if d > 0 && !c.get(i + 1 + d).map_or(false, |x| tok(*x)) {
                numbers.extend(c[i + 1..i + 1 + d].iter().collect::<String>().parse::<u64>().ok());
                (i, label) = (i + 1 + d, true);
                continue;
            }
        }
        // `Kişi [no]`: the leak check took the number of the label with the number behind it; the word of a label shows nothing
        if person && c.get(i) == Some(&' ') && c.get(i + 1) == Some(&'[') {
            continue;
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
/// refused without the rule and goes out with it is compared with the phone export without the rule. The round without
/// the rule is the round as it was before the step of issue #35 (`reply_main`); what that step adds is checked by `step`.
fn both(c: &Chat, packs: &[&str]) -> (Vec<(&'static str, String, String)>, Step) {
    off(true);
    let (phone0, r0, r0m) = (mask(c, packs), reply(c, packs), reply_main(c, None, packs, "tr"));
    off(false);
    let (phone1, r1, r1m) = (mask(c, packs), reply(c, packs), reply_main(c, None, packs, "tr"));
    let mut wrong = Vec::new();
    let s = step(c, &format!("{c:?}"), (&r1, &r1m), (&r0, &r0m), &mut wrong);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let (web0, web1) = (texts(&r0m), texts(&r1));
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
    (all, s)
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
    let (mut wrong, mut texts, mut stepped) = (Vec::new(), 0, Step::default());
    for (text, link) in cases {
        let known: Chat = ["Naime Xandor"].iter().chain(&people).map(|p| (p.to_string(), "selam".to_string()))
            .chain(["Naime Xandor"].iter().chain(&people).map(|p| (p.to_string(), text.to_string()))).collect();
        let nobody: Chat = [("Naime Xandor", "selam"), ("Pelin Sönmez", "selam"), ("Naime Xandor", *text), ("Pelin Sönmez", *text)]
            .iter().map(|(p, t)| (p.to_string(), t.to_string())).collect();
        for (chat, c) in [("known", known), ("nobody", nobody)] {
            let (all, s) = both(&c, &["tr"]);
            stepped.add(s);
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
    println!("surname rule, review lines: {texts} texts compared, {} show more with the rule; {stepped}", wrong.len());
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
    let mut stepped = Step::default();
    for n in 0..1000 {
        let one: Chat = (0..3 + below(4)).map(|_| {
            (SENDER[below(SENDER.len())].to_string(), fill(LINE[below(LINE.len())], &mut below))
        }).collect();
        // the same messages in both orders of appearance
        let back: Chat = one.iter().rev().cloned().collect();
        for c in [one, back] {
            let packs: &[&str] = if n % 4 == 0 { &["tr", "en"] } else { &["tr"] };
            let (all, s) = both(&c, packs);
            stepped.add(s);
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
              {more} with more masked, {} with a word readable again; {stepped}", wrong.len());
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

// ---------------------------------------------------------------- review round 2: what the leak check of the web round sees
// A check of its own for a round that goes out: it uses nothing of the engine, so it can see what the engine's check misses.

/// Lower case as a reader compares names: the three Turkish i are one letter.
fn fold(s: &str) -> String {
    s.chars().map(|c| if matches!(c, 'İ' | 'I' | 'ı') { 'i' } else { c }).flat_map(|c| c.to_lowercase()).collect()
}

fn combining(c: char) -> bool {
    ('\u{300}'..='\u{36f}').contains(&c)
}

/// A text as it is read: no hidden character, a letter and its combining mark as the one letter of Turkish.
fn composed(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if matches!(c, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}' | '\u{ad}') {
            continue;
        }
        let one = match (out.chars().last(), c) {
            (Some('g'), '\u{306}') => Some('ğ'),
            (Some('o'), '\u{308}') => Some('ö'),
            (Some('u'), '\u{308}') => Some('ü'),
            (Some('s'), '\u{327}') => Some('ş'),
            (Some('c'), '\u{327}') => Some('ç'),
            _ => None,
        };
        match one {
            Some(x) => {
                out.pop();
                out.push(x);
            }
            None => out.push(c),
        }
    }
    out
}

/// The letters of a text alone: no combining mark, and no mark of a Turkish letter.
fn bare(s: &str) -> String {
    composed(s).chars().filter(|c| !combining(*c)).map(|c| match c {
        'ş' => 's', 'Ş' => 'S', 'ö' => 'o', 'Ö' => 'O', 'ü' => 'u', 'Ü' => 'U', 'ç' => 'c', 'Ç' => 'C', 'ğ' => 'g', 'Ğ' => 'G',
        'ı' => 'i', 'İ' => 'I',
        x => x,
    }).collect()
}

/// The digits of a text in the groups they are written in, as runs: groups with only blanks, line breaks and `().-/` between
/// them are one run. (where the group starts, its digits)
fn digit_runs(s: &str) -> Vec<Vec<(usize, String)>> {
    let c: Vec<char> = s.chars().collect();
    let mut runs: Vec<Vec<(usize, String)>> = Vec::new();
    let mut run: Vec<(usize, String)> = Vec::new();
    let mut i = 0;
    while i < c.len() {
        if c[i].is_ascii_digit() {
            let n = c[i..].iter().take_while(|x| x.is_ascii_digit()).count();
            run.push((i, c[i..i + n].iter().collect()));
            i += n;
            continue;
        }
        if !(c[i].is_whitespace() || "().-/".contains(c[i])) && !run.is_empty() {
            runs.push(std::mem::take(&mut run));
        }
        i += 1;
    }
    if !run.is_empty() {
        runs.push(run);
    }
    runs
}

/// What of the raw rows of a chat is readable in the texts of a round (`out`, one per message): a name of a sender or a word
/// of the chat title (as written, as read, and by its letters alone in a text with a combining mark: an ASCII spelling in a
/// text without one is shown by every round), a handle or the host of an e-mail address, and a piece of a number: digits
/// that stand together in the output, 7 or more over 8 characters or more (a digit run of the rows as the web round reads
/// one), and are digits of one number of the rows. A label number in front of them does not hide them here.
fn readable(c: &Chat, out: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    let text = out.join("\n");
    let marked = text.chars().any(combining);
    let (written, read, letters) = (fold(&text), fold(&composed(&text)), fold(&bare(&text)));
    let mut names: Vec<String> = Vec::new();
    for s in c.iter().map(|x| x.0.as_str()).chain(["Deneme Grubu"]) {
        let whole = s.trim_matches(|x: char| !x.is_alphanumeric());
        for n in std::iter::once(whole).chain(whole.split(|x: char| x.is_whitespace() || ",.'’_@-".contains(x))) {
            if n.chars().count() >= 3 && !names.iter().any(|x| x == n) {
                names.push(n.to_string());
            }
        }
    }
    for n in &names {
        if written.contains(&fold(n)) || read.contains(&fold(&composed(n))) || marked && letters.contains(&fold(&bare(n))) {
            found.push(format!("the name {n}"));
        }
    }
    for (_, t) in c {
        for w in t.split_whitespace() {
            if let Some(at) = w.find('@') {
                let user: String = w[at..].chars().enumerate()
                    .take_while(|(i, x)| *i == 0 || x.is_alphanumeric() || *x == '_' || *x == '.').map(|x| x.1).collect();
                if user.chars().count() >= 4 && written.contains(&fold(&user)) {
                    found.push(format!("the address {user}"));
                }
            }
        }
    }
    let raw: Vec<String> = c.iter().flat_map(|(_, t)| digit_runs(t)).map(|r| r.iter().map(|g| g.1.as_str()).collect::<String>())
        .filter(|d| d.len() >= 7).collect();
    for t in out {
        for run in digit_runs(t) {
            for a in 0..run.len() {
                for b in a..run.len() {
                    let digits: String = run[a..=b].iter().map(|g| g.1.as_str()).collect();
                    let span = run[b].0 + run[b].1.len() - run[a].0;
                    if digits.len() >= 7 && span >= 8 && raw.iter().any(|r| r.contains(&digits)) {
                        found.push(format!("the number {digits}"));
                    }
                }
            }
        }
    }
    found
}

#[test]
fn the_check_of_a_round_sees_what_is_readable() {
    let chat = |texts: &[&str]| -> Chat {
        ["Veli Şölen", "Naime Xandor"].iter().map(|p| (p.to_string(), "selam".to_string()))
            .chain(texts.iter().map(|t| ("Naime Xandor".to_string(), t.to_string()))).collect()
    };
    let shown = |texts: &[&str], out: &[&str]| readable(&chat(texts), &out.iter().map(|x| x.to_string()).collect::<Vec<_>>());
    assert!(shown(&["Selin geldi"], &["Kişi 3 geldi"]).is_empty());
    assert_eq!(shown(&["dün şölen geldi"], &["dün ŞÖLEN geldi"]), ["the name Şölen"]);
    assert_eq!(shown(&["so\u{308}len geldi"], &["s\u{327}o\u{308}\u{200b}len geldi"]), ["the name Şölen"]);
    // by its letters alone a name is read in a text with a combining mark, as the leak check reads it
    assert_eq!(shown(&["x\u{301} solen_a"], &["x\u{301} solen_a"]), ["the name Şölen"]);
    assert!(shown(&["solen_a"], &["solen_a"]).is_empty());
    assert_eq!(shown(&["yaz: @xandor_58 ve zorvan@example.com"], &["yaz: @xandor_58 ve [e-posta]"]), ["the name Xandor", "the address @xandor_58"]);
    assert_eq!(shown(&["zorvan@example.com"], &["zorvan@example.com"]), ["the address @example.com"]);
    // a number behind the number of a label, a piece of a number, a number in other groups
    let raw = ["Ayşe demiroğlu 12345678 0532 000 00 00"];
    assert_eq!(shown(&raw, &["Kişi 3 12345678 [telefon]"]), ["the number 12345678"]);
    assert_eq!(shown(&raw, &["Kişi 3 1234 5678 [telefon]"]), ["the number 12345678"]);
    assert_eq!(shown(&raw, &["Kişi 3 [no] 532 00 00 00"]), ["the number 5320000", "the number 532000000"]);
    assert!(shown(&raw, &["Kişi 3 [no] [telefon]"]).is_empty());
    assert!(shown(&raw, &["Kişi 3 123 45 [telefon]"]).is_empty());
}

/// The lines of review round 2 (invented names). `gone`: what no round may show; `marked`: the surname form has a combining
/// mark or is written in decomposed letters, so the rule leaves the text to the engine as it is without the rule.
#[test]
fn the_lines_of_review_round_two() {
    wa2md_core::suffix::off_for_test(true);
    let named = ["Veli Şölen", "Naime Xandor"];
    let others = ["Naime Xandor", "Pelin Sönmez"];
    let cases: &[(&[&str], &[&str], &str, bool)] = &[
        // finding 1: the name of a participant in plain letters, next to a surname form with a mark
        (&named, &["Selin yılmaz\u{301} geldi, solen_a burada"], "solen", true),
        (&named, &["Selin yılmaz\u{301} geldi", "solen_a burada"], "solen", true),
        (&named, &["Selin zorvanog\u{306}lu geldi, solengiller burada"], "solen", true),
        (&named, &["zorvanog\u{306}ullarından biri, xsolen burada"], "solen", true),
        // finding 2: a number behind the label, before a phone number that takes the rest of the run
        (&others, &["Ayşe demiroğlu 12345678 0532 000 00 00"], "12345678", false),
        (&others, &["zorvanoğulları 12345678 0532 000 00 00"], "12345678", false),
        (&others, &["Ayşe demiroğlu\n12345678 0532 000 00 00"], "12345678", false),
        (&others, &["bugün zorvanoğulları\n12345678 0532 000 00 00"], "12345678", false),
        (&others, &["Ayşe demiroğlu (12345678) 0532 000 00 00"], "12345678", false),
        // the same without a surname form, and a label that somebody typed with a number as its number
        (&others, &["Selin 12345678 0532 000 00 00"], "12345678", false),
        (&others, &["Kişi 12345678 0532 000 00 00"], "12345678", false),
        // the same behind the time of the message, the line above its text in what the leak check reads
        (&others, &["123 45 67 0532 000 00 00"], "123 45 67", false),
        (&others, &["bugün zorvanoğulları geldi", "12345678 0532 000 00 00"], "12345678", false),
    ];
    let mut wrong = Vec::new();
    for (people, said, gone, marked) in cases {
        let c: Chat = people.iter().map(|p| (p.to_string(), "selam".to_string()))
            .chain(said.iter().map(|t| (people[1].to_string(), t.to_string()))).collect();
        off(true);
        let (phone0, web0) = (mask(&c, &["tr"]), round(&c, &["tr"]));
        off(false);
        let (phone1, web1) = (mask(&c, &["tr"]), round(&c, &["tr"]));
        println!("{said:?}: tab_round {web1:?} (without the rule {web0:?})");
        if *marked && phone1 != phone0 {
            wrong.push(format!("{said:?}: a text with a combining mark is not left as it is: {phone1:?}, without the rule {phone0:?}"));
        }
        if !*marked && web1.is_none() {
            wrong.push(format!("{said:?}: the round is refused"));
        }
        let Some(with) = web1 else { continue };
        if with.iter().any(|t| t.contains(gone)) {
            wrong.push(format!("{said:?}: {gone} is readable in {with:?}"));
        }
        let shown = readable(&c, &with);
        if !shown.is_empty() {
            wrong.push(format!("{said:?}: {shown:?} readable in {with:?}"));
        }
        if let Some(without) = web0 {
            if with.iter().zip(&without).any(|(a, b)| worse(a, b)) {
                wrong.push(format!("{said:?}: more is readable in {with:?} than without the rule: {without:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

const SENDER3: [&str; 6] = ["Naime Xandor", "Veli Şölen", "Ayşe Demiroğlu", "Veli Yılmaz", "Selin Zorvanoğulları", "Pelin Sönmez"];
/// A surname form with a combining mark, or written in decomposed letters
const MARKED: [&str; 6] = ["yılmaz\u{301}", "zorvanog\u{306}lu", "zorvanog\u{306}ulları", "demirog\u{306}lu'na", "s\u{327}o\u{308}len",
                           "o\u{308}ztu\u{308}rk"];
/// The name of a participant in plain letters inside a longer word
const SPELLED: [&str; 4] = ["solen_a", "solengiller", "xsolen", "yilmaz_58"];
const NUMBER: [&str; 6] = ["1234567", "12345678", "123456789", "5559876543", "12345678901", "123 45 67"];
/// F first name, l surname, L surname with a suffix, G family form, M a form of MARKED, S a word of SPELLED, N a number.
/// `true`: the line holds a surname form.
const LINE3: &[(&str, bool)] = &[
    ("F l geldi, S burada", true), ("F M geldi, S burada", true), ("F M geldi", true), ("M biri", true), ("G S", true),
    ("G biri, S burada", true), ("F l aradı", true), ("bugün G geldi", true), ("F L ile S", true),
    ("F l N 0532 000 00 00", true), ("G N 0532 000 00 00", true), ("F l N", true), ("G N", true), ("F L N 0532 000 00 00", true),
    ("F l\nN 0532 000 00 00", true), ("G\nN 0532 000 00 00", true), ("F l 0532 000 00 00", true), ("G 0532 000 00 00", true),
    ("F l (N) 0532 000 00 00", true), ("F l - N / 0532 000 00 00", true), ("bugün G\nN", true), ("F l\nN", true),
    ("F M N 0532 000 00 00", true), ("mail: zorvan@example.com F l", true), ("@zorvan_58 F l", true),
    ("S burada", false), ("S", false), ("F geldi, S burada", false), ("N 0532 000 00 00", false), ("F N 0532 000 00 00", false),
    ("F N", false), ("selam", false), ("yarın x\u{301}yz S", false), ("mail: zorvan@example.com", false), ("F geldi", false),
    ("F\nN 0532 000 00 00", false),
];

fn fill3(line: &str, below: &mut impl FnMut(usize) -> usize) -> String {
    let c: Vec<char> = line.chars().collect();
    let mut out = String::new();
    for (i, x) in c.iter().enumerate() {
        // a slot stands alone: no letter next to it
        let letter = |y: Option<&char>| y.map_or(false, |y| y.is_alphabetic());
        let slot = !letter(i.checked_sub(1).and_then(|k| c.get(k))) && !letter(c.get(i + 1));
        match x {
            'F' if slot => out += FIRST[below(FIRST.len())],
            'l' if slot => out += LAST[below(LAST.len())],
            'L' if slot => {
                out += LAST[below(LAST.len())];
                out += SUFFIX[below(SUFFIX.len())];
            }
            'G' if slot => out += FAMILY[below(FAMILY.len())],
            'M' if slot => out += MARKED[below(MARKED.len())],
            'S' if slot => out += SPELLED[below(SPELLED.len())],
            'N' if slot => out += NUMBER[below(NUMBER.len())],
            _ => out.push(*x),
        }
    }
    out
}

/// Rounds of the web page with what review round 2 found missing in the chats: the name of a participant in plain letters
/// inside longer words, in the message of a surname form with a combining mark and in another one, and numbers and phone
/// numbers directly behind a surname form. Rule off is the engine without the rule and the same leak check.
/// - A round without any surname form: the whole reply is the same with the rule and without it.
/// - A round that goes out both ways: no word is readable with the rule that is masked without it.
/// - A round that is refused without the rule and goes out with it: nothing of the raw rows is readable in it (`readable`).
#[test]
fn web_rounds_show_nothing_new() {
    wa2md_core::suffix::off_for_test(true);
    let mut seed = std::env::var("SURNAME_SEED").ok().and_then(|x| x.parse().ok()).unwrap_or(583u64);
    let mut below = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        ((seed.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) % n as u64) as usize
    };
    let plain: Vec<&str> = LINE3.iter().filter(|x| !x.1).map(|x| x.0).collect();
    let (mut same, mut both_out, mut released, mut refused, mut compared) = (0, 0, 0, 0, 0);
    let mut wrong: Vec<String> = Vec::new();
    let mut stepped = Step::default();
    for n in 0..1500 {
        // every third chat has no surname form at all
        let picked: Vec<(String, String, bool)> = (0..3 + below(4)).map(|_| {
            let (line, form) = if n % 3 != 0 { LINE3[below(LINE3.len())] } else { (plain[below(plain.len())], false) };
            (SENDER3[below(SENDER3.len())].to_string(), fill3(line, &mut below), form)
        }).collect();
        let form = picked.iter().any(|x| x.2);
        let c: Chat = picked.into_iter().map(|x| (x.0, x.1)).collect();
        let packs: &[&str] = if n % 4 == 0 { &["tr", "en"] } else { &["tr"] };
        off(true);
        let (r0, r0m) = (reply(&c, packs), reply_main(&c, None, packs, "tr"));
        off(false);
        let (r1, r1m) = (reply(&c, packs), reply_main(&c, None, packs, "tr"));
        assert!(r0["error"].is_null() && r1["error"].is_null(), "{c:?}: {r0} {r1}");
        stepped.add(step(&c, &format!("{c:?}"), (&r1, &r1m), (&r0, &r0m), &mut wrong));
        if !form {
            same += 1;
            if r1 != r0 {
                wrong.push(format!("a round without a surname form differs in {c:?}\n    without {r0}\n    with    {r1}"));
            }
            continue;
        }
        // without the rule: the round as it was before the step of issue #35
        match (texts(&r1), texts(&r0m)) {
            (Some(a), Some(b)) => {
                both_out += 1;
                assert_eq!(a.len(), b.len(), "{c:?}");
                for (with, without) in a.iter().zip(&b) {
                    compared += 1;
                    if worse(with, without) {
                        wrong.push(format!("tab_round in {c:?}\n    without {without:?}\n    with    {with:?}"));
                    }
                }
            }
            (Some(a), None) => {
                released += 1;
                let shown = readable(&c, &a);
                if !shown.is_empty() {
                    wrong.push(format!("a round that is refused without the rule shows {shown:?} in {c:?}\n    with    {a:?}"));
                }
            }
            (None, _) => refused += 1,
        }
    }
    println!("surname rule, web rounds: {same} without a surname form (reply equal), {both_out} shown with and without the rule \
              ({compared} texts compared), {released} shown only with the rule, {refused} refused with it, {} wrong; {stepped}", wrong.len());
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong[..wrong.len().min(40)].join("\n"));
    assert!(same >= 400 && both_out >= 100, "{same} rounds without a surname form, {both_out} shown with and without the rule");
}

// ---------------------------------------------------------------- issue #65: digits glued to a surname form
// The rule took the whole word with the digits glued to it (`zorvanoğulları12` -> `Kişi 3`). When those digits were the head
// of a digit run that the leak check of the web round clears without the rule, the rest of the run was too short to be a
// run and stayed readable (`zorvanoğulları12 34567` -> `Kişi 3 34567`). The rule now leaves a surname form with a digit in
// its word alone: such a text is the text without the rule.

/// Surname forms of the rule: the family form alone and with a suffix, a surname after a first name, with a suffix
const FORM65: [&str; 4] = ["zorvanoğulları", "Zorvanoğullarına", "Selin yılmaz", "Selin demiroğluna"];
/// What stands between the form and the digits glued to it: nothing, `_`, a zero-width space
const GLUE65: [&str; 3] = ["", "_", "\u{200b}"];
/// The digits glued to the form (one, two, seven, six) and the digits that follow them: seven digits or more in all
const DIGITS65: [(&str, &str); 4] = [("1", "234567"), ("12", "34567"), ("5077009", "12"), ("507700", "900-123")];
/// Where the digits that follow stand: after a blank, after a hyphen, on the next line, or the form is in the quote above
const PLACE65: [&str; 4] = ["blank", "hyphen", "line", "quote"];
const PACKS65: [&[&str]; 3] = [&["tr"], &["tr", "en"], &["en"]];

/// One case of the class: (the chat for the web round, the quote of its last message, the chat for the phone export)
fn case65(form: &str, glue: &str, digits: (&str, &str), place: &str) -> (Chat, Option<String>, Chat) {
    let head = format!("{form}{glue}{}", digits.0);
    let said = |t: String| -> Chat {
        [("Naime Xandor", "selam".to_string()), ("Pelin Sönmez", "selam".to_string()), ("Pelin Sönmez", t)]
            .into_iter().map(|(s, t)| (s.to_string(), t)).collect()
    };
    match place {
        "blank" => (said(format!("{head} {}", digits.1)), None, said(format!("{head} {}", digits.1))),
        "hyphen" => (said(format!("{head}-{}", digits.1)), None, said(format!("{head}-{}", digits.1))),
        "line" => (said(format!("{head}\n{}", digits.1)), None, said(format!("{head}\n{}", digits.1))),
        _ => (said(digits.1.to_string()), Some(head.clone()), said(format!("{head}\n{}", digits.1))),
    }
}

/// The four results of a case: the phone export and the reply of the web round, without the rule and with it
fn four65(case: &(Chat, Option<String>, Chat), packs: &[&str], lang: &str) -> (Vec<String>, Value, Vec<String>, Value) {
    off(true);
    let (m0, r0) = (mask_in(&case.2, packs, lang), reply_in(&case.0, case.1.as_deref(), packs, lang));
    off(false);
    let (m1, r1) = (mask_in(&case.2, packs, lang), reply_in(&case.0, case.1.as_deref(), packs, lang));
    assert!(r0["error"].is_null() && r1["error"].is_null(), "{case:?}: {r0} {r1}");
    (m0, r0, m1, r1)
}

/// The lines of the issue and their class, as a round of the web page and as the phone export, with the Turkish pack, with
/// both packs and with the English one, labels in Turkish and in English: no word and no digit is readable with the rule
/// that is masked without it, and a round that goes out without the rule goes out with it.
#[test]
fn no_digit_behind_digits_glued_to_a_surname_is_readable() {
    wa2md_core::suffix::off_for_test(true);
    let (mut cases, mut out, mut cleared, mut only_off, mut wrong) = (0, 0, 0, 0, Vec::new());
    for form in FORM65 {
        for glue in GLUE65 {
            for digits in DIGITS65 {
                for place in PLACE65 {
                    let case = case65(form, glue, digits, place);
                    for (n, packs) in PACKS65.iter().enumerate() {
                        for lang in ["tr", "en"] {
                            let (m0, r0, m1, r1) = four65(&case, packs, lang);
                            let what = format!("{form:?} {glue:?} {digits:?} {place}, packs {packs:?}, labels {lang}");
                            cases += 1;
                            for (with, without) in m1.iter().zip(&m0) {
                                if worse(with, without) {
                                    wrong.push(format!("mask_chat, {what}\n    without {without:?}\n    with    {with:?}"));
                                }
                            }
                            match (texts(&r1), texts(&r0)) {
                                (Some(a), Some(b)) => {
                                    out += 1;
                                    // the digits behind the glued ones are cleared without the rule: the case can show the defect
                                    cleared += (n < 2 && !b.iter().any(|t| t.contains(digits.1))) as usize;
                                    for (with, without) in a.iter().zip(&b) {
                                        if worse(with, without) {
                                            wrong.push(format!("tab_round, {what}\n    without {without:?}\n    with    {with:?}"));
                                        }
                                    }
                                }
                                (None, Some(b)) => {
                                    only_off += 1;
                                    wrong.push(format!("tab_round, {what}: refused only with the rule\n    without {b:?}"));
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
    }
    println!("surname rule, glued digits: {cases} cases, {out} web rounds shown with and without the rule ({cleared} of them with \
              the digits behind the glued ones cleared without the rule), {only_off} refused only with the rule, {} show more \
              with the rule", wrong.len());
    assert!(wrong.is_empty(), "{} of {cases}:\n{}", wrong.len(), wrong[..wrong.len().min(40)].join("\n"));
    assert!(cases == 1152 && cleared >= 100, "{cases} cases, {out} rounds shown, {cleared} with the digits cleared without the rule");
}

/// The line of the issue, as it reads without the rule and with it
#[test]
fn the_line_of_issue_65() {
    wa2md_core::suffix::off_for_test(true);
    for packs in [&["tr"][..], &["tr", "en"][..]] {
        let case = case65("zorvanoğulları", "", ("12", "34567"), "blank");
        let (_, r0, _, r1) = four65(&case, packs, "tr");
        let (without, with) = (texts(&r0).expect("the round goes out without the rule"), texts(&r1).expect("the round goes out with the rule"));
        assert_eq!(without[2], "zorvanoğulları[no]", "without the rule, packs {packs:?}");
        assert!(!with[2].contains("34567"), "packs {packs:?}: 34567 is readable in {:?} (without the rule {:?})", with[2], without[2]);
    }
}

/// The miss that closes issue #65: a surname form with a digit in its word is left to the engine as it is without the rule,
/// so both hosts give exactly the output without the rule (the surname stays readable there, as before issue #58). The
/// same forms with a blank before the digits are masked by the rule as before.
#[test]
fn a_surname_form_with_glued_digits_is_left_as_without_the_rule() {
    wa2md_core::suffix::off_for_test(true);
    let (mut cases, mut wrong) = (0, Vec::new());
    for form in FORM65 {
        for glue in GLUE65 {
            for digits in DIGITS65 {
                for place in PLACE65 {
                    let case = case65(form, glue, digits, place);
                    for packs in PACKS65 {
                        for lang in ["tr", "en"] {
                            let (m0, r0, m1, r1) = four65(&case, packs, lang);
                            cases += 1;
                            if m1 != m0 {
                                wrong.push(format!("mask_chat, {case:?}, packs {packs:?}, labels {lang}\n    without {m0:?}\n    with    {m1:?}"));
                            }
                            if r1 != r0 {
                                wrong.push(format!("tab_round, {case:?}, packs {packs:?}, labels {lang}\n    without {:?}\n    with    {:?}",
                                                   texts(&r0), texts(&r1)));
                            }
                        }
                    }
                }
            }
        }
    }
    println!("surname rule, glued digits: {cases} cases, {} differ from the output without the rule", wrong.len());
    assert!(wrong.is_empty(), "{} of {cases}:\n{}", wrong.len(), wrong[..wrong.len().min(40)].join("\n"));
    // the rule itself is as it was: a blank before the digits, or glued text without a digit
    for (text, stem) in [("zorvanoğulları 12 34567", "zorvanoğulları"), ("Selin yılmaz 12 34567", "yılmaz"), ("Selin yılmaz_velmor geldi", "yılmaz"),
                         ("Selin demiroğluna 12", "demiroğlu")] {
        let c: Chat = [("Naime Xandor", "selam"), ("Pelin Sönmez", "selam"), ("Pelin Sönmez", text)].iter()
            .map(|(s, t)| (s.to_string(), t.to_string())).collect();
        for packs in [&["tr"][..], &["tr", "en"][..]] {
            for lang in ["tr", "en"] {
                off(true);
                let m0 = mask_in(&c, packs, lang);
                off(false);
                let m1 = mask_in(&c, packs, lang);
                assert!(m0[2].contains(stem) && !m1[2].contains(stem), "{text:?}, packs {packs:?}, labels {lang}: {m1:?}, without the rule {m0:?}");
            }
        }
    }
}

/// What the generated chats of issue #65 put into the slots `{F}` first name, `{l}` surname, `{K}` surname with a suffix that
/// needs no apostrophe, `{G}` family form, `{J}` glued text of GLUED, `{D}` digits glued to the form, `{N}` a number
const SUFFIX65: [&str; 6] = ["", "", "na", "nun", "yla", "ndan"];
const DIGIT65: [&str; 12] = ["1", "12", "34", "1985", "507700", "5077009", "_1", "_12", "_5077009", "\u{200b}1", "\u{200b}12", "\u{200b}507700"];
const NUMBER65: [&str; 10] = ["34567", "234567", "12", "900-123", "0532 000 00 00", "12345678", "123 45 67", "5", "900 123 45", "(34567)"];
/// (the line, does a form of it stand without a digit in its word: only there the rule can act, does it hold a form at all)
const LINE65: &[(&str, bool, bool)] = &[
    // digits glued to the form, and more digits behind them: after a blank, a hyphen, on the next line
    ("{G}{D} {N}", false, true), ("{F} {l}{D} {N}", false, true), ("{F} {K}{D} {N}", false, true), ("{G}{D}\n{N}", false, true),
    ("{F} {l}{D}\n{N}", false, true), ("{G}{D}-{N}", false, true), ("{F} {l}{D}-{N}", false, true), ("{G}{D}", false, true),
    ("{F} {l}{D} geldi", false, true), ("bugün {G}{D} {N} 0532 000 00 00", false, true), ("{N} {G}{D} {N}", false, true),
    ("{F}\u{a0}{l}{D} {N}", false, true), ("{G}{D} {N}\n{N}", false, true), ("{F} {l}{D} {N} {F} {K}{D} {N}", false, true),
    ("{G}{D} / {N}", false, true), ("{F} {l}{D}\n\n{N}", false, true), ("{G}{D} ({N})", false, true),
    // the same beside a form that the rule takes, and forms without digits
    ("{G}{D} {N} {F} {l}", true, true), ("{F} {l} {G}{D} {N}", true, true), ("{F} {l}{D} {N}\n{G}", true, true),
    ("{F} {l} {l}{D} {N}", true, true), ("{F} {l} {N}", true, true), ("{G} {N}", true, true), ("{F} {K} {N}", true, true),
    ("{G}\n{N}", true, true), ("{F} {l}{J} {N}", true, true), ("{G}{J} {N}", true, true), ("{F} {l} aradı", true, true),
    ("bugün {G} geldi", true, true), ("{G} biri", true, true), ("Kişi 2 {l}{D} {N}", true, true), ("Kişi 2 {G}{D} {N}", true, true),
    // no form at all
    ("{N}", false, false), ("{F} {N}", false, false), ("{F} geldi {N}", false, false), ("selam", false, false),
    ("tamam{D} {N}", false, false), ("{F}{D} {N}", false, false), ("{N}\n{N}", false, false),
];

fn fill65(line: &str, below: &mut impl FnMut(usize) -> usize) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(at) = rest.find('{') {
        out += &rest[..at];
        let slot = &rest[at + 1..at + 2];
        match slot {
            "F" => out += FIRST[below(FIRST.len())],
            "l" => out += LAST[below(LAST.len())],
            "K" => {
                out += LAST[below(LAST.len())];
                out += SUFFIX65[below(SUFFIX65.len())];
            }
            "G" => out += FAMILY[below(FAMILY.len())],
            "J" => out += GLUED[below(GLUED.len())],
            "D" => out += DIGIT65[below(DIGIT65.len())],
            _ => out += NUMBER65[below(NUMBER65.len())],
        }
        rest = &rest[at + 3..];
    }
    out + rest
}

/// Generated chats with digits glued to the surname forms and digit runs behind them (issue #65), masked without the rule
/// and with it, as the phone export and as a round of the web page; packs tr, tr+en and en, labels in Turkish and English.
/// - No word and no digit that is masked without the rule is readable with it (`worse`), in either host.
/// - A round that goes out without the rule goes out with it.
/// - A round that goes out only with the rule shows nothing of the raw rows (`readable`).
/// - A chat in which the rule cannot act (no surname form, a digit in the word of every form, or the English pack alone)
///   gives the same phone export and the same reply of the web round, byte for byte. Not such a chat: one in which the
///   engine masks the glued digits itself (a phone number glued to the form); it is compared text by text.
#[test]
fn glued_digits_in_generated_chats() {
    wa2md_core::suffix::off_for_test(true);
    let mut seed = std::env::var("SURNAME_SEED").ok().and_then(|x| x.parse().ok()).unwrap_or(65u64);
    let mut below = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        ((seed.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) % n as u64) as usize
    };
    let quiet: Vec<(&str, bool, bool)> = LINE65.iter().filter(|x| !x.1).copied().collect();
    let (mut chats, mut same, mut both_out, mut released, mut refused, mut only_off, mut compared, mut more) = (0, 0, 0, 0, 0, 0, 0, 0);
    let mut wrong: Vec<String> = Vec::new();
    let mut taken = 0;
    let mut stepped = Step::default();
    for n in 0..1800 {
        // every third chat has no form that the rule can take
        let picked: Vec<(String, String, bool)> = (0..3 + below(4)).map(|_| {
            let (line, acts, _) = if n % 3 != 0 { LINE65[below(LINE65.len())] } else { quiet[below(quiet.len())] };
            (SENDER3[below(SENDER3.len())].to_string(), fill65(line, &mut below), acts)
        }).collect();
        let packs: &[&str] = [&["tr"][..], &["tr", "en"][..], &["en"][..]][(n / 3) % 3];
        let lang = if (n / 9) % 2 == 0 { "tr" } else { "en" };
        let acts = picked.iter().any(|x| x.2) && packs[0] == "tr";
        let c: Chat = picked.into_iter().map(|x| (x.0, x.1)).collect();
        off(true);
        let (m0, r0, r0m) = (mask_in(&c, packs, lang), reply_in(&c, None, packs, lang), reply_main(&c, None, packs, lang));
        off(false);
        let (m1, r1, r1m) = (mask_in(&c, packs, lang), reply_in(&c, None, packs, lang), reply_main(&c, None, packs, lang));
        assert!(r0["error"].is_null() && r1["error"].is_null(), "{c:?}: {r0} {r1}");
        chats += 1;
        let what = format!("packs {packs:?}, labels {lang}, {c:?}");
        stepped.add(step(&c, &what, (&r1, &r1m), (&r0, &r0m), &mut wrong));
        // The rule reads the masked text: digits glued to a form that the engine masks itself (`demiroğullarından` +
        // U+200B + `507700 0532 000 00 00` -> `demiroğullarından[telefon]`) are no digits of the word any more, and the
        // rule takes the form as it does before any label. Only such a text may differ where the rule cannot act
        // otherwise; it goes through the comparison below like every text of a chat in which the rule acts.
        let masked_digits = m1.iter().zip(&m0).any(|(a, b)| a != b) && m1.iter().zip(&m0).all(|(a, b)| a == b || b.contains('['));
        if !acts && !masked_digits {
            same += 1;
            if m1 != m0 {
                wrong.push(format!("mask_chat differs where the rule cannot act, {what}\n    without {m0:?}\n    with    {m1:?}"));
            }
            if r1 != r0 {
                wrong.push(format!("tab_round differs where the rule cannot act, {what}\n    without {:?}\n    with    {:?}", texts(&r0), texts(&r1)));
            }
            continue;
        }
        taken += !acts as usize;
        for (with, without) in m1.iter().zip(&m0) {
            compared += 1;
            more += (read(with).0.len() < read(without).0.len()) as usize;
            if worse(with, without) {
                wrong.push(format!("mask_chat, {what}\n    without {without:?}\n    with    {with:?}"));
            }
        }
        // without the rule: the round as it was before the step of issue #35
        match (texts(&r1), texts(&r0m)) {
            (Some(a), Some(b)) => {
                both_out += 1;
                assert_eq!(a.len(), b.len(), "{c:?}");
                for (with, without) in a.iter().zip(&b) {
                    compared += 1;
                    if worse(with, without) {
                        wrong.push(format!("tab_round, {what}\n    without {without:?}\n    with    {with:?}"));
                    }
                }
            }
            (Some(a), None) => {
                released += 1;
                let shown = readable(&c, &a);
                if !shown.is_empty() {
                    wrong.push(format!("a round that is refused without the rule shows {shown:?}, {what}\n    with    {a:?}"));
                }
            }
            (None, Some(b)) => {
                only_off += 1;
                wrong.push(format!("a round is refused only with the rule, {what}\n    without {b:?}"));
            }
            (None, None) => refused += 1,
        }
    }
    println!("surname rule, glued digits generated: {chats} chats and {chats} web rounds; {same} where the rule cannot act (export and \
              reply equal), {taken} more where the engine masked the glued digits itself, {both_out} rounds shown with and without the rule, {released} shown only with the rule, {refused} refused \
              both ways, {only_off} refused only with the rule, {compared} texts compared, {more} with more masked, {} wrong; {stepped}", wrong.len());
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong[..wrong.len().min(40)].join("\n"));
    assert!(chats == 1800 && same >= 600 && both_out >= 40 && more >= 50,"{chats} chats, {same} equal, {both_out} shown both ways, {more} with more masked");
}
