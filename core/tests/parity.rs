//! Parity replay (issue #26): every Anonymizer construction and call the Python test suite makes, plus unit oracles
//! of pure engine functions, recorded from the former Python engine (frozen, see NOTES-port.md), must give byte-identical results here.
//! Env: PARITY_SHOW=<n> prints the first n differing records; PARITY_T=unit|anon and PARITY_F=<function> filter;
//! SOURCES_OUT=<file> writes the pattern sources of every pack set (drift check against wa2md.py).

use flate2::read::GzDecoder;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use wa2md_core::plain;

fn call(q: Value) -> Value {
    serde_json::from_str(&wa2md_core::api::call(&q.to_string())).expect("reply is JSON")
}

/// Word lists that a language pack got after the corpus was recorded: a recorded custom pack has them empty (the rule
/// is off, as it was at the recording).
const FIELDS_ADDED_SINCE: [&str; 14] = ["unit_names", "unit_subjects", "unit_after", "unit_before", "firm_category",
                                       "honorific_name_stop", "honorific_name_lookalike", "honorific_name_soft", "letter_words", "name_ask_stop",
                                       "name_verbs", "name_verbs_unsure", "firm_descriptive", "phone_rest"];
/// The same for regex fields: they never match
const RULES_ADDED_SINCE: [&str; 7] = ["honorific_name", "honorific_name_ending", "honorific_name_verb",
                                      "honorific_name_unsure", "name_ask", "name_after", "name_join"];

struct Run {
    show: usize,
    mismatches: usize,
}

impl Run {
    fn diff(&mut self, idx: usize, what: &str, exp: &Value, got: &Value) -> bool {
        if exp == got {
            return false;
        }
        self.mismatches += 1;
        if self.show > 0 {
            self.show -= 1;
            println!("DIFF rec={idx} {what}\n  expected: {exp}\n  got:      {got}");
        }
        true
    }
}

fn configure(cfg: &Value, packs: &HashMap<String, Value>) -> Value {
    let mut q = json!({"op": "config", "lang": cfg["lang"], "packs": cfg["packs"], "pinned": cfg["pinned"],
                       "missing": cfg["missing"]});
    if let Some(p) = cfg["pinned"].as_str().and_then(|k| packs.get(k)) {
        q["pack"] = p.clone();
    }
    call(q)
}

#[test]
fn parity() {
    replay(false, false, false);
}

/// Issues #40 and #5: with the name rules made after the recording, the replay of the whole corpus differs from the record
/// only where a name is a person label now (or a later label has a new number, or a label covers the capitalised words after
/// it too, never one less); prints every newly masked name of the invented corpus, by kind.
#[test]
fn the_later_name_rules_only_add_masks() {
    let changed = replay(false, true, false);
    let mut kinds: std::collections::BTreeMap<(&str, String), usize> = Default::default();
    let mut wrong = Vec::new();
    for (was, now) in &changed {
        match new_masks(was, now) {
            Some(found) => {
                for (word, title) in found {
                    let kind = match word.chars().next() {
                        Some('#') => "renumbered",
                        Some('+') => "rest of a name",
                        Some(c) if c.is_uppercase() => "capitalised",
                        _ => "lower case",
                    };
                    *kinds.entry((kind, format!("{word} {title}"))).or_insert(0) += 1;
                }
            }
            None => wrong.push((was, now)),
        }
    }
    println!("later name rules: {} recorded texts differ", changed.len());
    for ((kind, what), n) in &kinds {
        println!("later name rules, new mask: {kind} | {what} | {n}");
    }
    assert!(wrong.is_empty(), "more than a new label differs ({}): {:#?}", wrong.len(), &wrong[..wrong.len().min(20)]);
}

/// The names of `was` (one to three words) that are person labels in `now`, each with the word that follows; `#` for a changed
/// label number, `+` before words that the label before them covers now. None: the texts differ in something else.
fn new_masks(was: &str, now: &str) -> Option<Vec<(String, String)>> {
    let (a, b): (Vec<char>, Vec<char>) = (was.chars().collect(), now.chars().collect());
    walk(&a, &b, 0, 0)
}

