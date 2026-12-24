//! Issue #6: the national mobile shapes of every shipped pack are masked whatever packs are selected (`phone_mobile` of
//! a pack). All numbers are invented (the 07700 900xxx range is reserved for fiction).

use serde_json::{json, Value};

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

/// One message with this text in a chat of the selection (labels in English) -> the masked text
fn masked(packs: Value, text: &str) -> String {
    assert!(call(json!({"op": "config", "lang": "en", "packs": packs, "pinned": null, "missing": []}))["error"].is_null());
    let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": [{"s": "Orhan Plimm", "l": [text]}],
                        "chat_no": 1, "group": true, "no_media": true}));
    assert!(r["error"].is_null(), "{r}");
    r["msgs"][0]["parts"][0][1].as_str().expect("text part").to_string()
}

fn selections() -> [Value; 4] {
    [json!(["tr"]), json!(["en"]), json!(["tr", "en"]), json!("auto")]
}

#[test]
fn the_issue_lines_with_the_turkish_pack() {
    assert_eq!(masked(json!(["tr"]), "Call me on 07700 900123 tomorrow"), "Call me on [phone] tomorrow");
    assert_eq!(masked(json!(["tr"]), "or 0500 000 12 34"), "or [phone]");
}

/// Every grouping the English pack reads as a UK mobile, and what a Turkish chat writes after a number: the question
/// particle 'mi' (also the English unit 'miles') and a time or a count.
#[test]
fn a_uk_mobile_is_masked_with_every_selection() {
    let cases = [
        ("07700900123", "[phone]"),
        ("07700 900 123", "[phone]"),
        ("07700-900-123", "[phone]"),
        ("0770 090 0123", "[phone]"),
        ("077 0090 0123", "[phone]"),
        ("(07700) 900123", "[phone]"),
        ("Yeni numara 07700\u{a0}900123 oldu", "Yeni numara [phone] oldu"),
        // lower case: with the English pack a capitalised word before a phone is a contact name
        ("numaram 07700 900123 mi?", "numaram [phone] mi?"),
        ("07700 900123 15:00 olur", "[phone] 15:00 olur"),
        ("07700 900123 2 kişi", "[phone] 2 kişi"),
        ("Tel: 07700 900123.", "Tel: [phone]."),
    ];
    for packs in selections() {
        for (text, want) in cases {
            assert_eq!(masked(packs.clone(), text), want, "packs {packs}");
        }
    }
}

/// Not the mobile shape: stays text in a Turkish chat.
#[test]
fn other_numbers_stay_text_with_the_turkish_pack() {
    for text in [
        "Tutar 7.700.900.123 TL",
        "Sipariş no SP-07700900123",
        "Takip #07700900123",
        "Kod A07700900123",
        "Fiyat 1,07700900123",
        "Oran 3.07700900123",
        "07700 900123,50 TL",
        "Tarih 07.12.2026 saat 11:30",
        "07-12-2026 1400 teslim",
        "No 0770090012",
        "No 077009001234",
        "07 700 90 01 23",
        "07700 90012 adet",
        "Parti 07700 9001234",
    ] {
        assert_eq!(masked(json!(["tr"]), text), text);
    }
}

// ---- the UK shape only adds masks

use std::sync::OnceLock;
use wa2md_core::plain::{subs, LabelShapes};

static ALL: [&[&str]; 3] = [&["tr"], &["en"], &["tr", "en"]];

/// The engine without any `phone_rest` shape, with the UK shape only (as it was before issue #59), or as it is
#[derive(Clone, Copy)]
enum Rest {
    Off,
    UkOnly,
    On,
}

fn set_rest(rest: Rest) {
    wa2md_core::engine::patterns::phone_rest_off_for_test(matches!(rest, Rest::Off));
    wa2md_core::engine::patterns::phone_rest_only_for_test(if matches!(rest, Rest::UkOnly) { Some("en") } else { None });
}

