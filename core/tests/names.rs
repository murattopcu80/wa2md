//! Turkish names that stayed readable: before `müdür`, alone in a line (issue #49), and a name that is also an everyday
//! word at the start of a sentence (issue #9). Invented names and lines only.

use serde_json::{json, Value};

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

/// A group chat of three senders (labels 1 to 3) and then these texts, masked
fn chat(texts: &[&str]) -> Vec<String> {
    chat_of(["Velko Darsun", "Brin Tamsel", "Korvin Zeld"], texts)
}

/// The same with these three senders
fn chat_of(who: [&str; 3], texts: &[&str]) -> Vec<String> {
    assert!(call(json!({"op": "config", "lang": "tr", "packs": ["tr"], "pinned": null, "missing": []}))["error"].is_null());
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
    // a count, not a target: no words because of this file
    assert!(wrong.len() <= 3);
}

// ---- a full name alone in a line (issue #49, point 2)

#[test]
fn a_full_name_alone_in_a_line_is_masked_as_a_whole() {
    check(&[
        ("1- Selvi Nur Tarvo", "1- Kişi 4"),
        ("Belgin Sönmezer Tarvo", "Kişi 4"),
        ("12. Belgin Sönmezer Tarvo", "12. Kişi 4"),
        ("3) Zelvo Narvik", "3) Kişi 4"),
        ("4-Zelvo Narvik", "4-Kişi 4"),
        ("- Zelvo Narvik", "- Kişi 4"),
        ("*Zelvo Narvik*", "*Kişi 4*"),
        ("Deniz Tarvo", "Kişi 4"),
        ("ZELVO NARVİK", "Kişi 4"),
        ("Liste:\n1- Selvi Nur Tarvo\n2- Zelvo Narvik\nbu kadar", "Liste:\n1- Kişi 4\n2- Kişi 5\nbu kadar"),
        // a participant's first name and one more word: the join rule gives it to the participant, as before
        ("Velko Tarvo", "Kişi 1"),
        ("Velko Nur Tarvo", "Kişi 4"),
        ("Velko Darsun", "Kişi 1"),
    ]);
}

#[test]
fn a_name_found_in_a_line_is_known_in_the_chat() {
    assert_eq!(chat(&["1- Selvi Nur Tarvo", "Selvi Nur Tarvo yarın gelecek", "dün Zelvo Narvik'e sordum", "Zelvo Narvik"]),
               ["1- Kişi 4", "Kişi 4 yarın gelecek", "dün Kişi 5'e sordum", "Kişi 5"]);
    // two people of a list who share the given name are two people
    assert_eq!(chat(&["1- Belgin Tarvo\n2- Belgin Narvik"]), ["1- Kişi 4\n2- Kişi 5"]);
    // the given name alone is still masked, with its suffixes, under the same label
    assert_eq!(chat(&["Belgin Sönmezer Tarvo", "Belgin geldi", "belginle konuştum"]), ["Kişi 4", "Kişi 4 geldi", "Kişi 4'le konuştum"]);
}

#[test]
fn a_name_line_takes_nothing_from_a_contact_name() {
    // the contact rule gives the parts of a name the label of the person; the line alone before it must not end that
    let out = chat(&["Arvo Dortel", "Arvo Dortel 0500 000 12 34", "dün Arvo Dortel gelmedi", "Zümrüt Çervo\n0500 000 12 35", "Zümrüt Çervo"]);
    for name in ["Arvo", "Dortel", "Zümrüt", "Çervo"] {
        assert!(!out.join("\n").contains(name), "{out:?}");
    }
}

#[test]
fn places_products_headings_and_greetings_stay() {
    stay(&["Üç Palet Su", "Yeni Fiyat Listesi", "1- Üç Palet Su", "2. Yeni Fiyat Listesi", "Kırmızı Biber", "Ankara İstanbul",
           "Atatürk Caddesi", "Mimar Sinan Üniversitesi", "İyi Bayramlar", "Teşekkür Ederim", "Toplantı Saati", "Satış Raporu",
           "Evet Tamam", "GELDİM ŞİMDİ", "Yarın Sabah", "Türk Lirası", "Temel Satranç Eğitimi", "Sipariş Listesi", "Güzel Haber"]);
}

