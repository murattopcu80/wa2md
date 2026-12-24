//! A new rule only adds masks (issue #61): the ONE comparison of "rule off" against "rule on" for every rule that has a
//! test hook. A branch with a new rule adds one test here: its `*_off_for_test` hook and the shapes the rule acts on.
//! The generator and the comparison are in tests/common/only_adds.rs; NOTES-port.md ("A new rule only adds masks") says
//! what they cover and what they cannot see. Invented names and numbers only.

mod common;

use common::only_adds::{bare_surname_glued_by_underscore, cases, check, digits_behind_a_surname_with_glued_digits,
                        digits_of_a_run_beside_an_email_label, digits_of_a_run_in_the_web_round, judge, only_adds, opened, read, shown,
                        tail_of_a_name_behind_a_removed_parameter, transcript_at, Case, Finding, Msg, Out, Seeds, HIDDEN, MAP, NAME, PHONE07,
                        SUFFIX, TITLE, TRACK};

// ---------------------------------------------------------------- one line per rule
/// Map links and pairs of coordinates (issue #56)
#[test]
fn location_56() {
    only_adds("location (#56)", wa2md_core::engine::location::off_for_test, Seeds::new(&[
        "https://maps.google.com/?q=41.0123,28.9765", "https://maps.app.goo.gl/AbCdEf123", "maps.app.goo.gl/XyZwVu",
        "41.0123 28.9765", "41.0123,28.9765", "41.0123, 28.9765", "41.0123 90.5321", "12.345678, 65.432109",
        "geo:41.0123,28.9765", "41.01° N, 28.97° E", "https://www.google.com/maps/place/{}/@41.0123,28.9765,17z",
        "https://maps.google.com/?q={}", "konum: {} 41.0123, 28.9765",
    ], MAP));
}

/// The phone shapes that read only what the other rules left: the UK mobile, 07 and nine digits (issue #6)
#[test]
fn phone_rest_6() {
    only_adds("phone_rest (#6)", wa2md_core::engine::patterns::phone_rest_off_for_test, Seeds::new(&[
        "07700 900123", "07700900123", "07700 900 123", "0770 090 0123", "077 0090 0123", "(07700) 900123", "07911\u{2013}234568",
        "07700\u{a0}900123", "071 {}", "0730 {}", "0712 {}", "07700 {}", "(0771) {}", "07700 900 {}", "{} 07700 900123",
        "07700 900123 {}", "Sipariş {} 07700 900123", "Ref {} 07700900123",
    ], PHONE07));
}

/// The tracking parameters of links are taken out (issues #10 and #47)
#[test]
fn tracking_47() {
    only_adds("tracking (#10, #47)", wa2md_core::engine::tracking::off_for_test, Seeds::new(&[
        "https://www.example.com/a?igsh=abc12", "https://youtu.be/x?si=abc12&t=5", "https://example.com/s?a=12&fbclid=abc12",
        "https://www.example.com/a\u{ff1f}igsh=abc12", "https://example.com/r?u=https://example.org/p?utm_source=x&igsh=abc12",
        "instagram.com/p/x/?igsh=abc12", "https://example.com/s/5?igsh=abc,{}", "https://example.com/{}?igsh=abc12",
        "https://example.com/s?igsh={}", "https://example.com/s?igsh=abc12&n={}", "https://example.com/s?n={}&gclid=abc12",
        "https://example.com/s?igsh=abc12&fbclid=abc34 {}", "{} https://example.com/s?gclid=12",
    ], TRACK).except(67, "web round: the rest of a digit run whose head went with a removed parameter", digits_of_a_run_in_the_web_round)
        .except(64, "web round: the rest of a participant's name whose ASCII head went with a removed value", tail_of_a_name_behind_a_removed_parameter)
        .except(68, "web round: the rest of a digit run beside an e-mail label that took a part of it", digits_of_a_run_beside_an_email_label));
}

/// The name that only a title shows: a word of no list before `Bey` / `Hanım` (issue #40)
#[test]
fn title_names_40() {
    only_adds("title names (#40)", wa2md_core::engine::patterns::title_names_off_for_test, Seeds::new(&[
        "Zorvan Bey", "Velmor Hanım", "zorvan bey", "Tavro Bey'e", "Dortel Hanım'ın", "ZORVAN BEY", "{} Bey", "{} Hanım",
        "Dortel Bey ile {}", "Quell Hanım {}", "{} Zorvan Bey", "Sayın {} Bey",
    ], TITLE));
}

/// The Turkish suffix after a label is rewritten to the form of the label (issue #38)
#[test]
fn suffix_fit_38() {
    only_adds("suffix fit (#38)", wa2md_core::suffix::off_for_test, Seeds::new(&[
        "Zorvan'ın", "Quell'e", "Tavro'dan", "Şölen'in", "Zorvan\u{2019}a", "0532 111 22 33'ü ara", "{}'nin", "{}'e", "{}'ye sor",
        "{}'da", "{}\u{2019}nin", "Zorvan Quell'in {}", "{}'ın {}'si", "Zorvan'ınmış {}",
    ], SUFFIX));
}

/// The plain forms: a text is also masked as a person reads it, without hidden characters and marks (issue #37)
#[test]
fn plain_forms_37() {
    only_adds("plain forms (#37)", wa2md_core::engine::anonymizer::plain_forms_off_for_test, Seeds::new(&[
        "Zor\u{200b}van Quell", "0532\u{200b}111 22 33", "Que\u{301}ll", "tavro\u{ad}.kaplo@example.com", "Z\u{200c}orvan",
        "0\u{200e}532 111\u{200b}22 33", "{}\u{200b}", "\u{200e}{}", "Zor\u{200b}van {}", "{} Que\u{301}ll", "\u{ff10}532 111 22 33",
        "Zorvan\u{a0}Quell {}", "Zo\u{34f}rvan {}",
    ], HIDDEN).except(63, "a participant's ASCII surname glued by _ or a digit is readable on main in any chat", bare_surname_glued_by_underscore)
        .except(68, "web round: the rest of a digit run beside an e-mail label that took a part of it", digits_of_a_run_beside_an_email_label));
}