/// Every text masked on its own thread: the engine and its test hooks live per thread, so `rest` cannot reach the other
/// side and no pattern built for one side is used by the other. `alone`: each text in a chat of its own.
fn mask_all(packs: &[&str], texts: &[String], rest: Rest, alone: bool) -> Vec<String> {
    let (packs, texts) = (json!(packs), texts.to_vec());
    std::thread::spawn(move || {
        set_rest(rest);
        let conf = call(json!({"op": "config", "lang": "en", "packs": packs, "pinned": null, "missing": []}));
        assert!(conf["error"].is_null(), "{conf}");
        let mut out = Vec::new();
        for part in texts.chunks(if alone { 1 } else { 100 }) {
            let msgs: Vec<Value> = part.iter().map(|t| json!({"s": "Orhan Plimm", "l": [t]})).collect();
            let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "group": true,
                                "no_media": true}));
            assert!(r["error"].is_null(), "{r}");
            for (i, t) in part.iter().enumerate() {
                out.push(r["msgs"][i]["parts"][0][1].as_str().unwrap_or_else(|| panic!("no text for {t:?}")).to_string());
            }
        }
        out
    }).join().expect("masking thread")
}

/// For every character of `text`: is it gone in `out`?
fn gone(text: &str, out: &str) -> Vec<bool> {
    let chars = |s: &str| s.chars().collect::<Vec<char>>();
    static SHAPES: OnceLock<(Vec<Vec<char>>, Vec<Vec<char>>)> = OnceLock::new();
    let (words, marks) = SHAPES.get_or_init(|| {
        let marks = ["[phone]", "[company]", "[path]", "[email]", "[user]", "[password]", "[code]", "[iban]", "[national-id]", "[plate]", "[number]"];
        (vec![chars("Person"), chars("Chat")], marks.iter().map(|m| chars(m)).collect())
    });
    let c = chars(text);
    let mut r = vec![false; c.len()];
    for x in subs(&c, &chars(out), &LabelShapes { words: words.clone(), marks: marks.clone() }) {
        r[x.st..x.en].fill(true);
    }
    r
}

/// Every letter and digit that the engine masks without the shapes of `phone_rest`, or with the UK shape only, is masked
/// with all of them too -> how many lines were compared and how many changed.
fn only_adds(texts: &[String], alone: bool) -> (usize, usize) {
    let (lines, changed) = adds_to(Rest::Off, texts, alone);
    let (more, tr) = adds_to(Rest::UkOnly, texts, alone);
    println!("the Turkish shape against the UK shape alone: {more} compared, {tr} changed");
    (lines, changed)
}

fn adds_to(before: Rest, texts: &[String], alone: bool) -> (usize, usize) {
    let (mut lines, mut changed, mut bad) = (0, 0, Vec::new());
    let runs: Vec<_> = ALL.iter().map(|x| {
        let packs: &'static [&'static str] = x;
        let (a, b) = (texts.to_vec(), texts.to_vec());
        (packs, std::thread::spawn(move || mask_all(packs, &a, before, alone)), std::thread::spawn(move || mask_all(packs, &b, Rest::On, alone)))
    }).collect();
    for (packs, off, on) in runs {
        let (off, on) = (off.join().expect("off"), on.join().expect("on"));
        for ((t, x), y) in texts.iter().zip(&off).zip(&on) {
            lines += 1;
            changed += (x != y) as usize;
            let shown = t.chars().zip(gone(t, x)).zip(gone(t, y)).any(|((c, was), now)| c.is_alphanumeric() && was && !now);
            if shown {
                bad.push(format!("{packs:?} {t:?}: {x:?} -> {y:?}"));
            }
        }
    }
    assert!(bad.is_empty(), "{} of {lines} lines show more with the shapes, e.g.\n{}", bad.len(),
            bad.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
    (lines, changed)
}

fn strings(x: &[&str]) -> Vec<String> {
    x.iter().map(|t| t.to_string()).collect()
}

#[test]
fn the_check_sees_a_shown_tail() {
    let t = "Oda 071 0049 1512 3456789";
    let (was, now) = (gone(t, "Oda 071 [phone]"), gone(t, "Oda [phone] 3456789"));
    assert!(was[18..].iter().all(|x| *x) && !was[4] && now[4] && !now[24], "{was:?} {now:?}");
}

/// A short number that starts with 07 (a room, a time) before the next phone: the phone stays masked to its end.
#[test]
fn the_next_phone_keeps_its_tail() {
    let texts = strings(&["Oda 071 0049 1512 3456789", "saat 0730 0090532 1112233 ara", "0712 0532111 2233",
                          "07700 900123 456789", "0770 090 0123@example.com yaz"]);
    only_adds(&texts, true);
    assert_eq!(mask_all(&["tr"], &texts[..3], Rest::On, true), ["Oda 071 [phone]", "saat 0730 [phone] ara", "0712 [phone]"]);
}

