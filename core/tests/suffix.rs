//! Issue #38: in text masked with the Turkish pack the suffix after a label fits the label as it is read aloud, not the
//! hidden value. All names and numbers are invented.

mod common;

use common::call;
use serde_json::{json, Value};

fn config(packs: &[&str], lang: &str) {
    let r = call(json!({"op": "config", "lang": lang, "packs": packs, "pinned": null, "missing": []}));
    assert!(r["error"].is_null(), "{r}");
}

/// The masked texts of a chat in which `sender` wrote every line
fn mask(sender: &str, texts: &[&str]) -> Vec<String> {
    let msgs: Vec<Value> = texts.iter().map(|t| json!({"s": sender, "p": [["text", t]]})).collect();
    let r = call(json!({"op": "mask_chat", "chat": "Deneme Grubu", "msgs": msgs, "chat_no": 1, "code": null, "extra": null,
                        "group": true, "no_media": true}));
    assert!(r["error"].is_null(), "{r}");
    r["msgs"].as_array().unwrap().iter().map(|m| m["parts"][0][1].as_str().unwrap().to_string()).collect()
}

fn turkish(texts: &[&str]) -> Vec<String> {
    config(&["tr"], "tr");
    mask("Orhan Plimm", texts)
}

/// (input, expected) under the Turkish pack; a failure shows every wrong line
fn check(table: &[(&str, &str)]) {
    let got = turkish(&table.iter().map(|x| x.0).collect::<Vec<_>>());
    let wrong: Vec<String> = table.iter().zip(&got).filter(|((_, want), got)| want != got)
        .map(|((src, want), got)| format!("{src:?}: {got:?}, expected {want:?}")).collect();
    assert!(wrong.is_empty(), "{} of {}:\n{}", wrong.len(), table.len(), wrong.join("\n"));
}

