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

#[test]
fn ordinary_lines_stay_turkish() {
    stays("tr", &[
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
    ]);
}

#[test]
fn ordinary_lines_stay_english() {
    stays("en", &[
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
    ]);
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
