//! A new rule only adds masks (issue #61), review round 1, finding 2: a web round that goes out only with the rule is read
//! against the file path, so a name or a number in the rule's own shapes cannot go out unseen. A file of its own because
//! it uses a function that the harness did not have before this fix. Invented names and numbers only.

mod common;

use common::only_adds::{sent_against_the_file_path, Case, Msg, Out};

fn out(path: &'static str, state: &str, msgs: &[&str]) -> Out {
    Out { path, state: state.to_string(), msgs: msgs.iter().map(|x| x.to_string()).collect(), reply: format!("{state} {msgs:?}") }
}

#[test]
fn a_round_sent_only_with_the_rule_shows_nothing_that_the_file_path_masks() {
    let case = Case { people: vec!["Naime Xandor".to_string()], shape: true, tags: 0, names: Vec::new(), marks: Vec::new(), numbers: Vec::new(),
                      what: "built by hand".to_string(), title: common::only_adds::CHAT.to_string(),
                      msgs: vec![Msg { who: 0, quote: None, text: "Zorvan Bey geldi, 07700900123".to_string() }] };
    let refused = out("web round", "leak", &[]);
    let (file_off, file_on) = (out("file path", "new", &["Zorvan Bey geldi, [phone]"]), out("file path", "new", &["[name] Bey geldi, [phone]"]));
    let told = |web: &str| -> Vec<String> {
        sent_against_the_file_path(&case, "en", &refused, &out("web round", "new", &[web]), &file_off, &file_on).iter()
            .map(|f| format!("{} {} {}", f.kind, f.class, f.opened)).collect()
    };
    // the name of the rule's own shape (masked on the file path with the rule on), the number (masked with it off too)
    assert_eq!(told("Zorvan Bey geldi, [phone]"), ["sent file Zorvan"]);
    assert_eq!(told("[name] Bey geldi, 07700900123"), ["sent file 07700900123"]);
    assert!(told("[name] Bey geldi, [phone]").is_empty() && told("[name] [name] geldi, [number]").is_empty());
    // a round that also goes out without the rule is compared with itself, not with the file path
    let sent = out("web round", "new", &["x"]);
    assert!(sent_against_the_file_path(&case, "en", &sent, &out("web round", "new", &["Zorvan Bey geldi, 07700900123"]), &file_off, &file_on).is_empty());
}
