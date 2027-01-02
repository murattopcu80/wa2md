//! WhatsApp Web rows -> messages: the port of `wa_web.py` (`parse_pre_plain`, `fold`, `parse_divider`, `meta_time`,
//! `resolve_when`, `build_messages`, `short_id`, `doc_name`, `_media_parts`, `filter_messages`) for the tab path
//! (issue #26). Dates are plain validated records (no time zone, no clock): `today` always comes from the caller.
//! Parity with Python: tests/web_parity.rs replays tests/data/web.jsonl.gz (a frozen record of the former Python functions of wa_web.py, see NOTES-port.md).

use crate::engine::rx::Rx;
use crate::engine::system::Part;
use crate::engine::Engine;
use crate::pystr::*;
use crate::uni;
use crate::web_tables::{MN, ND_ZERO};
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use unicode_normalization::UnicodeNormalization;

/// A message may stand a few minutes before the one above it (it arrived late). A step back of this many minutes or more is
/// not that: among stamped rows they are out of order (tab.rs), below the last dated row a new day began (`resolve_days`).
pub const MAX_STEP_BACK: i64 = 60;

const DATE: &str = r"(\d{1,2})[./](\d{1,2})[./](\d{2,4})";

// ---------------------------------------------------------------- dates (datetime.date / datetime.datetime)
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub y: i64,
    pub m: i64,
    pub d: i64,
}

fn leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        2 => 28 + leap(y) as i64,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl Date {
    /// `datetime.date(y, m, d)`; None where Python raises ValueError
    pub fn new(y: i64, m: i64, d: i64) -> Option<Date> {
        if !(1..=9999).contains(&y) || !(1..=12).contains(&m) || d < 1 || d > days_in_month(y, m) {
            return None;
        }
        Some(Date { y, m, d })
    }

    /// `date.fromisoformat("YYYY-MM-DD")` (only this form)
    pub fn parse(s: &str) -> Option<Date> {
        let b = s.as_bytes();
        if b.len() != 10 || b[4] != b'-' || b[7] != b'-' || !b.iter().enumerate().all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit()) {
            return None;
        }
        Date::new(s[0..4].parse().ok()?, s[5..7].parse().ok()?, s[8..10].parse().ok()?)
    }

    /// `date.toordinal()`
    pub fn ordinal(&self) -> i64 {
        let y = self.y - 1;
        let mut n = y * 365 + y / 4 - y / 100 + y / 400;
        for m in 1..self.m {
            n += days_in_month(self.y, m);
        }
        n + self.d
    }

    /// `date.fromordinal(n)`; None outside 0001-01-01 .. 9999-12-31 (Python: OverflowError)
    pub fn from_ordinal(n: i64) -> Option<Date> {
        if !(1..=3_652_059).contains(&n) {
            return None;
        }
        let mut n = n - 1;
        let n400 = n / 146_097;
        n %= 146_097;
        let n100 = (n / 36_524).min(3);
        n -= n100 * 36_524;
        let n4 = n / 1461;
        n %= 1461;
        let n1 = (n / 365).min(3);
        n -= n1 * 365;
        let y = n400 * 400 + n100 * 100 + n4 * 4 + n1 + 1;
        let mut m = 1;
        while n >= days_in_month(y, m) {
            n -= days_in_month(y, m);
            m += 1;
        }
        Some(Date { y, m, d: n + 1 })
    }

    /// `date.weekday()` (Monday = 0)
    pub fn weekday(&self) -> i64 {
        (self.ordinal() + 6) % 7
    }

    /// `date - timedelta(days=n)`
    pub fn minus(&self, days: i64) -> Option<Date> {
        Date::from_ordinal(self.ordinal() - days)
    }

    /// `f"{d:%Y-%m-%d}"` as the reference platform (glibc) writes it: the year is not zero-padded
    pub fn iso(&self) -> String {
        format!("{}-{:02}-{:02}", self.y, self.m, self.d)
    }
}

/// A message time: `datetime(y, m, d, H, M)` (build_messages drops the seconds)
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Dt {
    pub date: Date,
    pub h: i64,
    pub mi: i64,
}

impl Dt {
    /// `dt.strftime("%Y-%m-%dT%H:%M")`
    pub fn iso(&self) -> String {
        format!("{}T{}", self.date.iso(), self.hm())
    }

    /// `f"{dt:%H:%M}"`
    pub fn hm(&self) -> String {
        format!("{:02}:{:02}", self.h, self.mi)
    }

    /// `f"{dt:%Y%m%d-%H%M}"`
    fn stem(&self) -> String {
        format!("{}{:02}{:02}-{:02}{:02}", self.date.y, self.date.m, self.date.d, self.h, self.mi)
    }
}

/// (a, b, y, H, M, S, ampm)
pub type Raw7 = (i64, i64, i64, i64, i64, i64, Option<String>);