#[test]
fn only_a_line_of_its_own_counts() {
    stay(&["Zelvo Narvik nerede kaldı", "Zelvo", "zelvo narvik", "Zelvo narvik", "Zelvo Narvik Torsu Mirdan Pirun", "Zelvo Narvik?",
           "3 Zelvo Narvik"]);
}

#[test]
fn full_names_alone_in_a_line_measured() {
    let lines = measure("olcum-ad-satirlari.txt");
    assert_eq!(lines.len(), 25);
    let words = |s: &str| s.split(|c: char| !c.is_alphabetic()).filter(|w| w.chars().count() > 1).map(|w| w.to_string()).collect::<Vec<_>>();
    let open: Vec<&String> = lines.iter().filter(|l| words(&chat(&[l.as_str()])[0]) != ["Kişi"]).collect();
    println!("issue 49 measurement: {} of 25 full names masked as a whole", 25 - open.len());
    assert!(open.is_empty(), "{open:?}");
}

#[test]
fn ordinary_lines_measured() {
    let lines = measure("olcum-satirlar.txt");
    assert_eq!(lines.len(), 80);
    let wrong: Vec<&String> = lines.iter().filter(|l| chat(&[l.as_str()])[0] != **l).collect();
    println!("issue 49 measurement: {} of 80 ordinary lines falsely masked: {wrong:?}", wrong.len());
    // a count, not a target: no words because of this file
    assert!(wrong.len() <= 8);
}

// ---- a name that is also an everyday word, at the start of a sentence (issue #9)

#[test]
fn a_word_name_with_evidence_is_masked_at_the_start_of_a_sentence() {
    for evidence in ["dün Deniz aradı", "Deniz abi geldi", "Deniz'e sor", "Deniz Kaya geldi", "deniz müdüre sor", "Sayın Deniz Tarvo"] {
        // before and after the evidence: the whole chat is known when it is masked
        let out = chat(&["Deniz yarın izinli", evidence, "tamam. Deniz gelmez"]);
        assert!(!out.join("\n").to_lowercase().contains("deniz"), "{evidence:?}: {out:?}");
        assert!(out[0].ends_with(" yarın izinli") && out[2].starts_with("tamam. Kişi "), "{evidence:?}: {out:?}");
    }
    assert_eq!(chat(&["Deniz yarın izinli", "dün Deniz aradı"]), ["Kişi 4 yarın izinli", "dün Kişi 4 aradı"]);
}

#[test]
fn a_word_name_of_a_participant_is_masked_at_the_start_of_a_sentence() {
    assert!(call(json!({"op": "config", "lang": "tr", "packs": ["tr"], "pinned": null, "missing": []}))["error"].is_null());
    let msgs: Vec<Value> = [("Deniz Tarvo", "selam"), ("Velko Darsun", "Deniz yarın izinli"), ("Brin Tamsel", "tamam")].iter()
        .map(|(s, t)| json!({"s": s, "p": [["text", t]]})).collect();
    let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "code": null, "extra": null,
                        "group": true, "no_media": true}));
    assert_eq!(r["msgs"][1]["parts"][0][1], "Kişi 1 yarın izinli");
}

#[test]
fn a_word_name_does_not_hide_the_full_name_that_begins_with_it() {
    let out = chat(&["yarın Sivas yükü\nZümrüt Çervo\n0500 000 12 34", "Yetkili: Zümrüt\n0500 000 12 35", "dorse boş\nZümrüt Çervo\n0500 000 12 36",
                     "ZÜMRÜT ÇERVO çıktı"]);
    assert!(!out.join("\n").to_lowercase().contains("çervo") && !out.join("\n").to_lowercase().contains("zümrüt"), "{out:?}");
}

#[test]
fn an_everyday_word_without_evidence_stays() {
    stay(&["Deniz yarın izinli", "Deniz çok dalgalı", "deniz kenarı", "Umut var mı", "Güneş açtı", "tamam. Bahar geldi"]);
    // another name is no evidence for this word
    assert_eq!(chat(&["Deniz çok dalgalı", "dün Umut aradı", "Bahar geldi"]), ["Deniz çok dalgalı", "dün Kişi 4 aradı", "Bahar geldi"]);
}

