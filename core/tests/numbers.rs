//! Issue #57: payment cards, IBANs in any writing, and identity, tax and account numbers after their keyword, on the path of
//! a phone export (`mask_chat`). The web path: tests/tab_options.rs. Invented numbers and public test numbers only.

use serde_json::{json, Value};

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

/// The messages of one chat, each masked (its lines joined again), with the packs `packs` (`tr`, `en`, `tr+en`)
fn chat(packs: &str, texts: &[String]) -> Vec<String> {
    let codes: Vec<&str> = packs.split('+').collect();
    assert!(call(json!({"op": "config", "lang": codes[0], "packs": codes, "pinned": null, "missing": []}))["error"].is_null());
    let msgs: Vec<Value> = texts.iter().map(|t| json!({"s": "Naime Xandor", "l": t.split('\n').collect::<Vec<_>>()})).collect();
    let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "code": null, "extra": null, "group": true,
                        "no_media": true}));
    assert!(r["error"].is_null(), "{r}");
    r["msgs"].as_array().unwrap().iter()
        .map(|m| m["parts"].as_array().unwrap().iter().filter_map(|p| p[1].as_str()).collect::<Vec<_>>().join("\n")).collect()
}

/// One message alone with the packs and the labels of one language
fn one(lang: &str, text: &str) -> String {
    chat(lang, &[text.to_string()]).remove(0)
}