// ---------------------------------------------------------------- pack words of the web path
pub struct Web {
    pre_a: Rx,
    pre_b: Rx,
    time_only: Rx,
    date_full: Rx,
    pm: Rx,
    skip: Rx,
    weekdays: Vec<String>,
    today: HashSet<String>,
    yesterday: HashSet<String>,
    fold_i: HashSet<char>,
    quoted: Rx,
    non_alnum: Rx,
    invisible: Rx,
}

/// The label strings `build_messages` inserts (`wa2md.output_labels()`)
pub struct WebLabels {
    pub own_name: String,
    pub deleted: String,
    pub forwarded: String,
    pub download_failed: String,
    pub web_kinds: Map<String, Value>,
}

impl WebLabels {
    pub fn from_json(l: &Value) -> WebLabels {
        let s = |k: &str| l.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        WebLabels { own_name: s("own_name"), deleted: s("deleted"), forwarded: s("forwarded"), download_failed: s("download_failed"),
                    web_kinds: l.get("web_kinds").and_then(|x| x.as_object()).cloned().unwrap_or_default() }
    }
}

thread_local! {
    static WEBS: RefCell<HashMap<String, Rc<Web>>> = RefCell::new(HashMap::new());
}

/// The web-path patterns of the engine's active pack set (`wa2md.active_pack()`), built once per pack set.
pub fn web_of(e: &Engine) -> Result<Rc<Web>, String> {
    let key = e.active.set_key.clone();
    if let Some(w) = WEBS.with(|c| c.borrow().get(&key).cloned()) {
        return Ok(w);
    }
    let p = &e.active.p;
    let time = format!(r"(\d{{1,2}})[:.](\d{{2}})(?:[:.](\d{{2}}))?(?:\s*({}))?", p.s("ampm"));
    let mut fold_i = HashSet::new();
    for pk in e.data.packs.values() {
        fold_i.extend(pk.s("fold_i").chars().filter(|c| uni::is_lower(*c)));
    }
    let w = Rc::new(Web {
        pre_a: Rx::new(&format!(r"^\[{time},?\s*{DATE}\]\s*(.*?):\s*$"))?,
        pre_b: Rx::new(&format!(r"^\[{DATE},?\s*{time}\]\s*(.*?):\s*$"))?,
        time_only: Rx::new(&time)?,
        date_full: Rx::new(&format!("^{DATE}$"))?,
        pm: Rx::new(p.s("pm"))?,
        skip: Rx::new_i(p.s("web_system_skip"))?,
        weekdays: p.list("web_weekdays"),
        today: p.set("web_today"),
        yesterday: p.set("web_yesterday"),
        fold_i,
        quoted: Rx::new("^[\"\u{201c}](.+?)[\"\u{201d}](?:\\s|$)")?,
        non_alnum: Rx::new("[^A-Za-z0-9]")?,
        invisible: Rx::new("[\u{200e}\u{200f}\u{202a}-\u{202e}\u{feff}]")?,
    });
    WEBS.with(|c| c.borrow_mut().insert(key, w.clone()));
    Ok(w)
}

/// `wa2md.output_labels()`: the pinned pack's labels, else the label set of the message language
pub fn output_labels(e: &Engine) -> Result<Value, String> {
    let p = if e.pinned { e.active.p.clone() } else { e.data.pack(&e.lang)? };
    Ok(p.v.get("labels").cloned().unwrap_or(Value::Null))
}

// ---------------------------------------------------------------- Python value helpers
/// truth value of a JSON value as Python sees the decoded object
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map_or(false, |x| x != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

/// `r.get(k)` as a truthy string
fn tstr<'a>(r: &'a Value, k: &str) -> Option<&'a str> {
    r.get(k).and_then(|x| x.as_str()).filter(|s| !s.is_empty())
}

/// `int(s)` of a `\d+` match (any Unicode decimal digit)
fn py_int(c: &[char]) -> i64 {
    let mut n: i64 = 0;
    for ch in c {
        let u = *ch as u32;
        let d = match ND_ZERO.binary_search(&u) {
            Ok(_) => 0,
            Err(0) => 0,
            Err(i) => (u - ND_ZERO[i - 1]).min(9),
        };
        n = n.saturating_mul(10).saturating_add(d as i64);
    }
    n
}

fn is_mn(c: char) -> bool {
    let u = c as u32;
    MN.binary_search_by(|(a, b)| if u < *a { std::cmp::Ordering::Greater } else if u > *b { std::cmp::Ordering::Less } else { std::cmp::Ordering::Equal })
        .is_ok()
}

