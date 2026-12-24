//! A measurement (issue #61): the `company:NAME` entry of issue #11 against the shared only-adds test: "rule on" is the
//! request with the entry (`Seeds::extra_on`), "rule off" the one without it; there is no hook. Nothing is fixed here.
//! `measure` is `only_adds` that also prints every finding. Invented names and numbers only.

mod common;

use common::call;
use common::only_adds::{bare_surname_glued_by_underscore, check, digits_of_a_run_in_the_web_round,
                        tail_of_a_name_behind_a_removed_parameter, Case, Finding, Seeds, LINK, NAME};
use serde_json::json;

/// The known findings on main (#62, #63, #64) whose filter fits: a mark on the printed line, nothing is left out
fn like(f: &Finding) -> Vec<u32> {
    let c = Case { people: Vec::new(), msgs: Vec::new(), shape: true, tags: 0, names: Vec::new(), marks: Vec::new(), numbers: Vec::new(),
                   what: f.key.clone() };
    let known: [(u32, fn(&Case, &Finding) -> bool); 3] = [(62, digits_of_a_run_in_the_web_round), (63, bare_surname_glued_by_underscore),
                                                          (64, tail_of_a_name_behind_a_removed_parameter)];
    known.iter().filter(|(_, is)| is(&c, f)).map(|(n, _)| *n).collect()
}

fn no_hook(_: bool) {}

fn measure(name: &str, seeds: Seeds) {
    let r = check(name, no_hook, &seeds, None);
    println!("MEASURE {}", r.summary());
    println!("COUNTS {name}: {}", r.counts());
    for (i, f) in r.findings.iter().enumerate().take(800) {
        println!("FINDING {name} no {i} like {:?} opened {:?} {}", like(f), f.opened, f.text);
    }
    if let Err(e) = r.verdict() {
        panic!("{e}");
    }
}

/// A name that no person of the generator shares
#[test]
fn company_of_its_own_11() {
    measure("company entry, own name (#11)", Seeds::new(&[
        "Mertoğlu Lojistik ile anlaştık", "MERTOĞLU LOJİSTİK aradı", "mertoglu.lojistik yazdı", "MertoğluLojistik yazdı", "Mertoğlu Lojistik'ten geldi",
        "Mertoğlu'na sor", "Mertoğlu Bey'e sor", "www.mertoglulojistik.com/teklif", "info@mertoglulojistik.com yaz", "{} Mertoğlu Lojistik aradı",
        "Mertoğlu Lojistik {} geldi", "Mertoğlu {}", "{} Mertoğlu", "İrtibat: Mertoğlu {}",
    ], 0).extra_on(json!(["company:Mertoğlu Lojistik"])));
}

/// A name that shares its first word with a surname of the generator
#[test]
fn company_with_a_surname_11() {
    measure("company entry, a person's surname (#11)", Seeds::new(&[
        "Quell Lojistik ile anlaştık", "Quell aradı", "QUELL LOJİSTİK aradı", "Quell'e sor", "Zorvan Quell geldi", "Sayın Quell",
        "{} Quell Lojistik aradı", "Quell Lojistik {} geldi", "Quell {}", "{} Quell", "{} ile Quell Lojistik",
    ], NAME).extra_on(json!(["company:Quell Lojistik"])));
}

/// Names of sector, place and look-alike words
#[test]
fn company_of_listed_words_11() {
    measure("company entry, listed words (#11)", Seeds::new(&[
        "Kargo Lojistik aradı", "kargo.lojistik yazdı", "Gebze Nakliyat aradı", "Gebze Nakliyat Ltd. Şti. faturası", "Phonexa called",
        "Phonexa Ltd called", "kargo yolda", "{} Kargo Lojistik", "Gebze Nakliyat {} geldi", "Phonexa {}", "{} Gebze Nakliyat Ltd. Şti.",
    ], LINK).extra_on(json!(["company:Kargo Lojistik", "company:Gebze Nakliyat Ltd. Şti.", "company:Phonexa Ltd"])));
}

/// The open findings of review round 3, printed only: they compare the company entry with a PERSON entry of the same name,
/// so each line is shown without an entry, with the company entry and with the person entry
#[test]
fn open_findings_of_the_review() {
    for (packs, name, text) in [(["en"], "Phonexa Ltd", "Phonexa called"), (["tr"], "Kargo Lojistik", "kargo.lojistik yazdı"),
                                (["tr"], "Gebze Nakliyat Ltd. Şti.", "Gebze Nakliyat aradı")] {
        let conf = call(json!({"op": "config", "lang": packs[0], "packs": packs, "pinned": null, "missing": []}));
        assert!(conf["error"].is_null(), "{conf}");
        let run = |extra: Vec<String>| {
            let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": [{"s": "Naime Xandor", "p": [["text", text]]}], "chat_no": 1,
                                "code": null, "extra": extra, "group": true, "no_media": true}));
            r["msgs"][0]["parts"][0][1].to_string()
        };
        println!("REVIEW #11 {name:?}: {text:?} -> no entry {}, company entry {}, person entry {}", run(Vec::new()),
                 run(vec![format!("company:{name}")]), run(vec![name.to_string()]));
    }
}
