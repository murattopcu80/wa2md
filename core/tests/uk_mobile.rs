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

/// Every text masked on its own thread: the engine and its test hooks live per thread, so `off` cannot reach the other
/// side and no pattern built for one side is used by the other. `alone`: each text in a chat of its own.
fn mask_all(packs: &[&str], texts: &[String], off: bool, alone: bool) -> Vec<String> {
    let (packs, texts) = (json!(packs), texts.to_vec());
    std::thread::spawn(move || {
        wa2md_core::engine::patterns::phone_rest_off_for_test(off);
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
        let marks = ["[phone]", "[company]", "[path]", "[email]", "[user]", "[password]", "[code]", "[iban]", "[national-id]", "[plate]"];
        (vec![chars("Person"), chars("Chat")], marks.iter().map(|m| chars(m)).collect())
    });
    let c = chars(text);
    let mut r = vec![false; c.len()];
    for x in subs(&c, &chars(out), &LabelShapes { words: words.clone(), marks: marks.clone() }) {
        r[x.st..x.en].fill(true);
    }
    r
}

/// Every letter and digit that the engine masks without the UK shape is masked with it too -> how many lines were
/// compared and how many the shape changed.
fn only_adds(texts: &[String], alone: bool) -> (usize, usize) {
    let (mut lines, mut changed, mut bad) = (0, 0, Vec::new());
    let runs: Vec<_> = ALL.iter().map(|x| {
        let packs: &'static [&'static str] = x;
        let (a, b) = (texts.to_vec(), texts.to_vec());
        (packs, std::thread::spawn(move || mask_all(packs, &a, true, alone)), std::thread::spawn(move || mask_all(packs, &b, false, alone)))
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
    assert!(bad.is_empty(), "{} of {lines} lines show more with the UK shape, e.g.\n{}", bad.len(),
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
    assert_eq!(mask_all(&["tr"], &texts[..3], false, true), ["Oda 071 [phone]", "saat 0730 [phone] ara", "0712 [phone]"]);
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

/// Every phone shape the packs know, after a short number that starts with 07 and before further digit groups.
#[test]
fn generated_lines_only_gain_masks() {
    let phones = [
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
    let heads = ["", "071", "0730", "07700", "(0771)", "07700 900", "0771 234"];
    let tails = ["", "12", "456", "456789", "98 76 54", "3456789 12", "5 kişi", "07"];
    let mut texts = Vec::new();
    for sep in [" ", "-", ".", ""] {
        for p in phones {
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

/// `Sipariş 0770...`: the word says what the number is. It is no contact name, here and in the rest of the chat.
fn word_stays(packs: &[&str], words: &[&str]) {
    let mut bad = Vec::new();
    for w in words {
        for n in ["07700900123", "0532 111 22 33"] {
            let texts = [format!("{w} {n}"), format!("{n} {w}"), format!("{w}: {n}"), format!("{w} 12 geldi mi")];
            let msgs: Vec<Value> = texts.iter().map(|t| json!({"s": "Orhan Plimm", "l": [t]})).collect();
            assert!(call(json!({"op": "config", "lang": "en", "packs": packs, "pinned": null, "missing": []}))["error"].is_null());
            let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "group": true, "no_media": true}));
            let got: Vec<&str> = (0..texts.len()).map(|i| r["msgs"][i]["parts"][0][1].as_str().expect("text")).collect();
            let want = [format!("{w} [phone]"), format!("[phone] {w}"), format!("{w}: [phone]"), format!("{w} 12 geldi mi")];
            if got != want {
                bad.push(format!("{packs:?} {got:?}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn a_reference_word_is_no_name_in_turkish() {
    word_stays(&["tr"], &["Sipariş", "Barkod", "Kod", "Takip", "Referans"]);
}

#[test]
fn a_reference_word_is_no_name_in_english() {
    word_stays(&["en"], &["Order", "Code", "Barcode", "Tracking", "Reference", "Ref"]);
}

/// The name in the same place stays masked: only the word itself is left out.
#[test]
fn a_name_beside_a_reference_word_stays_masked() {
    for (packs, w) in [(["tr"], "Sipariş"), (["tr"], "Kod"), (["en"], "Order"), (["en"], "Ref")] {
        for n in ["0532 111 22 33", "07700900123"] {
            for t in [format!("Zorvan {w} {n}"), format!("{w} Zorvan {n}"), format!("{n} {w} Zorvan"), format!("{n} Zorvan {w}")] {
                let got = masked(json!(packs), &t);
                assert!(!got.contains("Zorvan") && got.contains("Person 2") && got.contains("[phone]"), "{packs:?} {t:?}: {got:?}");
            }
        }
    }
}
