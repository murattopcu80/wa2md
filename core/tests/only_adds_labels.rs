//! A new rule only adds masks (issue #61), review round 2. What the harness reads as a LABEL is one written definition
//! (tests/common/only_adds.rs, "THE DEFINITION of a label"): the labels of the active packs, and a label of no pack only
//! when the caller declares it; anything else in brackets is text. And the findings a named filter leaves out are
//! asserted as a SET, so that one gained and one lost do not cancel. A file of its own because it uses what the harness
//! did not have before this fix round. Invented names and numbers only.

mod common;

use common::only_adds::{check, compare_sets, judge_with, opened_with, plain_reading, unknown_brackets, Case, Labels, Msg, Out, Seeds, MAP};

fn strings(texts: &[&str]) -> Vec<String> {
    texts.iter().map(|t| t.to_string()).collect()
}

fn chat(text: &str) -> Case {
    Case { people: vec!["Naime Xandor".to_string()], shape: true, tags: 0, names: Vec::new(), marks: Vec::new(), numbers: Vec::new(),
           what: "built by hand".to_string(), title: common::only_adds::CHAT.to_string(), msgs: vec![Msg { who: 0, quote: None, text: text.to_string() }] }
}

fn out(msgs: &[&str]) -> Out {
    Out { path: "web round", state: "new".to_string(), msgs: strings(msgs), reply: format!("{msgs:?}") }
}

/// A label that no pack has is a label when the caller declares it (`Seeds::label`), and only then: the case of review
/// round 1 with the review's own label `[kart]` (moved here from tests/only_adds.rs, where the harness guessed it)
#[test]
fn a_declared_label_is_a_label() {
    let kart = strings(&["[kart]"]);
    let (with, without) = (Labels { pack: "tr", declared: &kart }, Labels { pack: "tr", declared: &[] });
    let input = "22 33 0532 111 22 33 0212 345 67 89";
    assert_eq!(opened_with(&with, input, "22 33 [telefon] [telefon]", "[kart] 22 33 [telefon]").text, "2233");
    assert!(unknown_brackets(&with, input, "[kart] 22 33 [telefon]").is_empty());
    // not declared: the output is not judged, the finding is `unknown label` with the text in the brackets
    assert_eq!(unknown_brackets(&without, input, "[kart] 22 33 [telefon]"), ["[kart]"]);
    let found = judge_with(&chat(input), &without, &out(&["22 33 [telefon] [telefon]"]), &out(&["[kart] 22 33 [telefon]"]));
    assert!(found.len() == 1 && found[0].kind == "unknown label" && found[0].text.contains("Seeds::label"), "{:?}", found.iter().map(|f| &f.text).collect::<Vec<_>>());
    // declared: the tail of the phone is found, and its mark names pack, path, chat, message and what opened
    let found = judge_with(&chat(input), &with, &out(&["22 33 [telefon] [telefon]"]), &out(&["[kart] 22 33 [telefon]"]));
    assert!(found.len() == 1 && found[0].mark() == "tr / web round / chat 0 / message 1 / opened 2233", "{:?}", found.iter().map(|f| f.mark()).collect::<Vec<_>>());
}

/// A declared label is a label only where its text does not stand in the message, both read plainly: the case of review
/// round 2 (a readable name in square brackets, a hidden character dropped beside it) is found even when a caller
/// declares exactly that text as a label
#[test]
fn a_declared_label_that_stands_in_the_message_is_text() {
    let name = strings(&["[Zorvan Bey]"]);
    let by = Labels { pack: "tr", declared: &name };
    for input in ["[Zorvan\u{200e} Bey] 3", "[Zo\u{301}rvan Bey] 3", "[Zorvan\u{a0}Bey] 3", "[Zor\u{ad}van\u{2007}Bey] 3"] {
        assert_eq!(opened_with(&by, input, "[[ad] Bey] 3", "[Zorvan Bey] 3").text, "Zorvan", "{input:?}");
        assert!(unknown_brackets(&by, input, "[Zorvan Bey] 3").is_empty(), "{input:?}");
    }
    // the plain reading: hidden characters and marks are gone, a no-break space is a blank, everything else stays
    let plain: String = plain_reading(&"Zo\u{301}r\u{200e}van\u{a0}Bey\u{ad} \u{2014} 5\u{ff10}".chars().collect::<Vec<char>>()).into_iter().collect();
    assert_eq!(plain, "Zorvan Bey \u{2014} 5\u{ff10}");
}

