//! Shared locations (issue #56): a map link and a pair of coordinates are one label each; prices, measures, dates, versions
//! and ordinary links stay. Invented places, names and links only.

use serde_json::{json, Value};

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

/// A chat of these messages in the language pack `lang`: (masked texts, statistics)
fn chat(lang: &str, texts: &[&str]) -> (Vec<String>, Value) {
    assert!(call(json!({"op": "config", "lang": lang, "packs": [lang], "pinned": null, "missing": []}))["error"].is_null());
    let msgs: Vec<Value> = texts.iter().map(|t| json!({"s": "Naime Xandor", "p": [["text", t]]})).collect();
    let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "code": null, "extra": null,
                        "group": true, "no_media": true}));
    assert!(r["error"].is_null(), "{r}");
    let out = r["msgs"].as_array().unwrap().iter().map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect();
    (out, r["stats"].clone())
}

/// Every case as one message alone, so that no neighbour rule takes part; `{}` in a wanted text is the location label
fn check(lang: &str, cases: &[(&str, &str)]) {
    let label = if lang == "tr" { "[konum]" } else { "[location]" };
    let wrong: Vec<String> = cases.iter().map(|(i, want)| (i, want.replace("{}", label), chat(lang, &[i]).0.remove(0)))
        .filter(|(_, want, got)| want != got).map(|(i, want, got)| format!("{i:?}\n    want {want:?}\n    got  {got:?}")).collect();
    assert!(wrong.is_empty(), "{lang}: {} of {}:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

const LINKS: &[(&str, &str)] = &[
    ("https://maps.google.com/?q=12.345678,65.432109", "{}"),
    ("konum: https://maps.google.com/?q=12.345678,65.432109", "konum: {}"),
    ("location: https://maps.google.com/?q=12.345678,65.432109", "location: {}"),
    ("maps.google.com/?q=12.345678,65.432109 buradayım", "{} buradayım"),
    ("https://maps.google.com.tr/maps?q=12.345678%2C65.432109&z=17", "{}"),
    ("https://maps.google.com/?q=12.345678, 65.432109 tamam", "{} tamam"),
    ("https://www.google.com/maps/@12.3456789,65.4321098,17z", "{}"),
    ("https://www.google.com/maps/place/Zorlu+Yapi/@12.3456789,65.4321098,17z/data=!3m1!4b1!8m2!3d12.3456789!4d65.4321098", "{}"),
    ("google.com.tr/maps/search/12.345678,+65.432109", "{}"),
    ("https://maps.app.goo.gl/AbCdEf123xyz?g_st=iw", "{}"),
    ("bak (https://maps.app.goo.gl/AbCdEf123).", "bak ({})."),
    ("maps.app.goo.gl/AbCdEf123", "{}"),
    ("https://goo.gl/maps/AbCdEf123", "{}"),
    ("https://maps.apple.com/?ll=12.345678,65.432109", "{}"),
    ("http://maps.apple.com/?q=Dropped%20Pin&ll=12.3456,65.4321", "{}"),
    ("https://maps.apple.com/?q=Zorlu+Sokak", "{}"),
    // a word of the address is a name for the name rules: the link is still one label
    ("https://maps.google.com/?q=Zorlu+Sokak+No+5", "{}"),
    ("konum: https://maps.apple.com/?q=Zorlu+Sokak&ll=12.345678,65.432109", "konum: {}"),
    ("https://maps.apple/p/U8rE9v8n8iVZjr", "{}"),
    ("https://yandex.com.tr/maps/?ll=65.432109%2C12.345678&z=17", "{}"),
    ("https://yandex.com.tr/harita/11508/istanbul/?ll=65.432109%2C12.345678&z=17", "{}"),
    ("https://www.openstreetmap.org/#map=17/12.34567/65.43210", "{}"),
    ("https://www.openstreetmap.org/?mlat=12.34567&mlon=65.43210", "{}"),
    ("geo:12.345678,65.432109", "{}"),
    ("geo:12.34,65.43?z=15", "{}"),
    ("https://ul.waze.com/ul?ll=12.34567%2C65.43210&navigate=yes", "{}"),
    ("https://www.bing.com/maps?cp=12.345678~65.432109&lvl=16", "{}"),
    ("https://foursquare.com/v/4b5c6d7ef964a520aa0c29e3", "{}"),
    ("https://example.com/harita?lat=12.345678&lng=65.432109", "{}"),
    ("https://www.google.com/url?q=https://maps.app.goo.gl/AbCdEf123", "https://www.google.com/url?q={}"),
    ("HTTPS://MAPS.GOOGLE.COM/?Q=12.345678,65.432109", "{}"),
];

#[test]
fn a_map_link_is_one_label_turkish() {
    check("tr", LINKS);
}

#[test]
fn a_map_link_is_one_label_english() {
    check("en", LINKS);
}

const PAIRS: &[(&str, &str)] = &[
    ("12.345678, 65.432109", "{}"),
    ("12.345678,65.432109", "{}"),
    ("12.345678 65.432109", "{}"),
    ("12.345678; 65.432109", "{}"),
    ("12.345678 / 65.432109", "{}"),
    ("12.345678,\n65.432109", "{}"),
    ("-12.345678, -65.432109", "{}"),
    ("(12.3456, 65.4321)", "({})"),
    ("buradayım 12.345678, 65.432109.", "buradayım {}."),
    ("12.345678° N, 65.432109° E", "{}"),
    ("N 12.345678 E 65.432109", "{}"),
    ("12.345678K 65.432109D", "{}"),
    ("65.432109 E, 12.345678 N", "{}"),
    ("12,345678, 65,432109", "{}"),
    ("12,345678 65,432109", "{}"),
    ("lat: 12.345678, lon: 65.432109", "lat: {}"),
    ("Enlem: 12.345678\nBoylam: 65.432109", "Enlem: {}"),
    ("41°00'45.2\"N 28°58'24.1\"E", "{}"),
    ("41° 00.753' K, 28° 58.402' D", "{}"),
    ("41.01° N, 28.97° E", "{}"),
    ("12.345\u{200b}678, 65.432109", "{}"),
    // accepted cost: two numbers with many decimals cannot be told from a position
    ("3.14159, 2.71828", "{}"),
    ("kur 34.1234 36.5678", "kur {}"),
];

#[test]
fn a_pair_of_coordinates_is_one_label_turkish() {
    check("tr", PAIRS);
}

#[test]
fn a_pair_of_coordinates_is_one_label_english() {
    check("en", PAIRS);
}

#[test]
fn a_location_counts_in_the_statistics() {
    for (lang, label) in [("tr", "[konum]"), ("en", "[location]")] {
        let (out, stats) = chat(lang, &["https://maps.google.com/?q=12.345678,65.432109", "12.345678, 65.432109"]);
        assert_eq!(out, [label, label]);
        assert_eq!(stats["location"], 2, "{stats}");
    }
}

/// No line of these is changed
fn stays(lang: &str, lines: &[&str]) {
    assert!(lines.len() >= 20);
    let cases: Vec<(&str, &str)> = lines.iter().map(|x| (*x, *x)).collect();
    check(lang, &cases);
}

const ORDINARY_TR: &[&str] = &[
    "12.50, 65.40",
    "1.250,00 TL, 2.300,00 TL",
    "34.5 x 28.75 cm",
    "fiyat 12,50 65,40 TL",
    "12.345 65.432 kg",
    "kur 34.1234 TL, 36.5678 TL",
    "pi 3.14159 eder",
    "190.1234, 200.5678",
    "1.250.000, 2.300.000",
    "12.12.2026, 13.12.2026",
    "2026-12-24 18:05 ile 19:30 arası",
    "sürüm 10.4.1234, 2.14.1033",
    "192.168.1.1, 192.168.1.255",
    "bugün 25°C, yarın 30°C",
    "5.5 km, 12.7 km yol",
    "%12.5, %13.5 zam",
    "3+1 daire 120 m2, 2+1 daire 85 m2",
    "konum at",
    "maps.google.com adresine bak",
    "google.com/maps uygulamasını aç",
    "https://www.google.com/maps/ açılmıyor",
    "https://www.example.com/urun/123?renk=mavi&beden=42",
    "https://www.example.com/maps-poster",
    "https://www.example.com/harita-seti/12.5x28.75",
    "https://www.google.com/search?q=harita",
    "geo: enerji 12, 14",
];

#[test]
fn ordinary_lines_stay_turkish() {
    stays("tr", ORDINARY_TR);
}

const ORDINARY_EN: &[&str] = &[
    "12.50, 65.40",
    "$1,250.00, $2,300.00",
    "34.5 x 28.75 cm",
    "it is 12.50 or 65.40",
    "12.345 65.432 kg",
    "rates 1.2345 USD, 1.5678 USD",
    "pi is 3.14159",
    "190.1234, 200.5678",
    "1,250,000, 2,300,000",
    "12/12/2026, 13/12/2026",
    "from 18:05 to 19:30 on 2026-12-24",
    "version 10.4.1234 is out, build 2.14.1033",
    "192.168.1.1, 192.168.1.255",
    "25°C today, 30°C tomorrow",
    "5.5 km, 12.7 km to go",
    "12.5%, 13.5% up",
    "3 bed 120 m2, 2 bed 85 m2",
    "send your location",
    "look at maps.google.com",
    "open google.com/maps",
    "https://www.google.com/maps/ does not open",
    "https://www.example.com/product/123?colour=blue&size=42",
    "https://www.example.com/maps-poster",
    "https://www.example.com/map-set/12.5x28.75",
    "https://www.google.com/search?q=map",
    "geo: energy 12, 14",
];

#[test]
fn ordinary_lines_stay_english() {
    stays("en", ORDINARY_EN);
}

/// A line of a message is a part of its own, and the leak check reads a number across the lines: what runs on from a
/// location is cleared with it
#[test]
fn a_number_on_the_line_beside_a_location_is_cleared_in_a_tab_round() {
    for (lang, label, number) in [("tr", "[konum]", "[no]"), ("en", "[location]", "[number]")] {
        let out = round_parts(lang, "https://maps.google.com/?q=12.345678,65.432109\n123 45");
        assert_eq!(out, [label, number]);
        let out = round_parts(lang, "123 45\n12.345678, 65.432109");
        assert_eq!(out, [number, label]);
        // The check cannot tell the number of a label from a typed one ('Person 5550147'), so it reads both as digits, as it
        // does without the rule beside coordinates: the label of a person loses its number here.
        let me = if lang == "tr" { "Kişi" } else { "Person" };
        let out = round_parts(lang, "Naime Xandor\nhttps://maps.google.com/?q=12.345678,65.432109");
        assert_eq!(out, [format!("{me} {number}"), label.to_string()]);
    }
}

/// Review round 1, findings 1 to 3: what the round masks without the rule is masked with it
#[test]
fn a_tab_round_with_a_location_shows_no_digit_it_masked_before() {
    let digits = |parts: &[String]| parts.iter().any(|p| p.chars().any(|c| c.is_ascii_digit()));
    for (lang, label) in [("tr", "[konum]"), ("en", "[location]")] {
        // a typed label with a number is no label of the engine
        for typed in ["Person 5550147", "Kişi 5550147", "Chat-5550147", "Sohbet-5550147"] {
            let out = round_parts(lang, &format!("{typed}\n41.0123 28.9765"));
            assert!(!digits(&out) && out[1] == label, "{lang} {typed}: {out:?}");
        }
        // a number with a hidden character in it, split over two lines under a map link
        for hidden in ['\u{200b}', '\u{200c}', '\u{ad}', '\u{301}'] {
            let out = round_parts(lang, &format!("https://maps.app.goo.gl/AbCdEf\n0532 111{hidden}\n22 33"));
            assert!(!digits(&out) && out[0] == label, "{lang} {:x}: {out:?}", hidden as u32);
        }
        // a part of a number on the line above a pair whose second number another mask overlaps
        let out = round_parts(lang, "0532 11\n41.0123 90.5321 11 22 33");
        assert!(!digits(&out), "{lang}: {out:?}");
    }
}

/// Review round 1, finding 3: a mask that overlaps a place is one with it and has the label of the place, so the check of
/// a tab round finds the label
#[test]
fn a_mask_that_overlaps_a_place_has_the_label_of_the_place() {
    check("tr", &[("41.0123 90.5321 11 22 33", "{}"), ("bak 41.0123 90.5321 11 22 33 tamam", "bak {} tamam")]);
    check("en", &[("41.0123 90.5321 11 22 33", "{}")]);
}

/// Review round 1, not blocking: pairs that follow each other are one place
#[test]
fn pairs_in_a_row_are_one_label() {
    for lang in ["tr", "en"] {
        check(lang, &[("41.0123,28.9765,41.0124,28.9766", "{}"), ("41.0123, 28.9765, 41.0124, 28.9766", "{}"),
                      ("41.0123,28.9765;41.0124,28.9766;41.0125,28.9767 arası", "{} arası"),
                      // a number that is no part of a pair stays outside
                      ("41.0123,28.9765,12.50", "{},12.50")]);
    }
}

/// Review round 1, not blocking: the error for a custom pack without the label names the label
#[test]
fn a_custom_pack_without_the_label_is_told_which_one_is_missing() {
    let data: Value = serde_json::from_str(include_str!("../data/packs.json")).unwrap();
    let mut pack = data["packs"]["tr"].clone();
    assert!(pack["labels"]["masks"].as_object_mut().unwrap().remove("location").is_some());
    let r = call(json!({"op": "config", "lang": "tr", "packs": ["tr"], "pinned": null, "pack": pack, "missing": []}));
    let error = r["error"].as_str().unwrap_or("").to_string();
    assert!(error.contains("masks") && error.contains("location"), "{r}");
    assert!(call(json!({"op": "config", "lang": "tr", "packs": ["tr"], "pinned": null, "missing": []}))["error"].is_null());
}

/// Review round 1, finding 4: many places and many masks in one line take linear time. Four times the text takes about
/// four times the time (sixty-four times when every place walks the whole run and asks every mask at each step; the best
/// of three).
#[test]
fn a_long_line_of_places_and_masks_takes_linear_time() {
    let lines: [(&str, fn(usize) -> String); 2] = [
        // the line of the review at its largest (13,600 characters): 400 pairs in one digit run, then 800 e-mail addresses
        ("pairs, then addresses", |n| "41.0123 28.9765 ".repeat(100 * n) + &"ab@cd.co ".repeat(200 * n)),
        // the masks first, and the pairs of one run with a sign between them
        ("addresses, then pairs with slashes", |n| "ab@cd.co ".repeat(200 * n) + &"41.0123 28.9765 / ".repeat(100 * n)),
    ];
    let mut slow = Vec::new();
    for (name, line) in lines {
        let [small, large] = [1, 4].map(|n| {
            let text = line(n);
            (0..3).map(|_| {
                let t = std::time::Instant::now();
                let out = chat("tr", &[&text]).0.remove(0);
                let took = t.elapsed();
                assert!(out.contains("[konum]") && !out.contains("41.0123") && !out.contains("28.9765"), "{name}");
                took
            }).min().unwrap()
        });
        let times = large.as_secs_f64() / small.as_secs_f64();
        println!("places {name}: {} characters in {small:?}, {} in {large:?}, {times:.1} times", line(1).len(), line(4).len());
        if times >= 8.0 {
            slow.push(format!("{name}: {small:?}, four times the text {large:?}, {times:.1} times"));
        }
    }
    assert!(slow.is_empty(), "not linear: {slow:?}");
}

/// The text parts of the one message of a tab round
fn round_parts(lang: &str, text: &str) -> Vec<String> {
    let rows = json!([{"id": "3EB0000000000001", "system": null, "out": false, "stamp": "[10:00, 20.12.2026] Naime Xandor: ",
                       "meta": "10:00", "author": "Naime Xandor", "text": text, "quote": null, "deleted": false,
                       "forwarded": false, "media": [], "divider": null}]);
    let r = call(json!({"op": "tab_round", "rows": rows, "chat": "Deneme Grubu", "today": "2026-12-21", "lang": lang,
                        "packs": [lang], "opts": {}, "select": {}}));
    assert_eq!(r["state"], "new", "{r}");
    r["chat"]["msgs"][0]["parts"].as_array().unwrap().iter().map(|p| p[1].as_str().unwrap().to_string()).collect()
}

/// The web path: a round of the tab with a location shares nothing of it and is not refused
fn round(lang: &str, texts: &[&str]) -> Vec<String> {
    let rows: Vec<Value> = texts.iter().enumerate().map(|(i, t)| {
        json!({"id": format!("3EB0{i:012}"), "system": null, "out": false, "stamp": format!("[10:{i:02}, 20.12.2026] Naime Xandor: "),
               "meta": "10:00", "author": "Naime Xandor", "text": t, "quote": null, "deleted": false, "forwarded": false,
               "media": [], "divider": null})
    }).collect();
    let r = call(json!({"op": "tab_round", "rows": rows, "chat": "Deneme Grubu", "today": "2026-12-21", "lang": lang,
                        "packs": [lang], "opts": {}, "select": {}}));
    assert_eq!((r["state"].as_str(), r["leak"].as_u64(), r["hidden"].as_u64().unwrap_or(0)), (Some("new"), Some(0), 0), "{r}");
    r["chat"]["msgs"].as_array().unwrap().iter().map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect()
}

#[test]
fn a_tab_round_masks_locations() {
    for (lang, word, label) in [("tr", "konum", "[konum]"), ("en", "location", "[location]")] {
        let first = format!("{word}: https://maps.google.com/?q=12.345678,65.432109");
        let out = round(lang, &[&first, "12.345678, 65.432109", "https://maps.app.goo.gl/AbCdEf123", "12.50, 65.40"]);
        assert_eq!(out, [format!("{word}: {label}"), label.to_string(), label.to_string(), "12.50, 65.40".to_string()]);
    }
}

/// A word that only a location holds is no suspect of the review file, and no sample of another one shows a location
#[test]
fn the_review_file_shows_no_location() {
    assert!(call(json!({"op": "config", "lang": "tr", "packs": ["tr"], "pinned": null, "missing": []}))["error"].is_null());
    let text = "deniz kenarı 12.345678, 65.432109";
    let a = call(json!({"op": "anon_new", "chat": "Deneme Grubu", "msgs": [{"s": "Naime Xandor", "p": [["text", text]]}],
                        "chat_no": 1, "code": null, "extra": null, "group": true}));
    assert!(a["error"].is_null(), "{a}");
    let r = call(json!({"op": "anon_text", "id": a["id"], "s": text, "m": 0, "mx": null, "title": false, "cred": true, "count": true}));
    assert_eq!(r["r"], "deniz kenarı [konum]", "{r}");
    let review = call(json!({"op": "anon_state", "id": a["id"]}))["review"].to_string();
    assert!(review.contains("deniz") && review.contains("[konum]") && !review.contains("345678"), "{review}");
}

/// What stands next to a location in the invariant test: what other rules mask, whole or in a part
const NEIGHBOURS: &[&str] = &[
    "0532 111 22 33", "+90 532 111 22 33", "05321112233", "(0212) 345 67 89", "0532.111.22.33", "07700 900123",
    "+44 20 7946 0123", "(202) 555-0147", "202-555-0147", "202.555.0147", "+1 202 555 0147", "wa.me/905321112233",
    "10000000078", "TR33 0006 1005 1978 6457 8413 26", "GB82 WEST 1234 5698 7654 32", "34 ABC 123", "06AB1234",
    "brin.tamsel@example.com", "65.4321@example.com", "ali.12.3456@example.com", "@brin.tamsel",
    "https://instagram.com/brin.tamsel", "Brin Tamsel", "Zorlu Bey", "İrtibat: Tavro Kaplo 0532 111 22 33",
    "şifre: Xy7!kd93qa", "password: Xy7!kd93qa", "0532 111\n22 33", "123 45", "12 34 56 78", "3",
];

const PLACES: &[&str] = &[
    "https://maps.google.com/?q=12.345678,65.432109", "12.345678, 65.432109", "12.345678 65.432109",
    "https://maps.app.goo.gl/AbCdEf123", "geo:12.345678,65.432109", "41.01° N, 28.97° E",
];

/// No line of a wanted output shows one of these, when the location stands apart from its neighbour
const PARTS: &[&str] = &["345678", "432109", "AbCdEf123", "28.97"];

/// (the text, whether the location stands apart)
fn neighbours() -> Vec<(String, bool)> {
    let mut all = Vec::new();
    for p in PLACES {
        for x in NEIGHBOURS {
            for t in [format!("{p} {x}"), format!("{x} {p}"), format!("({p}) {x}"), format!("{x} ({p})"), format!("{p} ({x})"),
                      format!("[{p}] {x}"), format!("{x}\n{p}"), format!("{p}\n{x}"), format!("{x}, {p}, {x}")] {
                all.push((t, true));
            }
            all.push((format!("{p}{x}"), false));
            all.push((format!("{x}{p}"), false));
        }
    }
    // inside the text of a link
    for x in NEIGHBOURS {
        let plus = x.replace(|c: char| c == ' ' || c == '\n', "+");
        for t in [format!("https://maps.google.com/?q={plus}"), format!("https://maps.google.com/?q=12.345678,65.432109&n={x}"),
                  format!("https://www.google.com/maps/place/{plus}/@12.345678,65.432109"),
                  format!("https://example.com/u/{plus}?ll=12.345678,65.432109"), format!("https://example.com/{x}/12.345678,65.432109")] {
            all.push((t, false));
        }
    }
    all.extend(ORDINARY_TR.iter().chain(ORDINARY_EN).map(|x| (x.to_string(), false)));
    all
}

/// What stands for something masked: the masks of both packs and of the leak check of a tab round
const MASKS: &[&str] = &[
    "[telefon]", "[firma]", "[yol]", "[e-posta]", "[kullanıcı]", "[parola]", "[kod]", "[iban]", "[tckn]", "[plaka]",
    "[konum]", "[phone]", "[company]", "[path]", "[email]", "[user]", "[password]", "[code]", "[national-id]", "[plate]",
    "[location]", "[ad]", "[başlık]", "[no]", "[gizlendi]", "[name]", "[title]", "[number]", "[hidden]",
];
const NUMBERED: &[&str] = &["Kişi ", "Kişi-", "Person ", "Person-", "Sohbet-", "Chat-"];

/// The pieces of a masked text between its labels
fn visible(out: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut rest = out;
    while let Some(c) = rest.chars().next() {
        if let Some(m) = MASKS.iter().find(|m| rest.starts_with(**m)) {
            rest = &rest[m.len()..];
            parts.push(String::new());
            continue;
        }
        if let Some(tail) = NUMBERED.iter().find_map(|w| rest.strip_prefix(w)) {
            let after = tail.trim_start_matches(|c: char| c.is_ascii_digit() || c == '?');
            if after.len() < tail.len() {
                rest = after;
                parts.push(String::new());
                continue;
            }
        }
        parts.last_mut().unwrap().push(c);
        rest = &rest[c.len_utf8()..];
    }
    parts
}

/// Every letter and digit that `off` masks is masked in `on` too: each visible piece of `on` stands inside one of `off`,
/// in order. Signs and blanks are left out: the check of a tab round clears a bracket that stands between the minutes of
/// the time line and a number, and no data is in it.
fn never_less(off: &str, on: &str) -> bool {
    let data = |x: &str| visible(x).iter().map(|p| p.chars().filter(|c| c.is_alphanumeric()).collect()).collect::<Vec<String>>();
    let old = data(off);
    let (mut i, mut at) = (0, 0);
    for piece in data(on).iter().filter(|x| !x.is_empty()) {
        loop {
            if i == old.len() {
                return false;
            }
            if let Some(k) = old[i][at..].find(piece.as_str()) {
                at += k + piece.len();
                break;
            }
            (i, at) = (i + 1, 0);
        }
    }
    true
}

fn compare(what: &str, inputs: &[(String, bool)], off: &[String], on: &[String]) {
    assert_eq!((off.len(), on.len()), (inputs.len(), inputs.len()), "{what}");
    let mut wrong = Vec::new();
    for ((input, apart), (off, on)) in inputs.iter().zip(off.iter().zip(on)) {
        if !never_less(off, on) {
            wrong.push(format!("less is masked: {input:?}\n    without {off:?}\n    with    {on:?}"));
        }
        if *apart && PARTS.iter().any(|x| on.contains(x)) {
            wrong.push(format!("a location stays: {input:?}\n    with {on:?}"));
        }
    }
    assert!(wrong.is_empty(), "{what}: {} findings:\n{}", wrong.len(), wrong[..wrong.len().min(40)].join("\n"));
}

/// The texts as messages of one chat: the phone path, and the tab round of the web path
fn masked(packs: &[&str], texts: &[(String, bool)]) -> (Vec<String>, Vec<String>) {
    let lang = packs[0];
    assert!(call(json!({"op": "config", "lang": lang, "packs": packs, "pinned": null, "missing": []}))["error"].is_null());
    let mut msgs = vec![json!({"s": "Brin Tamsel", "p": [["text", "selam"]]})];
    msgs.extend(texts.iter().map(|t| json!({"s": "Naime Xandor", "p": [["text", t.0]]})));
    let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "code": null, "extra": null,
                        "group": true, "no_media": true}));
    assert!(r["error"].is_null(), "{r}");
    let phone = r["msgs"].as_array().unwrap()[1..].iter().map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect();
    let mut web = Vec::new();
    for batch in texts.chunks(400) {
        let row = |i: usize, who: &str, text: &str| {
            json!({"id": format!("3EB0{i:012}"), "system": null, "out": false,
                   "stamp": format!("[{:02}:{:02}, 20.12.2026] {who}: ", i / 60, i % 60), "meta": format!("{:02}:{:02}", i / 60, i % 60),
                   "author": who, "text": text, "quote": null, "deleted": false, "forwarded": false, "media": [], "divider": null})
        };
        let mut rows = vec![row(0, "Brin Tamsel", "selam")];
        rows.extend(batch.iter().enumerate().map(|(i, t)| row(i + 1, "Naime Xandor", &t.0)));
        let r = call(json!({"op": "tab_round", "rows": rows, "chat": "Deneme Grubu", "today": "2026-12-21", "lang": lang,
                            "packs": packs, "opts": {}, "select": {}}));
        assert_eq!(r["state"], "new", "{} {}", r["error"], r["leak"]);
        web.extend(r["chat"]["msgs"].as_array().unwrap()[1..].iter().map(|m| {
            m["parts"].as_array().unwrap().iter().filter_map(|p| p[1].as_str()).collect::<Vec<_>>().join("\n")
        }));
    }
    (phone, web)
}

