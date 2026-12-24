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