/// The replay above lets through only texts in which a label stands where words stood. A text in which a word that the record
/// has masked is readable (review of issue #49: a name of a line took the start of a longer name, 'Zelvo Kişi 4' became
/// 'Kişi 5 Karakoç') is none of them; the corpus has no such record.
#[test]
fn a_word_that_the_record_masks_and_is_readable_now_is_no_new_mask() {
    assert!(new_masks("Zelvo Kişi 4 yarın gelecek", "Kişi 5 Karakoç yarın gelecek").is_none());
    assert!(new_masks("dün Zelvo Kişi 4'e sor", "dün Kişi 5 Karakoç'e sor").is_none());
    assert!(new_masks("Zelvo Kişi 4 yarın gelecek", "Kişi 5 Kişi 4 yarın gelecek").is_some());
    // the company label may cover more words, and gives none back, also none in lower case
    assert!(new_masks("from [company] Haulage Ltd", "from [company] Ltd").is_some());
    assert!(new_masks("the [company] Haulage Ltd", "the invoice from [company] Ltd").is_none());
    assert!(new_masks("the [company] Haulage Ltd", "the Quillfield [company] Ltd").is_none());
    assert!(new_masks("the [company] Ltd", "the Quillfield Ltd").is_none());
}

/// The end of the person label that begins at `j`
fn label(b: &[char], j: usize) -> Option<usize> {
    // `Pers`: the label of a custom pack of the corpus
    ["Kişi ", "Kişi-", "Person ", "Person-", "Pers ", "Pers-"].iter().find_map(|w| {
        let w: Vec<char> = w.chars().collect();
        let digits = b[j..].strip_prefix(&w[..])?.iter().take_while(|c| c.is_ascii_digit() || **c == '?').count();
        (digits > 0).then_some(j + w.len() + digits)
    })
}

fn walk(a: &[char], b: &[char], mut i: usize, mut j: usize) -> Option<Vec<(String, String)>> {
    // the end of the word or person label that begins there
    let word = |from: usize| label(a, from).unwrap_or(from + a[from..].iter().take_while(|c| c.is_alphabetic()).count());
    let mut found = Vec::new();
    loop {
        while i < a.len() && j < b.len() && a[i] == b[j] {
            i += 1;
            j += 1;
        }
        if i == a.len() && j == b.len() {
            return Some(found);
        }
        // a label of the record with another number (from its first digit: 1 and 11)
        while i > 0 && j > 0 && a[i - 1].is_ascii_digit() && a[i - 1] == b[j - 1]
            && (a.get(i).map_or(false, |c| c.is_ascii_digit()) || b.get(j).map_or(false, |c| c.is_ascii_digit()))
        {
            i -= 1;
            j -= 1;
        }
        if i < a.len() && j < b.len() && a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            i += a[i..].iter().take_while(|c| c.is_ascii_digit()).count();
            j += b[j..].iter().take_while(|c| c.is_ascii_digit()).count();
            found.push(("#".to_string(), String::new()));
            continue;
        }
        // back to the start of the word
        while i > 0 && j > 0 && a[i - 1].is_alphabetic() && a[i - 1] == b[j - 1] {
            i -= 1;
            j -= 1;
        }
        let company: Vec<char> = "[company]".chars().collect();
        // a label that covers the words after it now
        let ends_label = |at: usize| (at.saturating_sub(12)..at).any(|x| label(b, x) == Some(at)) || b[..at].ends_with(&company);
        if label(b, j).is_none() && i > 0 && j > 0 && a[i - 1] == ' ' && b[j - 1] == ' ' && ends_label(j - 1) {
            i -= 1;
            j -= 1;
        }
        if ends_label(j) && a.get(i) == Some(&' ') {
            let mut end = i;
            for _ in 0..2 {
                let next = word((end + 1).min(a.len()));
                if a.get(end) != Some(&' ') || next == end + 1 {
                    break;
                }
                end = next;
                if let Some(rest) = walk(a, b, end, j) {
                    found.push((format!("+{}", a[i..end].iter().collect::<String>()), String::new()));
                    found.extend(rest);
                    return Some(found);
                }
            }
            return None;
        }
        let after = label(b, j)?;
        let mut end = word(i);
        if end == i {
            return None;
        }
        for _ in 0..3 {
            if let Some(rest) = walk(a, b, end, after) {
                let next: String = a[end..].iter().skip_while(|c| **c == ' ').take_while(|c| c.is_alphabetic()).collect();
                found.push((a[i..end].iter().collect(), next));
                found.extend(rest);
                return Some(found);
            }
            if a.get(end) != Some(&' ') || word(end + 1) == end + 1 {
                break;
            }
            end = word(end + 1);
        }
        return None;
    }
}