/// The rule adds masks and never takes one away: the same texts with the rule off and on
fn only_adds(packs: &[&str]) {
    let inputs = neighbours();
    wa2md_core::engine::location::off_for_test(true);
    let (phone_off, web_off) = masked(packs, &inputs);
    wa2md_core::engine::location::off_for_test(false);
    let (phone_on, web_on) = masked(packs, &inputs);
    assert!(phone_off != phone_on && web_off != web_on, "the switch switches");
    compare(&format!("phone path {packs:?}"), &inputs, &phone_off, &phone_on);
    compare(&format!("tab round {packs:?}"), &inputs, &web_off, &web_on);
}

#[test]
fn the_rule_only_adds_masks_turkish() {
    only_adds(&["tr"]);
}

#[test]
fn the_rule_only_adds_masks_english() {
    only_adds(&["en"]);
}

#[test]
fn the_rule_only_adds_masks_both_packs() {
    only_adds(&["tr", "en"]);
}

// ---------------------------------------------------------------- review round 1: the comparison with what a reviewer builds
/// The pieces of a masked text that can hold data: letters and digits between the masks. The word of a numbered label is
/// a mask, its number is not: a typed 'Person 5550147' looks like a label and holds a number.
fn readable(out: &str) -> Vec<String> {
    let mut text = out.to_string();
    for mask in MASKS.iter().chain(["Kişi", "Person", "Sohbet", "Chat"].iter()) {
        text = text.replace(*mask, "\u{0}");
    }
    text.split('\u{0}').map(|p| p.chars().filter(|c| c.is_alphanumeric()).collect()).collect()
}

