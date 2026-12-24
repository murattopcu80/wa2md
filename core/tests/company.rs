//! Issue #11: an `--extra-names` entry (request field `extra`) marked `company:` is a business or brand name. It is
//! masked with the company label where a person entry would be masked, is no person (no number, no people list), and its
//! sector, legal and everyday words are not masked on their own. All names and numbers are invented.

mod common;

use common::call;
use serde_json::{json, Value};

const SENDER: &str = "Orhan Plimm";
const NAME: &str = "company:Mertoğlu Lojistik";

fn config(packs: &[&str], lang: &str) {
    let r = call(json!({"op": "config", "lang": lang, "packs": packs, "pinned": null, "missing": []}));
    assert!(r["error"].is_null(), "{r}");
}

fn chat(senders: &[&str], texts: &[&str], extra: &[&str]) -> Value {
    let msgs: Vec<Value> = texts.iter().enumerate()
        .map(|(i, t)| json!({"s": senders[i % senders.len()], "p": [["text", t]]})).collect();
    call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "code": null, "extra": extra,
                "group": true, "no_media": true}))
}

fn texts_of(r: &Value) -> Vec<String> {
    assert!(r["error"].is_null(), "{r}");
    r["msgs"].as_array().unwrap().iter().map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect()
}

fn mask(texts: &[&str], extra: &[&str]) -> Vec<String> {
    texts_of(&chat(&[SENDER], texts, extra))
}

/// (input, expected) under the Turkish pack with `extra`; a failure shows every wrong line
fn check(extra: &[&str], table: &[(&str, &str)]) {
    config(&["tr"], "tr");
    let got = mask(&table.iter().map(|x| x.0).collect::<Vec<_>>(), extra);
    let wrong: Vec<String> = table.iter().zip(&got).filter(|((_, want), got)| want != got)
        .map(|((src, want), got)| format!("{src:?}: {got:?}, expected {want:?}")).collect();
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), table.len(), wrong.join("\n"));
}

#[test]
fn whole_name_gets_the_company_label() {
    check(&[NAME], &[
        ("Mertoğlu Lojistik ile anlaştık", "[firma] ile anlaştık"),
        ("Mertoğlu Lojistik yarın yükleyecek", "[firma] yarın yükleyecek"),
        ("MERTOĞLU LOJİSTİK aradı", "[firma] aradı"),
        ("mertoglu lojistik aradı", "[firma] aradı"),
        ("yeni iş Mertoğlu   Lojistik, tamam", "yeni iş [firma], tamam"),
        ("@Mertoğlu Lojistik bakar mı", "[firma] bakar mı"),
        ("MertoğluLojistik yazdı", "[firma] yazdı"),
        ("mertoglu.lojistik yazdı", "[firma] yazdı"),
    ]);
    // a person next to the name keeps their own label
    check(&[NAME], &[("Ahmet, Mertoğlu Lojistik geldi", "Kişi 2, [firma] geldi")]);
}

#[test]
fn turkish_suffixes_after_the_name() {
    check(&[NAME], &[
        ("Mertoğlu Lojistik'ten geldi", "[firma]'dan geldi"),
        ("Mertoğlu Lojistikten geldi", "[firma]'dan geldi"),
        ("Mertoğlu Lojistik'e sor", "[firma]'ya sor"),
        ("Mertoğlu'na sor", "[firma]'ya sor"),
    ]);
}

#[test]
fn a_distinctive_word_alone_is_masked_and_a_sector_word_stays() {
    check(&[NAME], &[
        ("Mertoğlu aradı", "[firma] aradı"),
        ("Lojistik ekibi toplandı", "Lojistik ekibi toplandı"),
        ("Lojistikten haber yok", "Lojistikten haber yok"),
    ]);
}

#[test]
fn legal_and_sector_words_of_a_long_name() {
    check(&["company:Mertoğlu Uluslararası Lojistik Ltd. Şti."], &[
        ("Mertoğlu Uluslararası Lojistik Ltd. Şti. faturası", "[firma] faturası"),
        ("Mertoğlu Lojistik faturası", "[firma] faturası"),
        ("Lojistik Ltd kuruldu", "Lojistik Ltd kuruldu"),
    ]);
}