/// Issue #38: with the suffixes after labels fitted to the labels, the replay of the whole corpus differs from the record
/// in such suffixes only: every other byte of every masked text, and the stats and review words, are as recorded.
#[test]
fn the_suffix_rewrite_changes_suffixes_only() {
    let changed = replay(true, false, false);
    let wrong: Vec<&(String, String)> = changed.iter().filter(|(was, now)| !only_suffixes(was, now)).take(20).collect();
    println!("suffix rewrite: {} recorded texts differ", changed.len());
    assert!(changed.len() > 100, "the corpus has Turkish suffixes after labels: {}", changed.len());
    assert!(wrong.is_empty(), "more than a suffix differs: {wrong:#?}");
}

/// Every letter run after a label that the suffix rewrite changes in the corpus: (as recorded, the forms a label may
/// give it). The corpus is frozen, so another run is new: a suffix that the grammar learned since (add it here), or a
/// word that was rewritten (add it to `WORDS` in src/suffix.rs).
const SUFFIX_RUNS: [(&str, &str); 30] = [
    ("CIGIM", "CİĞİM"), ("CÜĞÜM", "CİĞİM"), ("NUN", "İN"), ("a", "e ya ye"), ("cigima", "ciğime"), ("cuk", "cik"),
    ("cum", "cim"), ("cüm", "cim"), ("cüğüm", "ciğim"), ("cım", "cim"), ("dan", "den ten"), ("den", "dan ten"),
    ("e", "a ya ye"), ("i", "ü"), ("in", "nin nın un ün"), ("la", "le yla yle"), ("lar", "ler"), ("le", "la yla yle"),
    ("na", "e"), ("nin", "in nın un ün"), ("nun", "in"), ("nın", "in nin ün"), ("ya", "a e ye"), ("ye", "a e ya"),
    ("yi", "i u yı ü"), ("yu", "i yi"), ("yı", "i u yi ü"), ("ı", "i yi ü"), ("ım", "m"), ("ın", "in nin nın un ün"),
];

/// The two texts differ in suffixes after labels only, each a listed one in a form that fits its label
fn only_suffixes(was: &str, now: &str) -> bool {
    suffix_changes(was, now).is_some_and(|runs| {
        runs.iter().all(|(label, w, n)| {
            SUFFIX_RUNS.iter().any(|(typed, forms)| *typed == w.as_str() && forms.split(' ').any(|f| f == n.as_str()))
                && form_fits(label_word(label), n)
        })
    })
}

/// The word that ends a label as it is read aloud: the last word of its number (`40`: kırk; `?`: as `bir`), or the word
/// of a mask in brackets
fn label_word(label: &str) -> &str {
    if let Some(mask) = label.strip_suffix(']') {
        return mask.rsplit('[').next().unwrap_or(mask);
    }
    const ONES: [&str; 10] = ["sıfır", "bir", "iki", "üç", "dört", "beş", "altı", "yedi", "sekiz", "dokuz"];
    const TENS: [&str; 10] = ["sıfır", "on", "yirmi", "otuz", "kırk", "elli", "altmış", "yetmiş", "seksen", "doksan"];
    if label.ends_with('?') {
        return ONES[1];
    }
    let digits: Vec<usize> = label.chars().rev().map_while(|c| c.to_digit(10)).map(|d| d as usize).collect();
    let zeros = digits.iter().take_while(|d| **d == 0).count();
    match (zeros, digits.get(zeros)) {
        (_, None) => ONES[0],
        (0, Some(d)) => ONES[*d],
        (1, Some(d)) => TENS[*d],
        (2, _) => "yüz",
        (3..=5, _) => "bin",
        (6..=8, _) => "milyon",
        _ => "milyar",
    }
}

