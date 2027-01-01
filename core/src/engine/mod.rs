//! The masking engine of wa2md.py (issue #26): one `Engine` holds what Python keeps in module globals (active pack
//! set, pin, language, packs option, `_DOMINANT`, caches).

pub mod anonymizer;
pub mod cards;
pub mod location;
pub mod names;
pub mod patterns;
pub mod rx;
pub mod scan;
pub mod secrets;
pub mod system;
pub mod tracking;

use crate::packs::{Pack, PackData};
use crate::pystr::*;
use anonymizer::{AnonArgs, Anonymizer, FILE_EXT};
use patterns::{Active, Statics};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use system::Msg;

const SEL_FLOOR: f64 = 0.10;
const SEL_MIN: f64 = 0.04;
const SEL_REL: f64 = 0.35;
const DOM_SHARE: f64 = 0.75;
const DOM_MIN: u32 = 6;

pub const KINDS: &[(&str, &[&str])] = &[
    ("image", &[".jpg", ".jpeg", ".png", ".webp", ".gif", ".heic", ".bmp"]),
    ("video", &[".mp4", ".3gp", ".mov", ".mkv", ".avi", ".webm"]),
    ("audio", &[".opus", ".ogg", ".mp3", ".m4a", ".aac", ".wav", ".amr"]),
    ("contact", &[".vcf"]),
    ("pdf", &[".pdf"]),
    ("office", &[".doc", ".docx", ".xls", ".xlsx", ".ppt", ".pptx", ".odt", ".ods", ".odp", ".rtf", ".csv", ".txt", ".pages",
                 ".numbers", ".key"]),
    ("archive", &[".zip", ".rar", ".7z", ".tar", ".gz", ".tgz", ".bz2", ".xz"]),
];

/// `media_kind`
pub fn media_kind(name: &str) -> &'static str {
    let ext = lower(&splitext(name).1);
    KINDS.iter().find(|(_, e)| e.contains(&ext.as_str())).map(|(k, _)| *k).unwrap_or("other")
}

pub struct Engine {
    pub data: Rc<PackData>,
    k: Rc<Statics>,
    pub lang: String,
    /// None = "auto"
    pub packs: Option<Vec<String>>,
    pub pinned: bool,
    absent: HashSet<String>,
    pub active: Rc<Active>,
    cur: (String, Rc<Pack>),
    active_key: Option<(Vec<String>, String)>,
    pub dominant: Option<String>,
    cache: HashMap<String, Rc<Active>>,
    pub anons: HashMap<u64, Anonymizer>,
    next_id: u64,
    /// `Anonymizer::label_count` of the chat that `api::mask_chat_with` masked last: the tab round reads it for its leak
    /// check (crate::tab, `engine_number`); it is no part of a reply
    pub last_label_count: usize,
    /// For the same reader: per message and part of that chat, the masked text as it was before the removal of tracking
    /// parameters took something out of it (`tracking::Before`; None: nothing went). No part of a reply.
    pub last_before: Vec<Vec<Option<tracking::Before>>>,
}

impl Engine {
    pub fn new() -> Result<Engine, String> {
        let data = Rc::new(PackData::load()?);
        let k = Rc::new(Statics::new()?);
        let p = data.pack(&data.default)?;
        let key = format!("pack:{}", data.default);
        let active = Rc::new(Active::build(k.clone(), p.clone(), &data, &key, &HashSet::new())?);
        let mut cache = HashMap::new();
        cache.insert(format!("{key}|"), active.clone());
        Ok(Engine { data, k, lang: "en".into(), packs: None, pinned: false, absent: HashSet::new(), active, cur: (key, p),
                    active_key: None, dominant: None, cache, anons: HashMap::new(), next_id: 1,
                    last_label_count: 0, last_before: Vec::new() })
    }

    /// `_activate`: patterns, dictionaries and caches of a pack set (built once per pack set and dictionary state)
    fn activate(&mut self, key: &str, p: Rc<Pack>) -> Result<(), String> {
        let mut miss: Vec<&String> = self.absent.iter().collect();
        miss.sort();
        let ck = format!("{key}|{}", miss.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(","));
        let act = match self.cache.get(&ck) {
            Some(a) => a.clone(),
            None => {
                let a = Rc::new(Active::build(self.k.clone(), p.clone(), &self.data, key, &self.absent)?);
                self.cache.insert(ck, a.clone());
                a
            }
        };
        self.active = act;
        self.cur = (key.to_string(), p);
        Ok(())
    }