/// A word with `-`, `&`, `.` or `'` in it is looked for as it is written, alone and beside the other words
#[test]
fn a_word_of_the_name_keeps_its_signs() {
    check(&["company:Vex-lund Lojistik"], &[("Vex-lund'un aracı", "[firma]'nın aracı"), ("VEX-LUND aradı", "[firma] aradı"),
                                            ("Vexlund aradı", "[firma] aradı")]);
    check(&["company:Vex-lund Uluslararası Lojistik Ltd. Şti."], &[("Vex-lund Uluslararası Lojistik aradı", "[firma] aradı")]);
    check(&["company:V&X Lojistik"], &[("V&X aradı", "[firma] aradı")]);
    check(&["company:K-Pop Lojistik"], &[("K-Poptan geldi", "[firma]'dan geldi")]);
    // the letters of `D&R` are those of a title, the word is not
    check(&["company:D&R Kitap"], &[("D&R aradı", "[firma] aradı"), ("dr aradı", "dr aradı")]);
    // a dot at the end of a word takes no ending: the path of a link still goes
    check(&["company:Vexlund. Lojistik"], &[("www.vexlund.dan.com/teklif", "www.[firma].dan.com/[yol]")]);
    // a legal form is none of the name's own words, however it is written
    check(&["company:Vexlund Lojistik A.Ş.", "company:Ovakent Ltd.Şti."], &[
        ("Lojistik A.Ş. kuruldu", "Lojistik A.Ş. kuruldu"), ("bir Ltd.Şti. kuruldu", "bir Ltd.Şti. kuruldu")]);
}

#[test]
fn a_name_of_sector_words_only_is_masked_as_a_whole() {
    check(&["company:Kargo Lojistik"], &[
        ("Kargo Lojistik aradı", "[firma] aradı"),
        ("kargo yolda", "kargo yolda"),
        ("lojistik zor iş", "lojistik zor iş"),
    ]);
}

#[test]
fn english_pack() {
    config(&["en"], "en");
    assert_eq!(mask(&["we met Vexlund Freight today", "Vexlund's offer", "VexlundFreight"], &["company:Vexlund Freight"]),
               ["we met [company] today", "[company]'s offer", "[company]"]);
}

#[test]
fn hidden_characters_do_not_hide_the_name() {
    check(&[NAME], &[("Mer\u{200b}toğlu Lojistik aradı", "[firma] aradı"),
                     ("Mertog\u{306}lu Lojistik aradı", "[firma] aradı")]);
}

#[test]
fn no_person_number_and_no_people_list() {
    config(&["tr"], "tr");
    let lines = ["Mertoğlu Lojistik ile anlaştık", "Zorbek Bey geldi", "Mertoğlu yarın gelecek"];
    let without = chat(&[SENDER], &lines, &[]);
    let with = chat(&[SENDER], &lines, &[NAME]);
    let (without_t, with_t) = (texts_of(&without), texts_of(&with));
    assert_eq!(with["people"], json!(["Kişi 1"]));
    assert_eq!(with_t[1], without_t[1], "the entry took a person number");
    assert_eq!(with_t[0], "[firma] ile anlaştık");
    assert_eq!(with_t[2], "[firma] yarın gelecek");

    let msgs = json!([{"s": SENDER, "p": [["text", lines[0]]]}]);
    let new = call(json!({"op": "anon_new", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "code": null,
                          "extra": [NAME], "group": true}));
    let text = call(json!({"op": "anon_text", "id": new["id"], "s": lines[0], "m": 0, "mx": null, "title": false,
                           "cred": true, "count": true}));
    assert_eq!(text["r"], "[firma] ile anlaştık");
    let state = call(json!({"op": "anon_state", "id": new["id"]}));
    assert_eq!(state["people"], json!(["Kişi 1"]));
    assert_eq!(state["labels"], json!([[SENDER, "Kişi 1"]]));
    assert_eq!(state["stats"]["company"], 1, "{state}");
}

