//! Turkish names that stayed readable: before `müdür`, alone in a line (issue #49), and a name that is also an everyday
//! word at the start of a sentence (issue #9). Invented names and lines only.

use serde_json::{json, Value};

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

/// A group chat of three senders (labels 1 to 3) and then these texts, masked
fn chat(texts: &[&str]) -> Vec<String> {
    assert!(call(json!({"op": "config", "lang": "tr", "packs": ["tr"], "pinned": null, "missing": []}))["error"].is_null());
    let who = ["Velko Darsun", "Brin Tamsel", "Korvin Zeld"];
    let msgs: Vec<Value> = who.iter().map(|s| (*s, "selam")).chain(texts.iter().enumerate().map(|(i, t)| (who[i % 3], *t)))
        .map(|(s, t)| json!({"s": s, "p": [["text", t]]})).collect();
    let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "code": null, "extra": null,
                        "group": true, "no_media": true}));
    assert!(r["error"].is_null(), "{r}");
    r["msgs"].as_array().unwrap().iter().skip(3).map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect()
}

/// Every text alone in its chat
fn check(cases: &[(&str, &str)]) {
    let wrong: Vec<String> = cases.iter().map(|(i, want)| (i, want, chat(&[i]).remove(0))).filter(|(_, want, got)| **want != got)
        .map(|(i, want, got)| format!("{i:?}\n    want {want:?}\n    got  {got:?}")).collect();
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

fn stay(texts: &[&str]) {
    check(&texts.iter().map(|t| (*t, *t)).collect::<Vec<_>>());
}

/// The lines of a measurement file (committed before the rules, never used to fit a list)
fn measure(name: &str) -> Vec<String> {
    let path = format!("{}/../tests/fixtures/hitap/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}")).lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#')).map(|l| l.to_string()).collect()
}

// ---- before 'müdür' (issue #49, point 1)

#[test]
fn a_name_before_mudur_is_masked() {
    check(&[
        ("Selvi müdürün haberi var", "Kişi 4 müdürün haberi var"),
        ("yarın selvi müdüre sor", "yarın Kişi 4 müdüre sor"),
        ("zelvo müdür geldi", "Kişi 4 müdür geldi"),
        ("Zelvo müdürden haber yok", "Kişi 4 müdürden haber yok"),
        ("dün Zelvo Müdür'e sordum", "dün Kişi 4 Müdür'e sordum"),
        ("selvi müdürü aradım", "Kişi 4 müdürü aradım"),
        ("zelvo müdürle konuştum", "Kişi 4 müdürle konuştum"),
        ("zelvo müdürüm bakar mısın", "Kişi 4 müdürüm bakar mısın"),
        ("deniz müdüre sor", "Kişi 4 müdüre sor"),
        ("Deniz müdür izinli", "Kişi 4 müdür izinli"),
        ("SELVİ MÜDÜRÜN HABERİ VAR", "Kişi 4 MÜDÜRÜN HABERİ VAR"),
    ]);
    // like the other names that only a title shows: capitalised forms elsewhere, the lower-case word stays
    assert_eq!(chat(&["zelvo müdür geldi", "Zelvo yarın yok", "zelvo nedir"]), ["Kişi 4 müdür geldi", "Kişi 4 yarın yok", "zelvo nedir"]);
}

#[test]
fn everyday_words_before_mudur_stay() {
    stay(&["satış müdürü geldi", "şube müdürüne sor", "yeni müdür", "Yeni müdür geldi", "Satış müdürü aradı", "dün Şube Müdürüne sordum",
           "genel müdürün haberi var", "müdür geldi", "bizim müdüre sor", "o müdür kim", "genç müdür", "bölge müdürünü aradım",
           "fabrikanın müdürü", "okul müdürüyle görüştüm", "insan kaynakları müdürü", "emniyet müdürlüğü", "orman müdürü geldi",
           "geldi müdür", "bugün müdüre sordum", "ilçe milli eğitim müdürü"]);
}

#[test]
fn ordinary_sentences_before_mudur_measured() {
    let lines = measure("olcum-mudur.txt");
    assert_eq!(lines.len(), 40);
    let wrong: Vec<&String> = lines.iter().filter(|l| chat(&[l.as_str()])[0] != **l).collect();
    println!("issue 49 measurement: {} of 40 ordinary sentences with 'müdür' falsely masked: {wrong:?}", wrong.len());
}