#[test]
fn the_lower_case_word_stays_also_with_evidence() {
    assert_eq!(chat(&["dün Deniz aradı", "deniz kenarında oturduk", "Deniz yarın izinli"]),
               ["dün Kişi 4 aradı", "deniz kenarında oturduk", "Kişi 4 yarın izinli"]);
}

#[test]
fn a_stray_capital_is_no_evidence_for_a_common_word() {
    // 'güzel', 'bilgi', 'türk': given names too, but a capital in mid-sentence is no person; a form of address is
    assert_eq!(chat(&["bugün Güzel geçti", "Güzel bir gün"])[1], "Güzel bir gün");
    assert_eq!(chat(&["Ege'ye gidiyoruz", "Ege çok sıcak"])[1], "Ege çok sıcak");
    assert_eq!(chat(&["Ege abi aradı", "Ege yarın izinli"]), ["Kişi 4 abi aradı", "Kişi 4 yarın izinli"]);
}

// ---- a name of a line opens nothing that was masked without it (review of issue #49)

/// The words (two letters and more) of a text
fn words_of(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphabetic()).filter(|w| w.chars().count() > 1).map(|w| w.to_string()).collect()
}

/// The invariant of the rule of full names alone in a line: no word of the chat is readable more often with the rule than
/// without it (the same engine with `name_lines_off_for_test`). Returns the words that are, with both results.
fn opened_by_name_lines(texts: &[&str]) -> Vec<String> {
    opened_of(["Velko Darsun", "Brin Tamsel", "Korvin Zeld"], texts)
}

/// The same with these three senders
fn opened_of(who: [&str; 3], texts: &[&str]) -> Vec<String> {
    wa2md_core::engine::patterns::name_lines_off_for_test(true);
    let without = chat_of(who, texts);
    wa2md_core::engine::patterns::name_lines_off_for_test(false);
    let with = chat_of(who, texts);
    let count = |out: &[String], w: &str| out.iter().flat_map(|t| words_of(t)).filter(|x| x == w).count();
    let mut all: Vec<String> = texts.iter().flat_map(|t| words_of(t)).collect();
    all.sort();
    all.dedup();
    all.into_iter().filter(|w| count(&with, w) > count(&without, w))
        .map(|w| format!("{w:?} of {texts:?} (senders {who:?})\n    without {without:?}\n    with    {with:?}")).collect()
}

fn upper_tr(s: &str) -> String {
    s.replace('i', "İ").replace('ı', "I").to_uppercase()
}

#[test]
fn a_name_line_that_begins_a_longer_name_leaves_the_rest_masked() {
    // the surname was masked before the rule ('Zelvo Kişi 4 yarın gelecek') and was readable with it ('Kişi 5 Karakoç ...')
    for texts in [["1- Zelvo Rasim", "Zelvo Rasim Karakoç yarın gelecek"], ["Zelvo Rasim Karakoç yarın gelecek", "1- Zelvo Rasim"],
                  ["1- Zelvo Rasim", "ZELVO RASİM KARAKOÇ yarın gelecek"], ["1- ZELVO RASİM", "Zelvo Rasim Karakoç yarın gelecek"],
                  ["1- Zelvo Rasim", "dün Zelvo Rasim Karakoç'e sor"], ["Zelvo Rasim", "Zelvo Rasim Karakoç'e sor"]] {
        let out = chat(&texts).join("\n").to_lowercase();
        assert!(!out.contains("karakoç") && !out.contains("rasim") && !out.contains("rasi̇m"), "{texts:?}: {out:?}");
    }
    // two names before a phone number
    for line in ["Tarvo Umut", "1- Tarvo Umut", "Zelvo Nur", "Tarvo Umut Zelvo"] {
        let texts = [line, "Tarvo Umut Zelvo Nur 0500 000 12 34"];
        assert_eq!(opened_by_name_lines(&texts), Vec::<String>::new());
        assert_eq!(opened_by_name_lines(&[texts[1], texts[0]]), Vec::<String>::new());
    }
}