/// Surnames as they are typed: a listed surname in lower case or one in `-oğlu` directly after a first name, and the
/// family form `-oğulları` with its case suffixes (issue #58)
#[test]
fn typed_surnames_58() {
    only_adds("typed surnames (#58)", wa2md_core::engine::patterns::typed_surnames_off_for_test, Seeds::new(&[
        "Selin yılmaz", "Ayşe öztürk aradı", "Naime zorvanoğlu", "dün Zelvo zorvanoğluna sordum", "Ayşe demiroğlu'na sor",
        "zorvanoğulları", "zorvanoğullarından biri", "Zorvanoğullarına", "velmoroğullarının", "zorvanogullarindan",
        "Selin yılmaz34 geldi", "Selin yılmaz_velmor", "zorvanoğulları_1985 geldi", "Kişi 3 demiroğlu", "Selin\u{a0}yılmaz aradı",
        "Selin yılmaz {}", "Ayşe demiroğlu {}", "{} yılmaz", "{} zorvanoğlu", "zorvanoğulları {}", "{} zorvanoğullarından",
        "Selin yılmaz 12345678 {}", "https://example.com/s?igsh=abc-Selin yılmaz {}",
    ], NAME).except(65, "web round: the rest of a digit run whose start was glued to a surname", digits_behind_a_surname_with_glued_digits));
}

// ---------------------------------------------------------------- the comparison can fail (without this it proves nothing)
/// The reading of an output against its input, on the cases of the reviews
#[test]
fn the_reading_sees_what_a_rule_opens() {
    // a rule takes the head of a phone: the tail is readable (#6 round 1, #57 round 1)
    assert_eq!(opened("0712 0532111 2233", "0712 [telefon]", "[telefon] 2233"), ("2233".to_string(), false));
    let (was, now) = (read("Oda 071 0049 1512 3456789", "Oda 071 [phone]"), read("Oda 071 0049 1512 3456789", "Oda [phone] 3456789"));
    assert!(was.readable[..7].iter().all(|x| *x) && was.readable[8..].iter().all(|x| !*x), "{:?}", was.readable);
    assert!(!now.readable[4] && now.readable[18..].iter().all(|x| *x), "{:?}", now.readable);
    // the rest of a number on the next line (#57 round 1, finding 3)
    assert_eq!(opened("TC kimlik no: 100 000\n000 78", "TC kimlik no: [no]\n[no]", "TC kimlik no: [tckn]\n000 78").0, "00078");
    // a typed label keeps its digits (#56 round 1, finding 1)
    assert_eq!(opened("Person 5550147\n41.0123 28.9765", "Person [number]\n[location]", "Person 5550147\n[location]").0, "5550147");
    // text glued to a masked word, and a digit glued to the number of a label (#58 round 1)
    assert_eq!(opened("Selin yılmaz_velmor geldi", "Kişi 3 [ad] geldi", "Kişi 3_velmor geldi").0, "velmor");
    // (the label may be `Kişi 3` or `Kişi 33`: what is reported is readable in both readings)
    assert_eq!(opened("Selin yılmaz34 geldi", "Kişi 3 [ad] geldi", "Kişi 334 geldi"), ("4".to_string(), true));
    // a word that opens (#49 round 3)
    assert_eq!(opened("Sayın Dortel Zelvo", "Sayın Kişi 4", "Sayın Kişi 4 Zelvo").0, "Zelvo");
    // a hidden character cuts a number (#56 round 1, finding 2)
    assert_eq!(opened("0532 111\u{200b}\n22 33", "[no]\n[no]", "[konum]\n22 33").0, "2233");
}

/// What is no finding: another label, another label number, more masked, text taken out, a refitted suffix
#[test]
fn the_reading_accepts_what_only_adds() {
    for (input, off, on) in [
        ("0532 111 22 33 Zorvan", "[telefon] Kişi 2", "[konum] Kişi 2"),
        ("Zorvan geldi, Quell de", "Kişi 2 geldi, Kişi 3 de", "Kişi 3 geldi, Kişi 4 de"),
        ("ara 0712 0532111 2233", "ara 0712 [telefon]", "ara [telefon]"),
        ("bak https://example.com/a?igsh=abc12 tamam", "bak https://example.com/a?igsh=abc12 tamam", "bak https://example.com/a tamam"),
        ("Zorvan'ın arabası", "Kişi 2'ın arabası", "Kişi 2'nin arabası"),
        ("Kişi 234 yazdı, Zorvan okudu", "Kişi 234 yazdı, Kişi 2 okudu", "Kişi 234 yazdı, Kişi 3 okudu"),
        ("Person 5550147 wrote", "Person 5550147 wrote", "Person [number] wrote"),
        // the label of a person inside an address has no blank
        ("532 111 22 33tavro.kaplo@example.com", "[telefon]tavro.ka[e-posta]", "[telefon]Kişi-2"),
        // a suffix that the engine rewrote behind a mask, with the rule off and on; the mask goes with the removed text
        ("https://example.com/p?utm_source=x&igsh=abc12_Zorvan'nin", "https://example.com/p?utm_source=x&[parola]'nın", "https://example.com/p?utm_source=x'nın"),
        // a refitted suffix whose letters also stand in the masked name, with a mask right behind it
        ("tamsel'da50532 111 22 33", "Kişi 3'da[no]", "Kişi 3'te[no]"),
        ("Sn. Quell'da50532 111 22 33", "Sn. Kişi 3'da[no]", "Sn. Kişi 3'te[no]"),
        // text taken out before a typed label and before a number that was masked
        ("https://example.com/s?igsh=abc12&fbclid=abc34 Kişi 234\n0532 111 22 33", "https://example.com/s?igsh=abc12&fbclid=abc34 Kişi 234\n[telefon]",
         "https://example.com/s Kişi 234\n[telefon]"),
        ("https://example.com/s?a=12&fbclid=abc12-+905321112233", "https://example.com/s?a=12&fbclid=abc12-[telefon]", "https://example.com/s?a=12"),
        // a hidden character before a typed label that stays
        ("x \u{200e}Person 5550147 y Zorvan", "x Person 5550147 y Zorvan", "x Person 5550147 y Person 2"),
        // the number of a label cleared beside a location: the word of the label is no text of the message
        ("Mr Demiroğlu 41.0123, 28.9765", "Mr Person 2 41.0123, 28.9765", "Mr Person [number] [location]"),
        ("Kaplo Tavro geo:41.0123,28.9765", "Kişi 1 Kişi 1 geo:41.0123,28.9765", "Kişi 1 Kişi [no] [konum]"),
    ] {
        assert_eq!(opened(input, off, on), (String::new(), false), "{input:?}");
    }
}