/// `form` can follow `word`: a buffer y, n or a bare m after a vowel only and a vowel after a consonant only, t/ç after a
/// voiceless consonant and d/c elsewhere, and every vowel in two- or four-way harmony with the one before it
fn form_fits(word: &str, form: &str) -> bool {
    let vowel = |c: char| "aeıioöuü".contains(c);
    let form: Vec<char> = form.chars().map(|c| match c {
        'I' => 'ı',
        'İ' => 'i',
        _ => c.to_lowercase().next().unwrap_or(c),
    }).collect();
    let open = word.ends_with(vowel);
    let hard = word.ends_with(|c| "çfhkpsşt".contains(c));
    let starts = match form[0] {
        'y' | 'n' | 'm' => open,
        'd' | 'c' => !hard,
        't' | 'ç' => hard,
        // `la`, `le` (with) take the buffer y after a vowel; the plural `lar`, `ler` follows both
        'l' => !open || form.get(2) == Some(&'r'),
        c => vowel(c) && !open,
    };
    let mut last = word.chars().rev().find(|c| vowel(*c)).unwrap_or('e');
    starts && form.iter().filter(|c| vowel(**c)).all(|v| {
        let two = if "aıou".contains(last) { 'a' } else { 'e' };
        let four = match last {
            'a' | 'ı' => 'ı',
            'e' | 'i' => 'i',
            'o' | 'u' => 'u',
            _ => 'ü',
        };
        last = *v;
        *v == two || *v == four
    })
}

/// Issue #45: a word after a label that was rewritten is no difference in a suffix
#[test]
fn a_rewritten_word_is_no_suffix_difference() {
    assert!(only_suffixes("Kişi 1'ya sor", "Kişi 1'e sor"));
    for (was, now) in [("Kişi 1'dedi", "Kişi 1'deydi"), ("Kişi 6'neler", "Kişi 6'yalar"), ("Kişi 1 'dün", "Kişi 1 'din"),
                       ("Kişi 1'ya dedi", "Kişi 1'e dedi bak")] {
        assert!(!only_suffixes(was, now), "{was:?} -> {now:?} passes as a suffix difference");
    }
}

/// Issue #45: a listed form that does not fit the label's number is no difference in a suffix either
#[test]
fn a_form_of_another_number_is_no_suffix_difference() {
    for (was, now) in [("Kişi 6'ye sor", "Kişi 6'ya sor"), ("Kişi 1'ya sor", "Kişi 1'e sor"), ("Kişi 2'a sor", "Kişi 2'ye sor"),
                       ("Kişi 3'dan sor", "Kişi 3'ten sor"), ("Pers 40'e sor", "Pers 40'a sor"), ("Kişi 10'in", "Kişi 10'un"),
                       ("Kişi ?'ya", "Kişi ?'e"), ("[telefon]'den", "[telefon]'dan"),
                       ("Kişi 6'le", "Kişi 6'yla"), ("Kişi 1'la", "Kişi 1'le"), ("Kişi 2'lar", "Kişi 2'ler")] {
        assert!(only_suffixes(was, now), "{was:?} -> {now:?} is a suffix difference");
    }
    for (was, now) in [("Kişi 6'ye sor", "Kişi 6'a sor"), ("Kişi 1'ya sor", "Kişi 1'ye sor"), ("Kişi 3'dan sor", "Kişi 3'den sor"),
                       ("Pers 40'e sor", "Pers 40'ye sor"), ("Kişi 10'in", "Kişi 10'ün"), ("[telefon]'den", "[telefon]'ten"),
                       ("Kişi 6'le", "Kişi 6'la")] {
        assert!(!only_suffixes(was, now), "{was:?} -> {now:?} passes as a suffix difference");
    }
}