#[test]
fn a_name_line_opens_nothing_that_was_masked_without_it() {
    // a line name of two and of three words, with listed and unlisted parts, as the start of a longer name: the word after it is
    // a listed surname, an unlisted one, or a name that is a word too; the line before and after the sentence
    let lines = ["Zelvo Rasim", "Selvi Nur", "Zelvo Narvik", "Belgin Sönmezer", "Tarvo Umut", "Zelvo Rasim Nur", "Selvi Nur Tarvo",
                 "Belgin Sönmezer Tarvo"];
    let tails = ["Karakoç", "Yıldırım", "Mirdan", "Kaya", "Deniz"];
    let frames = ["{} yarın gelecek", "dün {}'e sordum", "{} 0500 000 12 34", "{}\n0500 000 12 35", "Sayın {}", "{} bey aradı",
                  "tamam. {} gelmez", "yetkili: {}"];
    let (mut wrong, mut chats, mut masked) = (Vec::new(), 0, 0);
    for line in lines {
        for tail in tails {
            let long = format!("{line} {tail}");
            let mut texts: Vec<String> = frames.iter().map(|f| f.replace("{}", &long)).collect();
            texts.push(format!("{} çıktı", upper_tr(&long)));
            texts.push(format!("{} {} geldi", line.split(' ').next().unwrap(), long));
            for text in &texts {
                for numbered in [format!("1- {line}"), line.to_string()] {
                    for order in [[numbered.as_str(), text.as_str()], [text.as_str(), numbered.as_str()]] {
                        chats += 1;
                        wrong.extend(opened_by_name_lines(&order));
                    }
                }
                // the test has teeth only where the engine without the rule masks the word after the line name
                wa2md_core::engine::patterns::name_lines_off_for_test(true);
                masked += !words_of(&chat(&[text.as_str()])[0]).contains(&tail.to_string()) as usize;
                wa2md_core::engine::patterns::name_lines_off_for_test(false);
            }
        }
    }
    println!("name lines: {chats} generated chats, in {masked} of {} sentences the word after the line name is masked without the rule",
             lines.len() * tails.len() * (frames.len() + 2));
    assert!(masked >= 100, "{masked}");
    assert!(wrong.is_empty(), "{} words readable only with the rule:\n{}", wrong.len(), wrong[..wrong.len().min(20)].join("\n"));
}

#[test]
fn a_name_line_inside_a_capital_only_name_leaves_the_rest_masked() {
    // second review: 'Tarvo' is a name of every form (the title), 'Tarvo Dortel' one of capitalised forms only (the contact line);
    // going on from the line name 'Zelvo Tarvo' the short one was taken and the surname stayed readable
    let texts = ["Tarvo Dortel 0500 000 12 34", "dün Tarvo abi aradı", "1- Zelvo Tarvo", "Zelvo Tarvo Dortel yarın gelecek"];
    let out = chat(&texts);
    assert!(!out.join("\n").contains("Dortel"), "{out:?}");
    assert_eq!(opened_by_name_lines(&texts), Vec::<String>::new());
}