fn one(texts: &[&str], names: &[&str], numbers: &[&str], shape: bool) -> Case {
    Case { people: vec!["Naime Xandor".to_string()], msgs: texts.iter().map(|t| Msg { who: 0, quote: None, text: t.to_string() }).collect(),
           shape, tags: 0, names: names.iter().map(|x| x.to_string()).collect(), marks: vec!["solen.demiroglu@example.com".to_string()],
           numbers: numbers.iter().map(|x| x.to_string()).collect(), what: "built by hand".to_string() }
}

fn out(state: &str, msgs: &[&str]) -> Out {
    Out { path: "web round", state: state.to_string(), msgs: msgs.iter().map(|x| x.to_string()).collect(), reply: format!("{state} {msgs:?}") }
}

/// The kinds of the findings (a round sent only with the rule has one finding for each thing that is readable)
fn kinds(case: &Case, off: &Out, on: &Out) -> Vec<&'static str> {
    let mut k: Vec<&'static str> = judge(case, "tr", off, on).iter().map(|f| f.kind).collect();
    k.dedup();
    k
}

/// A word that opens in a LATER message is a finding of that message (what the engine learned changed)
#[test]
fn a_word_that_opens_in_a_later_message_is_found() {
    let case = one(&["Tarvo Dortel müdür nerede", "Sayın Dortel Zelvo"], &["Dortel"], &[], true);
    let found = judge(&case, "tr", &out("new", &["Kişi 3 müdür nerede", "Sayın Kişi 4"]), &out("new", &["Kişi 3 nerede", "Sayın Kişi 4 Zelvo"]));
    assert_eq!(found.len(), 1);
    assert!(found[0].kind == "opened" && found[0].text.contains("message 2 (a later message)") && found[0].text.contains("\"Zelvo\""), "{}", found[0].text);
}

/// A round that is refused without the rule and goes out with it has no "before" to compare with: it is read directly
#[test]
fn a_round_sent_only_with_the_rule_is_read_for_raw_data() {
    let case = one(&["Şo\u{308}len burada, solen_a da; ara 0532 111 22 33"], &["Şölen", "Demiroğlu"], &["05321112233"], true);
    let refused = out("leak", &[]);
    for (text, bad) in [
        ("[ad] burada, solen_a da; ara [telefon]", true),           // the bare letters of a name (#58 round 2, finding 1)
        ("[ad] burada, s\u{200b}olen_a da", true),                   // through a hidden character
        ("Kişi 2 burada, [ad] da; ara 0532 11 [no] 22 33", false),   // six digits in a row are no number
        ("Kişi 2 burada, [ad] da; ara 0532 111\n22 33", true),       // seven digits over a line break
        ("yaz: solen.demiroglu@example.com", true),
        ("Kişi 2 burada, [ad] da; ara [telefon]", false),
        ("Kişi 2 burada, [ad] da; saat 18:30, 3 koli, Kişi 12", false),
    ] {
        assert_eq!(kinds(&case, &refused, &out("new", &[text])), if bad { vec!["sent"] } else { vec![] }, "{text:?}: {:?}", shown(&case, text));
    }
    // refused with the rule: nothing goes out, nothing to find
    assert!(kinds(&case, &out("new", &["x"]), &out("leak", &[])).is_empty());
}

/// A chat without a place of the rule must give the identical reply
#[test]
fn a_control_chat_that_differs_is_found() {
    let case = one(&["Zorvan geldi"], &["Zorvan"], &[], false);
    assert_eq!(kinds(&case, &out("new", &["Kişi 2 geldi"]), &out("new", &["Kişi 3 geldi"])), ["differs"]);
    let with_shape = one(&["Zorvan geldi"], &["Zorvan"], &[], true);
    assert!(kinds(&with_shape, &out("new", &["Kişi 2 geldi"]), &out("new", &["Kişi 3 geldi"])).is_empty());
}

fn self_seeds() -> Seeds {
    Seeds::new(&["41.0123, 28.9765", "https://maps.app.goo.gl/AbCdEf123", "konum: {} 41.0123, 28.9765"], MAP).chats(150)
}

/// A test-only "rule" that ends a mask too early: the last three characters of a message that ended in a mask stand
/// behind it again (the tail of a phone after a rule took its head)
fn cuts_a_tail(case: &Case, on: &mut Out) {
    if !on.sent() || on.msgs.len() != case.msgs.len() {
        return;
    }
    for (k, m) in case.msgs.iter().enumerate() {
        let input: Vec<char> = m.input().chars().collect();
        if on.msgs[k].ends_with(']') && input.len() >= 3 && input[input.len() - 1].is_alphanumeric() {
            let tail: String = input[input.len() - 3..].iter().collect();
            on.msgs[k].push_str(&tail);
        }
    }
}

/// A test-only "rule" that makes the engine forget: every message after the first is readable as typed
fn forgets_later(case: &Case, on: &mut Out) {
    if !on.sent() || on.msgs.len() != case.msgs.len() {
        return;
    }
    for k in 1..case.msgs.len() {
        on.msgs[k] = case.msgs[k].input();
    }
}

/// A test-only "rule" that reaches a chat without any of its shapes
fn reaches_too_far(case: &Case, on: &mut Out) {
    if !case.shape {
        on.reply.push(' ');
    }
}

/// Through the engine, on generated chats: each of the three test-only rules is reported, and so is a hook that
/// switches nothing. The same chats with the real engine on both sides and no such rule have no finding.
#[test]
fn a_rule_that_takes_a_mask_away_fails_the_comparison() {
    let nothing = check("no rule at all", |_| {}, &self_seeds(), None);
    println!("{}", nothing.summary());
    assert!(nothing.findings.is_empty() && nothing.compared > 500 && nothing.controls > 10, "{}", nothing.text());
    let silent = nothing.verdict().expect_err("a hook that switches nothing is an error");
    assert!(silent.contains("does not switch"), "{silent}");
    let fakes: [(&str, fn(&Case, &mut Out), &str, &str); 3] = [
        ("cuts a tail", cuts_a_tail, "opened", "readable with it on"),
        ("forgets later", forgets_later, "opened", "(a later message)"),
        ("reaches too far", reaches_too_far, "differs", "no shape of the rule"),
    ];
    for (name, fake, kind, words) in fakes {
        let r = check(name, |_| {}, &self_seeds(), Some(fake));
        println!("{}", r.summary());
        let said = r.verdict().expect_err("the comparison fails for a rule that takes a mask away");
        assert!(r.kinds().contains(&kind) && r.findings.iter().any(|f| f.kind == kind && f.text.contains(words)), "{name}: {said}");
        // at most ten cases are printed, with pack, path, texts and both outputs
        assert!(said.matches("\n  rule on:  ").count() <= 10 && said.contains("[packs ") && said.contains("rule off: "), "{name}: {said}");
    }
}

