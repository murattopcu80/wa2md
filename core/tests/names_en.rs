//! English names that stayed readable and the company label (issue #5). Invented names and lines only.

use serde_json::{json, Value};

const EN: &[&str] = &["en"];
const MIXED: &[&str] = &["tr", "en"];

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

/// A group chat of two senders (labels 1 and 2) and then these texts, masked
fn chat(packs: &[&str], texts: &[&str]) -> Vec<String> {
    chat_of(packs, ["Harriet Plimm", "Zorbek Tuvaq"], texts)
}

fn chat_of(packs: &[&str], who: [&str; 2], texts: &[&str]) -> Vec<String> {
    assert!(call(json!({"op": "config", "lang": "en", "packs": packs, "pinned": null, "missing": []}))["error"].is_null());
    let msgs: Vec<Value> = who.iter().map(|s| (*s, "hello there")).chain(texts.iter().enumerate().map(|(i, t)| (who[i % 2], *t)))
        .map(|(s, t)| json!({"s": s, "p": [["text", t]]})).collect();
    let r = call(json!({"op": "mask_chat", "chat": "Freight Desk", "msgs": msgs, "chat_no": 1, "code": null, "extra": null,
                        "group": true, "no_media": true}));
    assert!(r["error"].is_null(), "{r}");
    r["msgs"].as_array().unwrap().iter().skip(2).map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect()
}

