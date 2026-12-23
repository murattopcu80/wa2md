//! Issue #32: a street-level address in a text becomes one label. All names, places and numbers are invented.

mod common;

use common::call;
use serde_json::{json, Value};

fn config(packs: &[&str], lang: &str) {
    let r = call(json!({"op": "config", "lang": lang, "packs": packs, "pinned": null, "missing": []}));
    assert!(r["error"].is_null(), "{r}");
}

fn chat(sender: &str, texts: &[&str]) -> Value {
    let msgs: Vec<Value> = texts.iter().map(|t| json!({"s": sender, "p": [["text", t]]})).collect();
    let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "code": null, "extra": null,
                        "group": true, "no_media": true}));
    assert!(r["error"].is_null(), "{r}");
    r
}

/// The masked texts of a chat in which `sender` wrote every text
fn mask(sender: &str, texts: &[&str]) -> Vec<String> {
    chat(sender, texts)["msgs"].as_array().unwrap().iter().map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect()
}

/// (input, expected), each a chat of its own; a failure shows every wrong text
fn check(packs: &[&str], lang: &str, table: &[(&str, &str)]) {
    config(packs, lang);
    let wrong: Vec<String> = table.iter().map(|(src, want)| (src, want, mask("Orhan Plimm", &[src]).remove(0)))
        .filter(|(_, want, got)| got != *want).map(|(src, want, got)| format!("{src:?}: {got:?}, expected {want:?}")).collect();
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), table.len(), wrong.join("\n"));
}

fn turkish(table: &[(&str, &str)]) {
    check(&["tr"], "tr", table);
}

fn stay(packs: &[&str], lang: &str, texts: &[&str]) {
    check(packs, lang, &texts.iter().map(|t| (*t, *t)).collect::<Vec<_>>());
}

const ISSUE: [(&str, &str); 7] = [
    ("Çınar Mah. Gül Sk. No:5 D:3 Örnekşehir/İstanbul", "[adres]"),
    ("papatya mahallesi 1453 sokak no:7/2 kat 3", "[adres]"),
    ("Barış Caddesi 45/B", "[adres]"),
    ("İnci Bulvarı No: 101, 34000 Örnekköy", "[adres]"),
    ("Yıldız Apt. kat 2 daire 5", "[adres]"),
    ("A blok kat:3 daire:14", "[adres]"),
    ("Gonca Sokak'ta oturuyor", "[adres]'te oturuyor"),
];

#[test]
fn the_forms_of_the_issue_are_one_label() {
    turkish(&ISSUE);
    turkish(&[
        ("Merhaba, ben Orhan. Adres: Lale Sokak No 12 Kadıköy. IBAN TR33 0006 1005 1978 6457 8413 26",
         "Merhaba, ben Kişi 1. Adres: [adres]. IBAN [iban]"),
        ("ÇINAR MAH. GÜL SK. NO:5 D:3 ÖRNEKŞEHİR/İSTANBUL", "[adres]"),
        ("çınar mah. gül sk. no:5 d:3 örnekşehir/istanbul", "[adres]"),
        ("PAPATYA MAHALLESİ 1453 SOKAK NO:7/2 KAT 3", "[adres]"),
        ("barış caddesi 45/b", "[adres]"),
        ("BARIŞ CADDESİ 45/B", "[adres]"),
        ("inci bulvarı no: 101, 34000 örnekköy", "[adres]"),
        ("yıldız apt. kat 2 daire 5", "[adres]"),
        ("a blok kat:3 daire:14", "[adres]"),
        ("gonca sokak'ta oturuyor", "[adres]'te oturuyor"),
        ("GONCA SOKAK'TA OTURUYOR", "[adres]'TE OTURUYOR"),
    ]);
}