// ---------------------------------------------------------------- the fix round after review round 1 of #61
type Filter = fn(&Case, &Finding) -> bool;

const FILTERS: [(u32, Filter); 5] = [(67, digits_of_a_run_in_the_web_round), (68, digits_of_a_run_beside_an_email_label), (63, bare_surname_glued_by_underscore),
                                     (64, tail_of_a_name_behind_a_removed_parameter), (65, digits_behind_a_surname_with_glued_digits)];

/// The findings of a hand-built web round that all five filters together still report, and those that `filter` leaves out
fn through(case: &Case, off: &Out, on: &Out, filter: Filter) -> (Vec<String>, usize) {
    let found = judge(case, "tr", off, on);
    let left = found.iter().filter(|f| filter(case, f)).count();
    (found.iter().filter(|f| !FILTERS.iter().any(|(_, is)| is(case, f))).map(|f| f.text.clone()).collect(), left)
}

/// Each named filter leaves out the shape of its issue (the case of the issue) and nothing that only looks like it: a
/// leak of the same look (digits in the web round, letters of a name in capitals, anything in a sent round) is reported
/// with all five filters active.
#[test]
fn a_filter_leaves_out_the_shape_of_its_issue_and_nothing_else() {
    let mut plain = one(&["x"], &[], &[], true);
    // #67, what the fix of #62 left open: the leak check cleared the run with the rule off; the tracking removal takes its
    // head with a parameter (the part of #62 in which a LABEL took a part of the run is fixed on main: a look-alike now, see
    // `the_filter_of_the_digit_run_reports_what_only_looks_like_its_issue`)
    plain.msgs[0].text = "https://example.com/a?igsh=12 34567".to_string();
    let (told, left) = through(&plain, &out("new", &["https://example.com/a?igsh=[no]"]), &out("new", &["https://example.com/a 34567"]),
                               digits_of_a_run_in_the_web_round);
    assert!(told.is_empty() && left == 1, "the digit run behind a removed parameter, its shape: {told:?} {left}");
    plain.msgs[0].text = "https://example.com/s?igsh=abc12&fbclid=abc34 07700\u{30fb}900\u{30fb}123".to_string();
    let (told, left) = through(&plain, &out("new", &["https://example.com/s?igsh=abc12&fbclid=abc[no]\u{30fb}900\u{30fb}123"]),
                               &out("new", &["https://example.com/s 07700\u{30fb}900\u{30fb}123"]), digits_of_a_run_in_the_web_round);
    assert!(told.is_empty() && left == 1, "the digit run behind a removed parameter, the end of a value: {told:?} {left}");
    // the look of #67 and #65 (digits only, web round, a letter before a digit in the chat), not their shape: the digits
    // stood under the label of a RULE, and a rule shows their tail
    plain.msgs[0].text = "abc12 ara 0532 111 22 33".to_string();
    for filter in [digits_of_a_run_in_the_web_round as Filter, digits_behind_a_surname_with_glued_digits] {
        let (told, left) = through(&plain, &out("new", &["abc12 ara [telefon]"]), &out("new", &["abc12 ara [telefon]22 33"]), filter);
        assert!(told.len() == 1 && told[0].contains("\"2233\"") && left == 0, "the tail of a phone behind its label: {told:?} {left}");
    }
    // #65: the head of the run is glued to a surname form of #58 and goes with it
    plain.msgs[0].text = "Zorvanoğullarına507700-900-123".to_string();
    let (told, left) = through(&plain, &out("new", &["Zorvanoğullarına[no]"]), &out("new", &["Kişi 3-900-123"]), digits_behind_a_surname_with_glued_digits);
    assert!(told.is_empty() && left == 1, "#65, its shape: {told:?} {left}");
    // the same digits glued to a word that is no surname form: not #65
    plain.msgs[0].text = "abcdef507700-900-123".to_string();
    assert_eq!(through(&plain, &out("new", &["abcdef[no]"]), &out("new", &["[kod]-900-123"]), digits_behind_a_surname_with_glued_digits).1, 0);
    // #64: the removal takes `?igsh=` and the ASCII head of a participant's name in capitals that is glued to it (the
    // labels are those of the pack of the round, tr: a label of another pack is no label there)
    let mut capitals = one(&["https://example.com/s?igsh=AYŞE YILMAZ 020"], &[], &[], true);
    capitals.people.push("Ayşe Yılmaz".to_string());
    capitals.what = "phone, with name upper case".to_string();
    let (told, left) = through(&capitals, &out("new", &["https://example.com/s?igsh=[ad] 020"]), &out("new", &["https://example.com/sŞE [ad] 020"]),
                               tail_of_a_name_behind_a_removed_parameter);
    assert!(told.is_empty() && left == 1, "#64, its shape: {told:?} {left}");
    // the look of #64 (letters of a name in capitals, web round), not its shape: no parameter was removed before them
    capitals.msgs[0].text = "AYŞE YILMAZ geldi".to_string();
    let (told, left) = through(&capitals, &out("new", &["[ad] geldi"]), &out("new", &["AYŞE [ad] geldi"]), tail_of_a_name_behind_a_removed_parameter);
    assert!(told.len() == 1 && told[0].contains("\"AYŞE\"") && left == 0, "letters of a name that no removal stood before: {told:?} {left}");
    // #63: a sent round in which a participant's surname stands in ASCII letters, glued by `_`
    let mut sent = one(&["demiroglu_a burada, ara 0532 111 22 33"], &["Şölen", "Demiroğlu"], &["05321112233"], true);
    sent.people.push("Şölen Demiroğlu".to_string());
    sent.what = "name, then bare surname glued by _".to_string();
    let refused = out("leak", &[]);
    let (told, left) = through(&sent, &refused, &out("new", &["demiroglu_a burada, ara [telefon]"]), bare_surname_glued_by_underscore);
    assert!(told.is_empty() && left == 1, "#63, its shape: {told:?} {left}");
    // the look of #63 (a sent round of such a chat), not its shape: a phone, the name as it is written, the ASCII
    // spelling standing alone
    for (text, word) in [("demiroglu_a burada, ara 0532 111 22 33", "seven digits"), ("[ad]_a burada, Demiroğlu ara [telefon]", "the name"),
                         ("demiroglu burada, ara [telefon]", "the name")] {
        let (told, _) = through(&sent, &refused, &out("new", &[text]), bare_surname_glued_by_underscore);
        assert!(told.iter().any(|t| t.contains(word)), "{text:?} must be reported ({word}): {told:?}");
    }
}

