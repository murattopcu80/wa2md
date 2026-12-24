//! Issue #57: payment cards, IBANs in any writing, and identity, tax and account numbers after their keyword, on the path of
//! a phone export (`mask_chat`). The web path: tests/tab_options.rs. Invented numbers and public test numbers only.

use serde_json::{json, Value};

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

/// One message alone with the packs and the labels of one language
fn one(lang: &str, text: &str) -> String {
    assert!(call(json!({"op": "config", "lang": lang, "packs": [lang], "pinned": null, "missing": []}))["error"].is_null());
    let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": [{"s": "Naime Xandor", "l": text.split('\n').collect::<Vec<_>>()}],
                        "chat_no": 1, "code": null, "extra": null, "group": true, "no_media": true}));
    assert!(r["error"].is_null(), "{r}");
    r["msgs"][0]["parts"].as_array().unwrap().iter().filter_map(|p| p[1].as_str()).collect::<Vec<_>>().join("\n")
}

fn check(cases: &[(&str, &str, &str)]) {
    let wrong: Vec<String> = cases.iter().map(|(l, i, want)| (l, i, want, one(l, i))).filter(|(_, _, want, got)| **want != got)
        .map(|(l, i, want, got)| format!("{l} {i:?}\n    want {want:?}\n    got  {got:?}")).collect();
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

/// The guard, written before the rules: ordinary lines without a card, IBAN, identity, tax or account word, or with such a
/// word and an amount, are the same with and without them.
#[test]
fn ordinary_numbers_stay() {
    let en = [
        "order number 1234567890123456",
        "order #20261114 shipped",
        "order 41270863 is late",
        "barcode 5012345678900",
        "barcode 8691234567890 on the box",
        "tracking 1Z999AA10123456784",
        "tracking 123456789012345678",
        "tracking number 1234 5678 9012",
        "parcel 0034 5678 is here",
        "invoice INV-2026-004512",
        "invoice 2026-1204, 41 pallets",
        "price £1,250 or 1 250 000",
        "loads 250 300 1500 kg today, 200 300 4000 boxes",
        "1500 1600 1700 1800 for the four of them",
        "the years 2023 2024 2025 2026",
        "0800 123 4567 1234 is the account",
        "at 202 555 0147 kg",
        "version 10.4.1234 is out, build 2.14.1033",
        "coordinates 51.5074, -0.1278",
        "the 2026-11-14 date, 14:30 on 12/11/2026, 12.11.2026",
        "flight BA 2490 lands at 9:41",
        "VAT 20% on 1234567",
        "VAT is 1250 on 6250",
        "the account shows 1250 today",
        "the card costs 12 GBP",
        "account 2026 budget",
        "sort the 12-34-56 boxes",
        "tin 12345 boxes",
        "https://example.com/p/4111111111111111",
        "https://example.com/item?id=12345678901234567",
        "timestamp 1766582400000",
        "serial 356938035643809",
        "no12 vans here for us",
        "it is 2.5 km away, 60 mph",
        "room 214, floor 3, gate 41270863",
    ];
    let tr = [
        "sipariş no 412345678",
        "sipariş no 1234567890123456",
        "sipariş numarası 2026-1204-77",
        "barkod 8691234567890",
        "barkod 5012345678900 kutuda",
        "takip no 123456789012345678",
        "kargo takip 7340012345678",
        "fatura no ABC2026000001204",
        "irsaliye 41270863 geldi",
        "fiyat 1.250.000 TL",
        "1.250,50 TL ödendi",
        "1500 1600 1700 1800 olarak dört ödeme",
        "2023 2024 2025 2026 yılları",
        "14.11.2026 saat 14:30",
        "12/11/2026 ile 15/11/2026 arası",
        "05,10,15,20,25 ton",
        "45.000 TL, 24 ton yük",
        "hesap 1250000 TL",
        "hesap: 1.250.000",
        "toplam hesap 12500",
        "vergi 12500 TL",
        "kart ile 1250 TL ödedim 14.11.2026",
        "karton 8690123456789",
        "kimlik kartı 2 adet",
        "hesap 12 gün sonra kapanıyor",
        "parti 20261114 hazır",
        "3 palet, 2500 kg, 41 koli",
        "https://www.example.com/urun/4111111111111111",
        "https://www.example.com/p-41234567",
        "seri 356938035643809",
        "no12 araç geldi ya",
        "iban atar mısın",
        "2.14.1033 sürümü",
        "ilan 1234567890 yayında",
        "dorse 13,60 metre 2026 model",
    ];
    for (lang, lines) in [("en", &en[..]), ("tr", &tr[..])] {
        assert!(lines.len() >= 25);
        check(&lines.iter().map(|t| (lang, *t, *t)).collect::<Vec<_>>());
    }
}

#[test]
fn payment_cards_are_masked() {
    check(&[
        ("en", "Card number: 4111 1111 1111 1111", "Card number: [card]"),
        ("en", "card 5500-0000-0000-0004 expired", "card [card] expired"),
        ("en", "use 4111 1111 1111 1111 please", "use [card] please"),
        ("en", "use 4111 1111 1111 1112 please", "use [card] please"),
        ("en", "it is 3782 822463 10005, thanks", "it is [card], thanks"),
        ("en", "3782-822463-10005", "[card]"),
        ("en", "it was 6759 6498 2643 8453 123", "it was [card]"),
        ("en", "it is 4111111111111111", "it is [card]"),
        ("en", "my credit card is 1234567890123456 and it works", "my credit card is [card] and it works"),
        ("en", "visa 4111 1111 1111 1111 12/27 123", "visa [card]"),
        ("en", "my card\n4222222222222", "my card\n[card]"),
        ("tr", "Kart no: 4111 1111 1111 1111", "Kart no: [kart]"),
        ("tr", "kart numaram 4111-1111-1111-1111 yaz", "kart numaram [kart] yaz"),
        ("tr", "kartım 1234567890123", "kartım [kart]"),
        ("tr", "KREDİ KARTI 5500 0000 0000 0004 olan", "KREDİ KARTI [kart] olan"),
        ("tr", "bunu kullan 9792 0300 0000 0000", "bunu kullan [kart]"),
        ("tr", "kart 4111 1111 1111 1111 1500 TL çek", "kart [kart] 1500 TL çek"),
        ("tr", "card number 4111 1111 1111 1111", "card number [kart]"),
    ]);
}

/// A mistyped digit makes no card readable: every digit of the number replaced by every other one.
#[test]
fn no_check_digit_shows_a_card() {
    let card: Vec<char> = "4111 1111 1111 1111".chars().collect();
    for i in (0..card.len()).filter(|i| card[*i] != ' ') {
        for d in '1'..='9' {
            let mut c = card.clone();
            c[i] = d;
            let c: String = c.into_iter().collect();
            assert_eq!(one("en", &format!("take {c} now")), "take [card] now", "{c}");
        }
    }
}

#[test]
fn ibans_are_masked_in_any_writing() {
    check(&[
        ("en", "IBAN: de89370400440532013000", "IBAN: [iban]"),
        ("en", "IBAN: NL91-ABNA-0417-1643-00", "IBAN: [iban]"),
        ("en", "IBAN: DE90370400440532013000", "IBAN: [iban]"),
        ("en", "send it to gb82 west 1234 5698 7654 32 today", "send it to [iban] today"),
        ("en", "send it to GB82-WEST-1234-5698-7654-33 today", "send it to [iban] today"),
        ("en", "ref DE89 3704 0044 0532 0130 01", "ref [iban]"),
        ("en", "my iban is DE89 3704 0044 0532 0130 0 sorry", "my iban is [iban] sorry"),
        ("en", "NL91ABNA0417164301 and FR14 2004 1010 0505 0001 3M02 607", "[iban] and [iban]"),
        ("tr", "IBAN: de89370400440532013000", "IBAN: [iban]"),
        ("tr", "IBAN'ım TR33 0006 1005 1978 6457 8413 2", "IBAN'ım [iban]"),
        ("tr", "iban 33 0006 1005 1978 6457 8413 26", "iban [iban]"),
        ("tr", "tr33-0006 1005 1978-6457 8413-26 gönder", "[iban] gönder"),
        // 32 characters or more in one word: the older rule for long secrets is first
        ("tr", "tr33-0006-1005-1978-6457-8413-26 gönder", "[parola] gönder"),
        ("tr", "iban\nnl91-abna-0417-1643-00 1500 TL", "iban\n[iban] 1500 TL"),
    ]);
}

#[test]
fn numbers_after_their_keyword_are_masked() {
    check(&[
        ("en", "SSN: 536-22-8145", "SSN: [national-id]"),
        ("en", "EIN: 12-3456789", "EIN: [number]"),
        ("en", "ITIN: 912-70-1234", "ITIN: [number]"),
        ("en", "UTR: 2234567890", "UTR: [number]"),
        ("en", "VAT number: GB 123 4567 27", "VAT number: [number]"),
        ("en", "VAT number: DE136695976", "VAT number: [number]"),
        ("en", "Vergi no: 1234567890", "Vergi no: [number]"),
        ("en", "ID number: 10000000078", "ID number: [national-id]"),
        ("en", "TC kimlik no: 100 000 000 78", "TC kimlik no: [national-id]"),
        ("en", "National Insurance number: AB 12 34 56 C", "National Insurance number: [national-id]"),
        ("en", "Sort code: 12-34-56", "Sort code: [number]"),
        ("en", "Account number: 41270863", "Account number: [number]"),
        ("en", "my ssn is 536 22 8145 ok", "my ssn is [national-id] ok"),
        ("en", "ni number ab123456c", "ni number [national-id]"),
        ("en", "my account number for the rent is 41270863 thanks", "my account number for the rent is [number] thanks"),
        ("en", "account number 41270863 1500 GBP", "account number [number] 1500 GBP"),
        ("en", "tax id 12-3456789, passport no U12345678", "tax id [number], passport no [national-id]"),
        ("en", "Account number:\n41270863", "Account number:\n[number]"),
        ("en", "sort code\n12-34-56\n41270863 boxes", "sort code\n[number]\n41270863 boxes"),
        ("en", "the account number is new\n41270863 boxes", "the account number is new\n41270863 boxes"),
        ("tr", "SSN: 536-22-8145", "SSN: [tckn]"),
        ("tr", "Vergi no: 1234567890", "Vergi no: [no]"),
        ("tr", "TC kimlik no: 100 000 000 78", "TC kimlik no: [tckn]"),
        ("tr", "T.C. KİMLİK NO 100-000-000-78", "T.C. KİMLİK NO [tckn]"),
        ("tr", "tc 100 000 000 78 kayıt", "tc [tckn] kayıt"),
        ("tr", "vergi numaramız 123 456 7890", "vergi numaramız [no]"),
        ("tr", "VKN 1234567890'dan kes", "VKN [no]'dan kes"),
        ("tr", "vergi no 1234567890 34 ABC 123 plaka", "vergi no [no] [plaka] plaka"),
        ("tr", "hesap no 12345678 1500 TL yatır", "hesap no [no] 1500 TL yatır"),
        ("tr", "Hesap numarası: 1234-5678901", "Hesap numarası: [no]"),
        ("tr", "hesap no 41270863numaralı", "hesap no [no]numaralı"),
        ("tr", "pasaport no: U 12345678", "pasaport no: [tckn]"),
        ("tr", "Sort code: 12-34-56", "Sort code: [no]"),
    ]);
}

/// The number goes, what stands around it is masked by its own rule as before: a phone, an e-mail address, a name between
/// the keyword and the number.
#[test]
fn the_neighbours_of_a_number_keep_their_masks() {
    check(&[
        ("en", "account number 41270863, call 07700 900123", "account number [number], call [phone]"),
        ("en", "account no 12ab@example.com", "account no [email]"),
        ("en", "id number 1234567.brin@example.com", "id number [email]"),
        ("tr", "hesap no 12345678 0532 111 22 33", "hesap no [no]"),
        ("tr", "hesap no 0532 111 22 33", "hesap no [telefon]"),
        ("tr", "hesap no TR33 0006 1005 1978 6457 8413 26", "hesap no [iban]"),
        ("tr", "hesap no Naime Xandor 12345678", "hesap no Kişi 1 [no]"),
    ]);
}
