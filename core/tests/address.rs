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

/// The time grows with the length, not with its square, and the depth of the stack does not grow at all: the words of an
/// address with every letter and number around them, repeated up to 64 KB. The module has a small stack, so the thread has one.
#[test]
fn repeated_words_take_linear_time() {
    let mut units: Vec<String> = ["gül ", "Gül ", "sokak ", "no 5 ", "Gül Sokak ", "gül sokak no 5 ", "5 ", "a.", "b ", "5/", "5/b ", "a b c ", "Adres: ", "Kadıköy/", "Kadıköy, ",
        "Kadıköy,\n", "Gül Sokak No 5\nKadıköy,\n", "Gül Sk\n", "1. Sk, ", "blok b ", "b blok ", "18 blok b ", "blok b 5 ", "5 blok b ", "blok: b ", "blok b blok ", "5 b blok b ", "'", "gül'ün ",
        "12 high street ", "high street ", "12 high ", "leeds ", "leeds ls1 ", "flat b ", "flat b, ", "#4 ", "#", "2nd floor ", "2nd ", "king's ", "5 king's ", "king's road ",
        "s' ", "12 st. ", "Rose House, "].iter().map(|x| x.to_string()).collect();
    for word in ["mah", "mahallesi", "sokak", "sokağı", "sk.", "cadde", "cad.", "bul.", "apt", "apartmanda", "site", "sitesi", "blok", "blk", "köyü", "yolu", "köy yolu", "no", "no:", "nolu",
                 "numara", "kapı", "kapı no", "kat", "katı", "kat:", "zemin", "zemin kat", "ikinci", "ikinci kat", "üst kat", "daire", "d", "d:", "k", "k:", "n:", "p.k.", "dükkan", "dükkan:", "ofis",
                 "depo no", "street", "road", "drive", "house", "flat", "apt.", "suite", "unit", "floor", "second floor", "st", "th", "po box"] {
        for unit in ["{} ", "{} b ", "{} 5 ", "b {} ", "5 {} ", "{} d ", "{} 5 b ", "5. {} ", "{} b 5 ", "{}\n"] {
            units.push(unit.replace("{}", word));
        }
    }
    let n = units.len();
    let slow = std::thread::Builder::new().stack_size(512 * 1024).spawn(move || {
        config(&["tr", "en"], "tr");
        mask("Orhan Plimm", &["merhaba"]);    // the packs are chosen for a chat
        let time = |part: &str, bytes: usize| {
            let t = part.repeat(bytes / part.len());
            let t0 = std::time::Instant::now();
            wa2md_core::engine::address::spans_for_test(&t);
            t0.elapsed().as_secs_f64()
        };
        let mut worst = (0.0, String::new());
        let slow: Vec<String> = units.into_iter().filter_map(|part| {
            let (mut a, mut b) = (time(&part, 8 << 10), time(&part, 64 << 10));
            // other work on the machine only adds time: a measurement over the limit counts as the fastest of three
            for _ in 0..2 {
                if b > 0.1 && b > a * 24.0 {
                    (a, b) = (a.min(time(&part, 8 << 10)), b.min(time(&part, 64 << 10)));                }
            }
            if b > worst.0 {
                worst = (b, part.clone());
            }
            (b > 0.1 && b > a * 24.0).then(|| format!("{part:?}: 8 KB {a:.4} s, 64 KB {b:.4} s"))
        }).collect();
        println!("repeated words: the slowest of {n} takes {:.4} s for 64 KB: {:?}", worst.0, worst.1);
        slow
    }).unwrap().join().unwrap();
    assert!(slow.is_empty(), "{} of {n} are slow:\n{}", slow.len(), slow.join("\n"));
}

/// The same through the whole masking, with many addresses in one message
#[test]
fn a_message_full_of_addresses_takes_linear_time() {
    for part in ["Gül Sk\n", "gül sokak no 5 ", "blok b ", "Orhan Gül Sokak No 5, "] {
        let time = |bytes: usize| {
            config(&["tr"], "tr");
            let t = part.repeat(bytes / part.len());
            let t0 = std::time::Instant::now();
            mask("Orhan Plimm", &[&t]);
            t0.elapsed().as_secs_f64()
        };
        let (mut a, mut b) = (time(8 << 10), time(64 << 10));
        for _ in 0..2 {
            if !(b < 0.1 || b < a * 24.0) {
                (a, b) = (a.min(time(8 << 10)), b.min(time(64 << 10)));
            }
        }
        println!("masking {part:?}: 8 KB {a:.4} s, 64 KB {b:.4} s");
        assert!(b < 0.1 || b < a * 24.0, "{part:?}: 8 KB {a} s, 64 KB {b} s");
    }
}

