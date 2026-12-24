//! Name dictionaries (`adlar/*.txt`, embedded) and the derived key sets (`name_lists`, `places`, `ilan_words`).

use crate::packs::{Pack, PackData};
use crate::pystr::{file_lines, split_ws, strip};
use std::collections::{HashMap, HashSet};

static FILES: &[(&str, &str)] = &[
    ("en-common.txt", include_str!("../../adlar/en-common.txt")),
    ("en-given-more.txt", include_str!("../../adlar/en-given-more.txt")),
    ("en-given.txt", include_str!("../../adlar/en-given.txt")),
    ("en-places.txt", include_str!("../../adlar/en-places.txt")),
    ("en-surnames.txt", include_str!("../../adlar/en-surnames.txt")),
    ("en-word-names.txt", include_str!("../../adlar/en-word-names.txt")),
    ("sozcuk-adlar.txt", include_str!("../../adlar/sozcuk-adlar.txt")),
    ("tr-adlar.txt", include_str!("../../adlar/tr-adlar.txt")),
    ("tr-common.txt", include_str!("../../adlar/tr-common.txt")),
    ("tr-soyadlar.txt", include_str!("../../adlar/tr-soyadlar.txt")),
    ("tr-yerler.txt", include_str!("../../adlar/tr-yerler.txt")),
];

#[derive(Default)]
pub struct Lists {
    pub g: HashSet<String>,
    pub f: HashSet<String>,
    /// the surnames of the packs in which lower case can be a name (`lower_case_context`)
    pub f_low: HashSet<String>,
    pub a: HashSet<String>,
    pub p: HashMap<String, String>,
    pub c: HashSet<String>,
    pub x: HashSet<String>,
    pub lw: HashSet<String>,
    pub xo: HashMap<String, HashSet<String>>,
    pub gcap: HashSet<String>,
    pub ilan: HashSet<String>,
    pub pure: HashSet<String>,
    pub missing: Vec<String>,
}

/// `_read_list`: lines of one dictionary file ('#' lines skipped); None when the file does not exist.
fn read_list(dir: &str, fn_: &str, absent: &HashSet<String>) -> Option<Vec<&'static str>> {
    if dir != "adlar" || absent.contains(fn_) {
        return None;
    }
    FILES.iter().find(|(n, _)| *n == fn_).map(|(_, t)| file_lines(t).into_iter().filter(|l| !l.starts_with('#')).collect())
}

impl Lists {
    pub fn build(p: &Pack, data: &PackData, absent: &HashSet<String>, ilan: &HashSet<String>,
                 key: &dyn Fn(&str) -> String) -> Result<Lists, String> {
        let mut l = Lists::default();
        let dir = p.s("dictionary_dir");
        let mut missing = Vec::new();
        for (k, kind) in [("g", "given"), ("f", "surname"), ("a", "ambiguous"), ("p", "places"), ("c", "common")] {
            let mut s = HashSet::new();
            for fn_ in p.dict_files(kind) {
                let lines = match read_list(dir, &fn_, absent) {
                    Some(x) => x,
                    None => {
                        missing.push(fn_.clone());
                        Vec::new()
                    }
                };
                for line in lines {
                    if k == "p" {
                        if let Some((kind, name)) = line.split_once('\t') {
                            let name = strip(name);
                            if !name.is_empty() {
                                l.p.insert(key(name), kind.to_string());
                            }
                        }
                    } else {
                        for w in split_ws(line) {
                            s.insert(key(&w));
                        }
                    }
                }
            }
            match k {
                "g" => l.g = s,
                "f" => l.f = s,
                "a" => l.a = s,
                "c" => l.c = s,
                _ => {}
            }
        }
        l.missing = missing;
        let codes: Vec<&str> = p.code().split('+').collect();
        if codes.len() == 1 && p.b("lower_case_context") {
            l.f_low = l.f.clone();
        }
        if codes.len() > 1 {
            let mut per: HashMap<&str, [HashSet<String>; 2]> = HashMap::new();
            let mut lcc: HashMap<&str, bool> = HashMap::new();
            for c in &codes {
                let cp = data.pack(c)?;
                let cdir = p.s("dictionary_dir");
                let mut two = [HashSet::new(), HashSet::new()];
                for (i, kind) in ["given", "common"].iter().enumerate() {
                    for fn_ in cp.dict_files(kind) {
                        for ln in read_list(cdir, &fn_, absent).unwrap_or_default() {
                            for w in split_ws(ln) {
                                two[i].insert(key(&w));
                            }
                        }
                    }
                }
                if cp.b("lower_case_context") {
                    for fn_ in cp.dict_files("surname") {
                        for ln in read_list(cdir, &fn_, absent).unwrap_or_default() {
                            l.f_low.extend(split_ws(ln).iter().map(|w| key(w)));
                        }
                    }
                }
                per.insert(c, two);
                lcc.insert(c, cp.b("lower_case_context"));
            }
            for c in &codes {
                for o in &codes {
                    if o != c {
                        let add: Vec<String> = per[c][0].iter()
                            .filter(|w| per[o][1].contains(*w) && !per[o][0].contains(*w)).cloned().collect();
                        let e = l.xo.entry(o.to_string()).or_default();
                        e.extend(add);
                        let all: Vec<String> = e.iter().cloned().collect();
                        l.x.extend(all);
                    } else if !lcc[c] {
                        let add: Vec<String> = per[c][0].intersection(&per[c][1]).cloned().collect();
                        l.lw.extend(add);
                    }
                }
            }
            // in a chat of two languages the everyday words of the other one are no surnames in lower case
            for c in codes.iter().filter(|c| !lcc[**c]) {
                l.f_low.retain(|w| !per[*c][1].contains(w));
            }
            let xs: Vec<String> = l.x.iter().cloned().collect();
            l.a.extend(xs);
            let mut up: HashSet<String> = HashSet::new();
            let mut low: HashSet<String> = HashSet::new();
            for c in &codes {
                if lcc[c] {
                    low.extend(per[c][0].iter().cloned());
                } else {
                    up.extend(per[c][0].iter().cloned());
                }
            }
            l.gcap = up.difference(&low).cloned().collect();
        }
        let region: HashSet<&str> = p.s("place_region_kind").split('|').collect();
        l.ilan = ilan.clone();
        for (k, v) in &l.p {
            if region.contains(v.as_str()) {
                l.ilan.insert(k.clone());
            }
            if !k.contains(' ') && (region.contains(v.as_str()) || (!l.g.contains(k) && !l.f.contains(k))) {
                l.pure.insert(k.clone());
            }
        }
        Ok(l)
    }
}