// ---------------------------------------------------------------- the fix round after review round 2 of #61
/// Review round 2, finding 1: a readable name in square brackets is TEXT, whatever was dropped beside it (a hidden
/// character that the web round strips, a combining mark, a no-break space written as a blank). The harness took such a
/// text for a label that no pack names yet, and reported nothing.
#[test]
fn a_name_in_square_brackets_is_text_and_no_unknown_label() {
    for (input, off, on) in [
        ("[Zorvan\u{200e} Bey] 3", "[[ad] Bey] 3", "[Zorvan Bey] 3"),         // the case of the review
        ("[Zo\u{301}rvan Bey] 3", "[[ad] Bey] 3", "[Zorvan Bey] 3"),          // a combining mark is gone
        ("[Zorvan\u{a0}Bey] 3", "[[ad] Bey] 3", "[Zorvan Bey] 3"),            // a no-break space is written as a blank
        ("[Zor\u{200b}van] geldi", "[[ad]] geldi", "[Zorvan] geldi"),
        ("[Zor\u{ad}van\u{200c} Bey] 0532 111 22 33", "[[ad] Bey] [telefon]", "[Zorvan Bey] [telefon]"),
        ("(Zorvan\u{200e} Bey) 3", "([ad] Bey) 3", "(Zorvan Bey) 3"),         // in round brackets it was found before
    ] {
        assert_eq!(opened(input, off, on).0, "Zorvan", "{input:?}: {off:?} -> {on:?}");
    }
}

/// Review round 2, finding 1, the general rule: a text in square brackets that is no label of the packs of the round
/// and no text of the message is not guessed to be a label. The message is not judged: the finding is `unknown label`
/// (a rule that writes a new label declares it, tests/only_adds_labels.rs). A label of a pack that is not active is no
/// label either.
#[test]
fn a_text_in_square_brackets_that_no_pack_names_is_no_label() {
    let case = one(&["ara 0532 111 22 33"], &[], &[], true);
    assert_eq!(kinds(&case, &out("new", &["ara [telefon]"]), &out("new", &["ara [kart] 22 33"])), ["unknown label"]);
    // the label of the English pack in a round with the Turkish pack alone (`kinds` judges with the pack tr)
    assert_eq!(kinds(&case, &out("new", &["ara [telefon]"]), &out("new", &["ara [phone]"])), ["unknown label"]);
    // the labels of the pack, and a typed text in square brackets that stays, are judged as before
    assert!(kinds(&case, &out("new", &["ara [telefon]"]), &out("new", &["ara [iban]"])).is_empty());
    assert_eq!(kinds(&case, &out("new", &["ara [telefon]"]), &out("new", &["ara [iban] 22 33"])), ["opened"]);
    let typed = one(&["[not] ara 0532 111 22 33"], &[], &[], true);
    assert!(kinds(&typed, &out("new", &["[not] ara [telefon]"]), &out("new", &["[not] ara [iban]"])).is_empty());
}

/// Review round 2, finding 2, the filter of the digit run behind a removed parameter (#67, what is open of #62): a leak that
/// only looks like its issue is reported with all five filters active.
#[test]
fn the_filter_of_the_digit_run_reports_what_only_looks_like_its_issue() {
    let mut case = one(&["0532 111 22 33 12345678"], &[], &[], true);
    // the case of the review: the tail of a phone beside another label; its own cover with the rule off was the label of
    // a RULE, the cleared-number label only stands beside it
    let (told, left) = through(&case, &out("new", &["[telefon] [no]"]), &out("new", &["[iban] 22 33 [no]"]), digits_of_a_run_in_the_web_round);
    assert!(told.len() == 1 && told[0].contains("\"2233\"") && left == 0, "the tail of a phone beside another label: {told:?} {left}");
    // the part of #62 that is fixed on main: a label takes a part of the run and no parameter is removed
    case.msgs[0].text = "07700 900123 0532".to_string();
    let (told, left) = through(&case, &out("new", &["[no]"]), &out("new", &["[telefon] 0532"]), digits_of_a_run_in_the_web_round);
    assert!(told.len() == 1 && told[0].contains("\"0532\"") && left == 0, "the rest of a run beside a new label: {told:?} {left}");
    // the head of the run is gone, but with no parameter: the digits stand in the path of the link
    case.msgs[0].text = "https://example.com/a/12 34567".to_string();
    let (told, left) = through(&case, &out("new", &["https://example.com/a/[no]"]), &out("new", &["https://example.com/a/ 34567"]), digits_of_a_run_in_the_web_round);
    assert!(told.len() == 1 && told[0].contains("\"34567\"") && left == 0, "the rest of a run whose head is gone without a parameter: {told:?} {left}");
    // the parameter stays and a label takes the head of the run
    case.msgs[0].text = "https://example.com/a?igsh=12 34567".to_string();
    let (told, left) = through(&case, &out("new", &["https://example.com/a?igsh=[no]"]), &out("new", &["https://example.com/a?igsh=[kod] 34567"]),
                               digits_of_a_run_in_the_web_round);
    assert!(told.len() == 1 && told[0].contains("\"34567\"") && left == 0, "the rest of a run behind a label in a parameter that stays: {told:?} {left}");
}

