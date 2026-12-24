//! A new rule only adds masks (issue #61): the ONE comparison of "rule off" against "rule on" for every rule that has a
//! test hook. A branch with a new rule adds one test here: its `*_off_for_test` hook and the shapes the rule acts on.
//! The generator and the comparison are in tests/common/only_adds.rs; NOTES-port.md ("A new rule only adds masks") says
//! what they cover and what they cannot see. Invented names and numbers only.

mod common;

use common::only_adds::{bare_surname_glued_by_underscore, check, digits_of_a_run_in_the_web_round, judge, only_adds, opened, read, shown,
                        tail_of_a_name_behind_a_removed_parameter, Case, Msg, Out, Seeds, HIDDEN, MAP, NAME, PHONE07, SUFFIX, TITLE, TRACK};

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
    ], PHONE07).except(62, "web round: the rest of a digit run beside the new phone label", digits_of_a_run_in_the_web_round));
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
    ], TRACK).except(62, "web round: the rest of a digit run beside a removed parameter", digits_of_a_run_in_the_web_round)
        .except(64, "web round: the rest of a name in capitals glued to a removed value", tail_of_a_name_behind_a_removed_parameter));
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
    ], HIDDEN).except(62, "web round: the rest of a digit run beside a number that only the plain form shows", digits_of_a_run_in_the_web_round)
        .except(63, "a participant's ASCII surname glued by _ is readable on main in any chat", bare_surname_glued_by_underscore));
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
    ], NAME));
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

fn kinds(case: &Case, off: &Out, on: &Out) -> Vec<&'static str> {
    judge(case, "tr", off, on).iter().map(|f| f.kind).collect()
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

#[test]
fn rows_of_the_issues() {
    use common::only_adds::row;
    use wa2md_core::engine::{anonymizer::plain_forms_off_for_test as plain, patterns::phone_rest_off_for_test as phone, tracking::off_for_test as track};
    for t in ["07700 900123 0532", "0123 07700 900123", "07700 900123\n0532 11"] {
        row(62, phone, "Orhan Plimm", "selam", t);
    }
    for t in ["https://example.com/a?igsh=12 34567", "https://example.com/s?igsh=07700/900/123"] {
        row(62, track, "Orhan Plimm", "selam", t);
    }
    row(62, plain, "Orhan Plimm", "selam", "900123\n\u{ff10}532 111 22 33");
    row(63, plain, "Şölen Demiroğlu", "tamam", "demiroglu_a burada");
    row(63, plain, "Şölen Demiroğlu", "tamam", "demiroglu burada");
    row(64, track, "Deniz Çelik", "selam", "https://www.example.com/a\u{ff1f}igsh=abc125DENİZ ÇELİK");
    row(64, track, "Deniz Çelik", "selam", "https://www.example.com/a?igsh=DENİZ");
    row(64, track, "Ayşe Yılmaz", "selam", "https://example.com/s?igsh=AYŞE YILMAZ 020\u{2011}79\n46\u{2011}0123");
}

#[test]
fn rows_of_the_new_finding() {
    use common::only_adds::row;
    use wa2md_core::engine::patterns::typed_surnames_off_for_test as surnames;
    for t in ["Zorvanoğullarına507700-900-123", "zorvanoğulları507700-900-123", "zorvanoğulları12 34567", "zorvanoğulları1 234567",
              "zorvanoğulları_12 34567", "zorvanoğulları12\n34567", "zorvanoğulları12 3456", "zorvanoğulları 12 34567",
              "Selin yılmaz12 34567", "Ayşe demiroğlu12 34567", "Selin yılmaz34 532 111", "zorvanoğulları1234567"] {
        row(58, surnames, "Orhan Plimm", "selam", t);
    }
}