#[test]
fn more_turkish_forms() {
    turkish(&[
        ("yarın gül sokak no 5'e gel", "yarın [adres]'e gel"),
        ("gonca sokağında oturuyor", "[adres]'te oturuyor"),
        ("Papatya Mahallesi'nden geçtik", "[adres]'ten geçtik"),
        ("Lale Mah.Gül Sok.No:12/A", "[adres]"),
        ("gül sokak 12", "[adres]"),
        ("Gül Sokak 12 Kadıköy", "[adres]"),
        ("Fevzi Çakmak Cad. No 3", "[adres]"),
        ("M. Kemal Cad. No:3 K:2 D:7", "[adres]"),
        ("19 Mayıs Caddesi No 4", "[adres]"),
        ("1453. Sokak No:8", "[adres]"),
        ("1453 sokakta oturuyorum", "[adres]'te oturuyorum"),
        ("Papatya Sitesi B Blok D:5", "[adres]"),
        ("B blok 3. kat 14 nolu daire", "[adres]"),
        ("Örnek Köyü küme evler no 3", "[adres]"),
        ("köy yolu no 12", "[adres]"),
        ("Kadıköy, Gül Sokak No 5", "[adres]"),
        ("Gül Sokak Kapı No: 5 Daire No: 3", "[adres]"),
        ("Uzun Sokak No 12", "[adres]"),
        ("lale mah gül sokak", "[adres]"),
        ("P.K. 123 Örnekşehir", "[adres] Örnekşehir"),
        ("Gül Sk. Kadıköy", "[adres]"),
        ("adresim papatya mah 3. sok no 8 kat 1 kadıköy istanbul", "adresim [adres]"),
        ("Atatürk Caddesi üzerinde bekliyorum", "[adres] üzerinde bekliyorum"),
        ("Şht. Ali Veli Sokağı 7", "[adres]"),
        ("gül apartmanı kat 3", "[adres]"),
        ("lale sok. 5/3 d:4", "[adres]"),
        ("zemin kat no 2 gül apt", "[adres]"),
        ("5. Cadde 12/4 Örnekşehir / İstanbul", "[adres]"),
        ("Atatürk Bulvarı 101 A", "[adres]"),
        ("lale sokakta 14 numaradayız", "[adres]'teyiz"),
        ("Papatya Sok. Gül Apt. No 7 Daire 3 (Kadıköy)", "[adres]"),
        ("Örnek Mahallesi, Lale Caddesi, No: 12, Kat: 4, Daire: 9, 34000 Kadıköy / İstanbul", "[adres]"),
        ("15 Temmuz Bulvarı No 3", "[adres]"),
        ("Lale Sokak No 5 45000 TL kira", "[adres] 45000 TL kira"),
        ("Lale Sokak 3 araç bekliyor", "[adres] 3 araç bekliyor"),
        ("dükkan çınar mahallesinde gül sokakta 14 numarada", "dükkan [adres]'te"),
    ]);
}

#[test]
fn an_address_over_lines_is_one_label() {
    turkish(&[
        ("Adres:\nÇınar Mah. Gül Sk.\nNo:5 D:3\nÖrnekşehir/İstanbul", "Adres:\n[adres]"),
        ("Adres: Lale sokak\nno 12\n34000 Örnekköy", "Adres: [adres]"),
        ("Adres:\nana cadde 14 Kadıköy\nyarın görüşürüz", "Adres:\n[adres]\nyarın görüşürüz"),
        ("Gül Sokak No 5\nAnkara 24 ton yük var", "[adres]\nAnkara 24 ton yük var"),
        ("Gül Sokak No 5\nLale Sokak No 7", "[adres]\n[adres]"),
    ]);
}

#[test]
fn ordinary_turkish_text_stays() {
    stay(&["tr"], "tr", &[
        "bu sokak çok güzel", "hangi cadde", "web sitesi hazır", "2 kat pahalı", "ürün no 12 stokta", "cd kapağı", "yarın 14:30",
        "3 kat 5 daire satılık", "aynı sokakta oturuyoruz", "BU SOKAK ÇOK GÜZEL", "Bu sokak çok güzel", "İstanbul - Ankara 24 ton",
        "Kadıköy yükleme", "Gebze OSB", "Kadıköy / İstanbul", "A blok önünde bekliyorum", "Kadıköy'de oturuyorum",
        "Mimar Sinan Üniversitesi", "her sokak dolu", "kat 3 ışıkları yanıyor", "evin sokağı karanlık", "Ankara yolu 5 km", "2 cd aldım",
    ]);
}

/// The route next to an address keeps its places
#[test]
fn a_route_next_to_an_address_stays() {
    turkish(&[
        ("Gül Sokak No 5 Gebze - Ankara 24 ton", "[adres] Gebze - Ankara 24 ton"),
        ("Gül Sokak No:5 yükleme, İstanbul - Ankara", "[adres] yükleme, İstanbul - Ankara"),
    ]);
}

