//! Turkish surnames as people type them in a chat (issue #58): in lower case directly after a masked name, and the family
//! form (`-oğulları`). Invented names only. That the rule only adds masks is checked in tests/surname_only_adds.rs.

use serde_json::{json, Value};

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

/// A group chat of these messages, all by the participant Naime Xandor: the masked texts
fn chat(texts: &[&str]) -> Vec<String> {
    assert!(call(json!({"op": "config", "lang": "tr", "packs": ["tr"], "pinned": null, "missing": []}))["error"].is_null());
    let msgs: Vec<Value> = texts.iter().map(|t| json!({"s": "Naime Xandor", "p": [["text", t]]})).collect();
    let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "code": null, "extra": null,
                        "group": true, "no_media": true}));
    assert!(r["error"].is_null(), "{r}");
    r["msgs"].as_array().unwrap().iter().map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect()
}

/// Each case is a chat of one message
fn check(cases: &[(&str, &str)]) {
    let wrong: Vec<String> = cases.iter().map(|(i, want)| (i, want, chat(&[*i]).remove(0))).filter(|(_, want, got)| **want != got)
        .map(|(i, want, got)| format!("{i:?}\n    want {want:?}\n    got  {got:?}")).collect();
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
}

#[test]
fn the_lines_of_the_issue() {
    check(&[
        ("dün Ayşe demiroğlu ile konuştum", "dün Kişi 2 ile konuştum"),
        ("Ayşe zorvanoğlu aradı", "Kişi 2 aradı"),
        ("demiroğullarından birinin arabası", "Kişi 2'den birinin arabası"),
        ("zorvanoğullarından biri", "Kişi 2'den biri"),
    ]);
}

#[test]
fn a_lower_case_surname_after_every_kind_of_masked_name() {
    check(&[
        // a participant, a name of the dictionary in lower case, a surname of the list with another ending
        ("naime demiroğlu geldi", "Kişi 1 geldi"),
        ("Naime zorvanoğlu geldi", "Kişi 1 geldi"),
        ("dün ayşe zorvanoğlu aradı", "dün Kişi 2 aradı"),
        ("Ayşe yılmaz aradı", "Kişi 2 aradı"),
        ("dün Ayşe akkaya ile konuştum", "dün Kişi 2 ile konuştum"),
        ("Ayşe demiroglu aradi", "Kişi 2 aradi"),
        // two surnames
        ("Ayşe yılmaz zorvanoğlu aradı", "Kişi 2 aradı"),
    ]);
    // a first name that only a title shows
    assert_eq!(chat(&["Zelvo Bey geldi", "dün Zelvo demiroğlu aradı", "Zelvo zorvanoğlu yazdı"]),
               ["Kişi 2 Bey geldi", "dün Kişi 2 aradı", "Kişi 2 yazdı"]);
    assert_eq!(chat(&["Zelvo zorvanoğlu yazdı", "Zelvo Bey geldi"]), ["Kişi 2 yazdı", "Kişi 2 Bey geldi"]);
}

#[test]
fn surnames_with_case_suffixes() {
    check(&[
        ("Ayşe demiroğlu'na sordum", "Kişi 2'ye sordum"),
        ("Ayşe demiroğluna sordum", "Kişi 2'ye sordum"),
        ("Ayşe zorvanoğlunun arabası", "Kişi 2'nin arabası"),
        ("Ayşe zorvanoğluyla geldim", "Kişi 2'yle geldim"),
        ("Ayşe akkaya'ya sordum", "Kişi 2'ye sordum"),
        ("Ayşe yılmaza sordum", "Kişi 2'ye sordum"),
        // letters behind the surname that are no suffix go with it
        ("Ayşe zorvanoğluxq aradı", "Kişi 2 aradı"),
    ]);
}

#[test]
fn the_family_form() {
    check(&[
        ("zorvanoğulları geldi", "Kişi 2 geldi"),
        ("bunu demiroğullarına verdim", "bunu Kişi 2'ye verdim"),
        ("bunu zorvanoğullarına verdim", "bunu Kişi 2'ye verdim"),
        ("demiroğullarının tarlası", "Kişi 2'nin tarlası"),
        ("zorvanoğullarıyla anlaştık", "Kişi 2'yle anlaştık"),
        ("zorvanoğulları'ndan biri", "Kişi 2'den biri"),
        ("zorvanogullarindan biri", "Kişi 2'den biri"),
        // a short stem only when the surname is in the list
        ("koçoğullarından biri", "Kişi 2'den biri"),
        // in capitals too: the same word is no less a name
        ("bugün Zorvanoğullarından biri geldi", "bugün Kişi 2'den biri geldi"),
        ("ZORVANOĞULLARINDAN BİRİ", "Kişi 2'DEN BİRİ"),
        // after a first name it is one person
        ("Ayşe zorvanoğullarından biri", "Kişi 2'den biri"),
    ]);
    // one family, one label
    assert_eq!(chat(&["zorvanoğullarından biri", "demiroğulları geldi", "zorvanoğullarına sor"]),
               ["Kişi 2'den biri", "Kişi 3 geldi", "Kişi 2'ye sor"]);
}

