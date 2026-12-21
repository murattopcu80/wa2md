//! Messages, export lines and system lines: `split_line`, `message_parts`, `system_people`, `group_only_event`,
//! `title_event_line`, `title_senders`, `is_group`, `mark_system_lines`.

use super::patterns::{Active, EVT_MAX};
use crate::pystr::*;
use crate::uni;
use serde_json::Value;
use std::collections::HashSet;

pub type Part = (String, Option<String>);

#[derive(Clone, Debug, Default)]
pub struct Msg {
    pub sender: Option<String>,
    pub parts: Option<Vec<Part>>,
    pub lines: Option<Vec<String>>,
    pub system: bool,
}

impl Msg {
    /// `{s, p|l, sys}` (the recorder's message shape)
    pub fn from_json(v: &Value) -> Msg {
        let parts = v.get("p").and_then(|x| x.as_array()).map(|a| {
            a.iter().map(|p| (p.get(0).and_then(|k| k.as_str()).unwrap_or("").to_string(),
                              p.get(1).and_then(|k| k.as_str()).map(|s| s.to_string()))).collect()
        });
        let lines = v.get("l").and_then(|x| x.as_array())
            .map(|a| a.iter().map(|l| l.as_str().unwrap_or("").to_string()).collect());
        Msg { sender: v.get("s").and_then(|x| x.as_str()).map(|s| s.to_string()), parts, lines,
              system: v.get("sys").and_then(|x| x.as_bool()).unwrap_or(false) }
    }

    pub fn has_body(&self) -> bool {
        self.parts.is_some() || self.lines.is_some()
    }

    /// `m.get("sender")` when truthy
    pub fn who(&self) -> Option<&str> {
        self.sender.as_deref().filter(|s| !s.is_empty())
    }
}

/// `v` of a part when truthy
pub fn pv(p: &Part) -> Option<&str> {
    p.1.as_deref().filter(|s| !s.is_empty())
}

impl Active {
    /// `split_line`
    pub fn split_line(&self, line: &str) -> Vec<Part> {
        let s = strip(line);
        if s.is_empty() {
            return Vec::new();
        }
        let c = cv(s);
        if let Some(m) = self.attach_android.match_at(&c, 0) {
            let (a, b) = m.span(1).unwrap_or((0, 0));
            return vec![("file".into(), Some(st(&c[a..b])))];
        }
        let ms = self.attach_ios.find_iter(&c);
        if !ms.is_empty() {
            let mut out = Vec::new();
            let mut pos = 0;
            for mm in &ms {
                let pre = st(&c[pos..mm.start()]);
                let pre = strip(&pre);
                if !pre.is_empty() {
                    out.push(("text".to_string(), Some(pre.to_string())));
                }
                let (a, b) = mm.span(1).unwrap_or((0, 0));
                out.push(("file".to_string(), Some(st(&c[a..b]))));
                pos = mm.end();
            }
            let post = st(&c[pos..]);
            let post = strip(&post);
            if !post.is_empty() {
                out.push(("text".to_string(), Some(post.to_string())));
            }
            return out;
        }
        if self.omitted.match_at(&c, 0).is_some() {
            return vec![("omitted".into(), None)];
        }
        vec![("text".into(), Some(s.to_string()))]
    }

    /// `message_parts`
    pub fn message_parts(&self, m: &Msg) -> Vec<Part> {
        if let Some(p) = &m.parts {
            return p.clone();
        }
        let mut parts = Vec::new();
        for line in m.lines.as_deref().unwrap_or(&[]) {
            parts.extend(self.split_line(line));
        }
        parts
    }

    /// `_body`
    pub fn body(&self, m: &Msg) -> String {
        if !m.has_body() {
            return String::new();
        }
        self.message_parts(m).iter().filter(|p| p.0 == "text").filter_map(pv).collect::<Vec<_>>().join(" ")
    }

    fn person_clean(&self, x: &str) -> String {
        let j = join_ws(x);
        strip_of(lstrip_of(&j, "~ "), " .,;").to_string()
    }

    /// `system_people` -> [(person, same person as)]
    pub fn system_people(&self, body: &str) -> Vec<(String, Option<String>)> {
        let b0 = self.k.invisible.sub_lit(body, "");
        let body = cv(strip(&b0));
        let mut out = Vec::new();
        let mut add = |x: &str, same: Option<String>| {
            let x = self.name_sfx_strip.sub_lit(&self.person_clean(x), "");
            if x.is_empty() || self.sys_not.contains(&lower(&x)) || x.chars().count() > 40 || count_ws(&x) > 5
                || self.sys_bad.has_s(&x)
            {
                return;
            }
            if !x.chars().any(uni::is_alpha) && x.chars().filter(|c| uni::is_digit(*c)).count() < 7 {
                return;
            }
            out.push((x, same));
        };
        for p in &self.sys_patterns {
            let m = match p.match_at(&body, 0) {
                Some(m) => m,
                None => continue,
            };
            let grp = |n: &str| p.named(&m, n).map(|(a, b)| st(&body[a..b]));
            let s = grp("s").unwrap_or_default();
            add(&s, None);
            for x in self.sys_split.split_s(&grp("o").unwrap_or_default()) {
                add(&x, None);
            }
            if let Some(same) = grp("same").filter(|x| !x.is_empty()) {
                add(&same, Some(self.person_clean(&s)));
            }
            break;
        }
        out
    }

