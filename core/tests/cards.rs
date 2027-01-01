//! Payment cards (issue #57): a card number, and near it the expiry date and the security code, never stay readable;
//! away from a card number nothing changes. The public test numbers of payment providers and invented names only.

mod common;

use common::call;
use serde_json::{json, Value};

const NUMBER: &str = "4111 1111 1111 1111";

fn label(lang: &str) -> &'static str {
    if lang == "tr" { "[kart]" } else { "[card]" }
}

fn configure(lang: &str) {
    assert!(call(json!({"op": "config", "lang": lang, "packs": [lang], "pinned": null, "missing": []}))["error"].is_null());
}

/// The masked text parts of a chat of these messages on the file path
fn file(lang: &str, texts: &[&str]) -> (Vec<String>, Value) {
    configure(lang);
    let msgs: Vec<Value> = texts.iter().map(|t| json!({"s": "Naime Xandor", "p": [["text", t]]})).collect();
    let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "code": null, "extra": null,
                        "group": true, "no_media": true}));
    assert!(r["error"].is_null(), "{r}");
    let out = r["msgs"].as_array().unwrap().iter().map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect();
    (out, r["stats"].clone())
}

/// The masked texts of a web round over these messages; the first `known` of them went out in an earlier round
fn web(lang: &str, texts: &[&str], known: usize) -> Vec<String> {
    let rows: Vec<Value> = texts.iter().enumerate().map(|(i, t)| json!({"id": format!("r{i}"), "author": "Naime Xandor",
        "stamp": format!("[10:{i:02}, 14.11.2026] Naime Xandor: "), "text": t, "out": false})).collect();
    let select = if known == 0 {
        json!({"select": {"from": "2026-11-14", "to": "2026-11-14", "max": 0}})
    } else {
        let iso = format!("2026-11-14T10:{:02}", known - 1);
        json!({"boundary": {"last5": [], "last_iso": iso}})
    };
    let mut q = json!({"op": "tab_round", "rows": rows, "chat": "Deneme Grubu", "today": "2026-11-15", "lang": lang, "packs": [lang],
                       "opts": {}});
    q.as_object_mut().unwrap().extend(select.as_object().unwrap().clone());
    let r = call(q);
    assert_eq!(r["state"], "new", "{r}");
    r["chat"]["msgs"].as_array().unwrap().iter().map(|m| {
        m["parts"].as_array().unwrap().iter().map(|p| p[1].as_str().unwrap()).collect::<Vec<_>>().join("\n")
    }).collect()
}