/// Guard: an entry without the marker is a person, as before
#[test]
fn an_entry_without_the_marker_is_a_person() {
    check(&["Mertoğlu Lojistik"], &[
        ("Mertoğlu Lojistik ile anlaştık", "Kişi 2 ile anlaştık"),
        ("Lojistik ekibi", "Kişi 2 ekibi"),
    ]);
    check(&["Dr. Zorbek: Tuvaq"], &[("Zorbek geldi", "Kişi 2 geldi")]);
    // given both ways, the person entry wins; a person who only shares a word with the company keeps that word
    check(&["Mertoğlu Lojistik", NAME], &[("Mertoğlu Lojistik ile", "Kişi 2 ile")]);
    check(&["Mertoğlu", NAME], &[("Mertoğlu Lojistik ile", "[firma] ile"), ("Mertoğlu geldi", "Kişi 2 geldi")]);
}

#[test]
fn a_word_of_a_participant_stays_theirs() {
    config(&["tr"], "tr");
    let got = texts_of(&chat(&["Ahmet Mertoğlu"], &["Mertoğlu aradı", "Mertoğlu Lojistik aradı", "Ahmet Mertoğlu geldi"], &[NAME]));
    assert_eq!(got, ["Kişi 1 aradı", "[firma] aradı", "Kişi 1 geldi"]);
}

#[test]
fn a_bad_entry_is_an_error() {
    config(&["tr"], "tr");
    for (bad, want) in [("şirket:Mertoğlu Lojistik", "unknown kind marker"), ("Company:Mertoğlu", "unknown kind marker"),
                        ("sirket :Mertoğlu", "unknown kind marker"), ("company:", "no name after"),
                        ("company:  - ", "no name after"),
                        // a colon and a marker that only read like one
                        ("firma：Mertoğlu", "unknown kind marker"), ("fir\u{200b}ma:Mertoğlu", "unknown kind marker"),
                        ("company：", "no name after")] {
        let r = chat(&[SENDER], &["merhaba"], &[bad]);
        let got = r["error"].as_str().unwrap_or_default();
        assert!(got.contains(want), "{bad:?}: {r}");
        assert!(!got.contains("Mertoğlu"), "the error shows the name: {got}");
        let u = call(json!({"op": "unit", "f": "extra_entry", "a": [bad]}));
        assert!(u["r"].is_string(), "{bad:?}: {u}");
    }
    for good in ["company:Mertoğlu", "company: Mertoğlu Lojistik", "Mertoğlu Lojistik", "Ahmet", "09:30 vardiyası", "company：Mertoğlu"] {
        let u = call(json!({"op": "unit", "f": "extra_entry", "a": [good]}));
        assert!(u["error"].is_null() && u["r"].is_null(), "{good:?}: {u}");
    }
}

/// The words of `text` that the masked text still shows
fn shown(src: &str, out: &str) -> Vec<String> {
    let words = |s: &str| s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase)
        .collect::<Vec<_>>();
    let out = words(out);
    words(src).into_iter().filter(|w| out.contains(w)).collect()
}

/// Lower case for a comparison in the test: `İ`, `I` and `ı` are `i`
fn fold(w: &str) -> String {
    w.to_lowercase().replace('\u{307}', "").replace('ı', "i")
}

/// The sector and legal words of the generated names AS THEY ARE WRITTEN, without the signs around them: the only words a
/// company entry leaves readable. `l.t.d` and `ş.t.i` are not among them: initials are a name.
const GENERIC: [&str; 8] = ["uluslararasi", "lojistik", "ltd", "şti", "san", "tic", "a.ş", "ltd.şti"];
const ENDINGS: [&str; 6] = ["", "'un", "'dan", "\u{2019}a", "dan", "un"];
const SIGNS: [char; 4] = ['&', '-', '.', '\''];