/// Every letter and digit that `off` masks is masked in `on` too: each readable piece of `on` stands inside one of `off`,
/// in order
fn nothing_new(off: &str, on: &str) -> bool {
    let old = readable(off);
    let (mut i, mut at) = (0, 0);
    for piece in readable(on).iter().filter(|x| !x.is_empty()) {
        loop {
            if i == old.len() {
                return false;
            }
            if let Some(k) = old[i][at..].find(piece.as_str()) {
                at += k + piece.len();
                break;
            }
            (i, at) = (i + 1, 0);
        }
    }
    true
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n
    }

    fn of<'a>(&mut self, all: &[&'a str]) -> &'a str {
        all[self.roll(all.len())]
    }

    /// a number of `n` digits that does not start with 0
    fn digits(&mut self, n: usize) -> String {
        let mut out = String::new();
        for i in 0..n {
            let d = if i == 0 { 1 + self.roll(9) } else { self.roll(10) };
            out.push(char::from(b'0' + d as u8));
        }
        out
    }
}

const SHARED: &[&str] = &[
    "https://maps.google.com/?q=41.0123,28.9765", "https://maps.app.goo.gl/AbCdEf123", "maps.app.goo.gl/XyZwVu",
    "41.0123 28.9765", "41.0123,28.9765", "41.0123, 28.9765", "41.0123 90.5321", "12.345678, 65.432109",
    "geo:41.0123,28.9765", "41.01° N, 28.97° E",
];