fn check(cases: &[(&str, &str, &str)]) {
    let wrong: Vec<String> = cases.iter().map(|(l, i, want)| (l, i, want, one(l, i))).filter(|(_, _, want, got)| **want != got)
        .map(|(l, i, want, got)| format!("{l} {i:?}\n    want {want:?}\n    got  {got:?}")).collect();
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

/// The guard, written before the rules: ordinary lines without a card, IBAN, identity, tax or account word, or with such a
/// word and an amount, are the same with and without them.
const ORDINARY_EN: &[&str] = &[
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

const ORDINARY_TR: &[&str] = &[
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

#[test]
fn ordinary_numbers_stay() {
    for (lang, lines) in [("en", ORDINARY_EN), ("tr", ORDINARY_TR)] {
        assert!(lines.len() >= 25);
        check(&lines.iter().map(|t| (lang, *t, *t)).collect::<Vec<_>>());
    }
}

const CARDS: &[(&str, &str, &str)] = &[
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
        ("tr", "kart 4111 1111 1111 1111 1500 TL çek", "kart [kart] TL çek"),
        ("tr", "card number 4111 1111 1111 1111", "card number [kart]"),
];

#[test]
fn payment_cards_are_masked() {
    check(CARDS);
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

const IBANS: &[(&str, &str, &str)] = &[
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
        ("tr", "iban\nnl91-abna-0417-1643-00 1500 TL", "iban\n[iban] TL"),
];

#[test]
fn ibans_are_masked_in_any_writing() {
    check(IBANS);
}

const NAMED: &[(&str, &str, &str)] = &[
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
        ("en", "account number 41270863 1500 GBP", "account number [number] GBP"),
        ("en", "tax id 12-3456789, passport no U12345678", "tax id [number], passport no [national-id]"),
        ("en", "Account number:\n41270863", "Account number:\n[number]"),
        ("en", "sort code\n12-34-56\n41270863 boxes", "sort code\n[number]\n[number] boxes"),
        ("en", "the account number is new\n41270863 boxes", "the account number is new\n41270863 boxes"),
        ("tr", "SSN: 536-22-8145", "SSN: [tckn]"),
        ("tr", "Vergi no: 1234567890", "Vergi no: [no]"),
        ("tr", "TC kimlik no: 100 000 000 78", "TC kimlik no: [tckn]"),
        ("tr", "T.C. KİMLİK NO 100-000-000-78", "T.C. KİMLİK NO [tckn]"),
        ("tr", "tc 100 000 000 78 kayıt", "tc [tckn] kayıt"),
        ("tr", "vergi numaramız 123 456 7890", "vergi numaramız [no]"),
        ("tr", "VKN 1234567890'dan kes", "VKN [no]'dan kes"),
        ("tr", "vergi no 1234567890 34 ABC 123 plaka", "vergi no [no] [plaka] plaka"),
        ("tr", "hesap no 12345678 1500 TL yatır", "hesap no [no] TL yatır"),
        ("tr", "Hesap numarası: 1234-5678901", "Hesap numarası: [no]"),
        ("tr", "hesap no 41270863numaralı", "hesap no [no]numaralı"),
        ("tr", "pasaport no: U 12345678", "pasaport no: [tckn]"),
        ("tr", "Sort code: 12-34-56", "Sort code: [no]"),
];

#[test]
fn numbers_after_their_keyword_are_masked() {
    check(NAMED);
}

/// The number goes, what stands around it is masked by its own rule as before: a phone, an e-mail address, a name between
/// the keyword and the number.
const NEIGHBOURS: &[(&str, &str, &str)] = &[
        ("en", "account number 41270863, call 07700 900123", "account number [number], call [phone]"),
        ("en", "account no 12ab@example.com", "account no [email]"),
        ("en", "id number 1234567.brin@example.com", "id number [email]"),
        ("tr", "hesap no 12345678 0532 111 22 33", "hesap no [no]"),
        ("tr", "hesap no 0532 111 22 33", "hesap no [telefon]"),
        ("tr", "hesap no TR33 0006 1005 1978 6457 8413 26", "hesap no [iban]"),
        ("tr", "hesap no Naime Xandor 12345678", "hesap no Kişi 1 [no]"),
];

#[test]
fn the_neighbours_of_a_number_keep_their_masks() {
    check(NEIGHBOURS);
}

// ---------------------------------------------------------------- review round 1: nothing is masked less
/// The lines of the review, findings 1 to 5 (the two of finding 3 are a number split over two lines)
const REVIEW: &[&str] = &[
    "Kargo 7340 1234 5678 0532 111 22 33",
    "iban atar mısın 34 ABC 123 0532 111 22 33",
    "TC kimlik no: 100 000\n000 78",
    "hesap no 0532 111\n22 33",
    "hesap no 12345678 1234 5678 9012 3456 7890 1234 5678 0532 111 22 33",
    "instagram.com/kart.4111111111111111.naime",
];

fn cv(s: &str) -> Vec<char> {
    s.chars().collect()
}

/// The labels of both packs and of the web path, for `plain::subs`
fn shapes() -> wa2md_core::plain::LabelShapes {
    let marks = ["[telefon]", "[firma]", "[yol]", "[e-posta]", "[kullanıcı]", "[parola]", "[kod]", "[iban]", "[tckn]", "[plaka]", "[kart]",
                 "[no]", "[phone]", "[company]", "[path]", "[email]", "[user]", "[password]", "[code]", "[national-id]", "[plate]",
                 "[card]", "[number]", "[ad]", "[başlık]", "[gizlendi]"];
    wa2md_core::plain::LabelShapes { words: ["Kişi", "Sohbet", "Person", "Chat"].iter().map(|w| cv(w)).collect(),
                                     marks: marks.iter().map(|m| cv(m)).collect() }
}

/// The letters and digits of `text` that `out` does not show: the places of `plain::subs`, the engine's own way from a
/// masked text back to the places of its source.
fn hidden(text: &str, out: &str, shapes: &wa2md_core::plain::LabelShapes) -> Vec<bool> {
    let c = cv(text);
    let mut gone = vec![false; c.len()];
    for x in wa2md_core::plain::subs(&c, &cv(out), shapes) {
        for i in x.st..x.en.min(c.len()) {
            gone[i] = c[i].is_alphanumeric();
        }
    }
    gone
}

/// What `with` (the number rules on) shows of `text` although `without` (the rules off) hides it
fn shown_again(text: &str, without: &str, with: &str, shapes: &wa2md_core::plain::LabelShapes) -> Option<String> {
    let (was, now) = (hidden(text, without, shapes), hidden(text, with, shapes));
    let c = cv(text);
    let again: String = (0..c.len()).filter(|i| was[*i] && !now[*i]).map(|i| c[i]).collect();
    if again.is_empty() { None } else { Some(format!("{text:?}\n    off {without:?}\n    on  {with:?}\n    shown again: {again:?}")) }
}

/// A card-like run, an IBAN-like run or a keyword with its value; the last ones are a keyword alone, so that what stands
/// next to it is its value
const NUMBERS: &[&str] = &[
    "4111 1111 1111 1111", "5500-0000-0000-0004", "4111111111111111", "3782 822463 10005", "7340 1234 5678",
    "TR33 0006 1005 1978 6457 8413 26", "tr330006100519786457841326", "DE89 3704 0044 0532 0130 00", "NL91-ABNA-0417-1643-00",
    "TR 33 0006 1005 1978 6457 8413 26",
    "hesap no 12345678", "TC kimlik no: 100 000 000 78", "vergi no 1234567890", "iban 33 0006 1005 1978 6457 8413 26",
    "kart no 1234567890123", "account number 41270863", "SSN: 536-22-8145", "sort code 12-34-56", "passport no U12345678",
    "iban atar mısın", "kart", "hesap no", "TC kimlik no:", "account number",
];

/// What stands next to it: every phone shape of the two packs, plates, an identity number, profile links with a handle,
/// e-mail addresses, and short numbers that no rule masks
const NEXT: &[&str] = &[
    "0532 111 22 33", "05321112233", "(0532) 111 22 33", "+90 532 111 22 33", "0090 532 111 22 33", "90 532 111 22 33",
    "0 532 111 2233", "0532 111 2233", "0212 444 55 66", "(322) 444 55 66", "0850 222 33 44", "532 111 22 33", "tel 5321112233",
    "+905321112233", "+44 7700 900123", "0044 7700 900123",
    "07700 900123", "07700 900 123", "01632 96012", "0161 496 0123", "0800 123456", "020 7946 0123", "07700900123",
    "(202) 555-0147", "1 (202) 555 0147", "202-555-0147", "1-202-555-0147", "202.555.0147", "call 202 555 0147",
    "call 2025550147", "0161 496 0123 ext 12", "+1 202 555 0147",
    "34 ABC 123", "06 AB 1234", "10000000078",
    "instagram.com/naime.xandor61", "https://www.instagram.com/kart.4111111111111111.naime", "wa.me/905321112233",
    "https://example.com/p/41234567",
    "naime.xandor@example.com", "4111.1111@example.com",
    "0532", "2024", "22 33", "1500 TL", "7",
];

/// A number and what stands next to it: before, after, in brackets, glued with punctuation, across a line break, and
/// with the line break inside either of them.
fn arranged(n: &str, x: &str) -> Vec<String> {
    let mut out = vec![format!("{n} {x}"), format!("{x} {n}"), format!("({n}) {x}"), format!("{n} ({x})"), format!("({x}) {n}"),
                       format!("{x} ({n})"), format!("({n} {x})"), format!("[{x}] {n}"), format!("{n}\n{x}"), format!("{x}\n{n}")];
    for sep in [",", "-", "/", ":", ".", ", "] {
        out.push(format!("{n}{sep}{x}"));
        out.push(format!("{x}{sep}{n}"));
    }
    // the line break at the last and at the first space of each
    for (a, b) in [(n, x), (x, n)] {
        for cut in [a.rfind(' '), a.find(' ')].into_iter().flatten() {
            let broken = format!("{}\n{}", &a[..cut], &a[cut + 1..]);
            out.extend([broken.clone(), format!("{broken} {b}"), format!("{b} {broken}"), format!("{b}\n{broken}"), format!("{broken}\n{b}")]);
        }
    }
    out
}

/// Every text of the invariant: the lines of the review, every guard and measurement line of this file, and the generated set
fn invariant_texts() -> Vec<String> {
    let mut all: Vec<String> = REVIEW.iter().chain(ORDINARY_EN).chain(ORDINARY_TR).map(|t| t.to_string()).collect();
    all.extend(CARDS.iter().chain(IBANS).chain(NEIGHBOURS).chain(NAMED).chain(AMOUNTS).map(|c| c.1.to_string()));
    for n in NUMBERS {
        for x in NEXT {
            all.extend(arranged(*n, *x));
        }
    }
    all.sort();
    all.dedup();
    all
}

/// THE INVARIANT (review round 1): with the number rules on, every letter and digit that is masked with them off is
/// still masked. The same engine in one binary, the rules switched off by their test hook; each text is a message of
/// its own, masked both ways with the packs tr, en and tr+en.
#[test]
fn nothing_is_masked_less() {
    let (texts, shapes) = (invariant_texts(), shapes());
    assert!(texts.len() > 10_000, "{}", texts.len());
    let (mut wrong, mut n) = (Vec::new(), 0);
    for packs in ["tr", "en", "tr+en"] {
        for part in texts.chunks(1000) {
            wa2md_core::engine::numbers::off_for_test(true);
            let without = chat(packs, part);
            wa2md_core::engine::numbers::off_for_test(false);
            let with = chat(packs, part);
            for (t, (a, b)) in part.iter().zip(without.iter().zip(&with)) {
                n += 1;
                wrong.extend(shown_again(t, a, b, &shapes).map(|w| format!("{packs} {w}")));
            }
        }
    }
    println!("nothing_is_masked_less: {n} texts compared, {} show more", wrong.len());
    assert!(wrong.is_empty(), "{} of {n} texts show more with the number rules:\n{}", wrong.len(), wrong[..wrong.len().min(60)].join("\n"));
}

/// A round of the web path (`tab_round`) with these texts as messages of one sender in a group of five -> per message its
/// parts joined; `None` when the round shows nothing at all
fn tab(texts: &[String]) -> Option<Vec<String>> {
    let who = ["Naime Xandor", "Pelin Sönmez", "Vexlar Zorblat", "Tavro Kaplo", "Qwyrtle Dorn"];
    let rows: Vec<Value> = who.iter().map(|w| (*w, "selam".to_string())).chain(texts.iter().map(|t| (who[0], t.clone()))).enumerate()
        .map(|(i, (w, t))| {
            let (h, m) = (10 + i / 60, i % 60);
            json!({"id": format!("3EB0{i:012}"), "system": null, "out": false, "stamp": format!("[{h}:{m:02}, 20.12.2026] {w}: "),
                   "meta": format!("{h}:{m:02}"), "author": w, "text": t, "quote": null, "deleted": false, "forwarded": false,
                   "media": [], "divider": null})
        }).collect();
    let r = call(json!({"op": "tab_round", "rows": rows, "chat": "Lale Craft", "today": "2026-12-21", "lang": "tr", "packs": null,
                        "opts": {}, "select": {}}));
    assert!(r["error"].is_null(), "{r}");
    if r["state"] != "new" {
        return None;
    }
    let msgs = r["chat"]["msgs"].as_array().unwrap();
    assert_eq!(msgs.len(), 5 + texts.len(), "{r}");
    Some(msgs[5..].iter().map(|m| m["parts"].as_array().unwrap().iter().filter_map(|p| p[1].as_str()).collect::<Vec<_>>().join("\n")).collect())
}

/// The same invariant on the web path, where the leak check masks every digit run of seven digits or more that the
/// engine left, also over a line break (finding 3): a label of the number rules must not end such a run and leave a
/// piece of it readable. A round that shows nothing counts as all masked.
#[test]
fn nothing_is_masked_less_in_the_tab() {
    let (texts, shapes) = (invariant_texts(), shapes());
    let (mut wrong, mut n) = (Vec::new(), 0);
    let both = |part: &[String]| {
        wa2md_core::engine::numbers::off_for_test(true);
        let without = tab(part);
        wa2md_core::engine::numbers::off_for_test(false);
        (without, tab(part))
    };
    for part in texts.chunks(400) {
        let pairs: Vec<(Option<String>, Option<String>)> = match both(part) {
            (Some(a), Some(b)) => a.into_iter().map(Some).zip(b.into_iter().map(Some)).collect(),
            // a round that was refused as a whole: every message in a round of its own
            _ => part.iter().map(|t| {
                let (a, b) = both(std::slice::from_ref(t));
                (a.map(|mut x| x.remove(0)), b.map(|mut x| x.remove(0)))
            }).collect(),
        };
        for (t, (a, b)) in part.iter().zip(pairs) {
            n += 1;
            let (a, b) = (a.unwrap_or_default(), b.unwrap_or_default());
            wrong.extend(shown_again(t, &a, &b, &shapes));
        }
    }
    println!("nothing_is_masked_less_in_the_tab: {n} texts compared, {} show more", wrong.len());
    assert!(wrong.is_empty(), "{} of {n} texts show more with the number rules:\n{}", wrong.len(), wrong[..wrong.len().min(60)].join("\n"));
}

/// No digit of the text is left, and none of these words
fn all_gone(lang: &str, text: &str, words: &[&str]) {
    let out = one(lang, text);
    assert!(!out.chars().any(|c| c.is_ascii_digit()) && !words.iter().any(|w| out.contains(w)), "{lang} {text:?} -> {out:?}");
}

/// Finding 1: a card does not end inside a phone
#[test]
fn a_card_does_not_cut_a_phone() {
    for lang in ["tr", "tr+en"] {
        all_gone(lang, REVIEW[0], &[]);
        all_gone(lang, "7340 1234 5678 0532 111 22 33 numaralı kargo", &[]);
    }
}

/// Finding 2: the value of the word IBAN does not start in a plate or a phone and leave the rest
#[test]
fn an_iban_word_does_not_cut_a_plate_or_a_phone() {
    for lang in ["tr", "tr+en"] {
        all_gone(lang, REVIEW[1], &["ABC"]);
        all_gone(lang, "iban 34 ABC 123", &["ABC"]);
    }
    assert_eq!(one("tr", "iban 0532 111 22 33"), "iban [telefon]");
}

/// Finding 4: a long value does not end inside the phone that follows it
#[test]
fn a_long_value_does_not_cut_a_phone() {
    for lang in ["tr", "tr+en"] {
        all_gone(lang, REVIEW[4], &[]);
    }
}

/// Finding 5: a profile link is one mask, whatever words and digits its handle holds
#[test]
fn a_keyword_in_a_profile_link_changes_nothing() {
    for link in [REVIEW[5], "https://www.instagram.com/kart.4111111111111111.naime", "instagram.com/hesap.no.12345678.naime"] {
        wa2md_core::engine::numbers::off_for_test(true);
        let without = one("tr", link);
        wa2md_core::engine::numbers::off_for_test(false);
        assert_eq!(one("tr", link), without, "{link}");
        assert!(!without.contains("naime") && !without.chars().any(|c| c.is_ascii_digit()), "{link} -> {without}");
    }
}

/// Finding 3 on the path of a phone export: the number goes on in the next line of the message
#[test]
fn a_number_goes_on_in_the_next_line() {
    for text in [REVIEW[2], REVIEW[3], "hesap no 0532 111\n22 33 tamam", "4111 1111 1111 1111\n22 33"] {
        all_gone("tr", text, &[]);
    }
    assert_eq!(one("tr", "hesap no 12345678\ntamam 22 33"), "hesap no [no]\ntamam 22 33");
}

/// Finding 3 on the web path: no piece of a number split over two lines is left
#[test]
fn a_number_goes_on_in_the_next_line_in_the_tab() {
    for text in [REVIEW[2], REVIEW[3], "hesap no 0532 111\n22 33 tamam", "4111 1111 1111 1111\n22 33"] {
        let out = tab(&[text.to_string()]).expect("a round").remove(0);
        assert!(!out.chars().any(|c| c.is_ascii_digit()), "{text:?} -> {out:?}");
    }
}

/// Finding 6: an amount with its currency or unit after a keyword is no number of that keyword. A number of eight digits
/// or more in one piece is masked also before a unit.
const AMOUNTS: &[(&str, &str, &str)] = &[
    ("tr", "hesap numarasına 25.000 TL attım", "hesap numarasına 25.000 TL attım"),
    ("tr", "pasaport için 11.500 TL", "pasaport için 11.500 TL"),
    ("tr", "hesap no 12 500 TL", "hesap no 12 500 TL"),
    ("en", "account number 25 000 GBP paid", "account number 25 000 GBP paid"),
    ("en", "passport renewal 11 500 USD", "passport renewal 11 500 USD"),
    ("tr", "hesap no 12345678 TL olarak", "hesap no [no] TL olarak"),
    ("tr", "hesap no 1234 5678 yatır", "hesap no [no] yatır"),
    ("en", "account number 41270863 GBP", "account number [number] GBP"),
];

#[test]
fn an_amount_after_a_keyword_stays() {
    check(AMOUNTS);
}

/// Not blocking in the review: an IBAN written with spaces after its country code is one label; an initial after a
/// number stays with the name.
#[test]
fn an_iban_in_groups_is_one_label_and_an_initial_stays() {
    check(&[
        ("tr", "TR 33 0006 1005 1978 6457 8413 26", "[iban]"),
        ("en", "pay to GB 82 WEST 1234 5698 7654 32 please", "pay to [iban] please"),
    ]);
    let out = one("tr", "hesap no 12345678 A. Yılmaz");
    assert!(out.starts_with("hesap no [no] ") && !out.contains("[no]."), "{out}");
}