/// Every case on both paths and both packs; `{}` in a wanted text is the card label
fn check(cases: &[(&[&str], &[&str])]) {
    let mut wrong = Vec::new();
    for lang in ["tr", "en"] {
        for (texts, want) in cases {
            let want: Vec<String> = want.iter().map(|w| w.replace("{}", label(lang))).collect();
            let (f, _) = file(lang, texts);
            if f != want {
                wrong.push(format!("{lang} file {texts:?}\n    want {want:?}\n    got  {f:?}"));
            }
            let w = web(lang, texts, 0);
            if w != want {
                wrong.push(format!("{lang} web {texts:?}\n    want {want:?}\n    got  {w:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn a_card_number_is_masked_in_every_usual_form() {
    check(&[
        (&[NUMBER], &["{}"]),
        (&["4111-1111-1111-1111"], &["{}"]),
        (&["4111\u{2013}1111\u{2013}1111\u{2013}1111"], &["{}"]),
        (&["4111.1111.1111.1111"], &["{}"]),
        (&["4111111111111111"], &["{}"]),
        (&["4111 - 1111 - 1111 - 1111"], &["{}"]),
        (&["41111111 11111111"], &["{}"]),
        (&["4222222222222"], &["{}"]),
        (&["3056 930902 5904"], &["{}"]),
        (&["3782 822463 10005"], &["{}"]),
        (&["6304 0000 0000 0000 018"], &["{}"]),
        (&["6304000000000000018"], &["{}"]),
        (&["kart 5555 5555 5555 4444 tamam"], &["kart {} tamam"]),
        (&["4111\u{200b}1111 1111 1111"], &["{}"]),
        // a number in front whose digits and the first half of the card make a number of their own
        (&["1008 2222 4111 1111 1111 1111"], &["{} {} {}"]),
    ]);
}

#[test]
fn a_card_number_split_over_lines_or_messages_is_masked() {
    check(&[
        (&["4111 1111", "1111 1111"], &["{}", "{}"]),
        (&["4111", "1111", "1111", "1111"], &["{}", "{}", "{}", "{}"]),
        (&["3782 822463", "10005"], &["{}", "{}"]),
        (&["kart no 4111 1111", "1111 1111 olacak"], &["kart no {}", "{} olacak"]),
        (&["4111 1111\n1111 1111"], &["{}\n{}"]),
        (&["4111 1111", "1111 1111", "12/28", "123"], &["{}", "{}", "{}", "{}"]),
    ]);
}

#[test]
fn expiry_and_code_near_a_card_number_are_masked() {
    check(&[
        (&[NUMBER, "12/28", "123"], &["{}", "{}", "{}"]),
        (&[NUMBER, "12/2028", "1234"], &["{}", "{}", "{}"]),
        (&[NUMBER, "1/28"], &["{}", "{}"]),
        (&[NUMBER, "12 / 28"], &["{}", "{}"]),
        (&[NUMBER, "12.28"], &["{}", "{}"]),
        (&[NUMBER, "12-28"], &["{}", "{}"]),
        (&[NUMBER, "12 28"], &["{}", "{}"]),
        (&["kart 4111111111111111 12/28 123"], &["kart {} {} {}"]),
        (&["4111 1111 1111 1111 123"], &["{} {}"]),
        (&[NUMBER, "SKT 12/28, CVV: 123"], &["{}", "SKT {}, CVV: {}"]),
        (&[NUMBER, "skt: 12/28"], &["{}", "skt: {}"]),
        (&[NUMBER, "son kullanma tarihi 12/28"], &["{}", "son kullanma tarihi {}"]),
        (&[NUMBER, "Son Kul. Tar: 12.28"], &["{}", "Son Kul. Tar: {}"]),
        (&[NUMBER, "cvc123"], &["{}", "cvc{}"]),
        (&[NUMBER, "CVV2: 123"], &["{}", "CVV2: {}"]),
        (&[NUMBER, "güvenlik kodu 123"], &["{}", "güvenlik kodu {}"]),
        (&[NUMBER, "GÜVENLİK KODU: 123"], &["{}", "GÜVENLİK KODU: {}"]),
        (&[NUMBER, "security code 123, exp 12/28"], &["{}", "security code {}, exp {}"]),
        (&[NUMBER, "arkasında 123 yazıyor"], &["{}", "arkasında {} yazıyor"]),
        // sent just before the number
        (&["12/28", "123", NUMBER], &["{}", "{}", "{}"]),
        // some talk in between
        (&[NUMBER, "gönderdim", "aldın mı", "bekle", "evet", "123"], &["{}", "gönderdim", "aldın mı", "bekle", "evet", "{}"]),
    ]);
}

/// There is no card number in the chat: the rule changes nothing on either path, and the file path keeps every line
#[test]
fn away_from_a_card_number_nothing_changes() {
    let lines: &[&str] = &[
        "123", "1234", "12/28", "12/2028", "SKT 12/28", "cvv 123", "güvenlik kodu 123", "son kullanma tarihi 12/28",
        "fiyat 150 TL", "toplantı 14:30", "14.11.2026", "3 adet 250 gr", "No 125 Daire 12", "2027 yılında",
        // a long number that is no card number (the check digit is wrong)
        "4111 1111 1111 1112", "1.234.567.890.123", "12.01.2027 13.01.2027", "1500", "2000",
    ];
    for lang in ["tr", "en"] {
        let mut chats: Vec<&[&str]> = lines.iter().map(std::slice::from_ref).collect();
        chats.push(lines);
        for texts in chats {
            wa2md_core::engine::cards::off_for_test(true);
            let off = (file(lang, texts), web(lang, texts, 0));
            wa2md_core::engine::cards::off_for_test(false);
            assert_eq!((file(lang, texts), web(lang, texts, 0)), off, "{lang}: {texts:?}");
        }
        let (kept, _) = file(lang, lines);
        assert_eq!(kept, lines, "{lang}");
    }
}

#[test]
fn far_from_the_card_number_nothing_changes() {
    let talk = ["bir", "iki", "üç", "dört", "beş", "altı"];
    let mut texts = vec![NUMBER];
    texts.extend(talk);
    texts.extend(["123", "12/28"]);
    let mut want = vec!["{}"];
    want.extend(talk);
    want.extend(["123", "12/28"]);
    check(&[(&texts, &want)]);
}

#[test]
fn near_a_card_number_prices_times_and_dates_stay() {
    let lines: &[&str] = &["150 TL", "1500 lira", "250₺", "$300", "150 000 TL", "toplantı 14:30", "saat 10.30 gibi", "14.11.2026",
                           "250 gr", "12,50", "+90 500 000 11 22"];
    for lang in ["tr", "en"] {
        let (alone, _) = file(lang, lines);
        for (line, alone) in lines.iter().zip(alone) {
            let (near, _) = file(lang, &[NUMBER, line]);
            assert_eq!(near[1], alone, "{lang}: {line:?}");
        }
    }
}

#[test]
fn the_earlier_round_of_the_web_path_counts() {
    for lang in ["tr", "en"] {
        let l = label(lang).to_string();
        assert_eq!(web(lang, &[NUMBER, "12/28", "123"], 1), [l.clone(), l.clone()], "{lang}");
        assert_eq!(web(lang, &["4111 1111", "1111 1111"], 1), [l.clone()], "{lang}");
    }
}

#[test]
fn a_quote_of_the_code_is_masked_too() {
    for lang in ["tr", "en"] {
        configure(lang);
        let msgs = json!([{"s": "Naime Xandor", "p": [["text", NUMBER]]}, {"s": "Naime Xandor", "p": [["text", "123"]]},
                          {"s": "Naime Xandor", "p": [["quote", "123"], ["text", "bu mu"]]}]);
        let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "code": null, "extra": null,
                            "group": true, "no_media": true}));
        assert_eq!(r["msgs"][2]["parts"][0][1], label(lang), "{r}");
    }
}

#[test]
fn cards_count_in_the_statistics() {
    for lang in ["tr", "en"] {
        let (_, stats) = file(lang, &[NUMBER, "12/28", "123"]);
        assert_eq!(stats["card"], 3, "{stats}");
    }
}

// ---------------------------------------------------------------- security review, round 1

#[test]
fn several_cards_and_many_numbers_do_not_stop_the_engine() {
    check(&[(&["4111 1111 1111 1111, 5555 5555 5555 4444, 4000 0566 5566 5556"], &["{}, {}, {}"])]);
    let stock = format!("stoklar{}", " 1234".repeat(10));
    let run = format!("123{}", " 1".repeat(30));
    for lang in ["tr", "en"] {
        for line in [&stock, &run] {
            file(lang, &[NUMBER, line]);
            web(lang, &[NUMBER, line], 0);
        }
    }
}

#[test]
fn irregular_groups_with_digits_behind_them() {
    check(&[
        (&["41111111 11111111 12/28 123"], &["{} {} {}"]),
        (&["411111 1111111111 123"], &["{} {}"]),
        (&["4111 11111111 1111 12/28"], &["{} {}"]),
        (&["37 8282 2463 10005"], &["{}"]),
        (&["4111    1111    1111    1111"], &["{}"]),
        (&["4111/1111/1111/1111"], &["{}"]),
        (&["4111,1111,1111,1111"], &["{}"]),
    ]);
}

#[test]
fn a_split_number_with_more_behind_or_between_it() {
    check(&[
        (&["4111 1111", "1111 1111 12/28"], &["{}", "{} {}"]),
        (&["4111 1111 1111", "1111 123"], &["{}", "{} {}"]),
        (&["4111 1111", "pardon", "1111 1111"], &["{}", "pardon", "{}"]),
        (&["4111 1111 1111 1", "111"], &["{}", "{}"]),
        (&["4111.1111", "1111.1111"], &["{}", "{}"]),
    ]);
    let texts = ["4111", "1111", "1111", "1111", "bir", "iki", "üç", "123", "12/28"];
    for lang in ["tr", "en"] {
        let l = label(lang).to_string();
        assert_eq!(web(lang, &texts, 7), [l.clone(), l.clone()], "{lang}");
    }
}

#[test]
fn a_code_joined_to_the_number_by_a_sign() {
    check(&[
        (&["4111111111111111,12/28,123"], &["{},{},{}"]),
        (&["4111111111111111/12/28/123"], &["{}/{}/{}"]),
        (&[NUMBER, "12/28-123"], &["{}", "{}-{}"]),
        (&[NUMBER, "12.28 123"], &["{}", "{} {}"]),
        (&[NUMBER, "_123_"], &["{}", "_{}_"]),
        (&[NUMBER, "#123"], &["{}", "#{}"]),
        (&[NUMBER, "skt aralık 28"], &["{}", "skt {}"]),
        (&[NUMBER, "skt: 31/12/28"], &["{}", "skt: {}"]),
        (&["+4111 1111 1111 1111"], &["{}"]),
    ]);
}

#[test]
fn letters_before_the_number_make_no_iban() {
    check(&[
        (&["KK4111111111111111", "12/28", "123"], &["KK{}", "{}", "{}"]),
        (&["NO4111111111111111"], &["NO{}"]),
        (&["TR 4111111111111111"], &["TR {}"]),
    ]);
}

/// Round prices and a phone with an amount under it are no card, also where their check digit is right by chance
#[test]
fn numbers_that_do_not_start_like_a_card_stay() {
    let chats: &[&[&str]] = &[
        &["1000", "1200", "1250", "2500", "fiyat 150"],
        &["1000 1200 1250 2500", "fiyat 150"],
        &["5321112239", "1500", "oda 123"],
    ];
    for lang in ["tr", "en"] {
        for texts in chats {
            wa2md_core::engine::cards::off_for_test(true);
            let off = (file(lang, texts), web(lang, texts, 0));
            wa2md_core::engine::cards::off_for_test(false);
            assert_eq!((file(lang, texts), web(lang, texts, 0)), off, "{lang}: {texts:?}");
        }
    }
}