/// New loop, review round 1, first finding: an address and many words for the review file in one message. Every line has
/// another invented word before 'abla', so every line adds a review word.
#[test]
fn many_review_words_beside_an_address_take_linear_time() {
    let text = |bytes: usize| {
        let mut t = String::from("Gül Sokak No 5\n");
        let mut n = 0u32;
        while t.len() < bytes {
            // a word of five letters that no list has, another one each time
            let w: String = (0..5).map(|i| char::from(b"bcdfgklmprstvz"[(n / 14u32.pow(i) % 14) as usize])).collect();
            t.push_str(&format!("Zq{w} abla\n"));
            n += 1;
        }
        t
    };
    let time = |bytes: usize| {
        config(&["tr"], "tr");
        let t = text(bytes);
        let t0 = std::time::Instant::now();
        let r = chat("Orhan Plimm", &[&t]);
        let s = t0.elapsed().as_secs_f64();
        // the input is what it is meant to be: an address, and a review word in most lines
        assert!(r["msgs"][0]["parts"][0][1].as_str().unwrap().starts_with("[adres]"), "no address");
        let (words, lines) = (r["review_count"].as_u64().unwrap() as usize, t.lines().count());
        assert!(words * 2 > lines, "{words} review words in {lines} lines");
        s
    };
    let (mut a, mut b) = (time(16 << 10), time(64 << 10));
    for _ in 0..2 {
        if b > a * 6.0 {
            (a, b) = (a.min(time(16 << 10)), b.min(time(64 << 10)));
        }
    }
    println!("review words beside an address: 16 KB {a:.4} s, 64 KB {b:.4} s");
    assert!(b <= a * 6.0, "16 KB {a} s, 64 KB {b} s: four times the text takes more than six times the time");
}

// ---------------------------------------------------------------- review round 1

/// A fixed row of pseudo-random picks
struct Pick(u64);

impl Pick {
    fn n(&mut self, k: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % k
    }

    fn of<'a>(&mut self, x: &[&'a str]) -> &'a str {
        x[self.n(x.len())]
    }
}

fn upper(s: &str) -> String {
    s.replace('i', "İ").to_uppercase()
}

fn lower(s: &str) -> String {
    s.replace('I', "ı").replace('İ', "i").to_lowercase()
}

/// Without Turkish letters
fn ascii(s: &str) -> String {
    s.chars().map(|c| "çğıöşüÇĞİÖŞÜ".chars().position(|x| x == c).map_or(c, |i| "cgiosuCGIOSU".chars().nth(i).unwrap())).collect()
}

/// Every text is ONE address from its first to its last character; the last dot of a text is its full stop too: it stays
fn whole(what: &str, texts: &[String]) {
    let mut wrong: Vec<String> = texts.iter().map(|t| (t, wa2md_core::engine::address::spans_for_test(t)))
        .filter(|(t, got)| *got != [(0, t.chars().count() - t.ends_with('.') as usize)]).map(|(t, got)| format!("{t:?}: {got:?}")).collect();
    wrong.sort_by_key(|x| x.len());
    println!("{what}: {} of {} are not one whole address", wrong.len(), texts.len());
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), texts.len(), wrong[..wrong.len().min(60)].join("\n"));
}

