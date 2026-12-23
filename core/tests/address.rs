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

// ---------------------------------------------------------------- review round 1

/// Every order and spelling of a street, a house number, a floor, a flat and a district is ONE address with nothing left over
#[test]
fn every_order_and_spelling_is_one_address() {
    config(&["tr"], "tr");
    let streets = ["Gül Sokak", "gül sokak", "GÜL SOKAK", "Gul Sokak", "gul sokak", "Barış Caddesi", "BARIŞ CADDESİ", "baris caddesi", "Barış Cad.",
                   "Barış Bul.", "Çınar Mah. Gül Sk.", "çınar mah gül sk", "1453. Sokak"];
    let numbers = ["No 5", "No:5", "no: 5", "NO 5", "No.5", "no 5/2", "No:5/A", "5", "5/2", "45/B"];
    let floors = ["kat 2", "Kat:2", "KAT 2", "Kat: 2", "2. kat", "2.kat", "K:2", "K 2", "k 2", "K.2"];
    let flats = ["daire 3", "Daire:3", "DAİRE 3", "daire no 3", "3 nolu daire", "D:3", "D 3", "d 3", "D.3", "d:3"];
    let places = ["Kadıköy", "KADIKÖY", "kadıköy", "Kadikoy"];
    let orders = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
    let (mut seed, mut wrong, mut n) = (7u64, Vec::new(), 0);
    let mut next = |k: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % k
    };
    for _ in 0..40_000 {
        let sep = [" ", ", ", " / ", "\n"][next(4)];
        let number = numbers[next(numbers.len())];
        let bare = number.as_bytes()[0].is_ascii_digit();
        // a bare number stands right after its street
        let mut parts = if bare { vec![format!("{} {number}", streets[next(streets.len())])] } else { vec![] };
        let set = [number, floors[next(floors.len())], flats[next(flats.len())]];
        let rest: Vec<String> = orders[next(6)].iter().filter(|x| !(bare && **x == 0)).map(|x| set[*x].to_string()).collect();
        let rest = rest[..rest.len() - next(rest.len())].to_vec();
        if bare {
            parts.extend(rest);
        } else {
            let street = streets[next(streets.len())].to_string();
            if next(3) == 0 {
                parts.extend(rest);
                parts.push(street);
            } else {
                parts.push(street);
                parts.extend(rest);
            }
        }
        let place = places[next(places.len())].to_string();
        match next(4) {
            0 if sep != "\n" => parts.insert(0, place),
            1 => parts.push(place),
            2 if parts.len() > 1 && sep != "\n" => parts.insert(1 + next(parts.len() - 1), place),
            _ => {}
        }
        let text = parts.join(sep);
        let got = wa2md_core::engine::address::spans_for_test(&text);
        n += 1;
        // the last dot of a text is its full stop too: it stays
        let end = text.chars().count() - text.ends_with('.') as usize;
        if got != [(0, end)] {
            wrong.push(format!("{text:?}: {got:?}"));
        }
    }
    wrong.sort_by_key(|x| x.len());
    println!("address forms: {} of {n} are not one whole address", wrong.len());
    assert!(wrong.is_empty(), "{} of {n}:\n{}", wrong.len(), wrong[..wrong.len().min(60)].join("\n"));
}

#[test]
fn no_piece_of_an_address_is_left() {
    turkish(&[
        ("Gül Sokak No 5 D 3 Kadıköy", "[adres]"),
        ("Gül Sokak 5 kat 2 daire 3 Kadıköy", "[adres]"),
        ("Barış Caddesi 45 Kat 3", "[adres]"),
        ("Barış Bul. No 45", "[adres]"),
        ("Barış Bul. 45 Kadıköy", "[adres]"),
        ("Gül Sokak No:5/D:3", "[adres]"),
        ("gül sokak no5d:3", "[adres]"),
        ("Gül Sokak no 5 3 kat daire 7", "[adres]"),
        ("Gül Sokak daire 3. kat 2", "[adres]"),
        ("gül sokak 16 a", "[adres]"),
        ("Gül Sokağı No 11 Kapı 3", "[adres]"),
        ("B Blk. K:2 D:3", "[adres]"),
        ("Sokak: Gül, No: 5, Daire: 3", "[adres]"),
        ("Mahalle: Çınar\nSokak: Gül\nNo: 5", "[adres]"),
        ("Adres: kat 2 daire 3", "Adres: [adres]"),
    ]);
    check(&["en"], "en", &[
        ("Address: 7 The Grove", "Address: [address]"),
        ("Flat 3, Rose House, 12 Example Lane", "[address]"),
        ("I live at 2010 Maple Avenue now", "I live at [address] now"),
        ("I live at 12 high street now", "I live at [address] now"),
        ("12 high street", "[address]"),
        ("12 High Street", "[address]"),
        ("12 high street, London", "[address]"),
    ]);
}