/// A surname in capitals with a suffix was readable after the name as well
#[test]
fn a_capitalised_surname_with_a_suffix() {
    check(&[("dün Ayşe Zorvanoğluna sordum", "dün Kişi 2'ye sordum")]);
}

/// Guards: green before the rule and after it. `Kişi 2` stands for Ayşe.
#[test]
fn everyday_words_after_a_first_name_stay() {
    let words = [
        "geldi", "oğlu ile geldi", "kızı aradı", "hanım", "oğluna sordu", "oğlunu aldı", "oğulları geldi", "oğullarından biri aradı",
        "kardeşoğlu ile geldi", "amcaoğlu ile geldi", "kardeşi aradı", "abla geldi", "verdi mi", "yardım istedi",
        "yakın oturuyor", "zaman istedi", "gider mi", "bakar mısın", "bilir onu", "yapar bunu", "söyler sana", "kesti ekmeği", "döner birazdan",
        "bekler seni", "uyanık mı", "zengin oldu", "sonuç bekliyor", "yeni geldi", "erken çıktı", "çay içiyor", "çiçek aldı",
        "yavaş yürüyor", "uzun konuştu", "kısa kesti", "küçük kaldı", "büyük konuştu", "doğru söylüyor", "mutlu oldu", "tatlı yaptı",
        "ses kaydı attı", "kapıyı açar", "bugün gelmez", "ile konuştum", "için aldım", "çok yorgun", "da gelecek", "neden aramadı",
        "yola çıktı", "adında biri", "adını yazdı", "arasında kaldı", "suda bekledi", "çalışır orada", "duran arabayı aldı",
    ];
    let cases: Vec<(String, String)> = words.iter().map(|w| (format!("Ayşe {w}"), format!("Kişi 2 {w}"))).collect();
    check(&cases.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect::<Vec<_>>());
}

#[test]
fn ordinary_lines_stay() {
    let lines = [
        "oğullarından biri", "oğulları geldi", "kendi oğulları gelmiş", "onun oğullarına sor", "kardeşoğlu", "kardeşoğlu geldi",
        "kardeşoğulları geldi", "amcaoğullarından biri", "insanoğlu işte", "insanoğulları böyle", "oğlu askerde", "oğluna araba almış",
        "yarın toplantı var", "saat üçte gelirim", "ekmek almayı unutma", "çocuklar okula gitti", "bugün hava çok sıcak",
        "akşam yemeğe bekliyoruz", "faturayı ödedin mi", "arabayı servise verdim", "yolda trafik var", "birazdan ararım seni",
        "marketten süt al", "kapıyı açık bırakma", "telefonun şarjı bitti", "hafta sonu köye gidiyoruz", "yardım lazım mı",
        "zaman bulursam gelirim", "kahve içelim mi", "yeni ev çok güzel", "çiçekleri suladın mı", "sonuç yarın belli olur",
        "bizim takım kazandı", "ses kaydını dinledim", "anahtar paspasın altında", "erken kalkmam lazım", "bu işi kim yapar",
        "yemek hazır gelin", "otobüs geç kaldı", "ders kaçta başlıyor", "kargo bugün gelmez", "resmi sonra atarım",
        "doktor ilaç yazdı", "yarına kadar bekler misin", "bence çok pahalı", "kışın kar yağar", "uzun zaman oldu görüşmeyeli",
    ];
    check(&lines.map(|l| (l, l)));
}

/// The measurement lines of issue #40 as they are, and each of their words after a first name. 15 of the lines were masked
/// before this rule already: the title rule of #40 takes the word before `hanım` / `bey` for a name there.
#[test]
fn false_masks_on_the_measurement_lines() {
    let files = [include_str!("../../tests/fixtures/hitap/olcum-siradan.txt"), include_str!("../../tests/fixtures/hitap/olcum-siradan-2.txt")];
    let lines: Vec<&str> = files.iter().flat_map(|f| f.lines()).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    let mut words: Vec<&str> = lines.iter().flat_map(|l| l.split(' ')).collect();
    words.sort();
    words.dedup();
    let changed: Vec<&&str> = lines.iter().filter(|l| chat(&[**l])[0] != **l).collect();
    let gone: Vec<&&str> = words.iter().filter(|w| chat(&[&format!("Ayşe {w} dedi")])[0] == "Kişi 2 dedi").collect();
    println!("false masks: {} of {} lines {changed:?}; {} of {} words after a first name {gone:?}", changed.len(), lines.len(),
             gone.len(), words.len());
    assert!(lines.len() > 90 && words.len() > 200, "{} lines, {} words", lines.len(), words.len());
    assert_eq!(changed.len(), 15, "{changed:?}");
    assert!(gone.is_empty(), "{gone:?}");
}