/// A name next to a phone is found from the end of the phone: a wrong end would lose the name.
#[test]
fn a_name_after_the_next_phone_stays_masked() {
    only_adds(&strings(&["071 0049 1512 3456789 Zorvan", "0712 0532111 2233 Zorvan aradı", "Zorvan 0712 0532111 2233",
                         "0730 0090532 1112233 Zorvan Quell"]), true);
}

#[test]
fn guard_and_measurement_lines_only_gain_masks() {
    let mut texts = strings(&[
        "Tutar 7.700.900.123 TL", "Navlun 07.500 TL + KDV", "Tutar 77009001234 TL", "Toplam 7700900123 TL",
        "Sipariş no 17700900123", "Sipariş no SP-07700900123", "Takip #07700900123", "Kod A07700900123",
        "Kod 07700900123A", "Ref X/07700900123", "Fiyat 1,07700900123", "Oran 3.07700900123", "Fiyat $07700900123",
        "Tarih 07.12.2026 saat 11:30", "Tarih 07/12/2026", "07-12-2026 1400 teslim", "07 12 2026 yükleme",
        "Plaka 07 ABC 123", "Plaka 07ABC1234", "34 AB 0770 geldi", "0770 adet koli", "07700 90012 adet",
        "No 0770090012", "No 077009001234", "Barkod 07700 9001234", "Parti 077 00 900 12", "07 700 90 01 23",
        "07, 700, 900, 123", "Parça 0770/090/0123", "Sıra 0770.090.0123", "07700 900123,50 TL", "07700 900123.5",
        "Saatler 07.00, 08.30, 09.00", "250 300 1500 kg", "1,500,000 TL", "Evrak 2026-0770090", "Kantar 07700 kg 900123",
        "or 0500 000 12 34", "0532 111 22 33", "(0532) 111 22 33", "05321112233", "0212 111 22 33", "+44 7700 900123",
        "0044 7700 900123", "+90 500 000 00 00", "0850 000 00 00", "TCKN 17700900124", "0500 000 00 00 2 araç",
        "020 7946 0123", "0161 496 0123", "0500 000 00 00 / 07700 900123", "şifre: 07700 900123", "şifre: (07700)900123",
        "parola (0771)0532111 2233", "kod 07700 900123", "kod 0712 0532111 2233", "pin 0770 090 0123",
        "code 07700 900 123", "07700 900 123 07 ABC 123", "0730 34 ABC 123", "07700 900123 www.zorvannakliyat.com",
        "07700 900123zorvan", "Call me on 07700 900123 tomorrow", "0730 123 4567", "07100 250 300 TL",
    ]);
    let files = [include_str!("../../tests/fixtures/hitap/olcum-siradan.txt"), include_str!("../../tests/fixtures/hitap/olcum-siradan-2.txt"),
                 include_str!("../../tests/fixtures/hitap/olcum-adlar.txt")];
    let from_files = files.iter().flat_map(|f| f.lines()).map(|l| l.trim()).filter(|l| !l.is_empty() && !l.starts_with('#'));
    let own = texts.len();
    texts.extend(from_files.map(|l| l.to_string()));
    assert!(texts.len() >= own + 100, "the files were read: {}", texts.len() - own);
    let (lines, changed) = only_adds(&texts, true);
    println!("guard and measurement lines: {lines} compared, {changed} changed by the UK shape");
    assert!(changed > 0);
}

/// Every phone shape the packs know
const PHONES: [&str; 49] = [
        // Turkish: trunk 0, 90, +90, 0090, land line, 0850, a missing digit, area code in brackets
        "0532 111 22 33", "0532 1112233", "05321112233", "0532111 2233", "(0532) 111 22 33", "0532-111-22-33", "0532.111.22.33",
        "0532 111 2 233", "0532 111 22 3", "90 532 111 22 33", "+90 532 111 22 33", "+905321112233", "0090 532 111 22 33",
        "0090532 1112233", "00905321112233", "0212 345 67 89", "02123456789", "0850 345 67 89", "(322) 456 78 91",
        "532 111 22 33",
        // UK national and US
        "07911 234568", "07911 234 568", "0791 123 4568", "079 1123 4568", "07911234568", "(07911) 234568", "020 7946 0123",
        "(020) 7946 0123", "0161 496 0123", "0161 4960123", "01632 960123", "01632 96012", "0800 123456", "(202) 555-0147",
        "1 (202) 555-0147", "202-555-0147", "1-202-555-0147", "202.555.0147",
        // international
        "+44 7911 234568", "+447911234568", "0044 7911 234568", "0049 1512 3456789", "00491512 3456789", "0049 1512 345 67 89",
        "+49 1512 3456789", "+1 202 555 0147", "001 202 555 0147", "0033 6 12 34 56 78", "+33 6 12 34 56 78",
];