#[test]
fn a_name_line_opens_nothing_of_a_name_learned_elsewhere() {
    // the longer name is known from another message: a contact line, a signature, a title, a participant, or the dictionary
    // alone; the line name is its start, its end or its middle, of two or three words, capitalised or in upper case, with and
    // without a list number, before and after the other messages
    let longs = ["Zelvo Tarvo Dortel", "Zelvo Rasim Karakoç", "Selvi Nur Dortel", "Tarvo Umut Yıldırım", "Belgin Deniz Narvik",
                 "Zelvo Tarvo Dortel Narvik", "Selvi Nur Rasim Karakoç", "Tarvo Umut Zelvo Nur"];
    let base = ["Velko Darsun", "Brin Tamsel", "Korvin Zeld"];
    let (mut wrong, mut chats) = (Vec::new(), 0);
    let mut by_source = std::collections::BTreeMap::new();
    for long in longs {
        let w: Vec<&str> = long.split(' ').collect();
        let n = w.len();
        let last2 = w[n - 2..].join(" ");
        // (source, senders, the messages that teach the longer name)
        let mut sources: Vec<(&str, [&str; 3], Vec<String>)> = vec![
            ("contact", base, vec![format!("{long} 0500 000 12 34")]),
            ("contact", base, vec![format!("yetkili\n{long}\n0500 000 12 35")]),
            ("contact", base, vec![format!("{last2} 0500 000 12 34"), format!("dün {} abi aradı", w[n - 2])]),
            ("contact", base, vec![format!("{last2} 0500 000 12 34"), format!("dün {} abi aradı", w[1])]),
            ("signature", base, vec![format!("yarın görüşürüz\nSaygılarımla\n{long}")]),
            ("signature", base, vec![format!("iyi çalışmalar\n{last2}"), format!("dün {} aradı", w[n - 2])]),
            ("title", base, vec![format!("dün {long} Bey aradı")]),
            ("title", base, vec![format!("{last2} Hanım geldi"), format!("{} bey aradı", w[1].to_lowercase())]),
            ("title", base, vec![format!("{} müdüre sor", w[n - 2].to_lowercase()), format!("{} müdür geldi", w[n - 1].to_lowercase())]),
            ("title", base, vec![format!("Sayın {long}"), format!("dün {} abi aradı", w[n - 1])]),
            ("participant", [long, base[1], base[2]], vec![]),
            ("participant", [base[0], last2.as_str(), base[2]], vec![format!("dün {} aradı", w[0])]),
            ("dictionary", base, vec![]),
            ("dictionary", base, vec![format!("dün {last2} geldi"), format!("{} gelmedi", w[n - 2])]),
        ];
        // every run of two or three words of the longer name that is not all of it
        let mut parts: Vec<String> = Vec::new();
        for len in 2..=3usize.min(n - 1) {
            for at in 0..=n - len {
                parts.push(w[at..at + len].join(" "));
            }
        }
        let uses = [format!("{long} yarın gelecek"), format!("dün {long}'e sordum"), format!("{} çıktı", upper_tr(long)),
                    format!("tamam. {long}\n0500 000 12 36")];
        for (source, who, teach) in sources.drain(..) {
            for part in &parts {
                for line in [part.clone(), format!("1- {part}"), upper_tr(part), format!("2) {}", upper_tr(part))] {
                    for used in &uses {
                        let mut first: Vec<&str> = vec![line.as_str()];
                        first.extend(teach.iter().map(|t| t.as_str()));
                        first.push(used.as_str());
                        let mut then: Vec<&str> = teach.iter().map(|t| t.as_str()).collect();
                        then.push(used.as_str());
                        then.push(line.as_str());
                        for texts in [first, then] {
                            chats += 1;
                            let found = opened_of(who, &texts);
                            *by_source.entry(source).or_insert(0) += found.len();
                            wrong.extend(found);
                        }
                    }
                }
            }
        }
    }
    println!("name lines next to a name learned elsewhere: {chats} generated chats, words readable only with the rule: {by_source:?}");
    assert!(chats > 5000, "{chats}");
    assert!(wrong.is_empty(), "{} words readable only with the rule ({by_source:?}):\n{}", wrong.len(), wrong[..wrong.len().min(25)].join("\n"));
}

// ---- an office of two words before 'müdür' (review of issue #49)

#[test]
fn an_office_of_two_words_before_mudur_stays() {
    stay(&["satın alma müdürü geldi", "Satın Alma Müdürü geldi", "satın alma müdürüne sor", "bilgi işlem müdürü aradı",
           "tedarik zinciri müdürü geldi", "ürün yönetimi müdürü geldi", "kredi kartları müdürü geldi",
           "bireysel bankacılık müdürü geldi", "sivil savunma müdürü geldi", "hasta hakları müdürü geldi",
           "insan kaynakları müdürü aradı", "iş geliştirme müdürü geldi", "kalite kontrol müdürü geldi", "genel müdür geldi",
           "halkla ilişkiler müdürü yazmış", "milli eğitim müdürüne dilekçe yazdık"]);
    // the second word alone is still a name there, and so is it after another word
    check(&[("alma müdüre sor", "Kişi 4 müdüre sor"), ("dün alma müdür geldi", "dün Kişi 4 müdür geldi"),
            ("işlem müdürü geldi", "Kişi 4 müdürü geldi"), ("yeni alma müdürü geldi", "yeni Kişi 4 müdürü geldi")]);
}
