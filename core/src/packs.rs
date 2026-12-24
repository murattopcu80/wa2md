//! Language pack data: `core/data/packs.json` (generated from `wa2md_lang/` by `core/tools/export_data.py`) and
//! custom packs supplied at run time in the same JSON shape.

use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

const PACKS_JSON: &str = include_str!("../data/packs.json");

pub struct Labels {
    pub person_word: String,
    pub person_sep: String,
    pub unknown_mark: String,
    pub chat: String,
    pub media: String,
    pub masks: HashMap<String, String>,
}

impl Labels {
    pub fn person(&self, n: usize) -> String {
        format!("{}{}{}", self.person_word, self.person_sep, n)
    }

    pub fn person_unknown(&self) -> String {
        format!("{}{}{}", self.person_word, self.person_sep, self.unknown_mark)
    }

    pub fn mask(&self, k: &str) -> &str {
        self.masks.get(k).map(|s| s.as_str()).unwrap_or("")
    }
}

pub struct Pack {
    pub v: Map<String, Value>,
    pub labels: Labels,
}

fn strs(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect(),
        Value::String(s) => vec![s.clone()],
        _ => Vec::new(),
    }
}

impl Pack {
    /// `check_pack`: every field present, labels well-formed (regexes are checked when the patterns are built).
    pub fn from_value(v: &Value, fields: Option<&Pack>) -> Result<Pack, String> {
        let m = v.as_object().ok_or("pack: not an object")?.clone();
        let code = m.get("code").and_then(|x| x.as_str()).unwrap_or("?").to_string();
        if let Some(f) = fields {
            for k in f.v.keys() {
                if m.get(k).map_or(true, |x| x.is_null()) {
                    return Err(format!("pack {code}: field {k} missing"));
                }
            }
        }
        let l = m.get("labels").and_then(|x| x.as_object()).ok_or(format!("pack {code}: field labels missing"))?;
        let ls = |k: &str| l.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let mut masks = HashMap::new();
        if let Some(mm) = l.get("masks").and_then(|x| x.as_object()) {
            for (k, x) in mm {
                masks.insert(k.clone(), x.as_str().unwrap_or("").to_string());
            }
        }
        let mut labels = Labels { person_word: ls("person_word"), person_sep: ls("person_sep"), unknown_mark: ls("unknown_mark"),
                              chat: ls("chat"), media: ls("media"), masks };
        let need = ["phone", "company", "path", "email", "user", "password", "code", "iban", "national_id", "plate", "card", "location"];
        let missing: Vec<&str> = need.iter().copied().filter(|k| !labels.masks.contains_key(*k)).collect();
        if !missing.is_empty() {
            return Err(format!("pack {code}: label masks incomplete, missing: {}", missing.join(", ")));
        }
        if labels.masks.len() != need.len() {
            let mut other: Vec<&str> = labels.masks.keys().map(|k| k.as_str()).filter(|k| !need.contains(k)).collect();
            other.sort();
            return Err(format!("pack {code}: label masks incomplete, not known: {}", other.join(", ")));
        }
        // the label of a long number (the tab round's leak check has it too) is a mask like the others
        let number = ls("cleared_number");
        labels.masks.insert("number".to_string(), if number.is_empty() { "[-]".to_string() } else { number });
        if !labels.chat.contains("{n}") || !labels.media.contains("{n}") || !labels.media.contains("{ext}")
            || labels.person_word.is_empty()
        {
            return Err(format!("pack {code}: label templates need {{n}} / {{ext}}"));
        }
        Ok(Pack { v: m, labels })
    }

    pub fn s(&self, k: &str) -> &str {
        self.v.get(k).and_then(|x| x.as_str()).unwrap_or("")
    }

    pub fn b(&self, k: &str) -> bool {
        self.v.get(k).and_then(|x| x.as_bool()).unwrap_or(false)
    }

    pub fn list(&self, k: &str) -> Vec<String> {
        self.v.get(k).map(strs).unwrap_or_default()
    }

    pub fn set(&self, k: &str) -> HashSet<String> {
        self.list(k).into_iter().collect()
    }

    pub fn code(&self) -> &str {
        self.s("code")
    }

    pub fn name_suffixes(&self) -> Vec<Vec<String>> {
        match self.v.get("name_suffixes") {
            Some(Value::Array(a)) => a.iter().map(strs).collect(),
            _ => Vec::new(),
        }
    }

    /// `_pack_files(dictionary_files[kind])`
    pub fn dict_files(&self, kind: &str) -> Vec<String> {
        self.v.get("dictionary_files").and_then(|d| d.get(kind)).map(strs).unwrap_or_default()
    }

    /// `fold_pairs` in the order of the JSON object
    pub fn fold_pairs(&self) -> Vec<(String, Vec<char>)> {
        match self.v.get("fold_pairs") {
            Some(Value::Object(o)) => o.iter().map(|(k, x)| (k.clone(), x.as_str().unwrap_or("").chars().collect())).collect(),
            _ => Vec::new(),
        }
    }
}

pub struct PackData {
    pub order: Vec<String>,
    pub default: String,
    pub never: String,
    pub packs: HashMap<String, Rc<Pack>>,
    pub sets: HashMap<String, Rc<Pack>>,
}

impl PackData {
    pub fn load() -> Result<PackData, String> {
        let v: Value = serde_json::from_str(PACKS_JSON).map_err(|e| format!("packs.json: {e}"))?;
        let mut d = PackData { order: strs(&v["order"]), default: v["default"].as_str().unwrap_or("").to_string(),
                               never: v["never"].as_str().unwrap_or("(?!)").to_string(), packs: HashMap::new(),
                               sets: HashMap::new() };
        for (name, into) in [("packs", &mut d.packs), ("sets", &mut d.sets)] {
            if let Some(o) = v[name].as_object() {
                for (k, x) in o {
                    into.insert(k.clone(), Rc::new(Pack::from_value(x, None)?));
                }
            }
        }
        if !d.packs.contains_key(&d.default) {
            return Err("packs.json: default pack missing".into());
        }
        Ok(d)
    }

    /// `wa2md_lang.load_pack(code)`
    pub fn pack(&self, code: &str) -> Result<Rc<Pack>, String> {
        self.packs.get(code).cloned().ok_or_else(|| format!("unknown language pack: {code:?}"))
    }

    /// a custom pack in the exported JSON shape (contract checked against the shipped default pack)
    pub fn custom(&self, v: &Value) -> Result<Rc<Pack>, String> {
        Ok(Rc::new(Pack::from_value(v, self.packs.get(&self.default).map(|p| p.as_ref()))?))
    }
}