/// `template.format(**kw)` for templates with plain `{name}` fields (and `{{` / `}}`)
fn py_format(t: &str, kw: &[(&str, &str)]) -> String {
    let c: Vec<char> = t.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        if c[i] == '{' && c.get(i + 1) == Some(&'{') {
            out.push('{');
            i += 2;
        } else if c[i] == '}' && c.get(i + 1) == Some(&'}') {
            out.push('}');
            i += 2;
        } else if c[i] == '{' {
            let j = (i + 1..c.len()).find(|j| c[*j] == '}').unwrap_or(c.len());
            let name: String = c[i + 1..j.min(c.len())].iter().collect();
            out.push_str(kw.iter().find(|(k, _)| *k == name).map(|(_, v)| *v).unwrap_or(""));
            i = j + 1;
        } else {
            out.push(c[i]);
            i += 1;
        }
    }
    out
}

// ---------------------------------------------------------------- messages
#[derive(Clone, Debug, PartialEq)]
pub struct WMsg {
    pub dt: Dt,
    pub sender: Option<String>,
    pub parts: Vec<Part>,
    pub id: String,
}

impl WMsg {
    /// `m["sender"]` when truthy
    pub fn who(&self) -> Option<&str> {
        self.sender.as_deref().filter(|s| !s.is_empty())
    }

    /// the recorder's shape: `{dt: [y, m, d, H, M], s, p, id}`
    pub fn to_json(&self) -> Value {
        json!({"dt": [self.dt.date.y, self.dt.date.m, self.dt.date.d, self.dt.h, self.dt.mi], "s": self.sender,
               "p": self.parts.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(), "id": self.id})
    }

    pub fn from_json(v: &Value) -> Result<WMsg, String> {
        let n = |i: usize| v["dt"].get(i).and_then(|x| x.as_i64()).ok_or("message: dt");
        let date = Date::new(n(0)?, n(1)?, n(2)?).ok_or("message: date")?;
        let parts = v["p"].as_array().map(|a| {
            a.iter().map(|p| (p.get(0).and_then(|k| k.as_str()).unwrap_or("").to_string(),
                              p.get(1).and_then(|k| k.as_str()).map(|s| s.to_string()))).collect()
        }).unwrap_or_default();
        Ok(WMsg { dt: Dt { date, h: n(3)?, mi: n(4)? }, sender: v["s"].as_str().map(|s| s.to_string()), parts,
                  id: v["id"].as_str().unwrap_or("").to_string() })
    }
}

impl Web {
    /// `wa2md.INVISIBLE.sub("", s)`
    pub fn visible(&self, s: &str) -> String {
        self.invisible.sub_lit(s, "")
    }

    /// `parse_pre_plain`: '[14:05, 14.11.2026] Name: ' -> (raw7, name)
    pub fn parse_pre_plain(&self, s: &str) -> Option<(Raw7, String)> {
        let v = self.visible(s);
        let c = cv(strip(&v));
        let grp = |m: &crate::engine::rx::M, i: usize| m.span(i).map(|(a, b)| c[a..b].to_vec());
        let int = |m: &crate::engine::rx::M, i: usize| grp(m, i).map_or(0, |x| py_int(&x));
        // group numbers: A = H M S ap a b y name; B = a b y H M S ap name
        let (m, o) = match self.pre_a.match_at(&c, 0) {
            Some(m) => (m, [5, 6, 7, 1, 2, 3, 4]),
            None => (self.pre_b.match_at(&c, 0)?, [1, 2, 3, 4, 5, 6, 7]),
        };
        let name = grp(&m, 8).map(|x| st(&x)).unwrap_or_default();
        let raw = (int(&m, o[0]), int(&m, o[1]), int(&m, o[2]), int(&m, o[3]), int(&m, o[4]), int(&m, o[5]), grp(&m, o[6]).map(|x| st(&x)));
        Some((raw, strip(&name).to_string()))
    }

    /// `fold`: accent-free lower case; the i-letters of every shipped pack fold to 'i'
    pub fn fold(&self, s: &str) -> String {
        let d: String = s.nfkd().filter(|c| !is_mn(*c)).collect();
        lower(&d).chars().map(|c| if self.fold_i.contains(&c) { 'i' } else { c }).collect()
    }

    /// `parse_divider`: day divider -> Raw(a, b, y) | Day(date) | None
    pub fn parse_divider(&self, text: &str, today: Date) -> Result<Option<Div>, String> {
        let t = self.fold(strip(text));
        let c = cv(&t);
        if let Some(m) = self.date_full.match_at(&c, 0) {
            let int = |i: usize| m.span(i).map_or(0, |(a, b)| py_int(&c[a..b]));
            return Ok(Some(Div::Raw(int(1), int(2), int(3))));
        }
        let back = if self.today.contains(&t) {
            0
        } else if self.yesterday.contains(&t) {
            1
        } else if let Some(i) = self.weekdays.iter().position(|w| *w == t) {
            let b = (today.weekday() - (i as i64 % 7)).rem_euclid(7);
            if b == 0 { 7 } else { b }
        } else {
            return Ok(None);
        };
        today.minus(back).map(|d| Some(Div::Day(d))).ok_or_else(|| "date out of range".to_string())
    }