/// Every phone shape after a short number that starts with 07 and before further digit groups.
#[test]
fn generated_lines_only_gain_masks() {
    let heads = ["", "071", "0730", "07700", "(0771)", "07700 900", "0771 234"];
    let tails = ["", "12", "456", "456789", "98 76 54", "3456789 12", "5 kişi", "07"];
    let mut texts = Vec::new();
    for sep in [" ", "-", ".", ""] {
        for p in PHONES {
            for h in heads {
                for t in tails {
                    let hs = if h.is_empty() { "" } else { sep };
                    let ts = if t.is_empty() { "" } else { sep };
                    if sep != " " && h.is_empty() && t.is_empty() {
                        continue;   // the bare phone once
                    }
                    texts.push(format!("{h}{hs}{p}{ts}{t}"));
                }
            }
        }
    }
    assert!(texts.len() > 10_000, "{}", texts.len());
    let (lines, changed) = only_adds(&texts, false);
    println!("generated lines: {lines} compared, {changed} changed by the UK shape");
    assert!(changed > 100);
}

// ---- the word next to a number

/// One chat: a second participant and the messages of the first one.
type Chat = (String, Vec<String>);

/// The masked messages of every chat, on a thread of its own (see `mask_all`).
fn mask_chats(packs: &[&str], chats: &[Chat], rest: Rest) -> Vec<Vec<String>> {
    let (packs, chats) = (json!(packs), chats.to_vec());
    std::thread::spawn(move || {
        set_rest(rest);
        let conf = call(json!({"op": "config", "lang": "en", "packs": packs, "pinned": null, "missing": []}));
        assert!(conf["error"].is_null(), "{conf}");
        chats.iter().map(|(who, texts)| {
            let mut msgs: Vec<Value> = texts.iter().map(|t| json!({"s": "Orhan Plimm", "l": [t]})).collect();
            msgs.push(json!({"s": who, "l": ["tamam"]}));
            let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "group": true,
                                "no_media": true}));
            assert!(r["error"].is_null(), "{r}");
            (0..texts.len()).map(|i| r["msgs"][i]["parts"][0][1].as_str().expect("text part").to_string()).collect()
        }).collect()
    }).join().expect("masking thread")
}

/// `Kod 0532 ...`: a word that says what the number is becomes a person like any other word in that place. Leaving it
/// readable showed names (review 2 of issue #6): a surname, a part of a participant's name, the name after a title. Whoever
/// frees such words has to keep these lines as they are.
#[test]
fn a_word_for_the_number_beside_a_phone_shows_no_name() {
    for n in ["0532 111 22 33", "07700900123"] {
        for (pack, who, text, want) in [
            ("tr", "Zorvan", format!("{n} Sipariş Zorvan Quell"), "[phone] Person 3 Person 2"),
            ("tr", "Naz Plomm", "Yetkili: Kod".to_string(), "Yetkili: Person 3"),
            ("tr", "Zorvan Kod", format!("Kod {n}"), "Person 3 [phone]"),
            ("tr", "Naz Plomm", format!("Mr Kod {n}"), "Person 3 [phone]"),
            ("en", "Naz Plomm", format!("John Ref {n}"), "Person 3 [phone]"),
        ] {
            let got = mask_chats(&[pack], &[(who.to_string(), vec![text.clone()])], Rest::On);
            assert_eq!(got, [[want]], "{pack} {who:?} {text:?}");
        }
    }
}

/// The name beside such a word is masked, on either side of it.
#[test]
fn a_name_beside_a_word_for_the_number_stays_masked() {
    for (packs, w) in [(["tr"], "Sipariş"), (["tr"], "Kod"), (["en"], "Order"), (["en"], "Ref")] {
        for n in ["0532 111 22 33", "07700900123"] {
            for t in [format!("Zorvan {w} {n}"), format!("{w} Zorvan {n}"), format!("{n} {w} Zorvan"), format!("{n} Zorvan {w}")] {
                let got = masked(json!(packs), &t);
                assert!(!got.contains("Zorvan") && got.contains("Person 2") && got.contains("[phone]"), "{packs:?} {t:?}: {got:?}");
            }
        }
    }
}