/// Review round 2, finding 2, the filter of #64: a WHOLE name that stays behind a removed parameter (no head of it is
/// gone), also in capitals, is reported; so is the tail of a name that is no participant's, and a tail whose head a
/// label took. The same shape as typed, not in capitals, is the issue too (main has it: `?gclid=12_Ayşe`).
#[test]
fn the_filter_of_64_reports_what_only_looks_like_its_issue() {
    let mut case = one(&["https://example.com/s?igsh=Zorvan geldi"], &[], &[], true);
    case.people.push("Zorvan Quell".to_string());
    case.people.push("Ayşe Yılmaz".to_string());
    // the case of the review
    let (told, left) = through(&case, &out("new", &["https://example.com/s?igsh=[ad] geldi"]), &out("new", &["https://example.com/sZorvan geldi"]),
                               tail_of_a_name_behind_a_removed_parameter);
    assert!(told.len() == 1 && told[0].contains("\"Zorvan\"") && left == 0, "a whole ASCII name behind a removed parameter: {told:?} {left}");
    case.msgs[0].text = "https://example.com/s?igsh=AYŞE geldi".to_string();
    let (told, left) = through(&case, &out("new", &["https://example.com/s?igsh=[ad] geldi"]), &out("new", &["https://example.com/sAYŞE geldi"]),
                               tail_of_a_name_behind_a_removed_parameter);
    assert!(told.len() == 1 && told[0].contains("\"AYŞE\"") && left == 0, "a whole name in capitals behind a removed parameter: {told:?} {left}");
    // the head of the name is not gone: a label took it, and the parameter stays
    case.msgs[0].text = "https://example.com/s?igsh=AYŞE geldi".to_string();
    let (told, left) = through(&case, &out("new", &["https://example.com/s?igsh=[ad] geldi"]), &out("new", &["https://example.com/s?igsh=[kod]ŞE geldi"]),
                               tail_of_a_name_behind_a_removed_parameter);
    assert!(told.len() == 1 && told[0].contains("\"ŞE\"") && left == 0, "the tail of a name behind a label: {told:?} {left}");
    // the shape of the issue with the name as typed (a hidden character in it), as main has it
    case.msgs[0].text = "https://example.com/s?gclid=12_Ayş\u{ad}e geldi".to_string();
    let (told, left) = through(&case, &out("new", &["https://example.com/s?gclid=[ad] geldi"]), &out("new", &["https://example.com/sş\u{ad}e geldi"]),
                               tail_of_a_name_behind_a_removed_parameter);
    assert!(told.is_empty() && left == 1, "#64, the name as typed: {told:?} {left}");
    // the shape of the issue, but the name of somebody who is no participant
    case.msgs[0].text = "https://example.com/s?igsh=GÜLŞEN geldi".to_string();
    let (told, left) = through(&case, &out("new", &["https://example.com/s?igsh=[ad] geldi"]), &out("new", &["https://example.com/sÜLŞEN geldi"]),
                               tail_of_a_name_behind_a_removed_parameter);
    assert!(told.len() == 1 && told[0].contains("\"ÜLŞEN\"") && left == 0, "the tail of a name of no participant: {told:?} {left}");
}

/// Review round 2, finding 2, the filter of #63: the ASCII spelling of a participant's name glued by LETTERS is
/// reported; glued by a digit it is the shape of the issue.
#[test]
fn the_filter_of_63_reports_what_only_looks_like_its_issue() {
    let mut sent = one(&["demiroglunun burada"], &["Şölen", "Demiroğlu"], &[], true);
    sent.people.push("Şölen Demiroğlu".to_string());
    let refused = out("leak", &[]);
    for text in ["demiroglunun burada", "bay xdemiroglu burada", "xdemiroglu_a burada", "demiroglu_a ve demiroglular burada"] {
        let (told, left) = through(&sent, &refused, &out("new", &[text]), bare_surname_glued_by_underscore);
        assert!(told.iter().any(|t| t.contains("the name")) && left == 0, "{text:?} must be reported: {told:?} {left}");
    }
    for text in ["demiroglu34 burada", "x_demiroglu burada", "demiroglu_a burada"] {
        let (told, left) = through(&sent, &refused, &out("new", &[text]), bare_surname_glued_by_underscore);
        assert!(told.is_empty() && left == 1, "{text:?} is the shape of #63: {told:?} {left}");
    }
}

/// Review round 2, finding 2, the filter of #65: the tail of a PHONE behind a surname form, where the engine wrote a
/// phone label in the run, is reported.
#[test]
fn the_filter_of_65_reports_what_only_looks_like_its_issue() {
    let mut case = one(&["zorvanoğulları0532 111 22 33"], &[], &[], true);
    // the case of the review
    let (told, left) = through(&case, &out("new", &["zorvanoğulları[no]"]), &out("new", &["Kişi 3[telefon] 22 33"]), digits_behind_a_surname_with_glued_digits);
    assert!(told.len() == 1 && told[0].contains("\"2233\"") && left == 0, "the tail of a phone behind a surname form: {told:?} {left}");
    // the surname form stays readable and a mask takes the head of the run: no person label took the digits
    let (told, left) = through(&case, &out("new", &["zorvanoğulları[no]"]), &out("new", &["zorvanoğulları[telefon] 22 33"]), digits_behind_a_surname_with_glued_digits);
    assert!(told.len() == 1 && told[0].contains("\"2233\"") && left == 0, "the tail of a phone behind a surname that stays: {told:?} {left}");
    // the shape of the issue: its first row
    case.msgs[0].text = "zorvanoğulları12 34567".to_string();
    let (told, left) = through(&case, &out("new", &["zorvanoğulları[no]"]), &out("new", &["Kişi 3 34567"]), digits_behind_a_surname_with_glued_digits);
    assert!(told.is_empty() && left == 1, "#65, the first row of the issue: {told:?} {left}");
}

/// The filter of #68 (found on the merged main in this fix round): digits beside an e-mail label that took a part of
/// their run are its shape; the tail of a phone beside the address, and digits that open where the e-mail label took
/// nothing of their run, are reported.
#[test]
fn the_filter_of_68_reports_what_only_looks_like_its_issue() {
    let mut case = one(&["solen.demiroglu@example.com-0532\u{200b}111 22 33"], &[], &[], true);
    // the shape of the issue: its second row
    let (told, left) = through(&case, &out("new", &["[e-posta]\u{200b}[no]"]), &out("new", &["[e-posta] 22 33"]), digits_of_a_run_beside_an_email_label);
    assert!(told.is_empty() && left == 1, "#68, the second row of the issue: {told:?} {left}");
    // the tail of a phone beside an address: its own cover with the rule off was the label of a rule
    case.msgs[0].text = "0532 111 22 334tavro.kaplo@example.com".to_string();
    let (told, left) = through(&case, &out("new", &["[telefon][e-posta]"]), &out("new", &["0532 111 22 [e-posta]"]), digits_of_a_run_beside_an_email_label);
    assert!(told.len() == 1 && told[0].contains("\"053211122\"") && left == 0, "the head of a phone beside an address: {told:?} {left}");
    // cleared digits open, and an address stands in the message, but its label took no digit of their run
    case.msgs[0].text = "12 34567 x tavro.kaplo@example.com".to_string();
    let (told, left) = through(&case, &out("new", &["[no] x [e-posta]"]), &out("new", &["12 [iban] x [e-posta]"]), digits_of_a_run_beside_an_email_label);
    assert!(told.len() == 1 && told[0].contains("\"12\"") && left == 0, "digits beside another label, an address elsewhere: {told:?} {left}");
}