    /// `meta_time`: message footer ('17:17' + tick icon text) -> (H, M, S, ampm)
    pub fn meta_time(&self, meta: &str) -> Option<(i64, i64, i64, Option<String>)> {
        let c = cv(&self.visible(meta));
        let m = self.time_only.search(&c)?;
        let grp = |i: usize| m.span(i).map(|(a, b)| c[a..b].to_vec());
        let int = |i: usize| grp(i).map_or(0, |x| py_int(&x));
        Some((int(1), int(2), int(3), grp(4).map(|x| st(&x))))
    }

    /// `wa2md.to_datetime`: one raw record -> (date, (hour, minute)); None when invalid
    pub fn to_datetime(&self, raw: &Raw7, mdy: bool) -> Option<(Date, (i64, i64))> {
        let (_, _, _, mut h, mi, s, ap) = raw.clone();
        if let Some(ap) = ap.filter(|x| !x.is_empty()) {
            let pm = self.pm.match_at(&cv(&lower(&ap)), 0).is_some();
            h = h % 12 + if pm { 12 } else { 0 };
        }
        let date = raw_date(raw, mdy)?;
        if !(0..=23).contains(&h) || !(0..=59).contains(&mi) || !(0..=59).contains(&s) {
            return None;
        }
        Some((date, (h, mi)))
    }

    /// `resolve_when`: (date, (hour, minute)) of every row
    pub fn resolve_when(&self, rows: &[Value], today: Date) -> Result<Vec<(Option<Date>, Option<(i64, i64)>)>, String> {
        Ok(self.resolve_days(rows, today)?.0)
    }