/// The same places with a participant, a title or a given name beside the word, and the later messages of the chat: the
/// UK shape only adds masks, and a chat without such a number is not changed at all.
#[test]
fn chats_with_a_word_beside_the_number_only_gain_masks() {
    let forms = ["{w} {n}", "{n} {w}", "{w}: {n}", "{n} {w} Zorvan Quell", "{n} Zorvan {w}", "Zorvan {w} {n}", "{w} Zorvan {n}",
                 "Zorvan Quell {w} {n}", "{w} Quell {n}", "Mr {w} {n}", "Dr. {w} {n}", "{w} Bey {n}", "Sayın {w} {n}",
                 "John {w} {n}", "Naime {w} {n}", "Naime Quell {w} {n}", "Yetkili: {w} {n}", "Contact: {w} {n}"];
    let later = ["{w} geldi mi", "Zorvan {w} aradı", "Zorvan Quell yazdı", "Yetkili: {w}", "Mr {w} arrived", "John {w} called"];
    let (uk, tr) = ("07700900123", "0532 111 22 33");
    let mut chats: Vec<Chat> = Vec::new();
    for w in ["Sipariş", "Kod", "Order", "Ref"] {
        for who in ["Zorvan", "Zorvan {w}", "{w} Quell", "Naime Quell"] {
            for f in forms {
                for n in [uk, tr] {
                    let texts = [f].iter().chain(&later).map(|x| x.replace("{w}", w).replace("{n}", n)).collect();
                    chats.push((who.replace("{w}", w), texts));
                }
            }
        }
    }
    let (mut changed, mut bad) = (0, Vec::new());
    for packs in ALL {
        let (off, on) = (mask_chats(packs, &chats, Rest::Off), mask_chats(packs, &chats, Rest::On));
        for (((who, texts), x), y) in chats.iter().zip(&off).zip(&on) {
            changed += (x != y) as usize;
            if texts[0].contains(tr) {
                assert_eq!(x, y, "{packs:?} {who:?}: no UK number in the chat");
            }
            for ((t, x), y) in texts.iter().zip(x).zip(y) {
                if t.chars().zip(gone(t, x)).zip(gone(t, y)).any(|((c, was), now)| c.is_alphanumeric() && was && !now) {
                    bad.push(format!("{packs:?} {who:?} {t:?}: {x:?} -> {y:?}"));
                }
            }
        }
    }
    println!("chats with a word beside the number: {} compared, {changed} changed by the UK shape", chats.len() * ALL.len());
    assert!(changed > 0);
    assert!(bad.is_empty(), "{} lines show more with the UK shape, e.g.\n{}", bad.len(),
            bad.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
}

// ---- issue #59: a Turkish mobile with something behind it

const TR_MOBILES: [&str; 5] = ["0532 111 22 33", "05321112233", "(0532) 111 22 33", "0532-111-22-33", "0532 077 0090"];

/// The Turkish mobile before, behind and between every other phone shape, an id, an IBAN, a time, a date and amounts
#[test]
fn generated_lines_with_a_turkish_mobile_only_gain_masks() {
    let more = ["12345678901", "TR12 0001 2345 6789 0123 4567 89", "GB12 ABCD 1234 5678 9012 34", "15:00", "9.30", "24.12.2026",
                "24/12/2026", "2026-12-24", "150\n180\n210", "1.500 TL", "1500 TL", "250 koli", "5 kişi", "34 ABC 123", "456789",
                "0123", "0770 090 0123 mi", "0090 0123", "123 45 67", "zorvan@example.com", "Zorvan Quell", "Kod"];
    let mut texts = Vec::new();
    for m in TR_MOBILES {
        for o in PHONES.iter().chain(&more) {
            for sep in [" ", "-", "\n", ""] {
                texts.push(format!("{m}{sep}{o}"));
                texts.push(format!("{o}{sep}{m}"));
                texts.push(format!("{o}{sep}{m} 15:00"));
                texts.push(format!("{m}{sep}{o} 15:00"));
                texts.push(format!("{m} 15:00 {o}"));
                texts.push(format!("{m}{sep}{o}{sep}{m}"));
                texts.push(format!("{o}{sep}{m} 5 kişi"));
            }
        }
    }
    texts.sort();
    texts.dedup();
    let (lines, changed) = adds_to(Rest::UkOnly, &texts, false);
    println!("lines with a Turkish mobile: {lines} compared, {changed} changed by the Turkish shape");
    assert!(lines > 20_000 && changed > 100, "{lines} {changed}");
}

/// One message as a round of the web page -> its text; None when the round is refused
fn web(packs: &[&str], texts: &[String], rest: Rest) -> Vec<Option<String>> {
    let (packs, texts) = (json!(packs), texts.to_vec());
    std::thread::spawn(move || {
        set_rest(rest);
        texts.iter().map(|t| {
            let row = json!({"id": "3EB0000000000001", "system": null, "out": false, "stamp": "[10:01, 20.12.2026] Orhan Plimm: ",
                             "meta": "10:01", "author": "Orhan Plimm", "text": t, "quote": null, "deleted": false,
                             "forwarded": false, "media": [], "divider": null});
            let r = call(json!({"op": "tab_round", "rows": [row], "chat": "Deneme Grubu", "today": "2026-12-21", "lang": "en",
                                "packs": packs, "opts": {}, "select": {}}));
            assert!(r["error"].is_null(), "{t:?}: {r}");
            let parts = r["chat"]["msgs"][0]["parts"].as_array()?;
            Some(parts.iter().filter_map(|p| p[1].as_str()).collect::<Vec<_>>().join("\n"))
        }).collect()
    }).join().expect("web thread")
}

/// The web round clears a run of digits as a whole, and a label inside the run cuts it: what stood around the number and
/// was cleared with it before issue #59 stays cleared. Only the time or the count behind the number is readable now, which
/// is what the issue asks for, and the minutes of a time in front of it.
#[test]
fn a_web_round_keeps_the_digits_around_a_turkish_mobile_masked() {
    let heads = ["", "5 ", "12 ", "123 ", "1234 ", "123456 ", "12-", "12 - ", "(12) ", "123 45 ", "1234567 ", "12345678 ", "oda 5 ",
                 "oda 123456 ", "2026 ", "24.12.2026 ", "15:00 ", "Zorvan ", "John Quell ", "+44 7911 234568 ", "07911 234568 ",
                 "123456\n", "12\n", "12 -\n", "123456\n\n", "150\n180\n", "tutar 1234\n", "12 \u{200b}\n", "geldi\n"];
    // (behind the number, how many characters of it may be readable now)
    let tails = [("", 0), (" 15:00", 6), (" 9.30", 5), (" 15:00 456789", 6), (" 15.00 456789", 0), (" 5 kişi", 2), (" 250 koli", 4),
                 (" 1234", 0), (" 1234 koli", 0), (" 456 789", 0), (" 123456", 0), (" 12", 0), (" 24.12.2026", 0),
                 (" 0123 mi", 0), (" 12345678901", 0), (" 34 ABC 123", 0), (" 07911 234568", 0), ("\n123456", 0), (" 5 kişi 123456", 2),
                 (" 15.00\n12", 0), (" 15:00\n123456", 6), (" 5 kişi\n123456", 2)];
    let (mut texts, mut free) = (Vec::new(), Vec::new());
    for h in heads {
        for m in TR_MOBILES {
            for (t, n) in tails {
                let from = h.chars().count() + m.chars().count();
                texts.push(format!("{h}{m}{t}"));
                free.push((if h == "15:00 " { 0..h.len() } else { 0..0 }, from..from + n));
            }
        }
    }
    let (mut lines, mut changed, mut bad) = (0, 0, Vec::new());
    for packs in ALL {
        let (was, now) = (web(packs, &texts, Rest::UkOnly), web(packs, &texts, Rest::On));
        for (((t, f), x), y) in texts.iter().zip(&free).zip(&was).zip(&now) {
            lines += 1;
            changed += (x != y) as usize;
            let Some(y) = y else { continue };
            let hidden = x.as_ref().map_or(vec![true; t.chars().count()], |x| gone(t, x));
            let shown = t.chars().zip(hidden).zip(gone(t, y)).enumerate()
                .any(|(i, ((c, was), now))| c.is_alphanumeric() && was && !now && !f.0.contains(&i) && !f.1.contains(&i));
            if shown {
                bad.push(format!("{packs:?} {t:?}: {x:?} -> {y:?}"));
            }
        }
    }
    println!("web rounds with a Turkish mobile: {lines} compared, {changed} changed by the Turkish shape, {} show more", bad.len());
    assert!(changed > 0);
    assert!(bad.is_empty(), "{} of {lines}:\n{}", bad.len(), bad.iter().take(60).cloned().collect::<Vec<_>>().join("\n"));
}