/// What was masked before stays masked, and a person in the address line is learned as before
#[test]
fn nothing_masked_before_gets_readable() {
    turkish(&[
        ("Gül Sokak No 5 0500 000 00 00", "[adres] [telefon]"),
        ("Gül Sokak No 5, 34 ABC 123 geldi", "[adres], [plaka] geldi"),
        ("Orhan Plimm Gül Sokak No 5", "Kişi 1 [adres]"),
        ("Orhan Plimm Caddesi No 5", "[adres]"),
        ("Zeynep Ankara Caddesi'nde oturuyor", "Kişi 2 [adres]'te oturuyor"),
        ("Tavro Kaplo Taşımacılık A.Ş. Gül Sokak No 5", "[firma] Taşımacılık A.Ş. [adres]"),
    ]);
    config(&["tr"], "tr");
    let texts = ["Mehmet Yılmaz, Gül Sokak No 5", "Mehmet Yılmaz aradı", "Naime Tan geldi"];
    wa2md_core::engine::address::off_for_test(true);
    let before = mask("Orhan Plimm", &texts);
    wa2md_core::engine::address::off_for_test(false);
    let got = mask("Orhan Plimm", &texts);
    assert_eq!(got[0], "Kişi 2, [adres]");
    assert_eq!(got[1..], before[1..]);
}

#[test]
fn english_addresses() {
    check(&["en"], "en", &[
        ("12 Rose Street", "[address]"),
        ("Flat 3, 45 Maple Avenue", "[address]"),
        ("221B Example Road", "[address]"),
        ("P.O. Box 123", "[address]"),
        ("send it to PO Box 123 please", "send it to [address] please"),
        ("I live at 12 rose street now", "I live at [address] now"),
        ("12 ROSE STREET", "[address]"),
        ("Address: Rose Street", "Address: [address]"),
        ("Unit 4B, 12 Rose St., London SW1A 1AA", "[address]"),
        ("221 5th Avenue Apt 4", "[address]"),
        ("meet at 9 Hill Road at 5pm", "meet at [address] at 5pm"),
        ("12 St. James Street", "[address]"),
        ("12 Rose Drive, Springfield, IL 62704", "[address]"),
    ]);
    stay(&["en"], "en", &["on the street", "the road to success", "5 stars", "Wall Street is up", "20 minute drive", "2 cars on the road",
                          "3 way call", "no 5 is mine", "5 min walk"]);
}

#[test]
fn both_packs_together() {
    let both: Vec<(&str, &str)> = ISSUE.iter().copied().chain([("12 Rose Street", "[adres]"), ("P.O. Box 123", "[adres]")]).collect();
    check(&["tr", "en"], "tr", &both);
    stay(&["tr", "en"], "tr", &["bu sokak çok güzel", "on the street", "Wall Street is up", "3 kat 5 daire satılık", "5 stars"]);
}

/// Issue #37: characters that show nothing do not hide an address
#[test]
fn hidden_characters_do_not_hide_an_address() {
    turkish(&[
        ("Gül Sok\u{200b}ak No 5 geldi", "[adres] geldi"),
        ("Gonca So\u{ad}kak'ta oturuyor", "[adres]'te oturuyor"),
        ("Gu\u{308}l Sokak No 5 geldi", "[adres] geldi"),
        ("Ｇül Ｓokak Ｎo ５ geldi", "[adres] geldi"),
    ]);
}

#[test]
fn addresses_are_counted_once() {
    config(&["tr"], "tr");
    let r = chat("Orhan Plimm", &["Gül Sokak No 5", "Orhan Plimm Caddesi No 5", "Gül So\u{200b}kak No 5"]);
    assert_eq!(r["stats"], json!({"address": 3}), "{r}");
}

/// Written before the rule was tuned; the number is a count, not a target
#[test]
fn measured_ordinary_lines() {
    let lines: Vec<&str> = include_str!("data/address-ordinary.txt").lines().filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    assert_eq!(lines.len(), 60);
    config(&["tr"], "tr");
    let wrong: Vec<&str> = lines.into_iter().filter(|l| mask("Orhan Plimm", &[l])[0].contains("[adres]")).collect();
    println!("issue 32 measurement: {} of 60 ordinary lines falsely labelled: {wrong:?}", wrong.len());
    assert!(wrong.is_empty(), "falsely labelled: {wrong:?}");      // the first run of the rule counted 0 too
}

/// The time grows with the length, not with its square
#[test]
fn a_long_line_takes_linear_time() {
    config(&["tr"], "tr");
    for part in ["gül ", "sokak ", "no 5 ", "Gül Sokak ", "gül sokak no 5 ", "5 ", "a.", "kat ", "Adres: ", "Kadıköy/", "Gül "] {
        let time = |n: usize| {
            let t = part.repeat(n);
            let t0 = std::time::Instant::now();
            wa2md_core::engine::address::find_for_test(&t);
            t0.elapsed().as_secs_f64()
        };
        time(2000);
        let (a, b) = (time(10_000), time(80_000));
        println!("address, {part:?}: {a:.4} s, eight times the length {b:.4} s");
        assert!(b < 0.05 || b < a * 24.0, "{part:?}: {a} s, eight times the length {b} s");
    }
}
