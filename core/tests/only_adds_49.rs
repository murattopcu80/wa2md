//! A measurement (issue #61): the Turkish name rules of issues #49 and #9 against the shared only-adds test. Nothing is
//! fixed here. `measure` is `only_adds` that also prints every finding. Invented names and numbers only.

mod common;

use common::only_adds::{bare_surname_glued_by_underscore, check, digits_of_a_run_in_the_web_round, show_both,
                        tail_of_a_name_behind_a_removed_parameter, Case, Finding, Seeds, NAME, TITLE};
use wa2md_core::engine::patterns::{name_lines_off_for_test, title_names_off_for_test, word_names_off_for_test};

/// The known findings on main (#62, #63, #64) whose filter fits: a mark on the printed line, nothing is left out
fn like(f: &Finding) -> Vec<u32> {
    let c = Case { people: Vec::new(), msgs: Vec::new(), shape: true, tags: 0, names: Vec::new(), marks: Vec::new(), numbers: Vec::new(),
                   what: f.key.clone() };
    let known: [(u32, fn(&Case, &Finding) -> bool); 3] = [(62, digits_of_a_run_in_the_web_round), (63, bare_surname_glued_by_underscore),
                                                          (64, tail_of_a_name_behind_a_removed_parameter)];
    known.iter().filter(|(_, is)| is(&c, f)).map(|(n, _)| *n).collect()
}

fn measure<H>(name: &str, off: H, seeds: Seeds)
where H: Fn(bool) + Copy + Send + 'static {
    let r = check(name, off, &seeds, None);
    println!("MEASURE {}", r.summary());
    println!("COUNTS {name}: {}", r.counts());
    for (i, f) in r.findings.iter().enumerate().take(800) {
        println!("FINDING {name} no {i} like {:?} opened {:?} {}", like(f), f.opened, f.text);
    }
    if let Err(e) = r.verdict() {
        panic!("{e}");
    }
}

/// `müdür` has no switch of its own: this hook switches the title rule of issue #40 (`Bey`, `Hanım`) with it
#[test]
fn mudur_49() {
    measure("müdür, with the title rule of #40 (#49)", title_names_off_for_test, Seeds::new(&[
        "Selvi müdürün haberi var", "yarın selvi müdüre sor", "zelvo müdür geldi", "Tarvo Dortel müdür nerede", "dün Zelvo Müdür'e sordum",
        "deniz müdüre sor", "SELVİ MÜDÜRÜN HABERİ VAR", "zorvan müdürüm bakar mısın", "satış müdürü geldi", "{} müdür", "{} müdür nerede",
        "{} müdürün haberi var", "{} müdüre sor", "Zelvo {} müdür geldi", "Dortel müdür {}",
    ], TITLE));
}

#[test]
fn name_lines_49() {
    measure("name lines (#49)", name_lines_off_for_test, Seeds::new(&[
        "1- Selvi Nur Tarvo", "Belgin Sönmezer Tarvo", "Zelvo Narvik", "3) Zelvo Narvik", "*Zelvo Narvik*", "ZELVO NARVİK", "Deniz Tarvo",
        "1- Zelvo Rasim", "Liste:\n1- Selvi Nur Tarvo\n2- Zelvo Narvik\nbu kadar", "1- {}", "{}\nZelvo Narvik", "Zelvo Narvik\n{}",
        "1- Selvi Nur Tarvo\n2- {}", "Zorvan Quell\n{}", "1- Tavro Kaplo\n2- {}",
    ], NAME));
}

#[test]
fn word_names_9() {
    measure("word-names with evidence (#9)", word_names_off_for_test, Seeds::new(&[
        "Deniz yarın izinli\ndün Deniz aradı", "Deniz abi geldi\nDeniz yarın izinli", "Deniz'e sor\nDeniz gelmez", "Deniz Kaya geldi\nDeniz yarın izinli",
        "Sayın Deniz Tarvo\nDeniz gelmez", "deniz müdüre sor\nDeniz yarın izinli", "Umut var mı\ndün Umut aradı", "Deniz yarın izinli\n{}",
        "dün Deniz aradı\nDeniz {}", "Deniz {} geldi\ndün Deniz aradı", "Deniz abi geldi\n{} Deniz gelmez",
    ], NAME));
}

/// The open finding of review round 3, printed only
#[test]
fn open_findings_of_the_review() {
    show_both("#49 finding, title hook", title_names_off_for_test, &[(None, "Tarvo Dortel müdür nerede"), (None, "Sayın Dortel Zelvo")]);
    show_both("#49 finding, Sn.", title_names_off_for_test, &[(None, "Tarvo Dortel müdürüm nerede"), (None, "Sn. Dortel Zelvo")]);
    // the same with the title of issue #40, which main has: is it the class of `müdür` alone?
    show_both("the same chat with Bey", title_names_off_for_test, &[(None, "Tarvo Dortel Bey nerede"), (None, "Sayın Dortel Zelvo")]);
}
