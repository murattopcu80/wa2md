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

/// What a name, a phone number or an address is in such a value goes with it
#[test]
fn a_name_phone_or_address_in_the_value_is_gone() {
    let (out, stats) = chat(&["https://example.com/?igsh=Xandor&mc_eid=naime@ornek.com&fbclid=905320000000".to_string()]);
    assert_eq!(out, ["https://example.com/"]);
    assert!(["password", "phone", "email"].iter().all(|k| stats[*k].is_null()), "{stats}");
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
        // a keyword inside the value that binds what follows: the parameter stays and is handled as before
        ("https://www.example.com/a?igsh=şifre:Zorlu61ab", "https://www.example.com/a?igsh=şifre:[parola]"),
        ("https://www.example.com/a?igsh=parola Zorlu61ab", "https://www.example.com/a?igsh=parola [parola]"),
        ("https://www.example.com/a?fbclid=Bearer abcdefgh12345678", "https://www.example.com/a?fbclid=Bearer [parola]"),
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

/// Seen only as the text stands (a character that shows nothing ends a word there), or only as a person reads it: a rule
/// that starts in a value and goes on behind it keeps the parameter. The expected texts are the ones of the module before.
#[test]
fn a_rule_that_goes_on_behind_the_value_keeps_the_parameter() {
    check(&[
        ("https://youtu.be/x?si=abc\u{200b}TR33 0006 1005 1978 6457 8413 26", "https://youtu.be/x?si=abc\u{200b}[iban]"),
        ("https://youtu.be/x?si=abc\u{200b}şifre: Zorlu61ab", "https://youtu.be/x?si=abc\u{200b}şifre: [parola]"),
        ("https://youtu.be/x?si=abc\u{200b}Bearer abcdefgh12345678", "https://youtu.be/x?si=abc\u{200b}Bearer [parola]"),
        ("https://youtu.be/x?si=abc\u{200b}0532 000 00 00", "https://youtu.be/x?si=abc\u{200b}[telefon]"),
        ("https://youtu.be/x?si=34 ABC 123", "https://youtu.be/x?si=[plaka]"),
    ]);
}
