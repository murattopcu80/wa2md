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

// ---------------------------------------------------------------- security review, round 2

#[test]
fn an_amount_behind_a_split_number_or_a_code_hides_neither() {
    // the web path also clears a number that stands beside a label (its leak check), so amounts are read on the file path
    let cases: &[(&[&str], &[&str])] = &[
        (&["4111 1111", "1111 1111 500 TL çek"], &["{}", "{} 500 TL çek"]),
        (&["5555 5555", "5555 4444 250 lira çekin"], &["{}", "{} 250 lira çekin"]),
        (&[NUMBER, "12/28, 123, 500 TL"], &["{}", "{}, {}, 500 TL"]),
        (&[NUMBER, "500 TL 123"], &["{}", "500 TL {}"]),
    ];
    for lang in ["tr", "en"] {
        for (texts, want) in cases {
            let want: Vec<String> = want.iter().map(|x| x.replace("{}", label(lang))).collect();
            assert_eq!(file(lang, texts).0, want, "{lang}: {texts:?}");
            let sent = web(lang, texts, 0).concat();
            assert!(!["1111", "4444", "5555", "12/28", "123"].iter().any(|x| sent.contains(x)), "{lang}: {texts:?}: {sent}");
        }
    }
}

#[test]
fn an_expiry_and_a_code_in_any_order_and_with_any_sign() {
    check(&[
        (&["4111111111111111,ok,12/28,123"], &["{},ok,{},{}"]),
        (&[NUMBER, "123,12/28"], &["{}", "{},{}"]),
        (&[NUMBER, "cvv123,12/28"], &["{}", "cvv{},{}"]),
        (&[NUMBER, "12.28 cvv 123"], &["{}", "{} cvv {}"]),
        (&["4111111111111111|12|28|123"], &["{}|{}|{}"]),
        (&["3782 822463 10005", "12/28/1234"], &["{}", "{}/{}"]),
        (&[NUMBER, "12/28de bitiyor"], &["{}", "{}de bitiyor"]),
        (&[NUMBER, "son kullanma tarihim 12.28"], &["{}", "son kullanma tarihim {}"]),
        (&[NUMBER, "skt 122028"], &["{}", "skt {}"]),
        (&[NUMBER, "cvv 1 2 3"], &["{}", "cvv {}"]),
        (&[NUMBER, "123tür"], &["{}", "{}tür"]),
        (&[NUMBER, "12/28+123"], &["{}", "{}+{}"]),
    ]);
}

#[test]
fn a_number_grouped_or_split_in_an_unusual_way() {
    check(&[
        (&["41111111.11111111"], &["{}"]),
        (&["4111.1111 1111.1111"], &["{}"]),
        (&["4111 1111, 1111 1111"], &["{}"]),
        (&["41 11 11 11 11 11 11 11"], &["{}"]),
        (&["411 111 111 111 1111"], &["{}"]),
        (&["37 8282 2463 10005 12/28 1234"], &["{} {} {}"]),
        (&["https://pay.example.com/?card=4111111111111111&cvv=123"], &["https://pay.example.com/?card={}&cvv={}"]),
        (&["4111-1111-", "1111-1111"], &["{}-", "{}"]),
        (&["4111 1111…", "…1111 1111"], &["{}…", "…{}"]),
        (&["4111 1111", "devamı 1111 1111"], &["{}", "devamı {}"]),
        (&["4111 1111", "2 dk", "1111 1111"], &["{}", "2 dk", "{}"]),
        (&["4111 1111 1111", "son 4 hane 1111"], &["{}", "son 4 hane {}"]),
        (&["8600 1234 5678 9012"], &["{}"]),
        (&["8171 9999 2576 6098"], &["{}"]),
    ]);
}

/// Year lists, round prices and a phone with an amount under it, whatever their check digit says
#[test]
fn lists_of_round_numbers_are_no_card() {
    let mut chats: Vec<Vec<String>> = [&["2023 2024 2025 2026", "fiyat 150", "oda 123"][..], &["2200", "2300", "2400", "2500", "oda 123"],
                                       &["5050000001", "1500", "oda 123"]]
        .iter().map(|c| c.iter().map(|x| x.to_string()).collect()).collect();
    let mut n = 7u64;
    for _ in 0..200 {
        let mut four = || {
            n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (2000 + 50 * ((n >> 33) % 80)).to_string()
        };
        let prices = [four(), four(), four(), four()];
        chats.push(prices.to_vec());
        chats.push(vec![prices.join(" ")]);
    }
    // rule off against rule on: a phone rule may mask a number of these lists, the card rule adds nothing
    for lang in ["tr", "en"] {
        for chat in &chats {
            let texts: Vec<&str> = chat.iter().map(String::as_str).collect();
            wa2md_core::engine::cards::off_for_test(true);
            let off = file(lang, &texts);
            wa2md_core::engine::cards::off_for_test(false);
            assert_eq!(file(lang, &texts), off, "{lang}: {chat:?}");
        }
    }
}