/// A test-only "rule" that leaks ONLY in the web round: behind the label of a phone that ends a message, the last four
/// digits of the message stand again on a line of their own (a label that hides them from the leak check across a line
/// break). The file path is untouched. It also acts on a message that holds a cleared-number label (`[no]`,
/// `[number]`): no filter may take that for the shape of its issue (review round 2).
fn leaks_digits_in_the_web_round(case: &Case, on: &mut Out) {
    if on.path != "web round" || !on.sent() || on.msgs.len() != case.msgs.len() {
        return;
    }
    for (k, m) in case.msgs.iter().enumerate() {
        let input: Vec<char> = m.input().chars().collect();
        let n = input.len();
        if (on.msgs[k].ends_with("[telefon]") || on.msgs[k].ends_with("[phone]")) && n >= 4 && input[n - 4..].iter().all(|c| c.is_ascii_digit()) {
            let tail: String = input[n - 4..].iter().collect();
            on.msgs[k].push('\n');
            on.msgs[k].push_str(&tail);
        }
    }
}

/// Through the engine with all five filters active: the rule that leaks only in the web round is reported there (digits
/// only: the look of #67, #68 and #65), no filter leaves any of it out, and the file path has no finding.
#[test]
fn a_leak_only_in_the_web_round_is_reported_with_the_filters_active() {
    let seeds = self_seeds().except(67, "the filter of #67", digits_of_a_run_in_the_web_round)
        .except(68, "the filter of #68", digits_of_a_run_beside_an_email_label)
        .except(63, "the filter of #63", bare_surname_glued_by_underscore)
        .except(64, "the filter of #64", tail_of_a_name_behind_a_removed_parameter)
        .except(65, "the filter of #65", digits_behind_a_surname_with_glued_digits);
    let r = check("leaks digits in the web round", |_| {}, &seeds, Some(leaks_digits_in_the_web_round));
    println!("{}", r.summary());
    let said = r.verdict().expect_err("a leak in the web round alone fails the comparison");
    assert!(r.findings.iter().any(|f| f.kind == "opened" && f.path == "web round" && f.opened.chars().all(|c| c.is_ascii_digit())), "{said}");
    assert!(r.findings.iter().all(|f| f.path == "web round"), "{said}");
    assert!(r.excluded.len() == 5 && r.excluded.iter().all(|e| e.contains(": 0 findings (")), "a filter left a part of the leak out: {:?}", r.excluded);
    // the fake rule did act beside a cleared-number label, and that leak is among the findings
    let beside_cleared = r.findings.iter().filter(|f| f.kind == "opened" && (f.text.contains("[no]") || f.text.contains("[number]"))).count();
    assert!(beside_cleared > 0, "no chat of the run has the leak in a message with a cleared-number label: {}", r.summary());
}

/// A test-only "rule" under which no web round goes out
fn kills_the_web_round(_: &Case, on: &mut Out) {
    if on.path == "web round" {
        on.state = "leak".to_string();
        on.msgs.clear();
    }
}

/// A path on which nothing is compared is no green comparison (review round 1, finding 3)
#[test]
fn a_path_on_which_nothing_is_compared_fails() {
    let r = check("no web round goes out", |_| {}, &self_seeds(), Some(kills_the_web_round));
    println!("{}", r.summary());
    let said = r.verdict().expect_err("a dead web round is an error");
    assert!(said.contains("too few chats were compared on the web round"), "{said}");
}

fn without_hidden(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii() || c.is_alphanumeric()).collect()
}

/// A round that goes out only with the rule is read for every number of the chat: also the numbers in the shapes of the
/// rule and in the later forms (review round 1, finding 2)
#[test]
fn a_sent_round_is_read_for_the_numbers_of_every_text() {
    let mut runs = 0;
    for case in cases(&Seeds::new(&["07700900123", "ara 07911 234568 {}"], 0).chats(200)) {
        for m in &case.msgs {
            let text = m.input();
            for run in text.split(|c: char| !c.is_ascii_digit()).filter(|r| r.len() >= 7) {
                runs += 1;
                assert!(shown(&case, run).is_some(), "the digits {run:?} of {text:?} could go out unseen in a round sent only with the rule ({})", case.what);
            }
        }
    }
    assert!(runs > 50, "{runs}");
}

/// Beside a shape stands every person of the generator in turn (review round 1, finding 4: two people never had one)
#[test]
fn every_person_gets_a_turn_beside_a_shape() {
    let all = cases(&Seeds::new(&["ŞEKİL"], 0));
    for surname in ["Quell", "Kaplo", "Tamsel", "Demiroğlu", "Yılmaz", "Çelik", "Harrison", "Velmor", "Kowalczyk", "Karakoç"] {
        for kind in ["surname,", "title Bey,", "title Mr,"] {
            assert!(all.iter().any(|c| c.shape && c.what.starts_with(kind) && c.msgs.iter().any(|m| without_hidden(&m.input()).contains(surname))),
                    "no chat has the neighbour {kind:?} of {surname} beside the shape");
        }
    }
}

/// The comparison reads by PLACES: a tail that a rule shows is found also when the same digits stand readable elsewhere
/// in the message (review round 1: missed at any length)
#[test]
fn a_tail_is_found_when_the_same_digits_stand_elsewhere() {
    let input = "22 33 0532 111 22 33 0212 345 67 89";
    // the case of the review with labels of the packs (the review's own label `[kart]` is of no pack: the same assertion
    // with that label DECLARED is in tests/only_adds_labels.rs, `a_declared_label_is_a_label`)
    assert_eq!(opened(input, "22 33 [telefon] [telefon]", "[telefon]22 33 [telefon]").0, "2233");
    assert_eq!(opened(input, "22 33 [telefon] [telefon]", "[iban] 22 33 [telefon]").0, "2233");
    // no finding: the readable digits stand where they stood
    for on in ["22 33 [telefon] [telefon]", "22 33 [konum] [telefon]", "22 33 [telefon]"] {
        assert_eq!(opened(input, "22 33 [telefon] [telefon]", on), (String::new(), false), "{on:?}");
    }
}