/// Numbers of every shape the other rules and the leak check know, whole and in parts
const NUMBERS: &[&str] = &[
    "0532 111 22 33", "+90 532 111 22 33", "05321112233", "(0212) 345 67 89", "0532.111.22.33", "07700 900123",
    "+44 20 7946 0123", "(202) 555-0147", "202-555-0147", "202.555.0147", "+1 202 555 0147", "10000000078",
    "TR33 0006 1005 1978 6457 8413 26", "GB82 WEST 1234 5698 7654 32", "4111 1111 1111 1111", "5550147", "555 01 47",
    "0532 11", "11 22 33", "+90 5", "0212 3", "123 45", "12 34 56 78", "3", "saat 18:30", "18:30", "120\n150\n180",
    "0532 111\n22 33",
];
const TYPED: &[&str] = &["Person ", "Kişi ", "Chat-", "Sohbet-", "Person-", "Kişi-"];
const WHOLE: &[&str] = &["05321112233", "+905321112233", "10000000078", "2025550147", "4111111111111111"];
const HIDDEN: &[char] = &['\u{200b}', '\u{200c}', '\u{ad}', '\u{301}'];

/// What stands next to a location: a number, a typed label with a number of 5 to 11 digits, or a number split over two
/// or three lines with a hidden character or a combining mark in it
fn beside(dice: &mut Dice) -> String {
    match dice.roll(4) {
        0 => {
            let word = dice.of(TYPED);
            let n = 5 + dice.roll(7);
            format!("{word}{}", dice.digits(n))
        }
        1 => {
            let whole: Vec<char> = dice.of(WHOLE).chars().collect();
            let lines = 2 + dice.roll(2);
            let mut cuts = Vec::new();
            for k in 1..lines {
                cuts.push(k * whole.len() / lines + dice.roll(2));
            }
            let hide = 1 + dice.roll(whole.len() - 1);
            let hidden = HIDDEN[dice.roll(HIDDEN.len())];
            let mut out = String::new();
            for (i, c) in whole.iter().enumerate() {
                if cuts.contains(&i) {
                    out.push('\n');
                } else if i > 0 && dice.roll(4) == 0 {
                    out.push(' ');
                }
                out.push(*c);
                if i + 1 == hide {
                    out.push(hidden);
                }
            }
            out
        }
        _ => dice.of(NUMBERS).to_string(),
    }
}