/// The labels are those of the ACTIVE packs: the label of the other pack is no label in a round with one pack
#[test]
fn a_label_of_a_pack_that_is_not_active_is_no_label() {
    let input = "ara 0532 111 22 33";
    for (pack, own, other) in [("tr", "[telefon]", "[phone]"), ("en", "[phone]", "[telefon]"), ("tr", "[no]", "[number]"), ("en", "[name]", "[ad]")] {
        let by = Labels { pack, declared: &[] };
        assert!(unknown_brackets(&by, input, &format!("ara {own}")).is_empty(), "{pack}: {own}");
        assert_eq!(unknown_brackets(&by, input, &format!("ara {other}")), [other], "{pack}: {other}");
        let both = Labels { pack: "tr+en", declared: &[] };
        assert!(unknown_brackets(&both, input, &format!("ara {own} {other}")).is_empty(), "tr+en: {own} {other}");
    }
}

/// A test-only "rule" that writes a label no pack has
fn writes_a_new_label(_: &Case, on: &mut Out) {
    for m in on.msgs.iter_mut() {
        *m = m.replace("[telefon]", "[kart]").replace("[phone]", "[kart]");
    }
}

/// Through the engine, on generated chats: a rule that writes a new label fails the comparison with `unknown label`
/// until its seeds declare the label; declared, a label in the place of another label is no finding
#[test]
fn a_rule_that_writes_a_new_label_declares_it() {
    let seeds = || Seeds::new(&["41.0123, 28.9765", "https://maps.app.goo.gl/AbCdEf123", "konum: {} 41.0123, 28.9765"], MAP).chats(150);
    let silent = check("writes a new label, not declared", |_| {}, &seeds(), Some(writes_a_new_label));
    println!("{}", silent.summary());
    assert!(silent.kinds() == ["unknown label"] && silent.verdict().is_err(), "{}", silent.text());
    let declared = check("writes a new label, declared", |_| {}, &seeds().label("[kart]"), Some(writes_a_new_label));
    println!("{}", declared.summary());
    assert!(declared.findings.is_empty() && declared.changed > 0, "{}", declared.text());
}

fn left(marks: &[&str]) -> Vec<(String, String)> {
    marks.iter().map(|m| (m.to_string(), format!("the full text of {m}"))).collect()
}

/// The findings a filter leaves out are compared as a set with the asserted list: the same number with one gained and
/// one lost is an error, and the error shows EVERY finding the filter left out, marked new or asserted, and the missing
/// ones (review round 2, findings 2 and 3)
#[test]
fn one_gained_and_one_lost_finding_do_not_cancel() {
    let want = ["tr / web round / chat 3 / message 1 / opened 34567", "en / web round / chat 3 / message 1 / opened 34567",
                "tr+en / web round / chat 7 / message 2 / opened 900123"];
    assert!(compare_sets(&want, &left(&want)).is_none());
    assert!(compare_sets(&want, &left(&[want[2], want[0], want[1]])).is_none(), "the order does not matter");
    assert!(compare_sets(&[], &left(&[])).is_none());
    // three asserted, three found: one of them is another finding
    let said = compare_sets(&want, &left(&[want[0], "tr / web round / chat 9 / message 2 / opened 2233", want[2]])).expect("a changed set is an error");
    assert!(said.contains("left out 3 findings, asserted are 3: 1 NEW") && said.contains("1 MISSING"), "{said}");
    for line in ["  asserted tr / web round / chat 3 / message 1 / opened 34567", "  new      tr / web round / chat 9 / message 2 / opened 2233",
                 "  asserted tr+en / web round / chat 7 / message 2 / opened 900123", "  missing  en / web round / chat 3 / message 1 / opened 34567",
                 "the full text of tr / web round / chat 9 / message 2 / opened 2233"] {
        assert!(said.contains(line), "{line:?} is not in:\n{said}");
    }
    // more and fewer are errors as before
    assert!(compare_sets(&want, &left(&want[..2])).expect("fewer").contains("0 NEW") && compare_sets(&want[..2], &left(&want)).expect("more").contains("1 NEW"));
}
