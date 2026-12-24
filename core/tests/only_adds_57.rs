//! A measurement (issue #61): the number rules of issue #57 against the shared only-adds test. Nothing is fixed here.
//! `measure` is `only_adds` that also prints every finding. Invented names and public test numbers only.

mod common;

use common::only_adds::{bare_surname_glued_by_underscore, check, digits_of_a_run_in_the_web_round, show_both,
                        tail_of_a_name_behind_a_removed_parameter, Case, Finding, Seeds, NUMBER};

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
fn numbers_57() {
    measure("numbers (#57)", wa2md_core::engine::numbers::off_for_test, Seeds::new(&[
        "4111 1111 1111 1111", "5500-0000-0000-0004", "4111111111111111", "Card number: 4111 1111 1111 1111", "kart no 1234567890123",
        "TR33 0006 1005 1978 6457 8413 26", "IBAN: de89370400440532013000", "IBAN: NL91-ABNA-0417-1643-00", "IBAN: DE90370400440532013000",
        "SSN: 536-22-8145", "EIN: 12-3456789", "UTR: 2234567890", "VAT number: GB 123 4567 27", "Vergi no: 1234567890",
        "ID number: 10000000078", "TC kimlik no: 100 000 000 78", "National Insurance number: AB 12 34 56 C", "Sort code: 12-34-56",
        "Account number: 41270863", "hesap no 12345678", "hesap no 123 456 789 TL",
        "TC kimlik no: {}", "TC kimlik no: {} 100 000", "vergi no {} 123 45", "hesap no {}", "hesap no {} 12345678", "account number {}",
        "SSN {} 536 22", "kart {}", "kart no {} 4111 1111 1111 1111", "iban {}", "IBAN: {} TR33 0006 1005 1978 6457 8413 26",
        "IBAN: TR33 0006 1005 1978 6457 8413 26 {}", "4111 1111 1111 1111 {}", "{} 4111 1111 1111 1111",
    ], NUMBER).chats(1800));
}

/// The open findings of review round 3, printed only
#[test]
fn open_findings_of_the_review() {
    let hook = wa2md_core::engine::numbers::off_for_test;
    show_both("#57 finding 1, identity", hook, &[(Some("TC kimlik no: Tavro KAPLO 100 000"), "000 78")]);
    show_both("#57 finding 1, tax", hook, &[(Some("vergi no Tavro Kaplo 123 45"), "678 90")]);
    show_both("#57 finding 2", hook, &[(None, "IBAN: TR33 0006 1005 1978 6457 8413 26 Tavro Kaplo")]);
    show_both("#57 finding 3, account", hook, &[(None, "hesap no 123 456 789 TL")]);
    show_both("#57 finding 3, SSN", hook, &[(None, "SSN 536 228 145 USD")]);
}
