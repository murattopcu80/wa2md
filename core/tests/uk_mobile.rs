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
        ("beni 07700\u{a0}900123 den ara", "beni [phone] den ara"),
        ("Numaram 07700 900123 mi?", "Numaram [phone] mi?"),
        ("07700 900123 15:00 gibi ara", "[phone] 15:00 gibi ara"),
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
        "Tutar 77009001234 TL",
        "Sipariş no 17700900123",
        "Sipariş no SP-07700900123",
        "Takip #07700900123",
        "Kod A07700900123",
        "Fiyat 1,07700900123",
        "Oran 3.07700900123",
        "07700 900123,50 TL",
        "Tarih 07.12.2026 saat 11:30",
        "07-12-2026 1400 teslim",
        "Plaka 07 ABC 123",
        "No 0770090012",
        "No 077009001234",
        "07 700 90 01 23",
        "07700 90012 adet",
        "Parti 07700 9001234",
    ] {
        assert_eq!(masked(json!(["tr"]), text), text);
    }
}