/// Every order and spelling of a street, a house number, a floor, a flat and a district
#[test]
fn every_order_and_spelling_is_one_address() {
    config(&["tr"], "tr");
    let streets = ["Gül Sokak", "Barış Caddesi", "Barış Cad.", "Barış Bul.", "Çınar Mah. Gül Sk.", "Çınar Mah Gül Sk", "1453. Sokak", "Çamlı Sokağı",
                   "Papatya Bulvarı", "Lale Apt. Gül Sok."];
    let numbers = ["No 5", "No:5", "No: 5", "No.5", "No 5/2", "No:5/A", "No 5 B", "No 5b", "No:5-B", "Kapı No: 5"];
    let bares = ["5", "5/2", "45/B", "12 B", "12b", "12-B"];
    let floors = ["Kat 2", "Kat:2", "Kat: 2", "2. Kat", "2.kat", "K:2", "K 2", "K.2", "Kat:Giriş", "Kat: Zemin", "Bodrum Kat", "Zemin kat", "Giriş katı",
                  "Çatı katı", "Asma kat", "Kat -1", "Kat:-1", "Birinci kat", "ikinci kat", "Üçüncü Kat", "Onuncu Kat", "Üst kat", "Alt Kat", "En üst kat"];
    let rooms = ["Dükkan:2", "Dükkan 2", "Dükkan No: 2", "Ofis 12", "Ofis:12", "Ofis No 12", "Büro 3", "Büro No:3", "Mağaza 4", "Mağaza:4", "Depo 3", "Depo no 3", "Depo:B"];
    let flats = ["Daire 3", "Daire:3", "Daire No 3", "3 nolu daire", "D:3", "D 3", "D.3", "Daire 3/A", "Daire B"];
    let places = ["Kadıköy", "Beşiktaş", "Üsküdar"];
    let ends = ["Kadıköy", "Beşiktaş", "Kadıköy/İstanbul", "34710 Kadıköy", "Örnekşehir/İstanbul"];
    let orders = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
    let mut r = Pick(7);
    let texts: Vec<String> = (0..60_000).map(|_| {
        let sep = r.of(&[" ", " ", ", ", " / ", " - ", "\n"]);
        let (street, bare) = (r.of(&streets), r.n(3) == 0);
        let set = [r.of(&numbers), r.of(&floors), r.of(&flats)];
        // a bare number stands right after its street
        let mut rest: Vec<String> = orders[r.n(6)].iter().filter(|x| !(bare && **x == 0)).map(|x| set[*x].to_string()).collect();
        // 'Bul.' needs its house number
        if street != "Barış Bul." {
            rest.truncate(rest.len() - r.n(rest.len()));
        }
        // a floor in words and a flat with a letter are no evidence: a street in small letters needs one number more
        if !bare && rest.iter().all(|x| *x == "Daire B" || ["Birinci", "ikinci", "Üçüncü", "Onuncu"].iter().any(|w| x.starts_with(w))) {
            rest.push(set[0].to_string());
        }
        let mut parts = Vec::new();
        if bare {
            parts.push(format!("{street} {}", r.of(&bares)));
            parts.extend(rest);
        } else if r.n(3) == 0 {
            parts.extend(rest);
            parts.push(street.to_string());
        } else {
            parts.push(street.to_string());
            parts.extend(rest);
        }
        if r.n(4) == 0 {
            let at = 1 + r.n(parts.len());
            parts.insert(at, r.of(&["B Blok", "Blok B", "A2 Blok", "Blok: C"]).to_string());
        }
        if r.n(4) == 0 {
            let at = r.n(parts.len() + 1);
            parts.insert(at, r.of(&rooms).to_string());
        }
        match r.n(4) {
            // a dash beside a place is a route
            0 if sep != "\n" && sep != " - " => parts.insert(0, r.of(&places).to_string()),
            1 if sep != " - " => parts.push(r.of(&ends).to_string()),
            2 if parts.len() > 1 && sep != "\n" && sep != " - " => {
                let at = 1 + r.n(parts.len() - 1);
                parts.insert(at, r.of(&places).to_string());
            }
            _ => {}
        }
        let text = parts.join(sep);
        match r.n(5) {
            0 | 1 => text,
            2 => lower(&text),
            3 => upper(&text),
            _ => { let x = lower(&text); ascii(&x) }
        }
    }).collect();
    whole("Turkish forms", &texts);
}

/// English: the flat before or after, a place, a postcode, capitals and small letters
#[test]
fn every_english_spelling_is_one_address() {
    config(&["en"], "en");
    mask("Orhan Plimm", &["hello"]);    // the packs are chosen for a chat
    let mut r = Pick(11);
    let texts: Vec<String> = (0..40_000).map(|_| {
        let street = format!("{} {} {}", r.of(&["34", "221B", "12-14", "3/12", "7", "100", "2001", "1420"]),
            r.of(&["Rose", "Church", "Station", "High", "Main", "Oak", "Maple", "St. James", "Old Mill", "5th", "Best", "New Park", "N Elm", "King's", "St Mary's", "St. John\u{2019}s", "Queens'"]),
            r.of(&["Street", "Road", "Avenue", "Lane", "St", "Rd", "Ave", "Blvd"]));
        let sep = r.of(&[" ", ", ", "\n"]);
        let flat = r.of(&["Flat 3", "Apt 5", "Unit 4B", "Flat 3b", "Apartment 12", "Suite 200", "2nd Floor", "Third Floor", "1st floor", "Ground Floor", "Top floor", "#4", "#4B", "Apt #5",
                          "Apt B", "Apt. B", "Flat B", "Flat A", "Unit B2", "Unit C", "Suite C", "Ste 500", "Ste. 500", "Room 5"]);
        let more = r.of(&["2nd Floor", "Floor 3", "Suite 12", "Rm 5"]);
        let mut parts = match r.n(4) {
            0 => vec![flat, &street],
            1 => vec![&street, flat],
            2 => vec!["Flat 3", "Rose House", &street],
            3 if r.n(3) == 0 => vec![&street, more, flat],
            _ => vec![&street[..]],
        };
        let us = r.n(6);
        match us {
            0 => parts.push("Leeds"),
            1 => parts.push("London"),
            2 => parts.push("Leeds LS1 4AB"),
            3 => parts.push("SW1A 1AA"),
            4 => parts.push("Springfield, IL 62704"),
            _ => {}
        }
        let text = parts.join(sep);
        // the state of a US postcode is in capitals, and 'house' in small letters is a word
        match r.n(4) {
            0 if us != 4 && !text.contains("House") => text.to_lowercase(),
            1 => text.to_uppercase(),
            _ => text,
        }
    }).collect();
    whole("English forms", &texts);
    // everyday words in small letters with a word that says where, in running text
    for lead in ["i live on ", "we live at ", "come to ", "address: "] {
        for street in ["7 station road", "34 church street", "12 high street", "2010 main street"] {
            let text = format!("{lead}{street} now");
            assert_eq!(mask("Orhan Plimm", &[&text])[0], format!("{lead}[address] now"));
        }
    }
}