    /// `resolve_when`, and for every message whose day the page did not prove the oldest and the newest day it can stand on
    /// (issue #55; None: proved, or a row above all dated ones, which can only be older): without a stamp and a day heading,
    /// between rows of different days or below the last dated one; or below the last stamped one under a heading of an
    /// earlier day than today where the clock went back (the heading may be the one of the day before).
    /// A heading that a stamped row under it has passed is only the oldest day of the rows without a stamp under it: they are
    /// dated by their neighbours and the clock.
    #[allow(clippy::type_complexity)]
    pub fn resolve_days(&self, rows: &[Value], today: Date) -> Result<(Vec<(Option<Date>, Option<(i64, i64)>)>, Vec<Option<(Date, Date)>>), String> {
        let pres: Vec<Option<(Raw7, String)>> = rows.iter().map(|r| tstr(r, "stamp").and_then(|s| self.parse_pre_plain(s))).collect();
        let mut cache: HashMap<String, Option<Div>> = HashMap::new();
        let mut divs = Vec::with_capacity(rows.len());
        for r in rows {
            divs.push(match r.get("divider").and_then(|x| x.as_str()) {
                Some(t) => {
                    if !cache.contains_key(t) {
                        cache.insert(t.to_string(), self.parse_divider(t, today)?);
                    }
                    cache[t]
                }
                None => None,
            });
        }
        let stamped: Vec<Raw7> = pres.iter().flatten().map(|p| p.0.clone()).collect();
        let mut raws = stamped.clone();
        for d in divs.iter().flatten() {
            if let Div::Raw(a, b, y) = d {
                raws.push((*a, *b, *y, 0, 0, 0, None));
            }
        }
        // stamps under a heading the page names by its day (today, yesterday, a weekday)
        let headed: Vec<(Raw7, Date)> = pres.iter().zip(&divs)
            .filter_map(|(p, dv)| match (p, dv) { (Some(p), Some(Div::Day(h))) => Some((p.0.clone(), *h)), _ => None })
            .collect();
        let mdy = detect_mdy(&raws, &stamped, &headed, today);
        let heading_day = |dv: &Option<Div>| match dv {
            Some(Div::Day(x)) => Some(*x),
            Some(Div::Raw(a, b, y)) => self.to_datetime(&(*a, *b, *y, 0, 0, 0, None), mdy).map(|f| f.0),
            None => None,
        };
        let stamps: Vec<_> = pres.iter().map(|p| p.as_ref().and_then(|p| self.to_datetime(&p.0, mdy))).collect();
        // The page does not always show the heading of a new day: then the one further up stands over its rows too. A row
        // with a stamp of a later day under a heading shows that (a message that came late is older, never later).
        let passed: Vec<Date> = divs.iter().zip(&stamps)
            .filter_map(|(dv, s)| heading_day(dv).filter(|h| s.map_or(false, |s| s.0 > *h)))
            .collect();
        let mut stale = Vec::with_capacity(rows.len());     // the day of such a heading, for a row without a stamp
        let mut out: Vec<(Option<Date>, Option<(i64, i64)>)> = Vec::with_capacity(rows.len());
        for (((r, p), dv), stamp) in rows.iter().zip(&pres).zip(&divs).zip(&stamps) {
            let (mut d, mut hm) = (None, None);
            let mut old = None;
            if p.is_some() {
                if let Some((fd, fhm)) = *stamp {
                    d = Some(fd);
                    hm = Some(fhm);
                }
            } else {
                d = heading_day(dv);
                if d.map_or(false, |h| passed.contains(&h)) {
                    old = d.take();     // dated below, with its neighbours
                }
                if let Some((h, mi, s, ap)) = r.get("meta").and_then(|x| x.as_str()).and_then(|m| self.meta_time(m)) {
                    hm = self.to_datetime(&(1, 1, 2000, h, mi, s, ap), false).map(|f| f.1);
                }
            }
            stale.push(old);
            out.push((d, hm));
        }
        // rows without a date: from the neighbours (the previous known one first, then the next)
        let n = out.len();
        let mut prev = vec![None; n];
        let mut last = None;
        for i in 0..n {
            prev[i] = last;
            if let Some(d) = out[i].0 {
                last = Some((d, out[i].1));
            }
        }
        let mut nxt = vec![None; n];
        last = None;
        for i in (0..n).rev() {
            nxt[i] = last;
            if let Some(d) = out[i].0 {
                last = Some((d, out[i].1));
            }
        }
        let mut unsure = vec![None; n];
        let last_stamped = pres.iter().rposition(|p| p.is_some());
        // Below the last dated row nothing says that the day changed but the clock: it is compared with the newest time of
        // the day above, which may itself come from here. A small step back is a message that came late.
        let mut above: Option<(Date, Option<(i64, i64)>)> = None;
        let step = |above: Option<(Date, Option<(i64, i64)>)>, d: Date, hm: Option<(i64, i64)>| {
            Some((d, hm.max(above.filter(|a| a.0 == d).and_then(|a| a.1))))
        };
        let mut proved = None;      // `above` of the dated rows only
        let mut doubted = None;     // the day of a heading that the clock contradicted: it dates the rows below too
        let is_message = |j: usize| rows[j].get("system").map_or(true, |x| x.is_null()) && !truthy(rows[j].get("unread").unwrap_or(&Value::Null));
        let minute = |d: Date, (h, m): (i64, i64)| d.ordinal() * 1440 + h * 60 + m;
        for i in 0..n {
            let (p, q) = (prev[i], nxt[i]);
            let message = is_message(i);
            let back = match (above, out[i].1) {
                (Some((_, Some((ah, am)))), Some((h, m))) => (ah * 60 + am) - (h * 60 + m),
                _ => 0,
            };
            if let Some(d) = out[i].0 {
                if message && last_stamped.map_or(true, |l| i > l) && d < today {
                    if doubted == Some(d) || (back > 0 && above.map_or(false, |a| a.0 == d)) {
                        doubted = Some(d);
                        unsure[i] = Some((d, today));
                    }
                }
                above = step(above, d, out[i].1);
                proved = step(proved, d, out[i].1);
                continue;
            }
            // Under a heading the chat has passed: not before the heading's day or a day above, not after the day of the
            // next dated row (today without one); between the two the clock decides.
            if let Some(h) = stale[i] {
                let lo = above.map_or(h, |a| a.0.max(h));
                let hi = q.map_or(today, |x| x.0).max(lo);
                let went_back = if q.is_some() { back > 0 } else { back >= MAX_STEP_BACK };
                let mut d = if went_back && above.map_or(false, |a| a.0 == lo) { hi } else { lo };
                // A message of before midnight that came late stands below newer ones: it is clearly later than the row
                // below it, and reads closer to the dated rows above as one of the day before. Rows without a day of their
                // own do not confirm each other: each may be such a late one.
                let (mut moved, mut open, mut stepped) = (false, false, false);
                if let Some(t) = out[i].1 {
                    let before = above.and_then(|(ad, a)| a.map(|a| minute(ad, a)));
                    // so one below only counts when it is clearly earlier and no later day is possible for it
                    let next = (i + 1..n).filter(|j| is_message(*j)).find_map(|j| match out[j] {
                        (Some(nd), Some(b)) => Some(minute(nd, b)),
                        (None, Some(b)) => Some(minute(d, b)).filter(|b| d == hi && minute(d, t) - b >= MAX_STEP_BACK),
                        _ => None,
                    });
                    let shown = proved.or(above).and_then(|(ad, a)| a.map(|a| minute(ad, a)));
                    let prior = d.minus(1).filter(|x| *x >= h).zip(shown);
                    match (next, prior) {
                        (Some(next), Some((x, a))) if minute(d, t) - next >= MAX_STEP_BACK && a - minute(x, t) < minute(d, t) - next => {
                            d = x;
                            moved = true;
                        }
                        // nothing below says it: it may be such a late one
                        (None, Some((x, a))) => open = a - minute(x, t) < minute(d, t) - a,
                        _ => {}
                    }
                    stepped = before.map_or(false, |a| a - minute(d, t) >= MAX_STEP_BACK);
                }
                let upper = if stepped { hi.max(today) } else { hi };
                if message && h < upper && (moved || open || stepped || p.map_or(true, |x| x.0 < upper)) {
                    unsure[i] = Some((h, upper));
                }
                out[i].0 = Some(d);
                if !moved {
                    above = step(above, d, out[i].1);
                }
                continue;
            }
            if let (Some((ad, _)), None) = (above, q) {
                let d = if back >= MAX_STEP_BACK && ad < today { today } else { ad };
                if let (true, Some((pd, _))) = (message && p.map_or(false, |x| x.0 < today), p) {
                    unsure[i] = Some((pd, today));      // the last proved day: the row above may be a guess of its own
                }
                out[i].0 = Some(d);
                above = step(above, d, out[i].1);
                continue;
            }
            if let (true, Some((pd, _)), Some((qd, _))) = (message, p, q) {
                if pd != qd {
                    unsure[i] = Some((pd.min(qd), pd.max(qd)));
                }
            }
            out[i].0 = match (p, q, out[i].1) {
                // the clock went backwards: the day changed
                (Some((pd, Some(phm))), Some((qd, _)), Some(hm)) if pd != qd && hm < phm => Some(qd),
                _ => p.or(q).map(|x| x.0),
            };
            if let Some(d) = out[i].0 {
                above = step(above, d, out[i].1);
            }
        }
        Ok((out, unsure))
    }

