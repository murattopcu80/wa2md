//! English names that stayed readable and the company label (issue #5). Invented names and lines only.

use serde_json::{json, Value};

const EN: &[&str] = &["en"];
const MIXED: &[&str] = &["tr", "en"];

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

/// A group chat of two senders (labels 1 and 2) and then these texts, masked
fn chat(packs: &[&str], texts: &[&str]) -> Vec<String> {
    assert!(call(json!({"op": "config", "lang": "en", "packs": packs, "pinned": null, "missing": []}))["error"].is_null());
    let who = ["Harriet Plimm", "Zorbek Tuvaq"];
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

#[test]
fn a_letter_at_the_end_of_a_sentence_is_no_initial() {
    let texts = ["That is plan B. Then we go home", "He needs vitamin C. Tomorrow we ask", "It is option A. Invoices follow",
                 "Take exit B. Texas is far"];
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