    /// `init_lang` / `use_pack` / `use_pack(None)` in one call
    pub fn config(&mut self, lang: &str, packs: Option<Vec<String>>, pinned: Option<&str>, custom: Option<&serde_json::Value>,
                  missing: Vec<String>) -> Result<(), String> {
        self.data.pack(lang)?;
        self.lang = lang.to_string();
        self.packs = packs.map(|c| self.data.order.iter().filter(|o| c.contains(o)).cloned().collect());
        self.absent = missing.into_iter().collect();
        if let Some(v) = custom {
            let p = self.data.custom(v)?;
            let key = pinned.map(|s| s.to_string()).unwrap_or_else(|| format!("custom:{}", v));
            self.activate(&key, p)?;
            self.pinned = true;
        } else if let Some(key) = pinned {
            let p = match self.data.sets.get(key) {
                Some(p) => p.clone(),
                None => self.data.pack(key)?,
            };
            self.activate(key, p)?;
            self.pinned = true;
        } else if self.pinned {
            self.pinned = false;
            self.active_key = None;
            let d = self.data.default.clone();
            self.activate(&format!("pack:{d}"), self.data.pack(&d)?)?;
        } else {
            let (k, p) = self.cur.clone();
            self.activate(&k, p)?;
        }
        Ok(())
    }

    /// `pack_scores`
    pub fn pack_scores(&self, msgs: &[Msg], available: &[String]) -> Result<(Vec<f64>, Vec<u32>), String> {
        let mut packs = Vec::new();
        for c in available {
            let p = self.data.pack(c)?;
            packs.push((p.set("stopwords"), p.s("detect_chars").to_string()));
        }
        let np = packs.len();
        let (mut hits, mut votes, mut total) = (vec![0u64; np], vec![0u32; np], 0u64);
        for m in msgs {
            if m.who().is_none() || m.system {
                continue;
            }
            let text = match &m.lines {
                Some(l) if !l.is_empty() => l.join("\n"),
                _ => m.parts.as_deref().unwrap_or(&[]).iter().filter(|p| p.0 == "text")
                    .map(|p| p.1.clone().unwrap_or_default()).collect::<Vec<_>>().join("\n"),
            };
            let c = cv(&text);
            let mut mh = vec![0u64; np];
            for w in self.k.word.find_iter(&c) {
                let word = st(&c[w.start()..w.end()]);
                let lw = lower(&word);
                total += 1;
                for (i, (stop, det)) in packs.iter().enumerate() {
                    if stop.contains(&lw) || (!det.is_empty() && word.chars().any(|ch| det.contains(ch))) {
                        mh[i] += 1;
                    }
                }
            }
            let top = mh.iter().cloned().max().unwrap_or(0);
            if top != 0 && mh.iter().filter(|x| **x == top).count() == 1 {
                votes[mh.iter().position(|x| *x == top).unwrap()] += 1;
            }
            for i in 0..np {
                hits[i] += mh[i];
            }
        }
        Ok((hits.iter().map(|h| if total != 0 { *h as f64 / total as f64 } else { 0.0 }).collect(), votes))
    }

    fn choose(available: &[String], scores: &[f64]) -> Vec<String> {
        let best = scores.iter().cloned().fold(0.0f64, f64::max);
        if best < SEL_FLOOR {
            return available.to_vec();
        }
        let v: Vec<String> = available.iter().zip(scores).filter(|(_, sc)| **sc >= SEL_MIN && **sc >= SEL_REL * best)
            .map(|(c, _)| c.clone()).collect();
        if v.is_empty() { available.to_vec() } else { v }
    }

    /// `detect_packs`
    pub fn detect_packs(&self, msgs: &[Msg], available: Option<Vec<String>>) -> Result<Vec<String>, String> {
        let av = available.filter(|a| !a.is_empty()).unwrap_or_else(|| self.data.order.clone());
        Ok(Self::choose(&av, &self.pack_scores(msgs, &av)?.0))
    }