/// A piece of a split number is masked in its own message, not wherever the same digits stand
#[test]
fn a_piece_is_masked_where_the_number_stands() {
    let mut texts = vec!["4111 2500 1111", "2900"];
    texts.extend(["ok"; 8]);
    texts.push("2900 TL");
    for lang in ["tr", "en"] {
        let (out, _) = file(lang, &texts);
        assert_eq!(out.last().map(String::as_str), Some("2900 TL"), "{lang}: {out:?}");
        assert_eq!(web(lang, &texts, 0).last().map(String::as_str), Some("2900 TL"), "{lang}");
    }
}

#[test]
fn long_runs_of_blanks_do_not_stop_the_engine() {
    let blanks = " ".repeat(60_000);
    for line in [format!("12.28{blanks}x"), format!("cvv{blanks}x"), format!("son{blanks}x"), format!("1234{blanks}x")] {
        for lang in ["tr", "en"] {
            file(lang, &[NUMBER, &line]);
        }
    }
}

// ---------------------------------------------------------------- security review, round 3

/// Cases on the file path; the web path may clear more beside a label (its leak check), but shows none of `gone`
fn check_file(cases: &[(&[&str], &[&str], &[&str])]) {
    let mut wrong = Vec::new();
    for lang in ["tr", "en"] {
        for (texts, want, gone) in cases {
            let want: Vec<String> = want.iter().map(|x| x.replace("{}", label(lang))).collect();
            let (f, _) = file(lang, texts);
            if f != want {
                wrong.push(format!("{lang} file {texts:?}\n    want {want:?}\n    got  {f:?}"));
            }
            let sent = web(lang, texts, 0).join("\n");
            if gone.iter().any(|x| sent.contains(x)) {
                wrong.push(format!("{lang} web {texts:?} shows one of {gone:?}: {sent:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

/// Chats that are the same with the rule and without it, on both paths
fn check_unchanged(chats: &[Vec<String>]) {
    for lang in ["tr", "en"] {
        for chat in chats {
            let texts: Vec<&str> = chat.iter().map(String::as_str).collect();
            wa2md_core::engine::cards::off_for_test(true);
            let off = (file(lang, &texts), web(lang, &texts, 0));
            wa2md_core::engine::cards::off_for_test(false);
            assert_eq!((file(lang, &texts), web(lang, &texts, 0)), off, "{lang}: {chat:?}");
        }
    }
}

/// K1: a name or a word that only starts like a unit makes no amount
#[test]
fn a_word_that_starts_like_a_unit_is_no_unit() {
    check_file(&[
        (&["4111 1111 1111", "1111 Yaşar Korvan", "12/28", "123"], &["{}", "{} Yaşar Korvan", "{}", "{}"], &["1111", "12/28", "123"]),
        (&["4111 1111", "1111 1111 Gündüz Korvan"], &["{}", "{} Gündüz Korvan"], &["1111"]),
        (&["4111 1111", "1111 1111 Günzet Zetil"], &["{}", "{} Günzet Zetil"], &["1111"]),
        (&["4111 1111", "1111 1111 saat 5te"], &["{}", "{} saat 5te"], &["1111"]),
        (&["3782 822463", "10005 Yaşar Korvan"], &["{}", "{} Yaşar Korvan"], &["10005", "3782"]),
        (&[NUMBER, "12/28 123 Yaşar Korvan"], &["{}", "{} {} Yaşar Korvan"], &["12/28", "123"]),
        (&[NUMBER, "123 kişisel kartım"], &["{}", "{} kişisel kartım"], &["123"]),
        (&[NUMBER, "123 günaydın"], &["{}", "{} günaydın"], &["123"]),
        (&[NUMBER, "123 tanecik"], &["{}", "{} tanecik"], &["123"]),
        (&[NUMBER, "123 Günsazak"], &["{}", "{} Günsazak"], &["123"]),
        (&[NUMBER, "123 Yaşa"], &["{}", "{} Yaşa"], &["123"]),
        (&[NUMBER, "123 saat 5te"], &["{}", "{} saat 5te"], &["123"]),
        (&[NUMBER, "123 try it"], &["{}", "{} try it"], &["123"]),
    ]);
}

/// K1, the other side: the units themselves and their Turkish endings still make an amount near a card number
#[test]
fn units_with_an_ending_stay_amounts() {
    for lang in ["tr", "en"] {
        for line in ["250 liraya aldım", "250 lirası kaldı", "250 TL'ye", "250 liralık", "250 dolara", "250 dolardan", "150 kişilik", "150 kişi",
                     "120 günlük", "120 gün", "250 gramı", "250 adet", "250 tanesi", "150 saat", "300 euros", "500 TRY", "250 liradır", "250$",
                     "100 yaşında", "150 000 TL", "150 000,00 TL", "1 250 000 lira"] {
            let (alone, _) = file(lang, &[line]);
            assert_eq!(file(lang, &[NUMBER, line]).0[1], alone[0], "{lang}: {line:?}");
        }
    }
}

/// K2: a code before an amount is no part of the amount
#[test]
fn a_code_before_an_amount_is_masked() {
    check_file(&[
        (&[NUMBER, "12/28 123 500 TL"], &["{}", "{} {} 500 TL"], &["12/28", "123"]),
        (&[NUMBER, "123 500 TL çek"], &["{}", "{} 500 TL çek"], &["123"]),
        (&["4111 1111 1111 1111 12/28 123 500 TL çek"], &["{} {} {} 500 TL çek"], &["12/28", "123"]),
        (&[NUMBER, "123 1.500 TL"], &["{}", "{} 1.500 TL"], &["123"]),
        (&[NUMBER, "123 10 000 TL"], &["{}", "{} 10 000 TL"], &["123"]),
        (&[NUMBER, "12/28 123 3 gün geçerli"], &["{}", "{} {} 3 gün geçerli"], &["12/28", "123"]),
        (&[NUMBER, "123 $500"], &["{}", "{} $500"], &["123"]),
        (&[NUMBER, "123 %50 indirim"], &["{}", "{} %50 indirim"], &["123"]),
    ]);
}

/// N1: lines of a name and a number are a list, also where the digits make a right check digit by chance
#[test]
fn lists_of_names_and_numbers_are_no_card() {
    let names = ["Selvi", "Korvan", "Zetil", "Derin", "Naime", "Belma", "Orkan", "Pelin", "elma", "armut"];
    let mut chats: Vec<Vec<String>> = vec![["Selvi 3025", "Korvan 2725", "Zetil 2300", "Derin 2400", "oda 123"].map(String::from).to_vec()];
    let mut n = 11u64;
    let mut next = |below: u64| {
        n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (n >> 33) % below
    };
    for (low, high, rounds) in [(1000, 10_000, 120), (10_000, 100_000, 40), (40_000_000, 60_000_000, 40)] {
        for lines in [4, 10] {
            for _ in 0..rounds {
                let mut chat: Vec<String> = (0..lines).map(|i| format!("{} {}", names[i], low + next(high - low))).collect();
                chat.push("oda 123".into());
                chats.push(vec![chat.join("\n")]);
                chats.push(chat);
            }
        }
    }
    check_unchanged(&chats);
}

/// N1, the other side: a piece behind a word that says the number goes on, or behind most of a number
#[test]
fn a_piece_behind_a_word_is_masked() {
    check(&[
        (&["4111 1111", "devamı 1111 1111"], &["{}", "devamı {}"]),
        (&["kart no 4111 1111", "devamı 1111 1111"], &["kart no {}", "devamı {}"]),
        (&["4111 1111 1111", "son 4 hane 1111"], &["{}", "son 4 hane {}"]),
        (&["4111 1111 1111", "pardon 1111"], &["{}", "pardon {}"]),
        (&["4111", "1111", "pardon 1111", "1111"], &["{}", "{}", "pardon {}", "{}"]),
        (&["bak 4111 1111", "işte 1111 1111"], &["bak {}", "işte {}"]),
    ]);
    check_file(&[
        (&["1. 4111 1111", "2. 1111 1111"], &["1. {}", "2. {}"], &["1111"]),
        (&["4111 1111 1111", "kalanı 1111"], &["{}", "kalanı {}"], &["1111"]),
        (&["4111 1111 1111", "son 4 hane 1111 olacak"], &["{}", "son 4 hane {} olacak"], &["1111"]),
        (&["4111 1111 1111", "son 4 hanesi 1111 tamam mı"], &["{}", "son 4 hanesi {} tamam mı"], &["1111"]),
    ]);
}

/// N2: sizes that rise or fall step by step are a list
#[test]
fn rising_size_lists_are_no_card() {
    let mut chats: Vec<Vec<String>> = vec![["50-52-54-56-58-60-62-64", "oda 123"].map(String::from).to_vec(),
                                           ["50-52-54-56", "58-60-62-64", "oda 123"].map(String::from).to_vec()];
    for sep in [" ", "-"] {
        for first in 30..60 {
            for step in [1, 2] {
                for n in 7..11 {
                    let mut sizes: Vec<String> = (0..n).map(|i| (first + step * i).to_string()).collect();
                    chats.push(vec![sizes.join(sep), "oda 123".into()]);
                    sizes.reverse();
                    chats.push(vec![sizes.join(sep), "oda 123".into()]);
                }
            }
        }
    }
    check_unchanged(&chats);
    check(&[
        (&["41 11 11 11 11 11 11 11"], &["{}"]),
        (&["41 11 11 11", "11 11 11 11"], &["{}", "{}"]),
        (&["41 11 11 11 11 11", "11 11"], &["{}", "{}"]),
        (&["37 82 82 24", "63 10 00 5"], &["{}", "{}"]),
    ]);
}

#[test]
fn an_expiry_with_a_dot_beside_a_code_or_with_an_ending() {
    check_file(&[
        (&["kart 4111 1111 1111 1111 12.28 123"], &["kart {} {} {}"], &["12.28", "123"]),
        (&["kart 4111 1111 1111 1111 12.28"], &["kart {} {}"], &["12.28"]),
        (&[NUMBER, "123 12.28"], &["{}", "{} {}"], &["12.28", "123"]),
        (&[NUMBER, "123, 12.28"], &["{}", "{}, {}"], &["12.28", "123"]),
        (&[NUMBER, "bak 12-28 123"], &["{}", "bak {} {}"], &["12-28", "123"]),
        (&[NUMBER, "al 12.28 cvv 123"], &["{}", "al {} cvv {}"], &["12.28", "123"]),
        (&[NUMBER, "(12.28) 123"], &["{}", "({}) {}"], &["12.28", "123"]),
        (&[NUMBER, "123/12.28"], &["{}", "{}/{}"], &["12.28", "123"]),
        (&[NUMBER, "12/28e kadar"], &["{}", "{}e kadar"], &["12/28"]),
        (&[NUMBER, "12/29a kadar"], &["{}", "{}a kadar"], &["12/29"]),
        // an amount is none, and no code either
        (&[NUMBER, "ekmek 12.28 250 gr"], &["{}", "ekmek 12.28 250 gr"], &["1111"]),
        (&[NUMBER, "tarih 2026.12.28"], &["{}", "tarih 2026.12.28"], &["1111"]),
        (&[NUMBER, "123 12.28 TL"], &["{}", "{} 12.28 TL"], &["123"]),
    ]);
}

#[test]
fn a_card_in_a_link_that_names_it() {
    check_file(&[
        (&["https://pay.example.com/?creditcard=4111111111111111"], &["https://pay.example.com/?creditcard={}"], &["1111"]),
        (&["https://pay.example.com/?number=4111111111111111&cvv=123"], &["https://pay.example.com/?number={}&cvv={}"], &["1111", "123"]),
        (&["https://pay.example.com/?a=1&credit_card_number=4111111111111111"], &["https://pay.example.com/?a=1&credit_card_number={}"], &["1111"]),
    ]);
    // any other link stays
    check_unchanged(&[vec!["https://shop.example.com/?item=4111111111111111".to_string()]]);
}

/// Four times the text costs about four times, not sixteen times
#[test]
fn many_expiry_dates_cost_no_more_than_their_length() {
    let cost = |times: usize| {
        let line = "12/28 ".repeat(times);
        (0..3).map(|_| {
            let t = std::time::Instant::now();
            file("tr", &[NUMBER, &line]);
            t.elapsed().as_secs_f64()
        }).fold(f64::MAX, f64::min)
    };
    let (short, long) = (cost(10_000), cost(40_000));
    assert!(long < 9.0 * short, "10 000 dates: {short:.2} s, 40 000 dates: {long:.2} s");
}