/// What of the line `src` may stay readable beside a company label: the pieces of a word that is a sector or legal word as
/// it is written (with an ending or without), and an ending after an apostrophe (it follows the label)
fn may_stay(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    for w in src.split_whitespace() {
        // the last apostrophe: a name can have one of its own (`O'Plimm'dan`)
        let (stem, end) = match w.rfind(['\'', '\u{2019}']) {
            Some(i) => (&w[..i], &w[i..]),
            None => (w, ""),
        };
        let t = fold(stem);
        let t = t.trim_matches(|c: char| !c.is_alphanumeric());
        if GENERIC.iter().any(|g| t.strip_prefix(g).is_some_and(|e| ["", "un", "dan", ".un", ".dan"].contains(&e))) {
            out.extend(t.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).map(str::to_string));
        }
        let e = fold(end.trim_start_matches(['\'', '\u{2019}']));
        if ["un", "dan", "a"].contains(&e.as_str()) {
            out.push(e);
        }
    }
    out
}

/// First words of the first two review rounds, then the shapes they did not have: initials with dots (two to four letters,
/// also those that spell a legal, sector, everyday or common word) and words joined by `&`, `-`, `.`, `'` in every pairing
fn first_words() -> (Vec<String>, usize) {
    let mut out: Vec<String> = ["Vexlund", "Vex-lund", "VEX-LUND", "V&X", "D&R", "Tur'an", "M.K.Vex", "Vexlund7", "Vex7-lund", "K-Pop",
                                "Zor&Bek", "7Vex"].iter().map(|s| s.to_string()).collect();
    let old = out.len();
    out.extend(["D.R.", "B.İ.Z.", "S.E.N.", "İ.Ş.", "V.E.", "T.I.R.", "L.T.D.", "Ş.T.İ.", "B.E.Y.", "B.İ.R.", "Q.X.", "Z.Q.W.", "X.Q.Z.W.",
                "D.R", "d.r."].iter().map(|s| s.to_string()));
    for a in SIGNS {
        out.push(format!("Zorbek{a}Tuvaq"));
        out.push(format!("Zor{a}Bek"));
        out.extend(SIGNS.iter().map(|b| format!("Zorbek{a}Tuvaq{b}Plomm")));
    }
    out.push("Zor&Bek-Tuv".to_string());
    (out, old)
}

/// Invented names of one to four words, some with a legal form behind: (own words, all words)
fn generated_names() -> Vec<(Vec<String>, Vec<String>)> {
    let second = ["Tuvaq", "Tu-vaq", "Q&Tuv", "O'Plimm", "TUVAQ9"];
    let tails: [&[&str]; 6] = [&[], &["Lojistik"], &["Uluslararası", "Lojistik"], &["Lojistik", "A.Ş."],
                               &["Uluslararası", "Lojistik", "Ltd.", "Şti."], &["Lojistik", "San.", "Tic.", "Ltd.Şti."]];
    let joined = |a: &[&str], b: &[&str]| a.iter().chain(b).map(|s| s.to_string()).collect::<Vec<_>>();
    let mut out = Vec::new();
    let (first, old) = first_words();
    for (i, f) in first.iter().enumerate() {
        let f = f.as_str();
        if i < old {
            for t in tails {
                out.push((joined(&[f], &[]), joined(&[f], t)));
            }
            for s in second {
                for t in &tails[..3] {
                    out.push((joined(&[f, s], &[]), joined(&[f, s], t)));
                }
            }
        } else {
            for t in [tails[0], tails[1], tails[4]] {
                out.push((joined(&[f], &[]), joined(&[f], t)));
            }
            out.push((joined(&[f, "Brumel"], &[]), joined(&[f, "Brumel"], tails[1])));
        }
    }
    for s in second {
        out.push((joined(&[s], &[]), joined(&["Lojistik", s], &[])));
    }
    out
}

fn push_new(out: &mut Vec<String>, t: String) {
    if !out.contains(&t) {
        out.push(t);
    }
}