#[test]
fn listings_and_references_stay() {
    stay(&["tr"], "tr", &[
        "satılık daire 3. kat 120 m2", "kiralık daire 2. kat 3 oda", "kat 5 no 38 beden ayakkabı", "no: 5 kat: 2", "irsaliye no 12345 kat 2",
        "SATILIK DAİRE 3. KAT 120 M2", "Kiralık daire, 2. kat, 3 oda", "ana cadde üstü 2. kat daire", "bana usta bul 5 dakika sürer",
        "Sokak: çok güzel", "lüks sitede 3. kat 120 m2", "3. kat 5 nolu daire satılık",
    ]);
    stay(&["en"], "en", &["10 best street food", "30 mph road", "In 2024 Wall Street crashed", "5 main road closures", "2008 Wall Street crash",
                          "the 10 best street food places", "2 bedroom flat, floor 3"]);
}

#[test]
fn only_the_place_of_the_address_goes_with_it() {
    turkish(&[
        ("Gül Sokak No 5 Gebze Kayseri 24 ton", "[adres] Kayseri 24 ton"),
        ("Gül Sokak No 5 Kadıköy İstanbul", "[adres]"),
    ]);
}

/// A person whom only the reading of the plain form finds, in an address: the numbers of the persons are as without the rule
#[test]
fn an_address_changes_no_person_number() {
    config(&["tr"], "tr");
    let texts = ["Oŕhan Yılmaz Caddesi No 5", "Naime Taŕık Sokak No 7", "Mehḿet aradı", "Zeynep geldi", "Oŕhan aradı", "Taŕık geldi"];
    for (a, b) in [(0, 6), (1, 6), (0, 5)] {
        wa2md_core::engine::address::off_for_test(true);
        let before = mask("Velko Plimm", &texts[a..b]);
        wa2md_core::engine::address::off_for_test(false);
        let got = mask("Velko Plimm", &texts[a..b]);
        assert!(got[0].contains("[adres]"), "{got:?}");
        assert_eq!(got[2 - a..], before[2 - a..]);
    }
}

/// Counted once on lines that were written before the change: 0 of 40 ordinary lines falsely labelled; of 40 addresses 37
/// whole, 2 partly (fixed after the count: '16 a', 'Kapı 3'), 1 missed ('8 birch close' in lower case)
#[test]
fn second_measurement() {
    let lines = |t: &'static str| t.split('\n').skip_while(|l| l.starts_with('#')).collect::<Vec<_>>().join("\n");
    let (mut wrong, mut whole, mut partly, mut missed) = (Vec::new(), 0, Vec::new(), Vec::new());
    let run = |pack: &str, text: &str| {
        config(&[pack], pack);
        mask("Orhan Plimm", &[text]).remove(0)
    };
    let label = |pack: &str| if pack == "tr" { "[adres]" } else { "[address]" };
    let ordinary = lines(include_str!("data/address-ordinary-2.txt"));
    for (pack, text) in ordinary.lines().map(|l| l.split_once('|').unwrap()) {
        let got = run(pack, text);
        if got.contains(label(pack)) {
            wrong.push(got);
        }
    }
    let forms = lines(include_str!("data/address-forms-2.txt"));
    let fields: Vec<&str> = forms.trim_end().split('|').collect();
    // <pack>|<before>|<address>|<after>, where <after> ends with the next line's <pack>
    let mut pack = fields[0];
    for x in fields[1..].chunks(3) {
        let (after, next) = x[2].rsplit_once('\n').unwrap_or((x[2], ""));
        let got = run(pack, &format!("{}{}{after}", x[0], x[1]));
        let rest = got.strip_prefix(x[0]).and_then(|g| g.strip_prefix(label(pack)));
        if !got.contains(label(pack)) {
            missed.push(got);
        } else if rest.is_some_and(|r| r.trim_start_matches('\'').trim_start_matches(char::is_alphabetic) == after.trim_start_matches('\'').trim_start_matches(char::is_alphabetic)) {
            whole += 1;
        } else {
            partly.push(got);
        }
        pack = next;
    }
    println!("second measurement: {} of {} ordinary lines falsely labelled: {wrong:#?}", wrong.len(), ordinary.lines().count());
    println!("second measurement: {whole} addresses whole, {} partly: {partly:#?}, {} missed: {missed:#?}", partly.len(), missed.len());
    assert!(wrong.is_empty() && partly.is_empty() && missed.len() <= 1);
    assert_eq!((ordinary.lines().count(), whole + partly.len() + missed.len()), (40, 40));
}