/// The texts of the comparison: those of the review first, then `n` built ones
fn shared_with_numbers(n: usize) -> Vec<(String, bool)> {
    let mut all: Vec<String> = ["Person 5550147\n41.0123 28.9765", "Kişi 5550147\n41.0123 28.9765", "41.0123 28.9765\nChat-5550147",
                                "https://maps.app.goo.gl/AbCdEf\n0532 111\u{200b}\n22 33", "0532 11\n41.0123 90.5321 11 22 33",
                                "saat 18:30 https://maps.app.goo.gl/AbCdEf", "https://maps.app.goo.gl/AbCdEf\n120\n150\n180",
                                "41.0123,28.9765,41.0124,28.9766"].iter().map(|x| x.to_string()).collect();
    let mut dice = Dice(56);
    for _ in 0..n {
        let p = dice.of(SHARED);
        let x = beside(&mut dice);
        let y = beside(&mut dice);
        all.push(match dice.roll(12) {
            0 => format!("{x} {p}"),
            1 => format!("{p} {x}"),
            2 | 3 => format!("{x}\n{p}"),
            4 | 5 => format!("{p}\n{x}"),
            6 | 7 => format!("{x}\n{p}\n{y}"),
            8 => format!("{x} {p} {y}"),
            9 => format!("{x}\n{p} {y}"),
            10 => format!("{p}\n{x}\n{y}"),
            _ => format!("{x}\n{y}\n{p}"),
        });
    }
    all.into_iter().map(|t| (t, false)).collect()
}