/// The two texts are equal except for runs of letters right after a label (and its apostrophe): those runs, as
/// (the text that ends with the label, recorded, now). None: the texts differ in something else.
fn suffix_changes(was: &str, now: &str) -> Option<Vec<(String, String, String)>> {
    let (a, b): (Vec<char>, Vec<char>) = (was.chars().collect(), now.chars().collect());
    let apostrophe = |c: char| "'\u{2019}\u{2bc}\u{2018}\u{b4}\u{2032}".contains(c);
    let unseen = |c: char| matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}') || plain::is_mark(c);
    let part = |c: char| c.is_alphabetic() && !apostrophe(c) || unseen(c);
    let label_before = |end: usize| {
        let mut e = end;
        while e > 0 && (apostrophe(a[e - 1]) || " *_~\"\u{201d}\u{bb})`".contains(a[e - 1]) || unseen(a[e - 1])) {
            e -= 1;
        }
        let head: String = a[e.saturating_sub(24)..e].iter().collect();
        let person = head.trim_end_matches('?').trim_end_matches(|c: char| c.is_ascii_digit());
        // `Pers` and `<ph>`: the labels of a custom pack of the corpus
        let label = head.ends_with(']') || head.ends_with("<ph>")
            || (person.len() < head.len() && ["Kişi ", "Kişi-", "Person ", "Person-", "Pers ", "Pers-", "Sohbet-", "Chat-"]
                .iter().any(|w| person.ends_with(w)));
        label.then_some(head)
    };
    let (mut i, mut j, mut found) = (0, 0, Vec::new());
    loop {
        while i < a.len() && j < b.len() && a[i] == b[j] {
            i += 1;
            j += 1;
        }
        if i == a.len() && j == b.len() {
            return Some(found);
        }
        // back to the start of the letters in which they differ
        while i > 0 && j > 0 && part(a[i - 1]) && a[i - 1] == b[j - 1] {
            i -= 1;
            j -= 1;
        }
        let run = |c: &[char], from: usize| from + c[from..].iter().take_while(|x| part(**x)).count();
        let (x, y) = (run(&a, i), run(&b, j));
        if a[i..x] == b[j..y] || x == i || y == j || x - i > 40 || y - j > 40 {
            return None;
        }
        found.push((label_before(i)?, a[i..x].iter().collect(), b[j..y].iter().collect()));
        (i, j) = (x, y);
    }
}

/// Issue #56: with the location rule, the replay of the whole corpus differs from the record only where coordinates have the
/// location label now.
#[test]
fn the_location_rule_only_masks_places() {
    let changed = replay(false, false, true);
    for (was, now) in &changed {
        println!("location rule: {was:?} -> {now:?}");
    }
    assert!(!changed.is_empty(), "the corpus has a line with coordinates");
    let wrong: Vec<_> = changed.iter().filter(|(was, now)| !only_places(was, now)).collect();
    assert!(wrong.is_empty(), "more than a location differs ({}): {:#?}", wrong.len(), &wrong[..wrong.len().min(20)]);
}

/// `now` is `was` with pairs of numbers replaced by the location label: every other character is as recorded
fn only_places(was: &str, now: &str) -> bool {
    let parts: Vec<&str> = now.split("[location]").flat_map(|x| x.split("[konum]")).collect();
    let mut rest = match was.strip_prefix(parts[0]) {
        Some(x) if parts.len() > 1 => x,
        _ => return false,
    };
    for (n, &part) in parts.iter().enumerate().skip(1) {
        let at = if n + 1 == parts.len() { rest.strip_suffix(part).map(str::len) } else { rest.find(part) };
        let gone = match at {
            Some(i) => &rest[..i],
            None => return false,
        };
        if gone.chars().filter(char::is_ascii_digit).count() < 10 || !gone.chars().all(|c| c.is_ascii_digit() || " .,-".contains(c)) {
            return false;
        }
        rest = &rest[gone.len() + part.len()..];
    }
    true
}