    /// `short_id`
    pub fn short_id(&self, msg_id: &str) -> String {
        let tail = msg_id.rsplit('_').next().unwrap_or("");
        let tail = if tail.chars().count() >= 6 { tail } else { msg_id };
        let c = cv(&self.non_alnum.sub_lit(tail, ""));
        let s = st(&c[c.len().saturating_sub(8)..]);
        if s.is_empty() { "x".to_string() } else { s }
    }

    /// `doc_name`: document title attribute ('"name.ext" <download hint>') -> the file name only
    pub fn doc_name(&self, label: &str) -> String {
        let v = self.visible(label);
        let label = strip(&v);
        let c = cv(label);
        match self.quoted.match_at(&c, 0).and_then(|m| m.span(1)) {
            Some((a, b)) => strip(&st(&c[a..b])).to_string(),
            None => label.to_string(),
        }
    }

    /// `_media_parts`; `media`: key -> extension of the media files at hand (a file is used once: Python moves it)
    #[allow(clippy::too_many_arguments)]
    fn media_parts(&self, l: &WebLabels, md: &Value, idx: usize, total: usize, when: &Dt, id: &str,
                   media: &mut Map<String, Value>, moves: &mut Vec<(String, String)>) -> Vec<Part> {
        let kind_of = |k: &str| l.web_kinds.get(k).and_then(|x| x.as_str()).map(|s| s.to_string());
        let kind = md.get("kind").and_then(|x| x.as_str()).filter(|k| l.web_kinds.contains_key(*k)).unwrap_or("document");
        let mut stem = format!("{}-{}", when.stem(), self.short_id(id));
        if total > 1 {
            stem.push_str(&format!("-{}", idx + 1));
        }
        if let Some((key, ext)) = tstr(md, "key").and_then(|k| media.remove(k).map(|e| (k, e))) {
            let name = format!("{stem}{}", ext.as_str().unwrap_or(""));
            moves.push((key.to_string(), name.clone()));
            return vec![("file".into(), Some(name))];
        }
        if kind == "image" {
            return vec![("file".into(), Some(format!("{stem}.jpg")))];
        }
        let shown = kind_of(kind).unwrap_or_default();
        let mut label = self.doc_name(md.get("label").and_then(|x| x.as_str()).unwrap_or(""));
        if label.is_empty() {
            label = shown.clone();
        }
        vec![("note".into(), Some(py_format(&l.download_failed, &[("kind", &shown), ("label", &label)])))]
    }

    /// `build_messages`: bundle rows -> messages (parts model)
    #[allow(clippy::too_many_arguments)]
    pub fn build_messages(&self, l: &WebLabels, rows: &[Value], title: &str, today: Date, media: &Map<String, Value>,
                          no_media: bool, own_name: Option<&str>) -> Result<Vec<WMsg>, String> {
        self.build_messages_moves(l, rows, title, today, media, no_media, own_name).map(|x| x.0)
    }