    /// `_dominant(codes, votes)`: the pack of `codes` that wins >= DOM_SHARE of at least DOM_MIN voting messages
    pub fn dominant_of(order: &[String], codes: &[String], votes: &[u32]) -> Result<Option<String>, String> {
        let mut vs = Vec::new();
        for c in codes {
            let i = order.iter().position(|o| o == c).ok_or_else(|| format!("unknown language pack: {c:?}"))?;
            vs.push(votes.get(i).copied().unwrap_or(0));
        }
        let total: u32 = vs.iter().sum();
        let top = vs.iter().cloned().max().unwrap_or(0);
        if codes.len() < 2 || total < DOM_MIN || (top as f64) < DOM_SHARE * total as f64 {
            return Ok(None);
        }
        Ok(Some(codes[vs.iter().position(|v| *v == top).unwrap()].clone()))
    }

    /// `_SEL_FLOOR`
    pub fn sel_floor() -> f64 {
        SEL_FLOOR
    }

    /// `select_packs`
    pub fn select_packs(&mut self, msgs: &[Msg]) -> Result<(), String> {
        let order = self.data.order.clone();
        let mut codes: Option<Vec<String>> = if self.pinned {
            Some(self.active.p.code().split('+').map(|s| s.to_string()).collect())
        } else {
            self.packs.clone()
        };
        let (scores, votes) = if codes.as_ref().map_or(true, |c| c.len() > 1) { self.pack_scores(msgs, &order)? } else { (Vec::new(), Vec::new()) };
        if !self.pinned {
            let c = match codes {
                None => Self::choose(&order, &scores),
                Some(c) => c,
            };
            let key = (c.clone(), self.lang.clone());
            if self.active_key.as_ref() != Some(&key) {
                let sk = format!("{}@{}", c.join("+"), self.lang);
                let p = self.data.sets.get(&sk).cloned().ok_or_else(|| format!("unknown pack set {sk}"))?;
                self.activate(&sk, p)?;
                self.active_key = Some(key);
            }
            codes = Some(c);
        }
        let codes = codes.unwrap_or_default();
        self.dominant = if votes.is_empty() { None } else { Self::dominant_of(&order, &codes, &votes)? };
        Ok(())
    }

    /// `Anonymizer(chat, msgs, chat_no, code, extra, group)` -> id
    pub fn anon_new(&mut self, args: AnonArgs) -> Result<u64, String> {
        // hidden characters can change the selection: the plain form of a chat selects its own packs (issue #37)
        let mut readers = Vec::new();
        for f in anonymizer::plain_forms(args.msgs, args.chat, &args.extra) {
            let msgs: Vec<Msg> = args.msgs.iter().map(|m| anonymizer::read_msg(m, f)).collect();
            self.select_packs(&msgs)?;
            readers.push((f, self.active.clone(), self.dominant.clone()));
        }
        self.select_packs(args.msgs)?;
        let an = Anonymizer::new(self.active.clone(), self.dominant.clone(), args, readers)?;
        let id = self.next_id;
        self.next_id += 1;
        self.anons.insert(id, an);
        Ok(id)
    }

    /// the Anonymizer with this id, running on the engine's current pack state (as the Python globals do)
    pub fn anon(&mut self, id: u64) -> Result<&mut Anonymizer, String> {
        let act = self.active.clone();
        let an = self.anons.get_mut(&id).ok_or_else(|| format!("unknown anonymizer {id}"))?;
        an.a = act;
        Ok(an)
    }

    /// `is_title_line`
    pub fn is_title_line(&self, val: &str, file_names: &HashSet<String>) -> bool {
        let a = &self.active;
        let v = nfc(strip(val));
        if file_names.contains(&v) || file_names.contains(&basename_any(&v)) {
            return true;
        }
        if v.contains(':') || v.contains('=') {
            return false;
        }
        let (stem, ext) = splitext(&v);
        if !a.k.title_line.full_s(&v) || !FILE_EXT.contains(&lower(&ext).as_str()) {
            return false;
        }
        let words = split_ws(&stem);
        if words.len() == 1 {
            return !file_names.is_empty();
        }
        words.iter().all(|w| is_alpha(w) && is_lower(w)) || (!file_names.is_empty() && !a.kw_any.has_s(&v))
    }
}