/// Replay the corpus. `places`: with the location rule of issue #56, returned like `later`. `later`: with the name rules made
/// since (issues #40, #5), returned like `fit` (its stats and review words are not
/// compared). `fit`: with the suffix rewrite (issue #38), which the recorded engine did not have; the texts that
/// then differ from the record are returned as (recorded, now) instead of counted as mismatches.
fn replay(fit: bool, later: bool, places: bool) -> Vec<(String, String)> {
    wa2md_core::engine::location::off_for_test(!places);
    wa2md_core::suffix::off_for_test(!fit);
    wa2md_core::engine::patterns::title_names_off_for_test(!later);
    wa2md_core::engine::patterns::english_names_off_for_test(!later);
    let mut changed = Vec::new();
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/corpus.jsonl.gz");
    let rd = BufReader::new(GzDecoder::new(std::fs::File::open(path).expect("corpus")));
    let only_t = std::env::var("PARITY_T").ok();
    let only_f = std::env::var("PARITY_F").ok();
    let mut run = Run { show: std::env::var("PARITY_SHOW").ok().and_then(|s| s.parse().ok()).unwrap_or(0), mismatches: 0 };
    let mut packs: HashMap<String, Value> = HashMap::new();
    let (mut anon, mut calls, mut unit, mut skipped, mut hidden) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let mut last = json!({"lang": "en", "packs": "auto", "missing": []});
    let t0 = std::time::Instant::now();
    for (idx, line) in rd.lines().enumerate() {
        let line = line.expect("line");
        // a record with characters that hide a word (issue #37) replays the pass the corpus recorded; the plain forms
        // only add masks to it (tests/hidden.rs). Every other record runs with them.
        let hides = !line.is_ascii() && plain::FORMS.iter().any(|f| plain::plain_str(&line, *f).is_some());
        wa2md_core::engine::anonymizer::plain_forms_off_for_test(hides);
        hidden += hides as usize;
        let r: Value = serde_json::from_str(&line).expect("record");
        let t = r["t"].as_str().unwrap_or("");
        if t == "pack" {
            let mut pack = r["pack"].clone();
            for f in FIELDS_ADDED_SINCE {
                assert!(pack[f].is_null(), "recorded pack with a field added later: {f}");
                pack[f] = json!([]);
            }
            for f in RULES_ADDED_SINCE {
                assert!(pack[f].is_null(), "recorded pack with a field added later: {f}");
                pack[f] = json!("(?!)");
            }
            assert!(pack["labels"]["masks"]["location"].is_null(), "recorded pack with a label added later");
            pack["labels"]["masks"]["location"] = json!("<lo>");
            packs.insert(r["key"].as_str().unwrap().to_string(), pack);
            continue;
        }
        if only_t.as_deref().map_or(false, |x| x != t) {
            continue;
        }
        if t == "unit" {
            if only_f.as_deref().map_or(false, |x| r["f"].as_str() != Some(x)) {
                continue;
            }
            unit += 1;
            let key = r["pack"].as_str().unwrap_or("");
            let lang = key.split('@').nth(1).map(|s| json!(s)).unwrap_or(last["lang"].clone());
            let c = configure(&json!({"lang": lang, "packs": last["packs"], "pinned": key, "missing": last["missing"]}), &packs);
            if !c["error"].is_null() {
                run.diff(idx, "unit config", &json!("ok"), &c);
                continue;
            }
            let got = call(json!({"op": "unit", "f": r["f"], "a": r["a"]}));
            let what = format!("unit {} a={}", r["f"], r["a"]);
            if !got["error"].is_null() {
                run.diff(idx, &what, &r["r"], &got);
            } else {
                run.diff(idx, &what, &r["r"], &got["r"]);
            }
            continue;
        }
        if t != "anon" {
            continue;
        }
        if r["cfg"]["phonenumbers"].as_bool() == Some(true) {
            skipped += 1;
            continue;
        }
        anon += 1;
        last = r["cfg"].clone();
        let c = configure(&r["cfg"], &packs);
        if !c["error"].is_null() {
            run.diff(idx, "anon config", &json!("ok"), &c);
            continue;
        }
        let a = call(json!({"op": "anon_new", "chat": r["chat"], "msgs": r["msgs"], "chat_no": r["chat_no"], "code": r["code"],
                            "extra": r["extra"], "group": r["group"]}));
        if !r["exc"].is_null() {
            run.diff(idx, "anon_new exc", &json!(true), &json!(!a["error"].is_null()));
            continue;
        }
        if !a["error"].is_null() {
            run.diff(idx, "anon_new", &r["init"], &a);
            continue;
        }
        let id = a["id"].clone();
        for f in ["code", "group", "pack", "dom", "title_in_text", "labels"] {
            run.diff(idx, &format!("init.{f} chat={}", r["chat"]), &r["init"][f], &a[f]);
        }
        for (ci, c) in r["calls"].as_array().map(|x| x.as_slice()).unwrap_or(&[]).iter().enumerate() {
            calls += 1;
            let f = c["f"].as_str().unwrap_or("");
            let got = match f {
                "text" => call(json!({"op": "anon_text", "id": id, "s": c["s"], "m": c["m"], "mx": c["mx"], "title": c["title"],
                                      "cred": c["cred"], "count": c["count"]})),
                "sender" => call(json!({"op": "anon_sender", "id": id, "s": c["s"]})),
                _ => call(json!({"op": "anon_media_name", "id": id, "s": c["s"]})),
            };
            let what = format!("call#{ci} {f} s={} m={} title={} cred={} count={} cfg={}", c["s"], c["m"], c["title"], c["cred"],
                               c["count"], r["cfg"]);
            if !got["error"].is_null() {
                run.diff(idx, &what, &c["r"], &got);
            } else if let (true, "text", Some(was), Some(now)) = (fit || later || places, f, c["r"].as_str(), got["r"].as_str()) {
                if was != now {
                    changed.push((was.to_string(), now.to_string()));
                }
            } else {
                run.diff(idx, &what, &c["r"], &got["r"]);
            }
        }
        let s = call(json!({"op": "anon_state", "id": id}));
        if !later && !places {
            run.diff(idx, "stats", &r["stats"], &s["stats"]);
            run.diff(idx, "review", &r["review"], &s["review"]);
        }
        call(json!({"op": "anon_free", "id": id}));
    }
    if let Ok(out) = std::env::var("SOURCES_OUT") {
        let mut all = serde_json::Map::new();
        for key in ["tr@tr", "tr@en", "en@en", "en@tr", "tr+en@tr", "tr+en@en"] {
            call(json!({"op": "config", "lang": "en", "packs": "auto", "pinned": key, "missing": []}));
            all.insert(key.to_string(), call(json!({"op": "unit", "f": "_sources", "a": []}))["r"].clone());
        }
        std::fs::write(out, Value::Object(all).to_string()).expect("write sources");
    }
    println!("parity: anon={anon} calls={calls} unit={unit} skipped={skipped} hidden={hidden} mismatches={} ({:.1}s)", run.mismatches,
             t0.elapsed().as_secs_f64());
    println!("pyre max steps: {} (limit {}), max steps of a request: {}", wa2md_core::pyre::max_steps_seen(),
             wa2md_core::pyre::step_limit(), wa2md_core::pyre::max_request_steps_seen());
    // the replay cannot pass empty: the frozen corpus has 1573 anonymizers, 45186 calls and 32541 unit oracles, and no
    // record may be skipped
    assert_eq!(skipped, 0, "parity: {skipped} records skipped");
    if only_t.is_none() && only_f.is_none() {
        assert!(anon >= 1573 && calls >= 45186 && unit >= 32541, "parity: too few records (anon={anon} calls={calls} unit={unit})");
    }
    assert_eq!(run.mismatches, 0, "parity mismatches");
    changed
}