/// Every text alone in its chat
fn check(packs: &[&str], cases: &[(&str, &str)]) {
    let wrong: Vec<String> = cases.iter().map(|(i, want)| (i, want, chat(packs, &[i]).remove(0))).filter(|(_, want, got)| **want != got)
        .map(|(i, want, got)| format!("{i:?}\n    want {want:?}\n    got  {got:?}")).collect();
    assert!(wrong.is_empty(), "{packs:?}, {} of {}:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

fn stay(packs: &[&str], texts: &[&str]) {
    check(packs, &texts.iter().map(|t| (*t, *t)).collect::<Vec<_>>());
}

// ---- an initial before a surname

#[test]
fn an_initial_before_a_surname_of_no_list_is_one_person() {
    let cases = [
        ("I spoke with J. Zabrowski yesterday", "I spoke with Person 3 yesterday"),
        ("J. Zabrowski signed the form", "Person 3 signed the form"),
        ("the van belongs to K. Zorvelt, not to us", "the van belongs to Person 3, not to us"),
        ("we have J. Zabrowski's keys", "we have Person 3's keys"),
        ("I spoke with J. Smith yesterday", "I spoke with Person 3 yesterday"),
    ];
    check(EN, &cases);
    check(MIXED, &cases);
}

/// Review of issue #5: 'J. Zabrowski' and 'j. Zabrowski' are one person
#[test]
fn an_initial_in_lower_case_gives_the_same_label() {
    for packs in [EN, MIXED] {
        assert_eq!(chat(packs, &["J. Zabrowski signed the form", "I saw j. Zabrowski yesterday", "ask j. Zorvelt about it"]),
                   ["Person 3 signed the form", "I saw Person 3 yesterday", "ask Person 4 about it"], "{packs:?}");
    }
}

#[test]
fn a_letter_at_the_end_of_a_sentence_is_no_initial() {
    let texts = ["That is plan B. Then we go home", "He needs vitamin C. Tomorrow we ask", "It is option A. Invoices follow",
                 "Take exit B. Texas is far", "it is option a. Invoices follow", "the load is 5 t. Invoices follow"];
    stay(EN, &texts);
    stay(MIXED, &texts);
}

// ---- a name that is an ordinary word too, joined to a name

#[test]
fn a_word_name_joined_to_a_name_is_masked_at_the_start_of_a_sentence() {
    let cases = [
        ("Pat and Chris both said yes", "Person 3 and Person 4 both said yes"),
        ("Grace & Emily will be late", "Person 3 & Person 4 will be late"),
        ("All set. Mark and Emily will bring it", "All set. Person 3 and Person 4 will bring it"),
        // the name of a participant
        ("Pat and Harriet both said yes", "Person 3 and Person 1 both said yes"),
    ];
    check(EN, &cases);
    check(MIXED, &cases);
}

#[test]
fn a_word_name_without_a_name_next_to_it_stays_at_the_start_of_a_sentence() {
    let texts = ["Mark the date on the calendar", "Will you come?", "Hope and pray", "Hope and patience help",
                 "Will and testament are ready", "Mark and send it"];
    stay(EN, &texts);
    stay(MIXED, &texts);
}

// ---- an English name that is an everyday Turkish word

#[test]
fn a_name_that_is_a_turkish_word_is_masked_before_an_english_verb() {
    check(MIXED, &[
        ("Ben said he would be late", "Person 3 said he would be late"),
        ("Ben will bring the keys", "Person 3 will bring the keys"),
        ("Ben is late again", "Person 3 is late again"),
        ("Ben has the keys", "Person 3 has the keys"),
        ("Ben isn't coming", "Person 3 isn't coming"),
        ("Kim was here", "Person 3 was here"),
        ("OK. Ben called me", "OK. Person 3 called me"),
        ("Ben and Emily came", "Person 3 and Person 4 came"),
    ]);
    // the chat of the issue
    assert_eq!(chat(MIXED, &["tamam, ben hazırlanıyorum, sen de gel", "Ben said he would be late", "Ben hazırım"]),
               ["tamam, ben hazırlanıyorum, sen de gel", "Person 3 said he would be late", "Ben hazırım"]);
    // also where Turkish prevails: the evidence is in the sentence
    let mut texts = vec!["merhaba abi nasılsın", "iyiyim sen nasılsın", "akşam gelir misin", "tamam geliyorum", "yarın saat kaçta",
                         "bilmiyorum daha sonra yazarım", "evet olur", "sağol abi", "tamam sonra bakarız", "bu akşam evdeyim",
                         "yarın gelmiyorum abi", "tamam görüşürüz", "dün Ben söyledim"];
    texts.push("Ben said he would be late");
    let got = chat(MIXED, &texts);
    assert_eq!(got[..13], texts[..13]);
    assert_eq!(got[13], "Person 3 said he would be late");
}

#[test]
fn the_turkish_word_stays() {
    stay(MIXED, &["tamam, ben hazırlanıyorum", "Ben hazırım", "Ben is yerindeyim", "Ben Zorvelt'i gördüm", "Kim geldi",
                  "ben said he would", "Ana kapıdan gir", "Ben de geliyorum"]);
}

// ---- the company label

#[test]
fn the_company_label_covers_the_trade_name_up_to_its_legal_form() {
    let cases = [
        ("send it to Quillfield Haulage Ltd", "send it to [company] Ltd"),
        ("send it to Quillfield Ltd", "send it to [company] Ltd"),
        ("we got the contract with Redwood Holdings Inc. today", "we got the contract with [company] Inc. today"),
        ("Blue Fern Freight Services Limited called", "[company] Limited called"),
        ("we work for Quillfield Trading Co. Ltd now", "we work for [company] Ltd now"),
        // without a legal form as before
        ("Ordway Freight called", "[company] Freight called"),
    ];
    check(EN, &cases);
    // in a chat of both languages the lower-case words before the name join it, as before: they can be names
    check(MIXED, &[
        ("send it to Quillfield Haulage Ltd", "[company] Ltd"),
        ("send it to Quillfield Ltd", "[company] Ltd"),
        ("we got the contract with Redwood Holdings Inc. today", "[company] Inc. today"),
        ("Blue Fern Freight Services Limited called", "[company] Limited called"),
        ("we work for Quillfield Trading Co. Ltd now", "we work for [company] Ltd now"),
        ("Ordway Freight called", "[company] Freight called"),
    ]);
}

/// Review of issue #5: the chain ended at the first common English word, and every name left of it was readable
#[test]
fn a_name_left_of_a_trade_name_stays_masked_in_a_chat_of_both_languages() {
    check(MIXED, &[
        ("ask deniz about Quillfield Haulage Ltd", "[company] Ltd"),
        ("ask umut about Quillfield Haulage Ltd", "[company] Ltd"),
        ("ask mark about Quillfield Haulage Ltd", "[company] Ltd"),
        ("ask zorvan about Quillfield Haulage Ltd", "[company] Ltd"),
        ("kowalczyk works at Quillfield Ltd", "[company] Ltd"),
        ("zelvo service Dortel Nakliyat Ltd Şti geldi", "[company] Nakliyat Ltd Şti geldi"),
        ("send it to green valley Foods Ltd", "[company] Ltd"),
    ]);
}

/// The words of a masked text that can be read, with their number: all but the labels. Letters glued to a label are the
/// Turkish ending of the masked word ('Person 3nin', 'Person 3'ün') and no word, unless one of `names` (lower case) is in them.
fn readable(s: &str, names: &[String]) -> std::collections::BTreeMap<String, usize> {
    let c: Vec<char> = s.replace("[company]", " ").chars().collect();
    let person: Vec<char> = "Person ".chars().collect();
    let mut words = std::collections::BTreeMap::new();
    let mut i = 0;
    while i < c.len() {
        let run = |from: usize| from + c[from..].iter().take_while(|x| x.is_alphabetic()).count();
        if c[i..].starts_with(&person) && c.get(i + person.len()).map_or(false, |x| x.is_ascii_digit()) {
            i += person.len();
            i += c[i..].iter().take_while(|x| x.is_ascii_digit()).count();
            let from = i + c.get(i).map_or(false, |x| *x == '\'' || *x == '’') as usize;
            let end = run(from);
            let glued = c[from..end].iter().collect::<String>().to_lowercase();
            if !names.iter().any(|n| glued.contains(n.as_str())) {
                i = end;
            }
        } else if c[i].is_alphabetic() {
            let end = run(i);
            *words.entry(c[i..end].iter().collect::<String>()).or_insert(0) += 1;
            i = end;
        } else {
            i += 1;
        }
    }
    words
}

/// The rules of issue #5 only add masks: no word that is masked without them is readable with them, neither in the message
/// nor in a later one that names the same people in another form. Generated chats, each masked twice.
#[test]
fn no_word_that_was_masked_is_readable_with_the_english_rules() {
    // listed names, names that are words too, a word of no list; capitalised and in lower case
    let names = ["Emily", "Deniz", "Kowalczyk", "Mark", "Umut", "Zorvan", "Kelly", "Burns", "Harrison", "Murphy"];
    // given names that are surnames too (adlar/en-given.txt and adlar/en-surnames.txt): the initial rule met them (review 2)
    let both = ["Kelly", "Burns", "Harrison", "Murphy", "Morgan", "Taylor", "Jordan", "Riley", "Parker", "Carter", "Logan", "Scott"];
    let companies = ["Quillfield Ltd", "Quillfield Haulage Ltd", "green valley Foods Ltd", "the Blue Fern Trading Co. Ltd",
                     "Dortel Nakliyat Ltd Şti", "Ordway Freight", "big Ordway Freight", "Quillfield", "Quillfield Lojistik A.Ş.",
                     "Quillfield Inc", "Quillfield Haulage LLC", "Quillfield GmbH"];
    let plain = ["Harriet Plimm", "Zorbek Tuvaq"];
    // (participants, first message, second message)
    let mut lines: Vec<([String; 2], String, String)> = Vec::new();
    let senders = |who: [&str; 2]| [who[0].to_string(), who[1].to_string()];
    for name in names {
        for n in [name.to_string(), name.to_lowercase()] {
            for c in companies {
                for one in [format!("ask {n} about {c}"), format!("{n} works for {c}"), format!("J. {n} called {c}"),
                            format!("j. {n} called {c}"), format!("tell {n} to call {c}"), format!("Ben said {n} is at {c}")] {
                    lines.push((senders(plain), one, format!("later {n} called and then {name} and Ben left")));
                }
                for m in ["Chris", "umut", "Zelvo"] {
                    lines.push((senders(plain), format!("{n} and {m} work for {c}"), format!("later {n} called and then {m} left with {name}")));
                }
            }
        }
    }
    // every rule's message, then the same name in another form: glued Turkish endings, a first name before the surname in
    // lower case, the name again with a title; also in a chat with a participant of that name
    let all: Vec<&str> = both.iter().chain(["Emily", "Deniz", "Kowalczyk", "Mark", "Umut", "Zorvan"].iter()).copied().collect();
    for name in &all {
        let n = name.to_lowercase();
        let first = [
            format!("i saw j. {name} yesterday"), format!("J. {name} signed the form"), format!("i spoke with j. {name} about it"),
            format!("ask for {name} at the gate"), format!("tell {name} to wait"), format!("a message from {name} came"),
            format!("{name} and Chris both said yes"), format!("Pat and {name} both said yes"), format!("{name} said he would be late"),
            format!("Ben said {name} is late"), format!("{name} works for Quillfield Haulage Ltd"),
            format!("J. {name} of Quillfield GmbH called"),
        ];
        let second = [
            format!("{n}nin aracı geldi"), format!("{n}a söyle"), format!("{n}'ü gördüm"), format!("umut {n} geldi"),
            format!("Emily {n} called again"), format!("later {n} called and then {name} and Ben left"),
            format!("{name}'s van is at Quillfield Inc"), format!("j. {name} and {name} Bey geldi"),
        ];
        let (given, family) = (format!("{name} Plimm"), format!("Odrin {name}"));
        for who in [plain, [given.as_str(), "Zorbek Tuvaq"], ["Harriet Plimm", family.as_str()]] {
            for one in &first {
                for two in &second {
                    lines.push((senders(who), one.clone(), two.clone()));
                }
            }
        }
    }
    // the pairs of review round 2
    for (one, two) in LEARNED {
        lines.push((senders(plain), one.to_string(), two.to_string()));
    }
    let lower: Vec<String> = all.iter().chain(["Chris", "Zelvo", "Pat", "Ben", "Quillfield", "Ordway", "Dortel", "Odrin", "Plimm"].iter())
        .map(|x| x.to_lowercase()).collect();
    let (mut chats, mut differ, mut wrong) = (0usize, 0usize, Vec::new());
    for packs in [EN, MIXED] {
        for (who, one, two) in &lines {
            let run = |off: bool| {
                wa2md_core::engine::patterns::english_names_off_for_test(off);
                chat_of(packs, [who[0].as_str(), who[1].as_str()], &[one, two])
            };
            let (without, with) = (run(true), run(false));
            chats += 1;
            differ += (without != with) as usize;
            for (was, now) in without.iter().zip(&with) {
                let had = readable(was, &lower);
                let opened: Vec<String> = readable(now, &lower).into_iter().filter(|(w, n)| *n > had.get(w).copied().unwrap_or(0)).map(|x| x.0).collect();
                if !opened.is_empty() {
                    wrong.push(format!("{packs:?} {who:?} {one:?} / {two:?}\n    without {was:?}\n    with    {now:?}\n    opened  {opened:?}"));
                }
            }
        }
    }
    println!("English rules off and on: {chats} chats compared, {differ} differ, {} open a masked word", wrong.len());
    assert!(chats >= 14000 && differ >= 500, "the comparison says nothing: {chats} chats, {differ} differ");
    assert!(wrong.is_empty(), "{} texts open a masked word:\n{}", wrong.len(), wrong[..wrong.len().min(40)].join("\n"));
}

/// Review round 2 of issue #5: a listed name after an initial, and then the name in a form that only a learned name masks
const LEARNED: [(&str, &str); 6] = [
    ("i saw j. Kelly yesterday", "kellynin aracı geldi"),
    ("i spoke with j. Harrison about it", "harrisona söyle"),
    ("i saw j. Burns yesterday", "umut burns geldi"),
    ("i saw J. Kelly yesterday", "kellynin aracı geldi"),
    ("i spoke with J. Murphy about it", "murphynin aracı geldi"),
    ("i saw J. Burns yesterday", "umut burns geldi"),
];

/// The initial rule took a listed name for itself ('j. kelly'), so the engine no longer learned 'kelly' and the later forms
/// stayed readable. The later message is masked exactly as without the rules, and the initial is masked with the name.
#[test]
fn a_listed_name_after_an_initial_is_learned_as_without_the_rules() {
    let mut wrong = Vec::new();
    for packs in [EN, MIXED] {
        for (one, two) in LEARNED {
            let run = |off: bool| {
                wa2md_core::engine::patterns::english_names_off_for_test(off);
                chat(packs, &[one, two])
            };
            let (without, with) = (run(true), run(false));
            let name = one.split(". ").nth(1).and_then(|x| x.split(' ').next()).unwrap();
            if with[1] != without[1] || with[0].contains(name) || with[0].to_lowercase().contains("j. ") {
                wrong.push(format!("{packs:?} {one:?} / {two:?}\n    without {without:?}\n    with    {with:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), 2 * LEARNED.len(), wrong.join("\n"));
    wa2md_core::engine::patterns::english_names_off_for_test(false);
    let second = |one: &str, two: &str| chat(MIXED, &[one, two]).remove(1);
    assert_eq!(second("i saw j. Kelly yesterday", "kellynin aracı geldi"), "Person 3'ün aracı geldi");
    assert_eq!(second("i spoke with j. Harrison about it", "harrisona söyle"), "Person 3'e söyle");
    assert_eq!(second("i saw j. Burns yesterday", "umut burns geldi"), "Person 4 burns geldi");
}

#[test]
fn lower_case_words_of_a_trade_name_stay_masked() {
    // a lower-case trade name in a chat of both languages, and a word that is in no list
    check(MIXED, &[
        ("send it to quillfield Haulage Ltd", "[company] Ltd"),
        ("zorvelt Quillfield Haulage Ltd", "[company] Ltd"),
    ]);
    check(EN, &[("the invoice from Quillfield Haulage Ltd is here", "the invoice from [company] Ltd is here")]);
    // the Turkish pack alone: as before
    assert!(call(json!({"op": "config", "lang": "tr", "packs": ["tr"], "pinned": null, "missing": []}))["error"].is_null());
    let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": [{"s": "Velko Darsun", "p": [["text", "yarın Zelvo Nakliyat Ltd gelecek"]]}],
                        "chat_no": 1, "code": null, "extra": null, "group": true, "no_media": true}));
    assert!(r["msgs"][0]["parts"][0][1].as_str().unwrap().ends_with("[firma] Nakliyat Ltd gelecek"), "{r}");
}

/// The Turkish pack alone never runs the rules of issue #5: every text of the frozen corpus that it masked gives the same
/// result with and without them. (The replay of tests/parity.rs has them switched off, so it does not show this.)
#[test]
fn the_turkish_pack_alone_does_not_change() {
    use std::io::BufRead;
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/corpus.jsonl.gz");
    let rd = std::io::BufReader::new(flate2::read::GzDecoder::new(std::fs::File::open(path).expect("corpus")));
    let (mut texts, mut wrong) = (0usize, Vec::new());
    for line in rd.lines() {
        let r: Value = serde_json::from_str(&line.expect("line")).expect("record");
        let key = r["init"]["pack"].as_str().unwrap_or("");
        if r["t"] != "anon" || !r["exc"].is_null() || key.split('@').next() != Some("tr") {
            continue;
        }
        let run = |off: bool| -> Vec<Value> {
            wa2md_core::engine::patterns::english_names_off_for_test(off);
            let lang = key.split('@').nth(1).unwrap_or("en");
            assert!(call(json!({"op": "config", "lang": lang, "packs": ["tr"], "pinned": null, "missing": []}))["error"].is_null());
            let a = call(json!({"op": "anon_new", "chat": r["chat"], "msgs": r["msgs"], "chat_no": r["chat_no"], "code": r["code"],
                                "extra": r["extra"], "group": r["group"]}));
            assert_eq!(a["pack"].as_str().and_then(|p| p.split('@').next()), Some("tr"), "{a}");
            let out = r["calls"].as_array().unwrap().iter().filter(|c| c["f"] == "text")
                .map(|c| call(json!({"op": "anon_text", "id": a["id"], "s": c["s"], "m": c["m"], "mx": c["mx"], "title": c["title"],
                                     "cred": c["cred"], "count": c["count"]}))["r"].clone()).collect();
            call(json!({"op": "anon_free", "id": a["id"]}));
            out
        };
        let (without, with) = (run(true), run(false));
        texts += with.len();
        wrong.extend(without.into_iter().zip(with).filter(|(x, y)| x != y));
    }
    println!("Turkish pack alone, with and without the rules of issue #5: {texts} texts, {} differ", wrong.len());
    assert!(texts >= 15000, "too few Turkish texts: {texts}");
    assert!(wrong.is_empty(), "{:#?}", &wrong[..wrong.len().min(10)]);
}

// ---- a surname alone after words that ask for a person

#[test]
fn a_surname_after_words_that_ask_for_a_person_is_masked() {
    let cases = [
        ("Ask for Kowalczyk at reception", "Ask for Person 3 at reception"),
        ("ask for Zabrowski at reception", "ask for Person 3 at reception"),
        ("Call Zabrowski now", "Call Person 3 now"),
        ("I spoke to Kowalczyk about the van", "I spoke to Person 3 about the van"),
        ("please speak with Zorvelt first", "please speak with Person 3 first"),
        ("tell Zabrowski's driver to wait", "tell Person 3's driver to wait"),
        ("tell Emily or Zabrowski to wait", "tell Person 3 or Person 4 to wait"),
        ("thanks Kowalczyk for the quick help today", "thanks Person 3 for the quick help today"),
        ("cc: Zabrowski on this one", "cc: Person 3 on this one"),
        ("I got a message from Zabrowski today", "I got a message from Person 3 today"),
        ("the keys are from Kowalczyk", "the keys are from Person 3"),
        ("ask for Odrin Zabrowski at the gate", "ask for Person 3 at the gate"),
        // a surname that is an ordinary word too
        ("ask for Butcher at the gate", "ask for Person 3 at the gate"),
    ];
    check(EN, &cases);
    check(MIXED, &cases);
}

#[test]
fn a_name_that_was_asked_for_is_known_in_the_chat() {
    assert_eq!(chat(EN, &["yesterday Zabrowski called", "Ask for Zabrowski at reception", "Zabrowski is late"]),
               ["yesterday Person 3 called", "Ask for Person 3 at reception", "Person 3 is late"]);
}

#[test]
fn places_words_and_brands_after_such_words_stay() {
    let texts = ["Call me tomorrow", "Ask for Reception please", "the load is from Manchester", "a parcel from Rotterdam came",
                 "tell Everyone to wait", "please call DHL again", "Call Back later", "it is a place called Zorvia",
                 "Thanks Everyone for the help today", "ask Google about it", "we talk to Customs on Monday"];
    stay(EN, &texts);
    stay(MIXED, &texts);
    check(EN, &[("call Ordway Freight today", "call [company] Freight today")]);
}
