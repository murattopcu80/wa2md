//! A measurement (issue #61): the five English shapes of issue #5 (one hook) against the shared only-adds test. Nothing is
//! fixed here. `measure` is `only_adds` that also prints every finding. Invented names and numbers only.

mod common;

use common::only_adds::{bare_surname_glued_by_underscore, check, digits_of_a_run_in_the_web_round, show_both,
                        tail_of_a_name_behind_a_removed_parameter, Case, Finding, Seeds, NAME};
use wa2md_core::engine::patterns::english_names_off_for_test;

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

#[test]
fn english_names_5() {
    measure("English names (#5)", english_names_off_for_test, Seeds::new(&[
        // an initial and a surname
        "I spoke with J. Zabrowski yesterday", "J. Zabrowski signed the form", "i saw j. Kelly yesterday", "J. {} signed the form", "i saw j. {}",
        // a word that asks for a person
        "Ask for Kowalczyk at reception", "tell Zabrowski's driver to wait", "tell Zorvan {} called", "tell {} to wait", "ask for {} at the gate",
        "thanks {} for the quick help today", "I got a message from {} today",
        // two names joined
        "Pat and Chris both said yes", "Grace & Emily will be late", "Pat and {} both said yes", "{} and Chris both said yes",
        // `Ben` and an English verb
        "Ben said he would be late", "Ben will bring the keys", "Ben and {} came", "Ben said {} is late",
        // a company before its legal form
        "send it to Quillfield Haulage Ltd", "Blue Fern Freight Services Limited called", "ask {} about Quillfield Haulage Ltd",
        "{} works for Quillfield Ltd", "{} Haulage Ltd called",
    ], NAME).chats(1800));
}

/// The open finding of review round 3, printed only
#[test]
fn open_findings_of_the_review() {
    show_both("#5 finding, later message", english_names_off_for_test, &[(None, "tell Zorvan Mrs Kowalczyk called"), (None, "Kowalczyk is here")]);
    show_both("#5 finding, one message", english_names_off_for_test, &[(None, "tell Kowalczyk Mrs. Zabrowski called")]);
}
