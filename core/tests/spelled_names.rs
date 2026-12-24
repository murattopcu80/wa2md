//! Issue #63: the name of a participant typed without its marks (`Demiroğlu` -> `demiroglu`) and glued to other text goes
//! out readable in a web round. The leak check of the round (tab.rs) knew a name by its bare letters only in a text with
//! a combining mark (`Form::Bare`); now it reads them in every text (`LeakInput::spelled`). Invented names only.
//! The comparison of the check with and without this reading on generated chats is in tests/only_adds.rs
//! (`spelled_names_63`).

mod common;

use common::call;
use serde_json::{json, Value};

const PACKS: [&[&str]; 3] = [&["tr"], &["en"], &["tr", "en"]];

/// A web round of a group: every one of `people` says `tamam`, then the first one says `text`. -> the whole reply
fn round(people: &[&str], text: &str, packs: &[&str]) -> Value {
    let said: Vec<(&str, &str)> = people.iter().map(|p| (*p, "tamam")).chain([(people[0], text)]).collect();
    let rows: Vec<Value> = said.iter().enumerate().map(|(i, (who, t))| {
        json!({"id": format!("3EB0{i:012}"), "system": null, "out": false, "stamp": format!("[10:{i:02}, 20.12.2026] {who}: "),
               "meta": format!("10:{i:02}"), "author": who, "text": t, "quote": null, "deleted": false, "forwarded": false,
               "media": [], "divider": null})
    }).collect();
    let conf = call(json!({"op": "config", "lang": packs[0], "packs": packs, "pinned": null, "missing": []}));
    assert!(conf["error"].is_null(), "{conf}");
    let r = call(json!({"op": "tab_round", "rows": rows, "chat": "Deneme Grubu", "today": "2026-12-21", "lang": packs[0],
                        "packs": packs, "opts": {}, "select": {}}));
    assert!(r["error"].is_null(), "{text:?}: {r}");
    r
}

/// The last text of a round that went out; None when it was refused
fn last(r: &Value) -> Option<String> {
    if r["state"] != "new" {
        return None;
    }
    r["chat"]["msgs"].as_array().and_then(|a| a.last()).and_then(|m| m["parts"][0][1].as_str()).map(|t| t.to_string())
}

/// Every text of `texts` in a round with `people`, with each pack selection: the rounds in which one of `names` (lower
/// case) is readable. A refused round shows nothing.
fn readable(people: &[&str], texts: &[&str], names: &[&str]) -> Vec<String> {
    let mut bad = Vec::new();
    for packs in PACKS {
        for text in texts {
            if let Some(out) = last(&round(people, text, packs)) {
                let low = out.to_lowercase();
                if names.iter().any(|n| low.contains(n)) {
                    bad.push(format!("[{}] {text:?} -> {out:?}", packs.join("+")));
                }
            }
        }
    }
    bad
}

const DEMIROGLU: [&str; 2] = ["Naime Xandor", "Şölen Demiroğlu"];

// ---------------------------------------------------------------- the finding (red before the fix)
/// The rows of the issue: `demiroglu_a burada` with the participant `Şölen Demiroğlu`, with every pack selection
#[test]
fn a_surname_without_its_marks_glued_by_underscore_is_not_readable() {
    let bad = readable(&DEMIROGLU, &["demiroglu_a burada"], &["demiroglu"]);
    assert!(bad.is_empty(), "the surname of a participant is readable:\n{}", bad.join("\n"));
    // the round is not refused for it: the word is replaced by the label of a cleared name
    let r = round(&DEMIROGLU, "demiroglu_a burada", &["tr"]);
    assert_eq!((last(&r).as_deref(), r["leak"].as_u64(), r["cleared"].as_u64()), (Some("[ad] burada"), Some(0), Some(1)), "{r}");
}

/// The same name glued in the other ways: capitals, a word before it, digits, letters, and the given name
#[test]
fn a_name_without_its_marks_glued_to_digits_or_letters_is_not_readable() {
    let texts = ["Demiroglu_a burada", "DEMIROGLU_A burada", "a_demiroglu burada", "demiroglu34 burada", "xdemiroglu burada",
                 "34demiroglu burada", "solen_a burada", "x_solen_1 burada", "solen.demiroglu_a burada"];
    let bad = readable(&DEMIROGLU, &texts, &["demiroglu", "solen"]);
    assert!(bad.is_empty(), "the name of a participant is readable:\n{}", bad.join("\n"));
}

/// With the English pack alone the engine does not know the word without its marks at all: the check does
#[test]
fn a_name_without_its_marks_is_not_readable_with_the_english_pack() {
    let mut bad = Vec::new();
    for text in ["demiroglu burada", "demiroglu.a burada", "ask demiroglunun about it"] {
        let out = last(&round(&DEMIROGLU, text, &["en"]));
        if out.as_deref().map_or(false, |o| o.contains("demiroglu")) {
            bad.push(format!("{text:?} -> {out:?}"));
        }
    }
    assert!(bad.is_empty(), "the surname of a participant is readable:\n{}", bad.join("\n"));
}