    /// `build_messages`, and which media file got which name: [(media key, file name)] in message order (the host
    /// renames the files; the core has no file system)
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    pub fn build_messages_moves(&self, l: &WebLabels, rows: &[Value], title: &str, today: Date, media: &Map<String, Value>,
                                no_media: bool, own_name: Option<&str>) -> Result<(Vec<WMsg>, Vec<(String, String)>), String> {
        let mut media = media.clone();
        let mut moves = Vec::new();
        let mut own_name = own_name.unwrap_or(&l.own_name).to_string();
        let whens = self.resolve_when(rows, today)?;
        for r in rows {   // your own name: from the stamp of an outgoing row
            if truthy(r.get("out").unwrap_or(&Value::Null)) {
                if let Some((_, name)) = tstr(r, "stamp").and_then(|s| self.parse_pre_plain(s)) {
                    if !name.is_empty() {
                        own_name = name;
                    }
                    break;
                }
            }
        }
        let mut msgs = Vec::new();
        let mut prev_dt: Option<Dt> = None;
        for (r, (d, hm)) in rows.iter().zip(whens) {
            let system = r.get("system").filter(|x| !x.is_null());
            if let Some(s) = system {
                if self.skip.has_s(s.as_str().unwrap_or("")) {
                    continue;
                }
            }
            let d = match d {
                Some(d) => d,
                None => continue,
            };
            let hm = hm.unwrap_or(match prev_dt {
                Some(p) if p.date == d => (p.h, p.mi),
                _ => (0, 0),
            });
            let when = Dt { date: d, h: hm.0, mi: hm.1 };
            prev_dt = Some(when);
            let id = r.get("id").and_then(|x| x.as_str()).ok_or("row without id")?.to_string();
            let mut m = WMsg { dt: when, sender: None, parts: Vec::new(), id };
            if let Some(s) = system {
                if let Some(s) = s.as_str().filter(|s| !s.is_empty()) {
                    m.parts.push(("text".into(), Some(s.to_string())));
                    msgs.push(m);
                }
                continue;
            }
            let out = truthy(r.get("out").unwrap_or(&Value::Null));
            let pre = tstr(r, "stamp").and_then(|s| self.parse_pre_plain(s)).map(|p| p.1).filter(|n| !n.is_empty());
            m.sender = Some(pre.unwrap_or_else(|| if out { own_name.clone() } else { tstr(r, "author").unwrap_or(title).to_string() }));
            let tv = self.visible(r.get("text").and_then(|x| x.as_str()).unwrap_or(""));
            let text = strip(&tv);
            if truthy(r.get("deleted").unwrap_or(&Value::Null)) && text.is_empty() {
                m.parts.push(("note".into(), Some(l.deleted.clone())));
            }
            if truthy(r.get("forwarded").unwrap_or(&Value::Null)) {
                m.parts.push(("note".into(), Some(l.forwarded.clone())));
            }
            if let Some(q) = tstr(r, "quote") {
                m.parts.push(("quote".into(), Some(strip(&self.visible(q)).to_string())));
            }
            let empty = Vec::new();
            let items = r.get("media").and_then(|x| x.as_array()).unwrap_or(&empty);
            if !items.is_empty() && no_media {
                m.parts.push(("omitted".into(), None));
            } else {
                for (i, md) in items.iter().enumerate() {
                    let p = self.media_parts(l, md, i, items.len(), &when, &m.id, &mut media, &mut moves);
                    m.parts.extend(p);
                }
            }
            for line in text.split('\n') {
                let line = strip(line);
                if !line.is_empty() {
                    m.parts.push(("text".into(), Some(line.to_string())));
                }
            }
            if !m.parts.is_empty() {
                msgs.push(m);
            }
        }
        Ok((msgs, moves))
    }
}

/// A parsed day divider
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Div {
    Raw(i64, i64, i64),
    Day(Date),
}

/// The date of a raw record in this order (the one rule of `to_datetime` and `detect_mdy`); None when invalid
pub fn raw_date(r: &Raw7, mdy: bool) -> Option<Date> {
    let (day, mon) = if mdy { (r.1, r.0) } else { (r.0, r.1) };
    Date::new(if r.2 < 100 { r.2 + 2000 } else { r.2 }, mon, day)
}

/// `wa2md.detect_mdy` of the tab path: true when the dates are month/day. `raws`: every date of the page (stamps and
/// dividers), `stamped`: the stamps in page order, `headed`: stamps under a heading named by its day.
/// A number above 12 decides. Otherwise the read knows its own day (`today`, issue #55): an order that puts a date after
/// it is impossible, so the other one wins. When both are possible the page decides: the order in which more stamps fall
/// on the day of their heading, then the one in which the stamps go back in time less often, then AM/PM means
/// month/day; still equal: day first.
pub fn detect_mdy(raws: &[Raw7], stamped: &[Raw7], headed: &[(Raw7, Date)], today: Date) -> bool {
    if raws.iter().any(|r| r.0 > 12) {
        return false;
    }
    if raws.iter().any(|r| r.1 > 12) {
        return true;
    }
    let day = raw_date;
    let possible = |mdy: bool| raws.iter().all(|r| day(r, mdy).map_or(false, |d| d <= today));
    match (possible(false), possible(true)) {
        (true, false) => return false,
        (false, true) => return true,
        (true, true) => {
            let on_heading = |mdy: bool| headed.iter().filter(|(r, h)| day(r, mdy) == Some(*h)).count();
            let (a, b) = (on_heading(false), on_heading(true));
            if a != b {
                return b > a;
            }
            let back = |mdy: bool| {
                let ds: Vec<Date> = stamped.iter().filter_map(|r| day(r, mdy)).collect();
                ds.windows(2).filter(|w| w[1] < w[0]).count()
            };
            let (a, b) = (back(false), back(true));
            if a != b {
                return b < a;
            }
        }
        (false, false) => {}
    }
    raws.iter().any(|r| r.6.as_deref().map_or(false, |s| !s.is_empty()))
}