    /// `_system_shaped`
    pub fn system_shaped(&self, body: &str) -> bool {
        !self.system_people(body).is_empty() || self.subject.has_s(body) || self.sys_notice.has_s(body)
    }

    /// `_evt_quick`
    pub fn evt_quick(&self, body: &str) -> bool {
        let low = lower(body);
        self.evt_words.iter().any(|w| low.contains(w.as_str()))
    }

    /// `_name_shaped`
    pub fn name_shaped(&self, x: &str) -> bool {
        let x = self.name_sfx_strip.sub_lit(&self.person_clean(x), "");
        if self.self_refs.contains(&self.key(&x)) || self.k.phone_shape.full_s(&x) {
            return true;
        }
        let toks = split_ws(&x);
        (1..=5).contains(&toks.len()) && toks.iter().all(|t| first_upper(t) || !t.chars().any(uni::is_alpha))
    }

    /// `group_only_event`
    pub fn group_only_event(&self, body: &str, weak: bool) -> bool {
        let b0 = self.k.invisible.sub_lit(body, "");
        let bs = strip(&b0);
        let body = cv(bs);
        if body.len() > EVT_MAX || !self.evt_quick(bs) {
            return false;
        }
        for p in &self.grp_only {
            if let Some(m) = p.match_at(&body, 0) {
                match p.named(&m, "o") {
                    None => return true,
                    Some((a, b)) => {
                        if self.sys_split.split(&body[a..b]).iter().filter(|x| !blank(x)).all(|x| self.name_shaped(&st(x))) {
                            return true;
                        }
                    }
                }
            }
        }
        if weak {
            if let Some(m) = self.grp_weak.match_at(&body, 0) {
                if let Some((a, b)) = self.grp_weak.named(&m, "s") {
                    return self.name_shaped(&st(&body[a..b]));
                }
            }
        }
        false
    }

    /// `title_event_line` (cached like the lru_cache)
    pub fn title_event_line(&self, body: &str) -> bool {
        if let Some(v) = self.title_evt_cache.borrow().get(body) {
            return *v;
        }
        let v = self.title_event_line_raw(body);
        self.title_evt_cache.borrow_mut().insert(body.to_string(), v);
        v
    }

    fn title_event_line_raw(&self, body: &str) -> bool {
        if body.chars().count() > EVT_MAX || !self.evt_quick(body) {
            return false;
        }
        if self.group_only_event(body, true) {
            return true;
        }
        let sp = self.system_people(body);
        !sp.is_empty() && sp.iter().all(|(x, _)| self.name_shaped(x))
    }

    /// `_loose`
    pub fn loose(&self, s: &str) -> String {
        self.k.loose.sub_lit(&self.key(s), "")
    }

    /// `title_senders`
    pub fn title_senders(&self, msgs: &[Msg], chat: &str) -> HashSet<String> {
        let (ck, loose) = (self.key(chat), self.loose(chat));
        let senders: HashSet<&str> = msgs.iter().filter_map(|m| m.who()).collect();
        senders.into_iter().filter(|s| self.key(s) == ck || (!loose.is_empty() && self.loose(s) == loose))
            .map(|s| s.to_string()).collect()
    }

    /// `is_group`
    pub fn is_group(&self, msgs: &[Msg], chat: &str) -> bool {
        let titles = self.title_senders(msgs, chat);
        let others: HashSet<String> = msgs.iter().filter_map(|m| m.who()).filter(|s| !titles.contains(*s))
            .map(|s| self.key(s)).collect();
        if others.len() >= 2 {
            return true;
        }
        for m in msgs {
            match &m.sender {
                None => {
                    if self.group_evt.has_s(&self.body(m)) {
                        return true;
                    }
                }
                Some(s) => {
                    if titles.contains(s) && self.group_only_event(&self.body(m), false) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// `mark_system_lines` -> the sender of every message afterwards
    pub fn mark_system_lines(&self, chat: &str, msgs: &[Msg], group: Option<bool>) -> Vec<Option<String>> {
        let same: Vec<Option<String>> = msgs.iter().map(|m| m.sender.clone()).collect();
        let group = group.unwrap_or_else(|| self.is_group(msgs, chat));
        if !group {
            return same;
        }
        let titles = self.title_senders(msgs, chat);
        let mine: Vec<usize> = (0..msgs.len()).filter(|i| msgs[*i].sender.as_ref().map_or(false, |s| titles.contains(s))).collect();
        if mine.is_empty() {
            return same;
        }
        let bodies: Vec<(usize, String)> = mine.iter().map(|i| (*i, self.body(&msgs[*i]))).collect();
        let pure = bodies.iter().all(|(_, b)| self.system_shaped(b));
        let ids: HashSet<usize> = bodies.iter().filter(|(_, b)| {
            (pure && self.system_shaped(b)) || (self.evt_quick(b) && (self.title_event_line(b) || self.sys_notice.has_s(b)))
        }).map(|(i, _)| *i).collect();
        same.into_iter().enumerate().map(|(i, s)| if ids.contains(&i) { None } else { s }).collect()
    }
}