/// Through the public path, with the rule on, no letter or digit is readable that is masked with the rule off
fn nothing_new_is_readable(packs: &[&str]) {
    let inputs = shared_with_numbers(1500);
    wa2md_core::engine::location::off_for_test(true);
    let (phone_off, web_off) = masked(packs, &inputs);
    wa2md_core::engine::location::off_for_test(false);
    let (phone_on, web_on) = masked(packs, &inputs);
    let mut wrong = Vec::new();
    for (path, off, on) in [("phone path", &phone_off, &phone_on), ("tab round", &web_off, &web_on)] {
        assert_eq!((off.len(), on.len()), (inputs.len(), inputs.len()), "{path}");
        assert!(off != on, "{path}: the switch switches");
        for (input, (off, on)) in inputs.iter().zip(off.iter().zip(on.iter())) {
            if !nothing_new(off, on) {
                wrong.push(format!("{path}: {:?}\n    without {off:?}\n    with    {on:?}", input.0));
            }
        }
    }
    println!("{packs:?}: {} texts compared on the phone path and in a tab round", inputs.len());
    assert!(wrong.is_empty(), "{packs:?}: more is readable with the rule in {} of {}:\n{}", wrong.len(), 2 * inputs.len(),
            wrong[..wrong.len().min(40)].join("\n"));
}

#[test]
fn nothing_new_is_readable_with_the_rule_turkish() {
    nothing_new_is_readable(&["tr"]);
}

#[test]
fn nothing_new_is_readable_with_the_rule_english() {
    nothing_new_is_readable(&["en"]);
}

#[test]
fn nothing_new_is_readable_with_the_rule_both_packs() {
    nothing_new_is_readable(&["tr", "en"]);
}