/// Names that end in different sounds, each with its own forms, give the same suffix after the label in every case
#[test]
fn every_name_gives_the_same_suffix() {
    // dative, accusative, genitive, locative, ablative, instrumental, -daki, -lardan, -ninki, -lara, -sına, -cığım
    let label = ["e", "i", "in", "de", "den", "le", "deki", "lerden", "inki", "lere", "e", "ciğim"];
    let names = [
        ("Xandor", ["a", "u", "un", "da", "dan", "la", "daki", "lardan", "unki", "lara", "una", "cuğum"]),
        ("Naime", ["ye", "yi", "nin", "de", "den", "yle", "deki", "lerden", "ninki", "lere", "sine", "ciğim"]),
        ("Vexlut", ["a", "u", "un", "ta", "tan", "la", "taki", "lardan", "unki", "lara", "una", "çuğum"]),
        ("Zülmü", ["ye", "yü", "nün", "de", "den", "yle", "deki", "lerden", "nünki", "lere", "süne", "cüğüm"]),
    ];
    config(&["tr"], "tr");
    let mut wrong = Vec::new();
    for (name, forms) in names {
        let texts: Vec<String> = forms.iter().map(|f| format!("{name}'{f} sor")).collect();
        let got = mask(name, &texts.iter().map(|x| x.as_str()).collect::<Vec<_>>());
        for ((src, want), got) in texts.iter().zip(label).zip(got) {
            let want = format!("Kişi 1'{want} sor");
            if got != want {
                wrong.push(format!("{src:?}: {got:?}, expected {want:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}:\n{}", wrong.len(), wrong.join("\n"));
}

/// The forms after a number are those of its last word
#[test]
fn numbers_take_the_suffix_of_their_last_word() {
    // dative, accusative, genitive, locative, ablative, instrumental
    let forms = |n: u32| -> [&'static str; 6] {
        let e = ["e", "i", "in", "de", "den", "le"];
        match n {
            1 | 8 | 80 | 1000 => e,                                    // bir, sekiz, seksen, bin
            5 | 70 => ["e", "i", "in", "te", "ten", "le"],            // beş, yetmiş
            2 | 7 | 20 | 50 => ["ye", "yi", "nin", "de", "den", "yle"], // iki, yedi, yirmi, elli
            3 | 4 => ["e", "ü", "ün", "te", "ten", "le"],             // üç, dört
            100 => ["e", "ü", "ün", "de", "den", "le"],               // yüz
            6 => ["ya", "yı", "nın", "da", "dan", "yla"],             // altı
            9 | 10 | 30 => ["a", "u", "un", "da", "dan", "la"],       // dokuz, on, otuz
            40 => ["a", "ı", "ın", "ta", "tan", "la"],                // kırk
            60 => ["a", "ı", "ın", "ta", "tan", "la"],                // altmış
            90 => ["a", "ı", "ın", "da", "dan", "la"],                // doksan
            _ => unreachable!("{n}"),
        }
    };
    let last = |n: u32| if n % 10 != 0 { n % 10 } else if n % 100 != 0 { n % 100 } else if n % 1000 != 0 { 100 } else { 1000 };
    let numbers: Vec<u32> = (1..=20).chain([30, 40, 50, 60, 70, 80, 90, 100, 21, 33, 46, 99, 101, 110, 200, 1000, 1001, 3000]).collect();
    let mut table = Vec::new();
    for n in numbers {
        // typed as for a name that ends in a front vowel, and as for one that ends in a back consonant
        for typed in [["ye", "yi", "nin", "de", "den", "yle"], ["a", "u", "un", "ta", "tan", "la"]] {
            for (t, want) in typed.iter().zip(forms(last(n))) {
                table.push((format!("Kişi {n}'{t} sor"), format!("Kişi {n}'{want} sor")));
            }
        }
    }
    check(&table.iter().map(|x| (x.0.as_str(), x.1.as_str())).collect::<Vec<_>>());
}

#[test]
fn chains_and_other_suffixes() {
    check(&[
        ("Kişi 6'deki", "Kişi 6'daki"),
        ("Kişi 6'dekilerden", "Kişi 6'dakilerden"),
        ("Kişi 3'daki", "Kişi 3'teki"),
        ("Kişi 3'dakine", "Kişi 3'tekine"),
        ("Kişi 2'ınki", "Kişi 2'ninki"),
        ("Kişi 9'lerin", "Kişi 9'ların"),
        ("Kişi 9'ler", "Kişi 9'lar"),
        ("Kişi 9'lerine", "Kişi 9'lara"),
        ("Kişi 2'ından", "Kişi 2'den"),
        ("Kişi 2'sından", "Kişi 2'den"),
        ("Kişi 2'ım", "Kişi 2'm"),
        ("Kişi 9'm", "Kişi 9'um"),
        ("Kişi 2'sı", "Kişi 2'yi"),
        ("Kişi 9'ni", "Kişi 9'u"),
        ("Kişi 2'na", "Kişi 2'ye"),
        ("Kişi 2'muş", "Kişi 2'ymiş"),
        ("Kişi 9'ydi", "Kişi 9'du"),
        ("Kişi 3'dır", "Kişi 3'tür"),
        ("Kişi 6'gil", "Kişi 6'gil"),
        ("Kişi 6'siz", "Kişi 6'sız"),
        ("Kişi 6'cim", "Kişi 6'cım"),
        ("Kişi 6'ce", "Kişi 6'ca"),
    ]);
}

#[test]
fn upper_case_and_the_typed_apostrophe_stay() {
    check(&[
        ("Kişi 1'YE", "Kişi 1'E"),
        ("Kişi 1'A", "Kişi 1'E"),
        ("Kişi 1'NIN", "Kişi 1'İN"),
        ("Kişi 1'NİN", "Kişi 1'İN"),
        ("Kişi 6'NİN", "Kişi 6'NIN"),
        ("Kişi 1’ya", "Kişi 1’e"),
        ("Kişi 1ʼya", "Kişi 1ʼe"),
        ("Kişi 1‘ya", "Kişi 1‘e"),
        ("Kişi 1´ya", "Kişi 1´e"),
    ]);
}

/// Every shape of a label: a person inside a token, an unknown person, the chat, quotes and marks around a label, and a
/// suffix that the engine leaves without an apostrophe
#[test]
fn every_shape_of_a_label() {
    check(&[
        ("Kişi-6'ye", "Kişi-6'ya"),
        ("Kişi ?'ya", "Kişi ?'e"),
        ("Sohbet-6'ye", "Sohbet-6'ya"),
        ("*Kişi 6*'ye", "*Kişi 6*'ya"),
        ("_Kişi 6_'ye", "_Kişi 6_'ya"),
        ("\"Kişi 6\"'nin", "\"Kişi 6\"'nın"),
        ("(Kişi 6)'den", "(Kişi 6)'dan"),
        ("Kişi-6in", "Kişi-6nın"),
        ("Kişi-3da", "Kişi-3te"),
        ("Kişi-6de.", "Kişi-6da."),
        ("Kişi 6'y\u{200b}e", "Kişi 6'ya"),
        ("Kişi 6'u\u{308}n", "Kişi 6'nın"),
    ]);
    // what masking makes: the glued forms of a name and of a phone number
    config(&["tr"], "tr");
    let got = mask("Xandor Vexlar", &["xandorvexlarda", "xandorvexların", "0500 111 22 33den ara", "0500 111 22 33ü",
                                      "0500 111 22 33'den"]);
    // a phone number is no name: without an apostrophe its suffix stays as typed
    assert_eq!(got, ["Kişi-1de", "Kişi-1in", "[telefon]den ara", "[telefon]ü", "[telefon]'dan"]);
}

/// A mask in brackets takes the harmony of its own word
#[test]
fn masks_take_the_harmony_of_their_word() {
    check(&[
        ("[telefon]'ü yazdı bak", "[telefon]'u yazdı bak"),
        ("[telefon]'ye yazdı bak", "[telefon]'a yazdı bak"),
        ("[firma]'u yazdı bak", "[firma]'yı yazdı bak"),
        ("[firma]'e yazdı bak", "[firma]'ya yazdı bak"),
        ("[e-posta]'de yazdı bak", "[e-posta]'da yazdı bak"),
        ("[kod]'ü yazdı bak", "[kod]'u yazdı bak"),
        ("[iban]'ye yazdı bak", "[iban]'a yazdı bak"),
        ("[tckn]'a yazdı bak", "[tckn]'ye yazdı bak"),
        ("[parola]'nin yazdı bak", "[parola]'nın yazdı bak"),
        ("[yol]'i yazdı bak", "[yol]'u yazdı bak"),
        ("[plaka]'den yazdı bak", "[plaka]'dan yazdı bak"),
        ("[kullanıcı]'e yazdı bak", "[kullanıcı]'ya yazdı bak"),
    ]);
}

#[test]
fn what_is_no_suffix_stays() {
    let same = ["Kişi 6'Aradı", "Kişi 6'bey", "Kişi 6's", "Kişi 6'll", "Kişi 6'diye", "Kişi 6'ile", "Kişi 6'Den", "Kişi 6' de",
                "Kişi 6 de", "Kişi 6'", "'Kişi 6' dedi", "Kişi 6'ya2", "Kişi 6'yavaş", "Kişi 6geldi", "Ankara'ye", "Kişiler 6'ye",
                "[not]'ye", "Kişi 6'denizlerdenizlerdenizlerdenizler", "Kişi 6 'nin", "Kişi 6\u{200b}'ye", "[telefon]den",
                "[telefon]-den", "Kişi 6-geldi", "Kişi 6-2", "Kişi-6dir", "Kişi-6dedi"];
    check(&same.map(|s| (s, s)));
}

/// Without the Turkish pack nothing is rewritten; with both packs English stays
#[test]
fn english_is_not_affected() {
    let texts = ["Person 1's car", "Person 1'ye", "[phone]'a", "Xandor's Person-2in"];
    config(&["en"], "en");
    assert_eq!(mask("Orhan Plimm", &texts), texts);
    config(&["tr", "en"], "en");
    assert_eq!(mask("Orhan Plimm", &["Person 1's car", "Person 1'd", "Person 1're", "Person 6'ye", "[phone]'e"]),
               ["Person 1's car", "Person 1'd", "Person 1're", "Person 6'ya", "[phone]'a"]);
}

/// Masking the result again changes nothing, and a long message is no problem
#[test]
fn twice_is_once_and_long_texts_are_fast() {
    config(&["tr"], "tr");
    let once = mask("Orhan Plimm", &["Orhan'ya, Plimm'un, Kişi 6'dekilerden, [telefon]'den, Kişi-9in"]);
    assert_eq!(mask("Orhan Plimm", &[once[0].as_str()]), once);
    for piece in ["Kişi 6'ye ", "Kişi 6'cicicicicicicicicicicicicicicicicicicix ", "Kişi 6'dekidekidekidekidekidekidekix ", "Kişi 6"] {
        let long = piece.repeat(65_000 / piece.chars().count());
        let t = std::time::Instant::now();
        mask("Orhan Plimm", &[long.as_str()]);
        assert!(t.elapsed().as_secs() < 10, "{piece:?} {:?}", t.elapsed());
    }
}

/// A quotation, a word behind a hidden character, a word glued to a number and a word that only looks like a suffix stay
#[test]
fn words_after_a_label_are_no_suffix() {
    // what a chat writes right after an apostrophe or a label; `\'de`, `\'den`, `\'ye`, `\'in` are suffixes and not listed
    let words = ["dün", "dedi", "yedi", "ne", "ise", "idi", "iken", "imiş", "ile", "din", "cin", "cuma", "deniz", "diler", "dik",
                 "esin", "aydın", "nadir", "tin", "tüm", "tün", "yüz", "sen", "sam", "san", "sak", "takım", "cami",
                 "ince", "insan", "müdür", "neyse", "sizin", "diye", "bey", "abi", "var", "yok", "gel", "git",
                 // issue #45: the question word `ne` with its endings
                 "neler", "nedir", "nedirler", "neydi", "neymiş", "neyim", "neyiz", "neyken", "nesin", "nesiniz", "NELER"];
    let mut table: Vec<(String, String)> = words.iter().flat_map(|w| {
        [6, 1].map(|n| format!("Kişi {n}'{w} bak"))
    }).map(|x| (x.clone(), x)).collect();
    for same in ["Kişi 1 'dün geldim' dedi", "Kişi 6 'yedi gibi", "Kişi 6 'a' harfi", "Kişi 6\u{200b}'de", "Kişi-1dün",
                 "[telefon]dedi", "Kişi-6ne"] {
        table.push((same.to_string(), same.to_string()));
    }
    check(&table.iter().map(|x| (x.0.as_str(), x.1.as_str())).collect::<Vec<_>>());
    // the same from what masking makes
    config(&["tr"], "tr");
    let got = mask("Xandor Vexlar", &["Xandor 'dün geldim' dedi", "Xandor\u{200b}dün geldi", "05001112233dedi", "Xandor'ise",
                                      "Xandor'dedi"]);
    assert_eq!(got, ["Kişi 1 'dün geldim' dedi", "Kişi 1\u{200b}dün geldi", "[telefon]dedi", "Kişi 1'ise", "Kişi 1'dedi"]);
}

/// Issue #45: a third person possessive before the question word. After a name that ends in a vowel (`'sinimi`) or in a
/// consonant (`'inimi`) the same stands after the label, and masking the result again changes nothing
#[test]
fn a_third_possessive_before_the_question_word() {
    // (as typed after a vowel, after a consonant, after `Kişi 1`, after `Kişi 6`)
    let forms = [("sinimi", "inimi", "mi", "mı"), ("sunumu", "unumu", "mi", "mı"), ("nimi", "inimi", "mi", "mı"),
                 ("sinimiydi", "inimiydi", "miydi", "mıydı"), ("SİNİMİ", "İNİMİ", "Mİ", "MI"),
                 ("lerinimi", "larınımı", "lerimi", "larımı")];
    let mut table = Vec::new();
    for (vowel, consonant, one, six) in forms {
        for typed in [vowel, consonant] {
            table.push((format!("Kişi 1'{typed} sor"), format!("Kişi 1'{one} sor")));
            table.push((format!("Kişi 6'{typed} sor"), format!("Kişi 6'{six} sor")));
        }
    }
    check(&table.iter().map(|x| (x.0.as_str(), x.1.as_str())).collect::<Vec<_>>());
    let once = turkish(&table.iter().map(|x| x.0.as_str()).collect::<Vec<_>>());
    assert_eq!(turkish(&once.iter().map(|x| x.as_str()).collect::<Vec<_>>()), once);
}

/// Chains that 9a8ff71 left as typed: capitals with a plain `I`, "I am", the question, `-ceğiz`, other apostrophes, `-`
#[test]
fn no_suffix_is_left_over() {
    check(&[
        ("Kişi 6'DEKI", "Kişi 6'DAKİ"),
        ("Kişi 6'DAKI", "Kişi 6'DAKİ"),
        ("Kişi 1'DAKI", "Kişi 1'DEKİ"),
        ("Kişi 6'NINKI", "Kişi 6'NINKİ"),
        ("Kişi 1'UNKI", "Kişi 1'İNKİ"),
        ("Kişi 6'DEKILERDEN", "Kişi 6'DAKİLERDEN"),
        ("Kişi 6'deyim", "Kişi 6'dayım"),
        ("Kişi 1'dayım", "Kişi 1'deyim"),
        ("Kişi 6'denim", "Kişi 6'danım"),
        ("Kişi 1'danım", "Kişi 1'denim"),
        ("Kişi 6'demi", "Kişi 6'damı"),
        ("Kişi 1'damı", "Kişi 1'demi"),
        ("Kişi 6'ceğiz", "Kişi 6'cağız"),
        ("Kişi 1'cağız", "Kişi 1'ceğiz"),
        ("Kişi 6`ye", "Kişi 6`ya"),
        ("`Kişi 6`'ye", "`Kişi 6`'ya"),
        ("Kişi 6\u{201b}ye", "Kişi 6\u{201b}ya"),
        ("Kişi 6-de", "Kişi 6-da"),
        ("Sohbet-6-ye", "Sohbet-6-ya"),
        // the question word right after the label; `my ...` as an object is written the same way
        ("Kişi 1'mi geldi", "Kişi 1'mi geldi"),
        ("Kişi 3'mi", "Kişi 3'mü"),
        ("Kişi 1'mı", "Kişi 1'mi"),
        ("Kişi 1'ımı", "Kişi 1'mi"),
        ("[telefon]'mi", "[telefon]'mu"),
        ("Kişi 6'midir", "Kişi 6'mıdır"),
        // they are at ...; ... too
        ("Kişi 6'deler", "Kişi 6'dalar"),
        ("Kişi 3'talar", "Kişi 3'teler"),
        ("Kişi 6'yede", "Kişi 6'yada"),
        ("Kişi 1'ada", "Kişi 1'ede"),
        // issue #45: ... too? After a vowel `'yedemi`, after a consonant `'adamı`
        ("Kişi 6'yedemi", "Kişi 6'yadamı"),
        ("Kişi 1'adamı", "Kişi 1'edemi"),
        ("Kişi 3'ıdamı", "Kişi 3'üdemi"),
        ("Kişi 6'dendemi", "Kişi 6'dandamı"),
        ("Kişi 1'ADAMI", "Kişi 1'EDEMİ"),
        // words that only begin like it
        ("Kişi 1'adam", "Kişi 1'adam"),
        ("Kişi 1'adamım", "Kişi 1'adamım"),
        ("Kişi 1'adamlar", "Kişi 1'adamlar"),
    ]);
}

/// Words that stay as typed after `Kişi 1` and `Kişi 6`
fn stay(words: &[&str]) {
    let table: Vec<String> = words.iter().flat_map(|w| [6, 1].map(|n| format!("Kişi {n}'{w} bak"))).collect();
    check(&table.iter().map(|x| (x.as_str(), x.as_str())).collect::<Vec<_>>());
}

/// Issue #45: the particle of `de mi` is never `te` or `ta`, so a word glued to the apostrophe that only looks like it stays
#[test]
fn words_that_only_look_like_de_mi_stay() {
    stay(&["sitemi", "atamı", "matemi", "ATAMI"]);
}

/// Issue #45: the listed forms of the question word `ne`
#[test]
fn the_word_ne_with_its_endings_stays() {
    stay(&["neydin", "neydiler", "neymişler", "neysek", "neymis", "NEYDİN"]);
    // what else begins with `n` is a suffix of a name that ends in a vowel, `'nede` and `'nemi` too: "to your X too", "to
    // your X?" (review of 2855515: `Plimme'nede` must give `'ede` and `Plimme'nemi` `'emi`, as on main)
    check(&[
        ("Kişi 1'nede", "Kişi 1'ede"),
        ("Kişi 6'nede", "Kişi 6'yada"),
        ("Kişi 1'nemi", "Kişi 1'emi"),
        ("Kişi 6'nemi", "Kişi 6'yamı"),
        ("Kişi 1'nedemi", "Kişi 1'edemi"),
        ("Kişi 1'nemiydi", "Kişi 1'emiydi"),
        ("Kişi 1'nemidir", "Kişi 1'emidir"),
        ("Kişi 1'nde", "Kişi 1'de"),
        ("Kişi 6'nden", "Kişi 6'dan"),
        ("Kişi 6'ndeki", "Kişi 6'daki"),
        ("Kişi 6'nin", "Kişi 6'nın"),
        ("Kişi 6'nce", "Kişi 6'ca"),
        ("Kişi 1'na", "Kişi 1'e"),
        ("Kişi 1'nada", "Kişi 1'ede"),
        ("Kişi 1'naydı", "Kişi 1'eydi"),
    ]);
}

/// Issue #60: `ata` is a word, not the dative with `de` (too), which is never written `ta` or `te`
#[test]
fn the_word_ata_stays() {
    stay(&["ata", "ATA"]);
}

/// Issue #60: `'ta` and `'te` are the place ("in") and fit every label, and a misspelled `de` (too) with a `t` is still
/// fitted: left as typed, `'yete` would show that the hidden name ends in a front vowel
#[test]
fn a_t_that_is_a_suffix_stays_fitted() {
    let place = ["de", "de", "te", "te", "te", "da", "de", "de", "da", "da"];
    let mut table: Vec<(String, String)> = Vec::new();
    for (i, want) in place.iter().enumerate() {
        for typed in ["ta", "te", "da", "de"] {
            table.push((format!("Kişi {}'{typed} sor", i + 1), format!("Kişi {}'{want} sor", i + 1)));
        }
    }
    for typed in ["ta", "te"] {
        for (label, want) in [("[telefon]", "da"), ("[firma]", "da"), ("[tckn]", "de"), ("Kişi 40", "ta"), ("Kişi ?", "de")] {
            table.push((format!("{label}'{typed} sor"), format!("{label}'{want} sor")));
        }
    }
    for typed in ["yete", "yata", "nete", "nata", "ete", "ate", "ıta", "danta", "dente", "YETE"] {
        let accusative = typed == "ıta";
        let ablative = typed.starts_with('d');
        let (one, six) = if accusative { ("ide", "yıda") } else if ablative { ("dende", "danda") } else { ("ede", "yada") };
        let (one, six) = if typed == "YETE" { ("EDE", "YADA") } else { (one, six) };
        table.push((format!("Kişi 1'{typed} sor"), format!("Kişi 1'{one} sor")));
        table.push((format!("Kişi 6'{typed} sor"), format!("Kişi 6'{six} sor")));
    }
    check(&table.iter().map(|x| (x.0.as_str(), x.1.as_str())).collect::<Vec<_>>());
}