/// Open on main since the review of #58: a mask of the engine takes the only combining mark of the text, so the check no
/// longer read the text by its bare letters and `solen_a` beside a participant `Şölen` went out
#[test]
fn a_name_without_its_marks_beside_a_masked_word_with_a_mark_is_not_readable() {
    let bad = readable(&["Naime Yılmaz", "Veli Şölen"], &["dün yılmaz\u{301} geldi, solen_a burada"], &["solen"]);
    assert!(bad.is_empty(), "the name of a participant is readable:\n{}", bad.join("\n"));
}

/// A short name (fewer than five letters) typed without its marks: found where no letter stands beside it
#[test]
fn a_short_name_without_its_marks_is_not_readable_as_a_whole_run_of_letters() {
    for (people, texts, name) in [
        (["Naime Xandor", "Pelin Gül"], &["gul_a geldi", "gul34 geldi", "a_gul geldi", "GUL_1 geldi"][..], "gul"),
        (["Naime Xandor", "Ömer Dorn"], &["omer_1 geldi", "34omer geldi"][..], "omer"),
        (["Naime Xandor", "Veli Şen"], &["sen_1 geldi"][..], "sen"),
        (["Naime Xandor", "Ayşe Çelik"], &["ayse34 geldi", "ayse_c geldi"][..], "ayse"),
    ] {
        let bad = readable(&people, texts, &[name]);
        assert!(bad.is_empty(), "the name of a participant is readable:\n{}", bad.join("\n"));
    }
}

// ---------------------------------------------------------------- guards (the same before and after the fix)
/// The letters of a short name inside another word are no find: the word stays, the round has no cleared place
#[test]
fn a_word_that_only_holds_the_letters_of_a_short_name_stays() {
    for (people, text) in [
        (["Naime Xandor", "Pelin Gül"], "uygulama_a hazır, regular iş"),
        (["Naime Xandor", "Ömer Dorn"], "customer_1 listesi"),
        (["Naime Xandor", "Veli Şen"], "insan_1 ve sende kalsın"),
        (["Naime Xandor", "Ayşe Dorn"], "paysera_2 hesabı"),
    ] {
        for packs in PACKS {
            let r = round(&people, text, packs);
            assert_eq!(last(&r).as_deref(), Some(text), "[{}] {r}", packs.join("+"));
            assert!(r.get("cleared").is_none() && r.get("hidden").is_none(), "{r}");
        }
    }
}

/// What the check did before with a name in its own spelling, from three letters on, it still does: the whole word around
/// it is cleared (`Ali` in `kalite_a`, `Can` in `scan_1`). Not changed here, in either direction.
#[test]
fn a_name_in_its_own_spelling_inside_a_word_is_cleared_as_before() {
    for (people, text, tr, en) in [
        (["Naime Xandor", "Ali Dorn"], "kalite_a raporu", "[ad] raporu", "[name] raporu"),
        (["Naime Xandor", "Can Dorn"], "scan_1 dosyası", "[ad] dosyası", "[name] dosyası"),
        (["Naime Xandor", "Şölen Demiroğlu"], "demiroğlu_a burada", "[ad] burada", "[name] burada"),
    ] {
        for packs in PACKS {
            let r = round(&people, text, packs);
            assert_eq!(last(&r).as_deref(), Some(if packs[0] == "tr" { tr } else { en }), "[{}] {r}", packs.join("+"));
        }
    }
}

/// Everyday words with `_` and file names beside a participant with marks in the name stay; a handle is masked by its
/// own rule, with its own label
#[test]
fn everyday_words_with_an_underscore_stay() {
    for packs in PACKS {
        let text = "rapor_son.pdf ve toplanti_notu hazir, dosya_2026_v2 de";
        let r = round(&DEMIROGLU, text, packs);
        assert_eq!(last(&r).as_deref(), Some(text), "[{}] {r}", packs.join("+"));
        assert!(r.get("cleared").is_none(), "{r}");
        let r = round(&DEMIROGLU, "@demiroglu_a yazdı", packs);
        assert_eq!(last(&r).as_deref(), Some(if packs[0] == "tr" { "[kullanıcı] yazdı" } else { "[user] yazdı" }), "{r}");
        assert!(r.get("cleared").is_none(), "{r}");
    }
}

/// Where the engine knows the word (Turkish pack), its label stays: the check has nothing to clear
#[test]
fn a_name_the_engine_masks_keeps_its_label() {
    for packs in [&["tr"][..], &["tr", "en"][..]] {
        let r = round(&DEMIROGLU, "demiroglu burada", packs);
        let out = last(&r).unwrap_or_default();
        assert!(out.starts_with("Kişi ") && out.ends_with(" burada") && r.get("cleared").is_none(), "[{}] {r}", packs.join("+"));
    }
}