/// The dotted initials of the ten people of the generator (given name and surname)
const INITIALS: [&str; 10] = ["Z.Q.", "T.K.", "B.T.", "Ş.D.", "A.Y.", "D.Ç.", "K.H.", "S.V.", "J.K.", "Z.K."];

/// A message of the chat holds the dotted initials of a person, not glued behind a letter or digit (the legal form
/// `A.Ş.` of a company is none of them): the SHAPE in the text, whatever the generator called the chat
fn has_dotted_initials(c: &Case) -> bool {
    c.msgs.iter().any(|m| {
        let text = without_hidden(&m.input());
        INITIALS.iter().any(|i| text.match_indices(*i).any(|(at, _)| !text[..at].chars().last().map_or(false, |x| x.is_alphanumeric())))
    })
}

/// What the reviews of the rules asked for stands in the generated chats (review round 1 of #61, generator gaps)
#[test]
fn the_generator_holds_what_the_reviews_asked_for() {
    let all = cases(&Seeds::new(&["ŞEKİL {}"], 0));
    for kind in ["with a namesake (the same given name)", "with a namesake (the same surname)", "short form of a three-word name", "title Rev",
                 "title Prof", "company with a legal form", "initial before a surname", "order word beside a phone"] {
        let n = all.iter().filter(|c| c.what.contains(kind)).count();
        assert!(n >= 2, "{n} chats hold {kind:?}");
    }
    // by the SHAPE in the text, not by the name the generator gave the chat: the text of a message that goes into the web
    // round as the transcript of a voice message holds the shape of the rule
    let spoken = all.iter().filter(|c| transcript_at(c).map_or(false, |i| c.msgs[i].quote.is_none() && without_hidden(&c.msgs[i].text).contains("ŞEKİL"))).count();
    assert!(spoken >= 2, "{spoken} chats send the shape of the rule as a transcript");
    let initials = all.iter().filter(|c| has_dotted_initials(c)).count();
    assert!(initials >= 2, "{initials} chats hold dotted initials of a person of the generator");
    for text in ["Ltd", "A.Ş.", "Ltd. Şti.", "Inc", "GmbH", "Zelvo Karakoç", "Rasim Karakoç", "Zorvan Quell ve Zorvan Kaplo", "z. Quell", "Z. Quell",
                 "Z.Q.", "Rev Quell", "Prof Quell", "Sipariş", "Kod: ", "Order ", "Ref "] {
        assert!(all.iter().any(|c| c.msgs.iter().any(|m| without_hidden(&m.input()).contains(text))), "no chat holds {text:?}");
    }
}

/// The shapes of the open findings of the reviews of #57, #49, #5 and #11 (round 3 each) stand in the generated chats: a
/// predicate per shape on the chats of one call, at the default size
#[test]
fn the_generator_holds_the_shapes_of_the_open_review_findings() {
    let all = cases(&Seeds::new(&["ŞEKİL {}"], 0));
    let words = |t: &str| t.split(' ').map(|w| w.to_string()).collect::<Vec<_>>();
    let pair = |first: &dyn Fn(&Msg) -> Option<String>, then: &dyn Fn(&Msg, &str) -> bool| {
        all.iter().filter(|c| (0..c.msgs.len()).any(|i| match first(&c.msgs[i]) {
            Some(name) => c.msgs[i + 1..].iter().any(|m| then(m, &name)),
            None => false,
        })).count()
    };
    // #57: a name between a keyword and a number in the quote, the rest of the number in the text
    let split = all.iter().filter(|c| c.msgs.iter().any(|m| m.text == "000 78" && m.quote.as_deref().map_or(false, |q| {
        let w = words(q);
        q.starts_with("TC kimlik no: ") && q.ends_with(" 100 000") && w.len() >= 7 && w[w.len() - 3].chars().all(|x| x.is_uppercase())
    }))).count();
    // #49: a name that only the title `müdür` shows, then a new title word, the surname and another word behind it
    let title = pair(&|m| { let w = words(&m.text); if m.text.ends_with(" müdür nerede") && w.len() >= 4 { Some(w[w.len() - 3].clone()) } else { None } },
                     &|m, name| { let w = words(&m.text); w.len() == 3 && w[0] == "Sayın" && w[1] == name });
    // #5: a title of no list before a name after an asking word, then the name alone
    let asking = pair(&|m| { let w = words(&m.text); if w.len() == 5 && w[0] == "tell" && w[2] == "Mrs" && w[4] == "called" { Some(w[3].clone()) } else { None } },
                      &|m, name| m.text == format!("{name} is here"));
    // #11: dotted initials, a brand that begins with a filler word, a place name in a company name, a name joined by a dot
    let brand = pair(&|m| if m.text.starts_with("Phonexa Ltd") { Some(String::new()) } else { None }, &|m, _| m.text == "Phonexa called");
    let place = pair(&|m| if m.text == "Gebze Nakliyat Ltd. Şti." { Some(String::new()) } else { None }, &|m, _| m.text == "Gebze Nakliyat aradı");
    let dotted = pair(&|m| if m.text == "Kargo Lojistik A.Ş." { Some(String::new()) } else { None }, &|m, _| m.text == "kargo.lojistik yazdı");
    let initials = all.iter().filter(|c| has_dotted_initials(c)).count();
    // the label of a name that two people share, as typed text
    let unknown = all.iter().filter(|c| c.msgs.iter().any(|m| m.input().contains("Person ?") || m.input().contains("Kişi ?"))).count();
    let counts = [("#57 name between keyword and number over quote and text", split), ("#49 title-learned name, new title word", title),
                  ("#5 title before a name after an asking word", asking), ("#11 brand with a filler word", brand), ("#11 place name in a company", place),
                  ("#11 name joined by a dot", dotted), ("#11 dotted initials", initials), ("the label of a shared name", unknown)];
    println!("the shapes of the open review findings in {} chats: {counts:?}", all.len());
    for (shape, n) in counts {
        assert!(n >= 2, "{n} chats hold the shape {shape:?}");
    }
}