/// Every word with a capital: 'Lüks Sitede 4. Kat'
fn title(s: &str) -> String {
    s.split(' ').map(|w| w.chars().take(1).map(|c| upper(&c.to_string())).chain(w.chars().skip(1).map(|c| c.to_string())).collect::<String>()).collect::<Vec<_>>().join(" ")
}

/// Property listings in every letter case: an adjective, a building word, a floor, a price
#[test]
fn listings_have_no_address() {
    config(&["tr"], "tr");
    let mut wrong = Vec::new();
    let mut n = 0;
    for pre in ["", "Satılık ", "Kiralık ", "Sahibinden "] {
        for adj in ["5 katlı", "Asansörlü", "Havuzlu", "Yeni", "Lüks", "Merkezi", "Deniz manzaralı", "Eşyasız", "Güvenlikli", "Sıfır", "Modern", "Bakımlı", "Nezih",
                    "Butik", "Geniş", "Ferah", "Elit", "Ultra lüks", "Küçük", "Büyük", "Temiz", "Köşe", "Sakin", "Şık", "Kapalı", "Güzel", "Özel", "Prestijli", "Akıllı", "Bahçeli",
                    "Merkezi konumda", "Ailelere uygun", "3 yıllık", "Metroya yakın", "Kuzey cephe", "Cadde üstü", "Sokak arası", "Kadıköy merkezde", "Müstakil", "Muhteşem", "Eski", "Prestij", "Full eşyalı", "Süper", "Rahat", "Yüksek", "Yeni bitmiş"] {
            for building in ["apartmanda", "sitede", "binada", "apartman dairesi", "site içinde daire", "plazada", "rezidansta", "apt", "apartman", "rezidans", "site", "plaza"] {
                for floor in ["3. kat", "2. kat 3 oda", "zemin kat", "kat 4", "2+1 daire", "daire 3. kat", "3+1 daire 2. kat", "giriş katı"] {
                    for tail in ["", " 120 m2", " 2.500.000 TL", " 15000 tl", " satılık"] {
                        let text = format!("{pre}{adj} {building} {floor}{tail}");
                        for t in [lower(&text), upper(&text), title(&text), text] {
                            n += 1;
                            if !wa2md_core::engine::address::spans_for_test(&t).is_empty() {
                                wrong.push(t);
                            }
                        }
                    }
                }
            }
        }
    }
    println!("listings: {} of {n} have a label", wrong.len());
    assert!(wrong.is_empty(), "{} of {n}:\n{}", wrong.len(), wrong.iter().step_by(wrong.len() / 60 + 1).cloned().collect::<Vec<_>>().join("\n"));
}