/// `filter_messages`: --from / --to / --max-messages (the newest N real messages)
pub fn filter_messages(msgs: Vec<WMsg>, from: Option<Date>, to: Option<Date>, max: Option<usize>) -> Vec<WMsg> {
    let mut msgs = msgs;
    if let Some(f) = from {
        msgs.retain(|m| m.dt.date >= f);
    }
    if let Some(t) = to {
        msgs.retain(|m| m.dt.date <= t);
    }
    if let Some(n) = max.filter(|n| *n > 0) {
        let real: Vec<usize> = (0..msgs.len()).filter(|i| msgs[*i].who().is_some()).collect();
        if real.len() > n {
            msgs.drain(..real[real.len() - n]);
        }
    }
    msgs
}

// ---------------------------------------------------------------- op `web` (unit oracles of the functions above)
fn date_arg(v: &Value) -> Result<Option<Date>, String> {
    match v {
        Value::Null => Ok(None),
        v => Date::parse(v.as_str().unwrap_or("")).map(Some).ok_or_else(|| format!("bad date {v}")),
    }
}

fn raw_json(r: &Raw7) -> Value {
    json!([r.0, r.1, r.2, r.3, r.4, r.5, r.6])
}

/// `web {f, a, labels?}` -> `{r}` (`build_messages` also `moves`: [[media key, file name]]); `labels` replaces
/// `output_labels()` (the recorder's value). The host's rows -> messages path (`wa_web import`) runs through here.
pub fn op(e: &mut Engine, q: &Value) -> Result<Value, String> {
    let w = web_of(e)?;
    let args = q["a"].as_array().cloned().unwrap_or_default();
    let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Null);
    let s0 = arg(0).as_str().unwrap_or("").to_string();
    let today = |i: usize| date_arg(&arg(i))?.ok_or_else(|| "today missing".to_string());
    let rows = |i: usize| arg(i).as_array().cloned().unwrap_or_default();
    let r = match q["f"].as_str().unwrap_or("") {
        "parse_pre_plain" => w.parse_pre_plain(&s0).map_or(Value::Null, |(raw, name)| json!([raw_json(&raw), name])),
        "fold" => json!(w.fold(&s0)),
        "parse_divider" => match w.parse_divider(&s0, today(1)?)? {
            None => Value::Null,
            Some(Div::Raw(a, b, y)) => json!(["raw", [a, b, y]]),
            Some(Div::Day(d)) => json!(["date", d.iso()]),
        },
        "meta_time" => w.meta_time(&s0).map_or(Value::Null, |(h, m, s, ap)| json!([h, m, s, ap])),
        "short_id" => json!(w.short_id(&s0)),
        "doc_name" => json!(w.doc_name(&s0)),
        "resolve_when" => json!(w.resolve_when(&rows(0), today(1)?)?.iter()
            .map(|(d, hm)| json!([d.map(|d| d.iso()), hm.map(|(h, m)| json!([h, m]))])).collect::<Vec<_>>()),
        "unsure_days" => json!(w.resolve_days(&rows(0), today(1)?)?.1.iter().map(|d| d.map(|(a, b)| [a.iso(), b.iso()])).collect::<Vec<_>>()),
        "build_messages" => {
            let l = WebLabels::from_json(&if q["labels"].is_object() { q["labels"].clone() } else { output_labels(e)? });
            let media = arg(3).as_object().cloned().unwrap_or_default();
            let (msgs, moves) = w.build_messages_moves(&l, &rows(0), arg(1).as_str().unwrap_or(""), today(2)?, &media, truthy(&arg(4)),
                                                       arg(5).as_str())?;
            return Ok(json!({"r": msgs.iter().map(|m| m.to_json()).collect::<Vec<_>>(),
                             "moves": moves.iter().map(|(k, n)| json!([k, n])).collect::<Vec<_>>()}));
        }
        "filter_messages" => {
            let msgs = rows(0).iter().map(WMsg::from_json).collect::<Result<Vec<_>, _>>()?;
            let max = arg(3).as_u64().map(|n| n as usize);
            json!(filter_messages(msgs, date_arg(&arg(1))?, date_arg(&arg(2))?, max).iter().map(|m| m.to_json()).collect::<Vec<_>>())
        }
        other => return Err(format!("unknown web function {other:?}")),
    };
    Ok(json!({"r": r}))
}
