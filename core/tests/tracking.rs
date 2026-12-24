//! Tracking parameters in a link query (issue #10) are removed from the link; nothing else in a query changes and nothing
//! is masked less than before. Invented links, names and values only.

use serde_json::{json, Value};

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

/// An invented value that today's rules take for a password
const LONG: &str = "IwAR3xK9dLmN2pQrStUvWxYz0123456789AbCdEf";

/// A chat of these messages: (masked texts, statistics)
fn chat(texts: &[String]) -> (Vec<String>, Value) {
    assert!(call(json!({"op": "config", "lang": "tr", "packs": ["tr"], "pinned": null, "missing": []}))["error"].is_null());
    let msgs: Vec<Value> = texts.iter().map(|t| json!({"s": "Naime Xandor", "p": [["text", t]]})).collect();
    let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "code": null, "extra": null,
                        "group": true, "no_media": true}));
    assert!(r["error"].is_null(), "{r}");
    let out = r["msgs"].as_array().unwrap().iter().map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect();
    (out, r["stats"].clone())
}

/// One message alone, so that no neighbour rule takes part
fn one(text: &str) -> String {
    chat(&[text.to_string()]).0.remove(0)
}

fn check(cases: &[(&str, &str)]) {
    let wrong: Vec<String> = cases.iter().map(|(i, want)| (i, want, one(i))).filter(|(_, want, got)| **want != got)
        .map(|(i, want, got)| format!("{i:?}\n    want {want:?}\n    got  {got:?}")).collect();
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

#[test]
fn the_links_of_the_issue_keep_their_address() {
    let texts = [
        "https://www.example.com/p/Cx9aBq2LmNoPqRsTuVwXyZ/?igsh=MzRlODBiNWFlZA0KbGVnbGVzaGVk".to_string(),
        format!("https://www.example.com/haber?fbclid={LONG}"),
        "https://www.example.com/urun/123?utm_source=newsletter&utm_medium=email&utm_campaign=kasim".to_string(),
    ];
    let (out, stats) = chat(&texts);
    assert_eq!(out, ["https://www.example.com/p/Cx9aBq2LmNoPqRsTuVwXyZ/", "https://www.example.com/haber",
                     "https://www.example.com/urun/123?utm_source=newsletter&utm_medium=email&utm_campaign=kasim"]);
    assert!(stats["password"].is_null(), "{stats}");
}

#[test]
fn the_query_that_is_left_is_correct() {
    check(&[
        ("https://example.com/s?a=1&fbclid=x&b=2", "https://example.com/s?a=1&b=2"),
        ("https://example.com/s?fbclid=x&b=2", "https://example.com/s?b=2"),
        ("https://example.com/s?a=1&fbclid=x", "https://example.com/s?a=1"),
        ("https://example.com/s?gclid=x&fbclid=y", "https://example.com/s"),
        ("https://example.com/s?a=1&gclid=x&fbclid=y", "https://example.com/s?a=1"),
        ("https://example.com/s?gclid=x&fbclid=y&b=2", "https://example.com/s?b=2"),
        ("https://example.com/s?gclid=x&b=2&fbclid=y&c=3&igsh=z", "https://example.com/s?b=2&c=3"),
        ("https://example.com/s?igsh=x#bolum-2", "https://example.com/s#bolum-2"),
        ("https://example.com/s?a=1,2&igsh=x#t=5", "https://example.com/s?a=1,2#t=5"),
        ("https://example.com/s?igsh=", "https://example.com/s"),
        ("https://example.com/s?igsh=MzRl%3D%3D", "https://example.com/s"),
    ]);
}

#[test]
fn every_listed_name_without_case_and_si_only_on_its_hosts() {
    for name in ["igsh", "igshid", "fbclid", "gclid", "gbraid", "wbraid", "dclid", "msclkid", "ttclid", "twclid", "li_fat_id",
                 "yclid", "mc_eid", "mc_cid", "_hsenc", "_hsmi", "mkt_tok"] {
        for n in [name.to_string(), name.to_uppercase()] {
            assert_eq!(one(&format!("https://example.com/s?{n}={LONG}")), "https://example.com/s", "{n}");
        }
    }
    check(&[
        ("https://youtu.be/dQw4w9WgXcQ?si=Ab3dEf9hJkLmNpQr", "https://youtu.be/dQw4w9WgXcQ"),
        ("https://www.youtube.com/watch?v=dQw4w9WgXcQ&SI=Ab3dEf9hJkLmNpQr", "https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
        ("https://music.youtube.com/playlist?si=Ab3dEf9h", "https://music.youtube.com/playlist"),
        ("https://open.spotify.com/track/4uLU6hMCjMI?si=a1b2c3d4", "https://open.spotify.com/track/4uLU6hMCjMI"),
        ("youtu.be/dQw4w9WgXcQ?si=a1b2c3d4", "youtu.be/dQw4w9WgXcQ"),
        ("https://example.com/s?si=a1b2c3d4", "https://example.com/s?si=a1b2c3d4"),
        ("https://notyoutube.com/s?si=a1b2c3d4", "https://notyoutube.com/s?si=a1b2c3d4"),
        ("https://youtube.com.example.com/s?si=a1b2c3d4", "https://youtube.com.example.com/s?si=a1b2c3d4"),
    ]);
}

#[test]
fn links_as_they_stand_in_a_message() {
    check(&[
        ("bak (https://example.com/p/1/?igsh=abc) burada", "bak (https://example.com/p/1/) burada"),
        ("<https://example.com/p/1/?igsh=abc>", "<https://example.com/p/1/>"),
        ("\"https://example.com/?fbclid=abc\"", "\"https://example.com/\""),
        ("şuraya bak https://example.com/?fbclid=abc.", "şuraya bak https://example.com/."),
        ("https://example.com/?fbclid=abc, sonra ara", "https://example.com/, sonra ara"),
        ("HTTP://EXAMPLE.COM/?FBCLID=abc!", "HTTP://EXAMPLE.COM/!"),
        ("www.example.com?fbclid=abc", "www.example.com"),
        ("example.com/p/1/?igsh=abc", "example.com/p/1/"),
        ("https://example.com/?igsh=a1 ve https://example.org/x?b=2&gclid=c3", "https://example.com/ ve https://example.org/x?b=2"),
        ("https://example.com/?igsh=a1,https://example.org/?gclid=c3", "https://example.com/,https://example.org/"),
        ("ilk\nhttps://example.com/?igsh=a1\nson", "ilk\nhttps://example.com/\nson"),
    ]);
}

/// Characters that show nothing inside the link (issue #37): the parameter goes, the text does not come back
#[test]
fn links_with_hidden_characters() {
    for c in ['\u{200b}', '\u{2060}', '\u{ad}'] {
        for text in [format!("https://example.com/p?a=1&ig{c}sh={LONG}&b=2"), format!("https://example.com/p?a=1&igsh=IwAR3x{c}{LONG}&b=2"),
                     format!("https://example.com/p?a=1&igsh{c}={LONG}&b=2")] {
            assert_eq!(one(&text), "https://example.com/p?a=1&b=2", "{text:?}");
        }
        let out = one(&format!("https://exam{c}ple.com/?igsh={LONG} Xan{c}dor geldi"));
        assert_eq!(out, format!("https://exam{c}ple.com/ Kişi 1 geldi"), "{:x}", c as u32);
    }
}

/// A name or a phone number in such a value goes with it and is not counted; what is masked elsewhere is
#[test]
fn a_name_or_phone_in_the_value_is_gone() {
    let text = "https://example.com/?igsh=Xandor&fbclid=905320000000";
    let (out, stats) = chat(&[text.to_string()]);
    assert_eq!((out[0].as_str(), stats), ("https://example.com/", json!({})));
    let (out, stats) = chat(&[format!("{text}&gclid={LONG} Xandor 0532 000 00 00")]);
    assert_eq!((out[0].as_str(), stats), ("https://example.com/ Kişi 1 [telefon]", json!({"sender": 1, "phone": 1})));
    // `@` is no character of these values
    check(&[("https://example.com/?mc_eid=naime@ornek.com&b=2", "https://example.com/?mc_eid=[e-posta]&b=2")]);
}

/// Everything else is masked as before the change (the expected texts are the ones of the module before it). Some values
/// are written in two parts so that the secret scan does not take the source for one.
#[test]
fn nothing_else_is_masked_less() {
    let same = |i: &'static str| (i, i);
    check(&[
        (concat!("https://www.example.com/a?token=Ab3dEf9h", "JkLmNpQr1234"), "https://www.example.com/a?[parola]"),
        ("https://www.example.com/a?password=Gizli123", "https://www.example.com/a?[parola]"),
        (concat!("https://www.example.com/a?key=IwAR3xK9", "dLmN2pQrStUvWxYz0123456789AbCdEf"), "https://www.example.com/a?[parola]"),
        (concat!("https://www.example.com/a?sessionid=IwAR3xK9", "dLmN2pQrStUvWxYz0123456789AbCdEf"), "https://www.example.com/a?[parola]"),
        (concat!("https://www.example.com/a?igsh=abc&token=Ab3dEf9h", "JkLmNpQr1234"), "https://www.example.com/a?[parola]"),
        ("https://www.example.com/a?password=Gizli123&fbclid=IwAR3xK9dLmN2pQrStUvWxYz0123456789AbCdEf", "https://www.example.com/a?[parola]"),
        (concat!("https://www.example.com/a?igsh=abc,token=Ab3dEf9h", "JkLmNpQr1234"), "https://www.example.com/a,[parola]"),
        ("https://www.example.com/a?igsh=abc şifre: Zorlu61ab", "https://www.example.com/a şifre: [parola]"),
        ("https://www.example.com/a?gclid=abc kod 482913", "https://www.example.com/a kod [kod]"),
        ("kod 482913 https://www.example.com/a?gclid=abc", "kod [kod] https://www.example.com/a"),
        ("şifre: instagram.com/p/x/?igsh=IwAR3xK9dLmN2pQrStUvWxYz0123456789AbCdEf", "şifre: [parola]"),
        // a keyword inside the value still masks what follows; `ş` is no character of these values
        ("https://www.example.com/a?igsh=şifre:Zorlu61ab", "https://www.example.com/a?igsh=şifre:[parola]"),
        ("https://www.example.com/a?igsh=parola Zorlu61ab", "https://www.example.com/a [parola]"),
        ("https://www.example.com/a?fbclid=Bearer abcdefgh12345678", "https://www.example.com/a [parola]"),
        // no link: as before
        same("?igsh=parola123"),
        ("?igsh=MzRlODBiNWFlZA0KbGVnbGVzaGVk", "?[parola]"),
        ("igsh=abc şifre: Zorlu61ab", "igsh=abc şifre: [parola]"),
        ("naime@ornek.com?igsh=abc", "[e-posta]?igsh=abc"),
        same("https://www.example.com/a#bolum?igsh=abc"),
        same("https://www.example.com/a?utm_source=newsletter&utm_medium=email"),
        same("https://www.example.com/a?code=482913"),
    ]);
}

/// Seen only as the text stands (a character that shows nothing ends a word there), or only as a person reads it: a mask
/// that starts in a value and goes on behind it keeps the parameter, and what a keyword in the value masks stays masked.
#[test]
fn a_mask_that_goes_on_behind_the_value_keeps_the_parameter() {
    check(&[
        ("https://youtu.be/x?si=abc\u{200b}TR33 0006 1005 1978 6457 8413 26", "https://youtu.be/x?si=abc\u{200b}[iban]"),
        // issue #64: the word glued to the value goes with it (before: `https://youtu.be/x\u{200b}şifre: [parola]`)
        ("https://youtu.be/x?si=abc\u{200b}şifre: Zorlu61ab", "https://youtu.be/x: [parola]"),
        ("https://youtu.be/x?si=abc\u{200b}Bearer abcdefgh12345678", "https://youtu.be/x [parola]"),
        ("https://youtu.be/x?si=abc\u{200b}0532 000 00 00", "https://youtu.be/x?si=abc\u{200b}[telefon]"),
        ("https://youtu.be/x?si=34 ABC 123", "https://youtu.be/x?si=[plaka]"),
    ]);
}

/// A value that the random-word rule takes for a password, with few different characters
const TOKEN: &str = "Aa1Aa1Aa1Aa1Aa1Aa1";

/// The chat as the masking alone gives it: the same engine with the tracking parameters left in
fn before(texts: &[String]) -> (Vec<String>, Value) {
    wa2md_core::engine::tracking::off_for_test(true);
    let r = chat(texts);
    wa2md_core::engine::tracking::off_for_test(false);
    r
}

/// Is `a` the text `b` with characters taken out?
fn only_less(a: &str, b: &str) -> bool {
    let mut rest = b.chars();
    a.chars().all(|x| rest.any(|y| x == y))
}

/// Review finding 1: a removal joins its two sides; a mask that touched the cut must stay
#[test]
fn a_mask_next_to_a_removed_parameter_stays() {
    let with_token = format!("https://example.com/s?a={TOKEN}&igsh=abc: bak");
    check(&[
        ("https://example.com/s/5?igsh=abc,0532 000 00 00", "https://example.com/s/5,[telefon]"),
        ("https://example.com/s?a=12&igsh=abc,0532 000 00 00", "https://example.com/s?a=12,[telefon]"),
        ("https://example.com/s/5?igsh=abc,34 ABC 123", "https://example.com/s/5,[plaka]"),
        (&with_token, "https://example.com/s?[parola]: bak"),
        ("https://example.com/Xandor?igsh=abchttps://example.org/x", "https://example.com/Kişi 1https://example.org/x"),
    ]);
}

/// Review finding 2: only the characters of such values belong to the value
#[test]
fn text_glued_to_the_value_stays() {
    check(&[
        ("https://example.com/s?igsh=abc\u{1f447}Fiyat 500 TL", "https://example.com/s\u{1f447}Fiyat 500 TL"),
        ("https://example.com/s?igsh=abc\u{2013}Fiyat 500 TL", "https://example.com/s\u{2013}Fiyat 500 TL"),
        ("https://example.com/s?igsh=abc/Fiyat 500 TL", "https://example.com/s/Fiyat 500 TL"),
    ]);
}

/// Review finding 3
#[test]
fn a_long_line_of_links_and_parameters_takes_linear_time() {
    let text = "https://a.com?b=".repeat(2000) + &"&igsh=x".repeat(2000);
    let t = std::time::Instant::now();
    let out = one(&text);
    let took = t.elapsed();
    println!("long line: {} characters in {took:?}", text.len());
    assert!(!out.contains("igsh"), "{}", &out[out.len() - 80..]);
    assert!(took.as_secs() < 5, "{took:?}");
    // with a mask in every link
    let text = "https://a.com/34 ABC 123?b=1 https://a.com?igsh=x&b=2 ".repeat(1000);
    let t = std::time::Instant::now();
    let out = one(&text);
    let took = t.elapsed();
    println!("long line with masks: {} characters in {took:?}", text.len());
    assert_eq!(out, "https://a.com/[plaka]?b=1 https://a.com?b=2 ".repeat(1000));
    assert!(took.as_secs() < 5, "{took:?}");
    // many removals behind a long stretch of characters that stand inside a number, and behind a digit: four times the
    // text takes about four times the time (sixteen times when each removal looks at the whole line; the best of three)
    let lines: [(&str, fn(usize) -> String); 2] = [
        ("behind slashes", |n| format!("https://a.com?b={}{}", "/".repeat(8000 * n), "&igsh=".repeat(1375 * n))),
        ("behind a digit", |n| format!("https://a.com?b=1{}", "&igsh=".repeat(2625 * n))),
    ];
    let mut slow = Vec::new();
    for (name, line) in lines {
        let [small, large] = [1, 4].map(|n| {
            let text = line(n);
            (0..3).map(|_| {
                let t = std::time::Instant::now();
                let out = one(&text);
                let took = t.elapsed();
                assert_eq!(out, text.replace("&igsh=", ""), "{name}");
                took
            }).min().unwrap()
        });
        let times = large.as_secs_f64() / small.as_secs_f64();
        println!("removals {name}: {} characters in {small:?}, {} in {large:?}, {times:.1} times", line(1).len(), line(4).len());
        if times >= 8.0 {
            slow.push(format!("{name}: {small:?}, four times the text {large:?}, {times:.1} times"));
        }
    }
    assert!(slow.is_empty(), "not linear: {slow:?}");
    // issue #64: a word glued to the value of every link (each is looked at once, with one search in the masks)
    let text = "https://a.com?igsh=a\u{15f}\u{15f} ".repeat(1000);
    let t = std::time::Instant::now();
    let out = one(&text);
    let took = t.elapsed();
    println!("a glued word in every link: {} characters in {took:?}", text.len());
    assert_eq!(out, "https://a.com ".repeat(1000));
    assert!(took.as_secs() < 5, "{took:?}");
    // and one long word glued to a value: four times the word takes under eight times the time (the best of three)
    let [small, large] = [1, 4].map(|n| {
        let text = format!("https://a.com?igsh=a{}", "\u{15f}".repeat(8000 * n));
        (0..3).map(|_| {
            let t = std::time::Instant::now();
            assert_eq!(one(&text), "https://a.com");
            t.elapsed()
        }).min().unwrap()
    });
    let times = large.as_secs_f64() / small.as_secs_f64();
    println!("one long glued word: 8000 letters in {small:?}, 32000 in {large:?}, {times:.1} times");
    assert!(times < 8.0, "not linear: {small:?}, four times the word {large:?}");
}

/// Review finding 4
#[test]
fn nested_links_odd_values_and_learned_names() {
    let nested = "https://a.example.com/?u=https://example.org/?igsh=x1&fbclid=y1";
    assert_eq!(one(nested), "https://a.example.com/?u=https://example.org/");
    assert_eq!(one(&one(nested)), one(nested));
    // what follows the value is part of the query: the parameter is handled as before
    check(&[("https://example.com/s?fbclid=x'y&b=2", "https://example.com/s?fbclid=x'y&b=2")]);
    let texts = ["https://example.com/s?igsh=@Tavro".to_string(), "Tavro geldi".to_string()];
    let (now, old) = (chat(&texts).0, before(&texts).0);
    assert_ne!(old[1], "Tavro geldi");
    assert_eq!(now[1], old[1]);
}

/// Issue #47: the removal leaves nothing that it would remove from its own output in a second run
#[test]
fn a_second_run_finds_nothing_more() {
    let cases = [
        // a `?` behind a removed value would open the next query
        ("https://example.com/s?igsh=abc?fbclid=x", "https://example.com/s"),
        ("https://example.com/s?fbclid=x'y?igsh=z", "https://example.com/s'y"),
        ("https://example.com/s?igsh=abc/?fbclid=x?gclid=y bak", "https://example.com/s/ bak"),
        ("https://example.com/s?igsh=abc'?b=2?fbclid=x", "https://example.com/s'?b=2?fbclid=x"),
        // a value with other text stays only for a parameter behind it that stays
        ("https://example.com/s?fbclid=x'y&igsh=z", "https://example.com/s'y"),
        ("https://example.com/s?igsh=abc?b=2&fbclid=x", "https://example.com/s?b=2"),
        ("https://example.com/s?fbclid=x'y&gclid=z?b=2", "https://example.com/s'y?b=2"),
        ("https://example.com/s?fbclid=x'y&igsh=z&b=2", "https://example.com/s?fbclid=x'y&b=2"),
        // the label of a mask that went on behind the value
        ("https://youtu.be/x?si=abc-Naime Xandor", "https://youtu.be/x?si=abc-Kişi 1"),
        ("https://youtu.be/x?si=abc\u{200b}TR33 0006 1005 1978 6457 8413 26", "https://youtu.be/x?si=abc\u{200b}[iban]"),
        ("https://youtu.be/x?si=abc\u{200b}0532 000 00 00", "https://youtu.be/x?si=abc\u{200b}[telefon]"),
    ];
    let both: Vec<(&str, &str)> = cases.iter().flat_map(|(i, want)| [(*i, *want), (*want, *want)]).collect();
    check(&both);
}

/// The reply of a masked tab round over these messages, one row each
fn round(texts: &[String]) -> Value {
    let rows: Vec<Value> = texts.iter().enumerate().map(|(i, t)| {
        json!({"id": format!("3EB0{i:012}"), "system": null, "out": false, "stamp": format!("[10:{i:02}, 20.12.2026] Naime Xandor: "),
               "meta": format!("10:{i:02}"), "author": "Naime Xandor", "text": t, "quote": null, "deleted": false,
               "forwarded": false, "media": [], "divider": null})
    }).collect();
    call(json!({"op": "tab_round", "rows": rows, "chat": "Deneme Grubu", "today": "2026-12-21", "lang": "tr", "packs": ["tr"],
                "opts": {}, "select": {}}))
}

fn round_texts(r: &Value) -> Vec<String> {
    let msgs = r["chat"]["msgs"].as_array().unwrap_or_else(|| panic!("no chat: {r}"));
    msgs.iter().map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect()
}

/// Issue #47: a removal does not bring the digits on its two sides together: they would be one long number, which the tab
/// round masks. The `?` or `&` of the removed parameter stays between them.
#[test]
fn a_removal_brings_no_numbers_together() {
    let cases = [
        ("https://example.com/ilan/123456?igsh=abc 10.30", "https://example.com/ilan/123456? 10.30"),
        ("https://example.com/ilan/123456?igsh=abc&fbclid=x 10.30", "https://example.com/ilan/123456? 10.30"),
        ("https://example.com/s?a=123456&igsh=abc 10.30", "https://example.com/s?a=123456& 10.30"),
        ("https://example.com/ilan/123456?igsh=abc(10.30)", "https://example.com/ilan/123456?(10.30)"),
        ("https://example.com/ilan/123456/?igsh=abc 10.30", "https://example.com/ilan/123456/? 10.30"),
        // nothing to keep apart
        ("https://example.com/ilan/123456?igsh=abc", "https://example.com/ilan/123456"),
        ("https://example.com/ilan/123456?igsh=abc saat 10.30", "https://example.com/ilan/123456 saat 10.30"),
        ("https://example.com/ilan?igsh=abc 10.30", "https://example.com/ilan 10.30"),
    ];
    let texts: Vec<String> = cases.iter().map(|x| x.0.to_string()).collect();
    let want: Vec<&str> = cases.iter().map(|x| x.1).collect();
    assert_eq!(round_texts(&round(&texts)), want);
    let both: Vec<(&str, &str)> = cases.iter().flat_map(|(i, want)| [(*i, *want), (*want, *want)]).collect();
    check(&both);
}

/// The numbers of a text: the digits of each stretch of digits, blanks and `().-/`
fn numbers(s: &str) -> Vec<String> {
    s.split(|c: char| !(c.is_ascii_digit() || c.is_whitespace() || "().-/\u{200b}\u{2013}".contains(c)))
        .map(|x| x.chars().filter(char::is_ascii_digit).collect::<String>()).filter(|x| !x.is_empty()).collect()
}

/// Texts of links, parameters, secrets and separators in random order (env TRACKING_SEED=<n> for another walk): the output
/// is the one of the masking alone with characters taken out, nothing it masks is readable, and its masks outside the
/// parameters are all there. No ordinary parameter or path is deleted, no number is made of two, a second run removes
/// nothing more, and a tab round over the same messages masks no number that it would not mask without the removal.
#[test]
fn random_texts_are_masked_as_before_outside_the_parameters() {
    let hex = "0a".repeat(16);
    let (long, param) = (format!("?a={TOKEN}"), format!("?gclid={TOKEN}"));
    let links = ["https://example.com/s", "https://example.org/Xandor", "www.example.com/5", "https://youtu.be/x",
                 "https://a.example.com/?u=https://example.org/", "example.com/7", "https://example.com/ilan/123456"];
    let params = ["?igsh=abc", "&fbclid=x1", "?a=12&igsh=abc", "&igsh=", param.as_str(), "&si=34", "?igsh=905320000000", "?igsh=Xandor",
                  "&igsh=parola", "?gclid=kod", "?mc_eid=naime@ornek.com", "?fbclid=x'y", "&igsh=Bearer"];
    let others = ["&b=2", long.as_str(), "?token=abc", "&page=7"];
    let secrets = ["0532 000 00 00", "TR33 0006 1005 1978 6457 8413 26", "34 ABC 123", TOKEN, "naime@ornek.com", "Xandor",
                   "Naime Xandor", "\u{15f}ifre: Zorlu61ab", "Bearer aaaabbbbcccc1234", "kod 482913", hex.as_str(), "@Tavro", "482913",
                   "10.30", "2026 10 30"];
    // what no tracking parameter is: it stays wherever the masking alone leaves it (a link without a scheme can be glued
    // to a value, as its letters and dots are those of a value)
    let ordinary = ["https://example.com/s", "https://example.org/", "https://youtu.be/x", "/ilan/123456", "?u=https://example.org/",
                    "b=2", "?a=", "token=", "page=7"];
    let seps = [" ", " ", ",", ":", "/", ".", "'", "&", "#", "?", "\u{1f447}", "\u{2013}", "\n", "(", ")", "\u{200b}", "=", "-", "", ""];
    let raw = ["0532 000 00 00", "0006 1005", "34 ABC 123", TOKEN, "naime@ornek.com", "Xandor", "Naime", "Zorlu61ab", "aaaabbbb",
               "482913", hex.as_str(), "Tavro"];
    // what a parameter of `params` can hold, so that a mask can go with it (`Bearer` becomes a name in some of the chats)
    let labels = [("[iban]", vec![]), ("[plaka]", vec!["&si=34"]), ("[telefon]", vec!["?igsh=905320000000"]),
                  ("[e-posta]", vec!["?mc_eid=naime@ornek.com"]), ("[kod]", vec![]), ("Ki\u{15f}i", vec!["?igsh=Xandor", "&igsh=Bearer"])];
    let mut seed = std::env::var("TRACKING_SEED").ok().and_then(|x| x.parse().ok()).unwrap_or(10u64);
    let mut below = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        ((seed.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) % n as u64) as usize
    };
    let (mut wrong, mut shorter, mut all, mut rounds, mut again) = (Vec::new(), 0, 0, 0, 0);
    for _ in 0..500 {
        // a text, and how many secrets stand glued to a value, so that they are a part of it
        let made: Vec<(String, usize)> = (0..12).map(|_| {
            let (mut t, mut glued) = (String::new(), 0);
            for _ in 0..2 + below(3) {
                t += seps[below(seps.len())];
                t += links[below(links.len())];
                for _ in 0..1 + below(3) {
                    t += if below(4) == 0 { others[below(others.len())] } else { params[below(params.len())] };
                }
                let sep = seps[below(seps.len())];
                glued += ["", "-", "=", ".", "\u{200b}"].contains(&sep) as usize;
                t += sep;
                t += secrets[below(secrets.len())];
            }
            (t, glued)
        }).collect();
        let texts: Vec<String> = made.iter().map(|x| x.0.clone()).collect();
        let (now, old) = (chat(&texts).0, before(&texts).0);
        // the removal run again over its own output
        // (where masking the output again leaves it as it is, so that the removal sees its own output)
        for (((t, out), a), b) in texts.iter().zip(&now).zip(&chat(&now).0).zip(&before(&now).0) {
            if out != b {
                continue;
            }
            again += 1;
            if a != b {
                wrong.push(format!("a second run removes more: {t:?}\n    masked  {b:?}\n    removed {a:?}"));
            }
        }
        // the tab round, which masks long numbers after the masking: none more than without the removal. A tab round masks a
        // message line by line, so a line cannot see the number that the next one starts with: one line per message here.
        let lines: Vec<String> = texts.iter().map(|t| t.replace('\n', " ")).collect();
        let tab = round(&lines);
        wa2md_core::engine::tracking::off_for_test(true);
        let tab_off = round(&lines);
        wa2md_core::engine::tracking::off_for_test(false);
        if tab["state"] == "new" && tab_off["state"] == "new" {
            rounds += 1;
            for ((t, a), b) in lines.iter().zip(round_texts(&tab)).zip(round_texts(&tab_off)) {
                let cleared = |s: &str| s.matches("[no]").count() + s.matches("[gizlendi]").count();
                if cleared(&a) > cleared(&b) {
                    wrong.push(format!("the tab round masks a number more: {t:?}\n    masked  {b:?}\n    removed {a:?}"));
                }
            }
        }
        for (((t, glued), a), b) in made.iter().zip(&now).zip(&old) {
            all += 1;
            shorter += (a.len() < b.len()) as usize;
            let count = |s: &str, x: &str| s.matches(x).count();
            let why = if !only_less(a, b) {
                "not the masked text with characters taken out"
            } else if raw.iter().any(|x| count(a, x) > count(b, x)) {
                "readable"
            } else if labels.iter().any(|(l, from)| count(a, l) + glued + from.iter().map(|p| count(t, p)).sum::<usize>() < count(b, l)) {
                "a mask outside a parameter is missing"
            } else if ordinary.iter().any(|x| count(a, x) < count(b, x)) {
                "an ordinary part is gone"
            } else if numbers(a).iter().any(|x| numbers(b).iter().all(|y| !y.contains(x.as_str()))) {
                "two numbers are brought together"
            } else {
                continue;
            };
            wrong.push(format!("{why}: {t:?}\n    masked  {b:?}\n    removed {a:?}"));
        }
    }
    println!("random texts: {all}, with a removal {shorter}, run again {again}, tab rounds {rounds} of 500, wrong {}", wrong.len());
    let mut kinds = std::collections::BTreeMap::new();
    for w in &wrong {
        *kinds.entry(w.split([':', '\n']).next().unwrap_or("")).or_insert(0) += 1;
    }
    assert!(wrong.is_empty(), "{} of {all} {kinds:?}:\n{}", wrong.len(), wrong[..wrong.len().min(12)].join("\n"));
    assert!(shorter * 2 > all, "{shorter} of {all}");
    assert!(rounds * 2 > 500, "{rounds} tab rounds");
    assert!(again * 2 > all, "{again} of {all} run again");
}