/// The parts of a word between its signs, with the sign that follows each
fn parts(w: &str) -> Vec<(String, Option<char>)> {
    let (mut out, mut cur) = (Vec::new(), String::new());
    for c in w.chars() {
        if SIGNS.contains(&c) {
            if !cur.is_empty() {
                out.push((std::mem::take(&mut cur), Some(c)));
            }
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        out.push((cur, None));
    }
    out
}

/// The whole name, its beginnings, its first and last word, each own word, the name as one word; as given, in lower and in
/// upper case; with every ending. Then what the third round adds: every word alone, every pair of neighbouring words, of
/// a word with signs every part, every pair of neighbouring parts (with their sign and with a blank) and every beginning;
/// in the three cases with three endings. Last, every form with an unknown capitalised word before it and after it and
/// with a surname after it.
fn texts_with(own: &[String], all: &[String]) -> Vec<String> {
    let mut forms: Vec<String> = (1..=all.len()).map(|n| all[..n].join(" ")).collect();
    forms.push(format!("{} {}", all[0], all[all.len() - 1]));
    forms.extend(own.iter().cloned());
    forms.push(all.concat().chars().filter(|c| c.is_alphanumeric()).collect());
    let mut more: Vec<String> = all.to_vec();
    more.extend(all.windows(2).map(|w| w.join(" ")));
    for w in own {
        let ps = parts(w);
        if ps.len() < 2 {
            continue;
        }
        let mut begin = String::new();
        for (i, (p, sign)) in ps.iter().enumerate() {
            more.push(p.clone());
            begin.push_str(p);
            more.push(begin.clone());
            if let (Some(s), Some(next)) = (sign, ps.get(i + 1)) {
                more.push(format!("{p}{s}{}", next.0));
                more.push(format!("{p} {}", next.0));
                begin.push(*s);
            }
        }
    }
    let lower = |f: &str| f.replace('I', "ı").replace('İ', "i").to_lowercase();
    let upper = |f: &str| f.replace('i', "İ").to_uppercase();
    let mut out: Vec<String> = Vec::new();
    for f in &forms {
        for v in [f.clone(), lower(f), upper(f)] {
            for e in ENDINGS {
                push_new(&mut out, format!("dün {v}{e} aradı"));
            }
        }
    }
    for f in &more {
        for v in [f.clone(), lower(f), upper(f)] {
            for e in ["", "'un", "dan"] {
                push_new(&mut out, format!("dün {v}{e} aradı"));
            }
        }
    }
    for f in forms.iter().chain(&more) {
        push_new(&mut out, format!("dün Brondal {f} aradı"));
        push_new(&mut out, format!("dün {f} Brondal aradı"));
        push_new(&mut out, format!("dün {f} Yılmaz aradı"));
    }
    out
}

/// Nothing that is masked without the entry becomes visible with it, and what a person entry of the same name hides the
/// company entry hides too, apart from the words that are a sector or legal word as they are written
#[test]
fn the_entry_only_adds_masks() {
    let lines = [
        "Mertoğlu Lojistik ile anlaştık", "Ali Mertoğlu aradı 0500 000 00 00", "Mertoğlu Yılmaz Bey geldi",
        "İrtibat: Mertoğlu Lojistik 0500 000 00 00", "İrtibat: Zorbek Mertoğlu 0500 000 00 00",
        "Yükleme Mertoğlu Nakliyat Gebze", "Mertoğlu Lojistik Ahmet Demir", "Ahmet Mertoğlu Lojistik",
        "www.mertoglulojistik.com/teklif", "info@mertoglulojistik.com yaz", "Mertoğlu Lojistik Şti. Zorbek Tuvaq",
        "Öz Mertoğlu Lojistik aradı", "Mertoğlu Bey'e sor", "Sayın Mertoğlu", "Demir Mertoğlu\n0500 000 00 00",
        "Mertoğlu Lojistik - Zorbek 0500 000 00 00", "şifre: Mertoğlu123",
    ];
    for extra in [NAME, "company:Mertoğlu", "company:Demir"] {
        config(&["tr"], "tr");
        let without = mask(&lines, &[]);
        let person = mask(&lines, &[extra.strip_prefix("company:").unwrap()]);
        let with = mask(&lines, &[extra]);
        for (i, src) in lines.iter().enumerate() {
            let (n, p, c) = (shown(src, &without[i]), shown(src, &person[i]), shown(src, &with[i]));
            let new: Vec<&String> = c.iter().filter(|w| !n.contains(w)).collect();
            assert!(new.is_empty(), "{extra}: {src:?} shows {new:?} only with the entry: {:?} / {:?}", with[i], without[i]);
            let more: Vec<&String> = c.iter().filter(|w| !p.contains(w) && w.as_str() != "lojistik").collect();
            assert!(more.is_empty(), "{extra}: {src:?}: {:?} shows {more:?}, a person entry gives {:?}", with[i], person[i]);
        }
    }
    // the same for generated names in every form a person entry masks
    let (mut pairs, mut bad, mut wrong) = (0, 0, Vec::new());
    for (own, all) in generated_names() {
        let name = all.join(" ");
        let texts = texts_with(&own, &all);
        let lines: Vec<&str> = texts.iter().map(|t| t.as_str()).collect();
        let (without, person, with) = (mask(&lines, &[]), mask(&lines, &[name.as_str()]), mask(&lines, &[format!("company:{name}").as_str()]));
        let mut of_name = 0;
        for (i, src) in lines.iter().enumerate() {
            pairs += 1;
            let (n, p, stay) = (shown(src, &without[i]), shown(src, &person[i]), may_stay(src));
            let more: Vec<String> = shown(src, &with[i]).into_iter()
                .filter(|w| !(n.contains(w) && p.contains(w)) && !stay.contains(&fold(w)))
                // the ending that the label itself takes (`D.R.dan` -> `[firma]'dan`) is not the one that was typed
                .filter(|w| !(w == "dan" && with[i].contains("[firma]'dan"))).collect();
            if !more.is_empty() {
                bad += 1;
                of_name += 1;
                // a few lines of a name are enough to see its shape
                if of_name <= 6 {
                    wrong.push(format!("{name:?}: {src:?}: {:?} shows {more:?}, a person entry gives {:?}", with[i], person[i]));
                }
            }
        }
    }
    println!("{pairs} name/text pairs compared");
    assert!(pairs > 60000, "{pairs}");
    assert!(bad == 0, "{bad} of {pairs} name/text pairs:\n{}", wrong[..wrong.len().min(200)].join("\n"));
}

/// The shapes of review round 2: initials are a name, whatever word their letters spell; the words that `&` joins
#[test]
fn initials_and_joined_words_are_the_name() {
    check(&["company:D.R. Uluslararası Lojistik Ltd. Şti."], &[
        ("D.R. Uluslararası Lojistik aradı", "[firma] aradı"), ("D.R. aradı", "[firma] aradı"),
        ("Uluslararası Lojistik kuruldu", "Uluslararası Lojistik kuruldu"),
    ]);
    check(&["company:B.İ.Z. Lojistik"], &[("B.İ.Z. aradı", "[firma] aradı"), ("biz aradık", "biz aradık")]);
    check(&["company:İ.Ş. Lojistik"], &[("İ.Ş. aradı", "[firma] aradı")]);
    check(&["company:Zorbek&Tuvaq-Plomm Lojistik"], &[("Zorbek&Tuvaq aradı", "[firma] aradı")]);
    check(&["company:Zor&Bek-Tuv Lojistik"], &[("Zor&Bek aradı", "[firma] aradı")]);
    check(&["company:Zorbek Lojistik"], &[("Zorbek&Tuvaq aradı", "[firma] aradı")]);
}

/// A sector word stays readable only where it stands alone: in the host of a link, or joined to another word by a sign,
/// it is part of something longer and is masked as for a person entry
#[test]
fn a_sector_word_in_a_link_does_not_stand_alone() {
    config(&["tr"], "tr");
    let line = ["www.Kargo.com/x", "Kargo yolda"];
    let (without, person, with) = (mask(&line, &[]), mask(&line, &["Vexlund Kargo"]), mask(&line, &["company:Vexlund Kargo"]));
    assert_eq!(without, line);
    assert!(!person[0].contains("Kargo") && !person[1].contains("Kargo"), "{person:?}");
    assert_eq!(with, ["www.[firma].com/[yol]", "Kargo yolda"]);
    assert_eq!(mask(&["www.vexlund.com/x"], &["company:Vexlund Kargo"]), ["www.[firma].com/[yol]"]);
}