/// The other side: the same words are the name of a building when a house number, or a floor and a flat, goes with them
#[test]
fn a_building_named_like_a_listing() {
    turkish(&[
        ("Yeni Site No 5 Kadıköy", "[adres]"),
        ("Modern Apt. Kat 2 Daire 5", "[adres]"),
        ("Elit Apt. No:5 D:3", "[adres]"),
        ("Yeni Sitesi Kat 3", "[adres]"),
        ("Merkez Sitesi B Blok D:5", "[adres]"),
        ("Ferah Sokak No 5", "[adres]"),
        ("Zorlu Plaza Kat 3", "[adres]"),
        ("Nazlı Apt. Kat 2", "[adres]"),
        ("Güneş Apartmanda kat 3", "[adres]"),
        ("Gül Sokak Yeni Apt. Kat 2", "[adres]"),
    ]);
    stay(&["tr"], "tr", &["Aile Apartmanında 2. Kat Kiralık Daire", "aile apartmanında 2. kat kiralık", "3 Yıllık Apartmanda 2. Kat", "Lüks sitede 3. kat 5 nolu daire", "Caddeye Cephe Apartmanda 3. Kat"]);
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
        ("no 5 daire 2. kat 1453. sokak", "[adres]"),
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

#[test]
fn review_round_2() {
    turkish(&[
        ("lale sokak 12 b beşiktaş", "[adres]"),
        ("gül sokak no 5 b kat 2 daire 3", "[adres]"),
        ("Gül Sokak No 5 Kat:Giriş", "[adres]"),
        ("Gül Sokak No 5 zemin", "[adres]"),
        ("Gül Sokak 5 giriş kapısında", "[adres] giriş kapısında"),
        ("Papatya Bul. 45 yanında", "[adres] yanında"),
        ("Papatya Bul. No 4", "[adres]"),
    ]);
    stay(&["tr"], "tr", &["5 katlı apartmanda 2. kat satılık", "Asansörlü apartmanda 3. kat", "Havuzlu sitede 2+1 daire", "Acil Araç Bul. 3 tır lazım",
                          "Usta Bul. 2 gün sürer", "Auto Cad 2026", "fişi prize sok 5 dakika", "suya un kat 3 kere", "Hemen çık. 5 dakika var"]);
    check(&["en"], "en", &[
        ("34 church street, leeds LS1 4AB", "[address]"),
        ("flat 3 34 church street", "[address]"),
        ("i live on 7 station road", "i live on [address]"),
        ("100 main street apt 5", "[address]"),
        ("1600 Example Avenue NW", "[address]"),
        ("1600 Example Avenue NW, Springfield, IL 62704 is new", "[address] is new"),
        ("2001 Oak Street apt 3", "[address]"),
    ]);
    stay(&["en"], "en", &["5 main road closures", "30 mph road", "10 best street food", "10 Best Street Food Spots"]);
}

/// Floors in words, shops and offices, flats with a letter or '#', a name with an apostrophe
#[test]
fn review_round_3() {
    turkish(&[
        ("Kestane Sokak No 8 ikinci kat daire 6", "[adres]"),
        ("Kestane Sokak No 8 üst kat", "[adres]"),
        ("Kestane Sokak No 8 alt kat daire 1", "[adres]"),
        ("Kestane Sokak No:8 en üst kat", "[adres]"),
        ("Kestane Sokak No:8 Dükkan:2", "[adres]"),
        ("Kestane Sokak No:8 Ofis 12", "[adres]"),
        ("Kestane Sokak No:8 Ofis:12 Şişli", "[adres]"),
        ("Kestane Sokak No:8 Büro No 12", "[adres]"),
        ("Kestane Sokak No:8 Mağaza 3'te", "[adres]'te"),
        ("Kestane Sokak No:8 Depo no 3", "[adres]"),
        ("Kestane Sokak No:8 K:Z D:1", "[adres]"),
        ("Kestane Sokak 8 dükkan 2 Kadıköy", "[adres]"),
        ("kestane sokak no 8 kartal istanbul", "[adres]"),
        // a count is no part of the address
        ("Kestane Sokak No:8 depo 3 araç bekliyor", "[adres] depo 3 araç bekliyor"),
        ("Kestane Sokakta dükkan 2 gün kapalı", "[adres]'te dükkan 2 gün kapalı"),
    ]);
    // none of them is evidence
    stay(&["tr"], "tr", &["ofis 12 ikinci kat", "dükkan:2 depo 3 büro no 5", "ikinci kat dükkan 2", "mağaza 3 üst kat", "2. kat ofis 12", "bu sokakta ikinci kat", "depo no 3 kat 2",
                          "yük ikinci depoda", "lüks sitede ikinci kat daire", "Ofis 12 Kadıköy"]);
    check(&["en"], "en", &[
        ("12 Oak Street, 2nd Floor", "[address]"),
        ("12 Oak Street, second floor", "[address]"),
        ("12 Oak Street #4", "[address]"),
        ("#4, 12 Oak Street", "[address]"),
        ("12 Oak Street, Apt B", "[address]"),
        ("12 Oak Street, Apt B please", "[address] please"),
        ("12 Oak Street Apt #5", "[address]"),
        ("Flat B, 12 Oak Street", "[address]"),
        ("flat b, 12 oak street", "[address]"),
        ("200 Market St Ste 500", "[address]"),
        ("200 Market St, Suite C, Springfield, IL 62704", "[address]"),
        ("5 King's Road, London", "[address]"),
        ("12 St Mary's Road, Oxford", "[address]"),
        ("12 St. John's Street", "[address]"),
        ("55 queen's road", "[address]"),
        ("5 Queens' Road", "[address]"),
        ("12 Oak Street flat a mess", "[address] flat a mess"),
        ("12 Oak Street, flat I rent", "[address], flat I rent"),
    ]);
    stay(&["en"], "en", &["we are #1 on the 2nd floor", "second floor, flat b", "suite b room 5", "ste 500 #4", "the 5 kids' road trip"]);
}

/// Review round 4, first finding: a building with a capitalised name and one flat, floor or block is an address. Only the
/// words of the pack's listing list are no name there (`address_listing`, `address_never`), not every word in -lı/-siz.
#[test]
fn round_4_a_named_building_with_one_number() {
    turkish(&[
        ("Kardelen Plazada 3. kattayız", "[adres]'teyiz"),
        ("Kardelen Apartmanda daire 5", "[adres]"),
        ("Çamlı Apt. Daire 5", "[adres]"),
        ("Pınarlı Site B Blok", "[adres]"),
        ("Çamlı Apartmanı Kat 2", "[adres]"),
        ("Pınarlı Sitede 3. Kat", "[adres]"),
        ("Tunalı Apt. Kat 2", "[adres]"),
        ("Yarın Kardelen Plazada 3. kattayız", "Yarın [adres]'teyiz"),
    ]);
    // the listing words stay what they were, in every letter case
    stay(&["tr"], "tr", &["Havuzlu Sitede 3. Kat", "Asansörlü Apt. Daire 5", "Lüks Sitede 4. Kat 3+1 Daire", "Otoparklı Site B Blok",
                          "Bahçeli Apartmanda daire 5", "çamlı apartmanda 3. kat", "ÇAMLI APARTMANDA 3. KAT"]);
    // an everyday word with a capital is no name of a building
    stay(&["tr"], "tr", &["Dün Apartmanda 3. Kat Yandı", "Yarın Sitede 2. Kat Boşalıyor", "Bugün Plazada 3. Katta Toplantı Var", "Ofis Plazada 3. Katta",
                          "Merhaba Apartmanda daire 5 boş mu", "Fiyat Apartmanda daire 5 için ne kadar", "Sıcak Apartmanda 3. Kat", "Ev Apartmanda 2. Kat"]);
    // docs/anonymization.md: a listing in title case with a word that no list has gets a label
    turkish(&[("Şömineli Sitede 3. Kat", "[adres]"), ("Kestane Yokuşu No 3", "[adres]")]);
}

/// Review round 4, second finding: the '2' of 'm2' is no house number of the street word after it
#[test]
fn round_4_a_unit_before_a_street_word() {
    stay(&["tr"], "tr", &["Satılık Dükkan 60 m2 Cadde Üzeri", "satılık dükkan 60 m2 cadde üzeri", "120 m2 Sokak Arası Daire", "85 m2 site içinde",
                          "Satılık Dükkan Cadde Üzeri", "Kiralık Ofis Cadde Üstü"]);
    turkish(&[("Dükkan 60 m2 Gül Caddesi No 5", "Dükkan 60 m2 [adres]")]);
}

/// Review round 4, third finding: a floor named by a letter inside an address
#[test]
fn round_4_a_floor_with_a_letter() {
    turkish(&[
        ("Kestane Sokak No:8 Kat:Z", "[adres]"),
        ("Kestane Sokak No:8 Kat:Z D:1", "[adres]"),
        ("Kestane Sokak No:8 Kat: Z Daire: 1", "[adres]"),
        ("Kestane Sokak No:8 kat:z d:1", "[adres]"),
        ("Kestane Sokak No:8 Kat:B Şişli", "[adres]"),
    ]);
    stay(&["tr"], "tr", &["Kat:Z", "kat: z"]);
}

/// Review round 4, fourth finding: a street name with an apostrophe inside
#[test]
fn round_4_a_name_with_an_apostrophe() {
    check(&["en"], "en", &[
        ("12 O'Connor Street", "[address]"),
        ("12 O'Connor Street, Leeds", "[address]"),
        ("12 o'connor street, leeds", "[address]"),
        ("12 D'Arcy Road", "[address]"),
        ("I live at 12 O\u{2019}Connor Street now", "I live at [address] now"),
    ]);
    stay(&["en"], "en", &["5 o'clock street food"]);
    check(&["tr", "en"], "tr", &[
        ("12 O'Connor Street", "[adres]"),
        ("12 O'Connor Street, Leeds", "[adres]"),
        ("12 D'Arcy Road", "[adres]"),
        ("12 O\u{2019}Connor Street", "[adres]"),
    ]);
    stay(&["tr", "en"], "tr", &["5 o'clock street food", "saat 5 o'clock street"]);
}

/// New loop, review round 1, finding 2: the postcode before the place before an address goes with it
#[test]
fn new_round_1_a_postcode_before_the_address() {
    turkish(&[
        ("Adres: 34710 Kadıköy, Gül Sokak No 5", "Adres: [adres]"),
        ("34710 Kadıköy / İstanbul, Gül Sokak No 5", "[adres]"),
        ("teslim 34710 Kadıköy, Gül Sokak No 5", "teslim [adres]"),
    ]);
    // a number that is no postcode, and a postcode without its place
    turkish(&[("3 araç Kadıköy, Gül Sokak No 5", "3 araç [adres]"), ("fiyat 34710, Gül Sokak No 5", "fiyat 34710, [adres]")]);
}

/// New loop, review round 1, finding 3: a floor in words above ten
#[test]
fn new_round_1_a_floor_in_words_above_ten() {
    turkish(&[
        ("Gül Sokak No 5 on ikinci kat daire 7", "[adres]"),
        ("Gül Sokak No 5 yirminci kat", "[adres]"),
        ("Gül Sokak No 5 yirmi birinci kat daire 80", "[adres]"),
        ("Gül Sokak No 5 on birinci kat", "[adres]"),
    ]);
    stay(&["tr"], "tr", &["on ikinci kat boş", "yirminci kat çok yüksek", "on kişi geldi", "yirmi ikinci gün"]);
}

/// New loop, review round 1, finding 5: the letter of a block with a dash
#[test]
fn new_round_1_a_block_with_a_dash() {
    turkish(&[
        ("Kestane Sokak No:8 B-Blok Daire 5", "[adres]"),
        ("Kestane Sokak No 8 b-blok daire 5", "[adres]"),
        ("Papatya Sitesi C-Blok D:5", "[adres]"),
        ("A-Blok kat:3 daire:14", "[adres]"),
    ]);
    stay(&["tr"], "tr", &["A-Blok önünde bekliyorum", "e-blok zinciri"]);
}

/// New loop, review round 2, finding 1: the house number before a block with a dash stays inside the label
#[test]
fn new_round_2_a_house_number_before_a_block_with_a_dash() {
    turkish(&[
        ("Kestane Sokak No:8/B-Blok Daire 5", "[adres]"),
        ("Gül Sok. No:12/B-Blok", "[adres]"),
        ("Kestane Sokak No:12-B-Blok Daire 5", "[adres]"),
        ("Kestane Sokak No:12B-Blok Daire 5", "[adres]"),
        ("Kestane Sokak 12 / B-Blok Daire 5", "[adres]"),
        ("Kestane Sokak No:8/B Blok Daire 5", "[adres]"),
        ("Kestane Sokak No:8/B Daire 5", "[adres]"),
    ]);
}

/// New loop, review round 2, finding 2: a street named after a shop word is a street when a house number goes with it
#[test]
fn new_round_2_a_street_named_after_a_shop_word() {
    turkish(&[
        ("Depo Sokak No 5", "[adres]"),
        ("Dükkan Sokağı No:3 D:4", "[adres]"),
        ("Ofis Caddesi No 12", "[adres]"),
        ("Adres: Depo Sokak 5", "Adres: [adres]"),
        ("DEPO SOKAK NO:5", "[adres]"),
        ("depo sokak no 5", "[adres]"),
        ("Depo Sokağı", "[adres]"),
        ("Dükkan Caddesi üzerinde", "[adres] üzerinde"),
        ("Depo Sokak'ta bekliyorum", "[adres]'te bekliyorum"),
    ]);
    stay(&["tr"], "tr", &["Satılık Dükkan Cadde Üzeri", "Kiralık Ofis Cadde Üstü", "depo sokak tarafında", "Dükkan Cadde Üzerinde"]);
}

/// New loop, review round 1, finding 6: an English street name with a hyphen or with 'Mt.'
#[test]
fn new_round_1_english_names_with_a_hyphen_or_an_abbreviation() {
    check(&["en"], "en", &[
        ("12 Rose-Marie Street", "[address]"),
        ("12 rose-marie street, leeds", "[address]"),
        ("12 Mt. Oak Avenue", "[address]"),
        ("12 Mt Oak Avenue", "[address]"),
        ("12 Ft. Example Road", "[address]"),
    ]);
    stay(&["en"], "en", &["a 12-lane street", "5 one-way street signs", "the 24-hour drive"]);
}

/// What docs/anonymization.md names as not covered
#[test]
fn documented_limits() {
    stay(&["tr"], "tr", &["Lale 12/5 Kadıköy", "3. kat 5 nolu daire", "K:3 D:5", "Barış Bul. kat 2", "çamlı apartmanda 3. kat", "gonca sokakta oturuyor",
                          "Papatya Sitesi", "Örnek Köyü", "İş Hanı Kat 3 No 12", "Yeni Apt. Kat 2", "gül sokak ikinci kat", "Moda Plaza Ofis 12"]);
    stay(&["en"], "en", &["12 high street please", "8 birch close", "2010 Maple Avenue sold", "Wall Street is up"]);
    // new loop, review round 1, findings 4 and 7: named in the docs
    stay(&["tr"], "tr", &["5. sokakta oturuyorum", "12. CADDE", "2. caddede sağa dön"]);
    // new loop, review round 2: the postcode and the place before an address without a comma
    turkish(&[("34710 Kadıköy Gül Sokak No 5", "34710 [adres]")]);
    stay(&["en"], "en", &["12 oak street, springfield, il 62704"]);
    check(&["en"], "en", &[("12 Oak Street, Springfield, Illinois 62704", "[address], Springfield, Illinois 62704")]);
    turkish(&[
        ("Gül Sokak No 5 Kadıköy İstanbul 2 araç", "[adres] İstanbul 2 araç"),
        ("Gül Sokak No 5 Kadıköy-İstanbul", "[adres] Kadıköy-İstanbul"),
        ("karayemiş dere sokak no 5", "karayemiş [adres]"),
        ("Gül Sokak No 5 kat 2 sol", "[adres] sol"),
    ]);
}

/// The persons are learned and labelled as without the rule, also when only a reader finds the name
#[test]
fn a_person_beside_an_address_has_one_number() {
    config(&["tr"], "tr");
    for first in ["Y\u{200b}etkili: Selin Tarvo M. Sokak'ta", "Y\u{200b}etkili: Selin Tarvo Gül Sokak No 5", "Yetkili: Selin Tarvo, Gül Sokak No 5",
                  "Gül So\u{200b}kak No 5 Y\u{200b}etkili: Selin Tarvo"] {
        let texts = [first, "Selin Tarvo aradı", "Naime Tan geldi"];
        wa2md_core::engine::address::off_for_test(true);
        let before = mask("Velko Plimm", &texts);
        wa2md_core::engine::address::off_for_test(false);
        let got = mask("Velko Plimm", &texts);
        assert!(got[0].contains("[adres]"), "{got:?}");
        assert_eq!(got[1..], before[1..]);
        let label = |t: &str| t.split("Kişi ").skip(1).map(|x| x.chars().take_while(|c| c.is_ascii_digit()).collect::<String>()).collect::<Vec<_>>();
        assert!(label(&got[0]).iter().all(|x| label(&before[0]).contains(x)), "{first:?}: {got:?}, without the rule {before:?}");
    }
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

/// Lines written before a change of the rule, counted once after it. (false labels; addresses whole, partly, missed)
fn measure(name: &str, ordinary: &'static str, forms: &'static str) -> (usize, usize, usize, usize) {
    let lines = |t: &'static str| t.split('\n').skip_while(|l| l.starts_with('#')).collect::<Vec<_>>().join("\n");
    let (mut wrong, mut whole, mut partly, mut missed) = (Vec::new(), 0, Vec::new(), Vec::new());
    let run = |pack: &str, text: &str| {
        config(&[pack], pack);
        mask("Orhan Plimm", &[text]).remove(0)
    };
    let label = |pack: &str| if pack == "tr" { "[adres]" } else { "[address]" };
    let ordinary = lines(ordinary);
    for (pack, text) in ordinary.lines().map(|l| l.split_once('|').unwrap()) {
        let got = run(pack, text);
        if got.contains(label(pack)) {
            wrong.push(got);
        }
    }
    let forms = lines(forms);
    let fields: Vec<&str> = forms.trim_end().split('|').collect();
    // <pack>|<before>|<address>|<after>, where <after> ends with the next line's <pack>
    let mut pack = fields[0];
    let ending = |t: &str| t.trim_start_matches('\'').trim_start_matches(char::is_alphabetic).to_string();
    for x in fields[1..].chunks(3) {
        let (after, next) = x[2].rsplit_once('\n').unwrap_or((x[2], ""));
        let got = run(pack, &format!("{}{}{after}", x[0], x[1]));
        let rest = got.strip_prefix(x[0]).and_then(|g| g.strip_prefix(label(pack)));
        if !got.contains(label(pack)) {
            missed.push(got);
        } else if rest.is_some_and(|r| ending(r) == ending(after)) {
            whole += 1;
        } else {
            partly.push(got);
        }
        pack = next;
    }
    println!("{name} measurement: {} of {} ordinary lines falsely labelled: {wrong:#?}", wrong.len(), ordinary.lines().count());
    println!("{name} measurement: {whole} addresses whole, {} partly: {partly:#?}, {} missed: {missed:#?}", partly.len(), missed.len());
    assert_eq!((ordinary.lines().count(), whole + partly.len() + missed.len()), (40, 40));
    (wrong.len(), whole, partly.len(), missed.len())
}

/// First count: 0 false labels; 37 addresses whole, 2 partly ('16 a', 'Kapı 3', fixed after it), 1 missed ('8 birch close')
#[test]
fn second_measurement() {
    let got = measure("second", include_str!("data/address-ordinary-2.txt"), include_str!("data/address-forms-2.txt"));
    assert_eq!(got, (0, 39, 0, 1));
}

/// First count: 0 false labels; 38 addresses whole, 2 partly ('18 Blok B Daire 9', 'cankaya', fixed after it), 0 missed
#[test]
fn third_measurement() {
    let got = measure("third", include_str!("data/address-ordinary-3.txt"), include_str!("data/address-forms-3.txt"));
    assert_eq!(got, (0, 40, 0, 0));
}
