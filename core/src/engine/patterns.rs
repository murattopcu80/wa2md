//! Patterns of the engine: the fixed ones (`Statics`, module-level constants of wa2md.py) and everything derived
//! from the active language pack (`Active`, the `@_on_pack` builders of wa2md.py, in the same order).
//! Every regex SOURCE is built exactly like the Python string.

use super::rx::Rx;
use crate::lists::Lists;
use crate::packs::{Pack, PackData};
use crate::pystr::*;
use crate::uni;
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

pub const SEP: &str = r"[ \-.\u00a0\u2010-\u2015\u2212\uff0d]";
pub const ZWP: &str = r"[\u00ad\u200b\u200c\u200d\u2060]*";
pub const KEYCAP: &str = r"(?:\ufe0f?\u20e3)?";
pub const DASH_CH: &str = "-\u{2010}\u{2011}\u{2012}\u{2013}\u{2014}\u{2015}\u{2212}\u{fe63}\u{ff0d}";
pub const EMAIL: &str = r"(?<![\w.+\-])[\w.+\-]+@[\w\-]+(?:\.[\w\-]+)+";
pub const IBAN_ANY: &str = r"(?<![\w])[A-Z]{2}\d{2}(?:[ \u00a0]?[A-Z0-9]{4}){2,7}(?:[ \u00a0]?[A-Z0-9]{1,3})?(?!\w)";
pub const SL: &str = r"(?:/|%2F)";
pub const WAME: &str = r"(?i:(?<![\w\-.])(?P<wp>(?:https?://)?(?:api\.)?wa\.me/)\+?(?P<wn>\d{6,15})(?!\d))";
pub const URL_TLD: &str = r"(?:com|net|org|biz|info|io|co|app|dev|me|edu|gov|online|site|shop|store|web|gen|[a-z]{2})";
pub const CAT_MIN: usize = 6;
pub const TOKEN_BEFORE: &str = "_/-.@:=#%~";
pub const TOKEN_AFTER: &str = "_/#?@=:%~";
pub const EDGE: &str = "\"'`()[]<>.,;:!?";
pub const FIELD_SEP: &str = r"(?:=>|->|[:\-\u2013\u2014]|\.(?!\w)|[\u21d2\u2192\u279c\u2794]|\u27a1\ufe0f?)";
pub const CTX_PUNCT: &str = "☎\u{1f4de}\u{1f4f1}\u{1f4f2}\u{1f448}\u{1f449}☛☞→⇒➡➜➔>=|*";
pub const ARROW: &str = r"(?:\u27a1\ufe0f?|\u2192|\u21d2|\u279c|\u2794|->|=>|>|-|\u2013|\u2014)";
pub const ROUTE_GAP: &str = " \t:.,;/()-\u{2013}\u{2014}";
pub const EVT_MAX: usize = 1000;
pub const TWO_GROUPS: &str = r"(?:\d{2}(?:[^\w\n]|_){1,4}){2,8}\d{2}(?!\w)";
pub const THOUSANDS: &str = r"\d{1,3}(?:[,_\u00b7\u2022\u2219\u30fb]\d{3}){2,5}(?!\d)";

pub fn dash() -> String {
    format!("\\{DASH_CH}")
}

pub fn dg0() -> String {
    format!(r"(?:\d{KEYCAP})")
}

pub fn dg() -> String {
    format!(r"(?:{ZWP}\d{KEYCAP})")
}

/// `_dl(*ds)`
pub fn dl(ds: &[u32]) -> String {
    let mut chars = String::new();
    for d in ds {
        for b in [0x30u32, 0xFF10, 0x1D7CE, 0x1D7D8, 0x1D7E2, 0x1D7EC, 0x1D7F6, 0x1FBF0, 0x660, 0x6F0] {
            chars.push(char::from_u32(b + d).unwrap());
        }
    }
    format!("(?:{ZWP}[{chars}]{KEYCAP})")
}

pub fn gsep() -> String {
    format!("[{}{}]", dash(), r"./\uff0e\uff0f,_\u00b7\u2022\u2219\u30fb\u2026")
}

pub fn gs0() -> String {
    let g = gsep();
    format!(r"(?:\)?[^\S\n]{{0,2}}{g}(?:[^\S\n]?{g}){{0,2}}[^\S\n]{{0,2}}|[^\S\n]{{1,2}}|\)[^\S\n]{{0,2}}|[^\S\n]{{0,2}}\()")
}

pub fn gs() -> String {
    format!("(?:{ZWP}{})", gs0())
}

pub fn gs_t() -> String {
    format!(r"(?:{ZWP}(?:[^\S\n]{{0,2}}[{}./\uff0e\uff0f][^\S\n]{{0,2}}|[^\S\n]{{1,2}}|\)[^\S\n]{{0,2}}|[^\S\n]{{0,2}}\())", dash())
}

pub fn phone_universal() -> Vec<String> {
    let (d0, gst, dgv, gsv, gs0v, dg0v) = (dl(&[0]), gs_t(), dg(), gs(), gs0(), dg0());
    vec![
        format!(r"(?<!\d[.,]){d0}{{2}}{gst}?(?!{d0}){dgv}{{1,3}}{gsv}{dgv}(?:{gsv}?{dgv}){{5,11}}(?!{gs0v}?{dg0v})"),
        format!(r"(?<!\w)(?<!\d[.,\-])\+{dgv}(?:[ \-.() ]{{0,2}}{dgv}){{7,14}}"),
    ]
}

pub fn social() -> String {
    let mut s = String::from(r"(?i:(?<![\w\-.])(?P<sp>(?:https?(?::|%3A)");
    s += SL;
    s += "{2})?(?:www\\.|m\\.|mobile\\.|tr\\.|web\\.)?";
    s += r"(?:instagram\.com|facebook\.com|fb\.com|twitter\.com|x\.com|tiktok\.com|youtube\.com|t\.me|threads\.net|";
    s += r"linkedin\.com|whatsapp\.com";
    s += SL;
    s += "channel|chat\\.whatsapp\\.com)";
    s += SL;
    s += "(?:(?:in|stories|c|user|invite)";
    s += SL;
    s += ")?)";
    s += r"(?!(?:p|reel|reels|explore|watch|share|groups|hashtag|tv|shorts|events|pages|search|status|home|login|company|";
    s += r"school|jobs|posts|feed|results|i|intent|hashtag|embed|playlist)(?:[/?#]|$|[^\w.\-]))";
    s += r"(?P<sh>profile\.php\?id=\d+|@?[\w][\w.\-]*[\w]|@?\w))";
    s
}

/// `_rx_lit`
pub fn rx_lit(s: &str) -> String {
    re_escape(s).replace("\\ ", " ")
}

/// `sorted(set, key=len, reverse=True)`: ties are in set order in Python (arbitrary); here: code point order.
// py set order
pub fn sorted_len_desc(set: BTreeSet<String>) -> Vec<String> {
    let mut v: Vec<String> = set.into_iter().collect();
    v.sort_by(|a, b| b.chars().count().cmp(&a.chars().count()));
    v
}

/// Module-level patterns that do not depend on the pack.
pub struct Statics {
    pub invisible: Rx,
    pub dash_rx: Rx,
    pub compound_surname: Rx,
    pub initial_before: Rx,
    /// a bare number between two words
    pub number_gap: Rx,
    /// a line that is nothing but two or three words, with or without a list number (issue #49)
    pub name_line: Rx,
    pub handle: Rx,
    pub url_q: Rx,
    /// a link without a scheme, at the start of its path (crate::engine::tracking)
    pub link_bare: Rx,
    pub secret: Rx,
    pub random: Rx,
    pub bearer: Rx,
    pub wa_media: Rx,
    pub quoted: Rx,
    pub word: Rx,
    pub apos: Rx,
    pub gap_ini: Rx,
    pub lm_next: Rx,
    pub firm_prev: Rx,
    pub join_gap: Rx,
    pub gap_ws: Rx,
    pub phone_q: Rx,
    pub ctx_gap_after: Rx,
    pub ctx_gap_before: Rx,
    pub colon: Rx,
    pub hws: Rx,
    pub alnum: Rx,
    pub route_pre: Rx,
    pub route_post: Rx,
    pub title_line: Rx,
    pub email: Rx,
    pub ws: Rx,
    pub not_word: Rx,
    pub nonspace: Rx,
    pub web_strip: Rx,
    pub clean_name: Rx,
    pub file_flat: Rx,
    pub d68: Rx,
    pub letters: Rx,
    pub apos_dash: Rx,
    pub cat_strip: Rx,
    pub phone_shape: Rx,
    pub loose: Rx,
    pub code_line: Rx,
    pub digits: RefCell<HashMap<u32, Rc<Rx>>>,
}

impl Statics {
    pub fn new() -> Result<Statics, String> {
        let d = dash();
        Ok(Statics {
            invisible: Rx::new("[\u{200e}\u{200f}\u{202a}-\u{202e}\u{feff}]")?,
            dash_rx: Rx::new(&format!("[{d}]"))?,
            compound_surname: Rx::new(r" ((?:[^\W\d_]{1,12}['’\-])+[^\W\d_]{2,})(?![\w'’\-])")?,
            initial_before: Rx::new(r"(?<![\w.])([A-Z])\.[ \t]?\Z")?,
            number_gap: Rx::new(r"[ \t]+[0-9]{1,4}[ \t]+")?,
            name_line: Rx::new(concat!(
                "(?:[^\\w@#]|_)*(?:[0-9]{1,3}[ \\t]*[.)\\-\u{2013}\u{2014}:/\u{fe0f}\u{20e3}](?:[^\\w@#]|_)*)?",
                r"([^\W\d_]{2,}(?:-[^\W\d_]{2,})?(?:[ \t]{1,3}[^\W\d_]{2,}(?:-[^\W\d_]{2,})?){1,2})(?:[^\w?!@#]|_)*"))?,
            handle: Rx::new(r"@(?<![\w.+\-@/]@)(?=[\w.]*(?:\.\w|_))\w[\w.]*\w")?,
            url_q: Rx::new(r"\.[A-Za-z]{2,6}[/?#]")?,
            link_bare: Rx::new(&format!(r"(?<![\w\-.@])(?:(?i:www)\.[\w\-]+(?:\.[\w\-]+)*|(?:[\w\-]+\.)+(?i:{URL_TLD}))(?::\d+)?(?=/|$)"))?,
            secret: Rx::new(&[
                r"(?<!\w)gh[pousr]_[A-Za-z0-9]{20,}",
                r"(?<!\w)github_pat_[A-Za-z0-9_]{20,}",
                r"(?<!\w)sk-[A-Za-z0-9_\-]{16,}",
                r"(?<!\w)AKIA[0-9A-Z]{16}(?!\w)",
                r"(?<!\w)eyJ[\w\-]{5,}\.[\w\-]{5,}\.[\w\-]{5,}",
                r"(?<![\w/.\-])[0-9a-fA-F]{32,}(?!\w)",
                r"(?<![\w/.\-+=])(?=[A-Za-z0-9+/_\-]*\d)(?=[A-Za-z0-9+/_\-]*[A-Za-z])[A-Za-z0-9+/_\-]{32,}={0,2}(?!\w)",
            ].join("|"))?,
            random: Rx::new(concat!(
                r"(?<![\w.\-/+=@:#%])(?=[A-Za-z0-9_\-+=]*[a-z])(?=[A-Za-z0-9_\-+=]*[A-Z])(?=[A-Za-z0-9_\-+=]*\d)",
                r"[A-Za-z0-9_\-+=]{16,}(?!\w|[\-/@:]|\.\w)"))?,
            bearer: Rx::new(r"(?<!\w)([Bb]earer\s+)[A-Za-z0-9._\-+/=]{12,}")?,
            wa_media: Rx::new(r"(?:IMG|VID|PTT|DOC|STK|AUD)-\d{8}-WA\d{4,}(?:\.[A-Za-z0-9]{1,5})?")?,
            quoted: Rx::new("([\\\"“])([^\\\"“”\\n]{1,200})([\\\"”])")?,
            word: Rx::new(r"[^\W\d_]+(?:['’][^\W\d_]+)?")?,
            apos: Rx::new("['’]")?,
            gap_ini: Rx::new(r"[.!?…:;]")?,
            lm_next: Rx::new(r" ([^\W\d_]\w*)")?,
            firm_prev: Rx::new(&format!(
                r"(?<![\w./@:#{d}])([^\W\d_]+(?:['\u2019][^\W\d_]+)?(?:[{d}][^\W\d_]+)*)(?:[ \t]+(?:&[ \t]+)?|[{d}])$"))?,
            join_gap: Rx::new(r"[ \t]{0,2}[+&][ \t]{0,2}|[ \t]")?,
            gap_ws: Rx::new(r"\s+")?,
            phone_q: Rx::new(r"\d(?:\D{0,14}\d){6}")?,
            ctx_gap_after: Rx::new(&format!(r"(?:[\s:.\-\u2013\u2014,/(){CTX_PUNCT}]\ufe0f?){{0,4}}"))?,
            ctx_gap_before: Rx::new(&format!(r"(?:[\s:.\-\u2013\u2014,/({CTX_PUNCT}]\ufe0f?){{0,4}}"))?,
            colon: Rx::new(r"[ \t]*:")?,
            hws: Rx::new(r"[ \t]*")?,
            alnum: Rx::new(r"[^\W_]")?,
            route_pre: Rx::new(&format!(r"([^\W\d_]+)(?:['\u2019][^\W\d_]+)?[ \t]*{ARROW}[ \t]*$"))?,
            route_post: Rx::new(&format!(r"[ \t]*{ARROW}[ \t]*([^\W\d_]+)"))?,
            title_line: Rx::new(r"\S.{0,200}\.[A-Za-z0-9]{2,5}$")?,
            email: Rx::new(EMAIL)?,
            ws: Rx::new(r"\s")?,
            not_word: Rx::new(r"[^\w]")?,
            nonspace: Rx::new(r"\S+")?,
            web_strip: Rx::new(r"[\d\-_]+")?,
            clean_name: Rx::new(r"[^\w\s'’.+()\-]")?,
            file_flat: Rx::new(r"[_\-.]+")?,
            d68: Rx::new(r"\d{6,8}")?,
            letters: Rx::new(r"[^\W\d_]+")?,
            apos_dash: Rx::new(r"['’\-]")?,
            cat_strip: Rx::new(r"[._\-]")?,
            phone_shape: Rx::new(r"\+?\d[\d ()\-]{6,}\d")?,
            loose: Rx::new(r"[\W_]+")?,
            code_line: Rx::new(r"^(\s*)\d{6,8}$")?,
            digits: RefCell::new(HashMap::new()),
        })
    }

    /// `re.fullmatch(r"\d{%d,8}" % digits, core)`
    pub fn digits_full(&self, digits: u32, core: &str) -> bool {
        let mut d = self.digits.borrow_mut();
        if !d.contains_key(&digits) {
            match Rx::new(&format!(r"\d{{{digits},8}}")) {
                Ok(r) => {
                    d.insert(digits, Rc::new(r));
                }
                Err(_) => return false,
            }
        }
        d[&digits].full_s(core)
    }
}

thread_local! {
    static BARE_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static LINES_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static WORDS_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static CAP_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Test hook like `title_names_off_for_test`: the engine without the English rules of issue #5.
pub fn english_names_off_for_test(off: bool) {
    CAP_OFF.with(|x| x.set(off));
}

/// Test hook like `title_names_off_for_test`: the engine without the rule of full names alone in a line (issue #49).
pub fn name_lines_off_for_test(off: bool) {
    LINES_OFF.with(|x| x.set(off));
}

/// Test hook (not reachable through `api::call` or the C ABI): the engine without the title rule of issue #40, as the
/// frozen corpus of tests/parity.rs recorded it.
pub fn title_names_off_for_test(off: bool) {
    BARE_OFF.with(|x| x.set(off));
}

/// Test hook like `title_names_off_for_test`: the engine that forgets the evidence for a name that is an everyday word
/// outside its own place (issue #9).
pub fn word_names_off_for_test(off: bool) {
    WORDS_OFF.with(|x| x.set(off));
}

/// Everything derived from the active pack set (and its dictionaries).
pub struct Active {
    pub k: Rc<Statics>,
    pub p: Rc<Pack>,
    pub set_key: String,
    pub never: String,
    pub lcc: bool,
    // _build_export
    pub attach_android: Rx,
    pub attach_ios: Rx,
    pub omitted: Rx,
    // _build_phone_ids
    pub phone: String,
    pub phone_rx: Rx,
    pub iban: String,
    pub tckn: String,
    pub plaka: String,
    pub iban_rx: Rx,
    pub tckn_rx: Rx,
    pub plaka_rx: Rx,
    // _build_fold
    pub fold_i: Vec<char>,
    pub fold_pairs: HashMap<String, Vec<char>>,
    pub to_base: HashMap<char, String>,
    pub key_table: HashMap<char, String>,
    pub i_any: String,
    pub i_cap: String,
    // _build_trade
    pub sector_w: Vec<String>,
    pub sector_sfx_w: Vec<String>,
    pub sector_key: Rx,
    pub sector_strong_key: Rx,
    pub web_keys: Vec<String>,
    pub web_affix: HashSet<String>,
    pub web_pre: HashSet<String>,
    pub web_sq: Rx,
    pub web_strong: Rx,
    pub tr_sld_nc: HashSet<String>,
    pub web_rx: Rx,
    pub web_q: Rx,
    // _build_suffix
    pub sfx_rx: String,
    // _build_secrets
    pub kw_rx: Rx,
    pub kw_end: Rx,
    pub kw_any: Rx,
    pub otp_kw: Rx,
    pub otp_num: Rx,
    pub otp_short: Rx,
    // _build_units
    pub not_secret: Rx,
    pub stop: HashSet<String>,
    pub code_ctx: Rx,
    // _build_system
    pub sys_patterns: Vec<Rx>,
    pub subject: Rx,
    pub sys_split: Rx,
    pub sys_not: HashSet<String>,
    pub sys_bad: Rx,
    pub sys_notice: Rx,
    pub group_evt: Rx,
    pub grp_only: Vec<Rx>,
    pub grp_weak: Rx,
    pub evt_words: Vec<String>,
    pub self_refs: HashSet<String>,
    pub name_sfx_strip: Rx,
    // _build_names
    pub takvim: HashSet<String>,
    pub cal_names: HashSet<String>,
    pub sign_off: Option<Rx>,
    pub sign_alone: Rx,
    pub sign_lone: Rx,
    pub capword: HashSet<String>,
    pub hon: Rx,
    pub hon_org: Rx,
    pub hon_stop: HashSet<String>,
    pub hon_name: Rx,
    pub hon_name_stop: HashSet<String>,
    /// the words of `hon_name_stop` as the pack writes them, for the endings
    hon_name_stem: HashSet<String>,
    /// words before an office title ('satış müdürü'; an entry of two words, 'satın alma', counts only as a whole), as keys
    /// and as the pack writes them
    pub hon_name_unit: HashSet<String>,
    hon_unit_stem: HashSet<String>,
    /// words that make a line of capitalised words a heading (issue #49), as keys and as the pack writes them
    line_stop: HashSet<String>,
    line_stop_stem: HashSet<String>,
    pub hon_name_look: HashSet<String>,
    pub hon_name_ending: Rx,
    pub hon_name_soft: Vec<(char, char)>,
    pub hon_name_verb: Rx,
    pub hon_name_unsure: Rx,
    pub inst_any: Rx,
    pub inst_cap: Rx,
    pub inst_any_k: Vec<String>,
    pub inst_cap_k: HashSet<String>,
    pub lm_hz: Rx,
    pub surname_sfx: Rx,
    pub family: HashSet<String>,
    pub title_stop: HashSet<String>,
    pub sayin: HashSet<String>,
    pub not_name_sfx: Rx,
    pub sayin_stop: HashSet<String>,
    pub org_unit: Rx,
    pub contact: HashSet<String>,
    pub filler: HashSet<String>,
    pub ord_sfx: Rx,
    pub ord_w: HashSet<String>,
    pub filler_pfx: Vec<String>,
    pub contact_field: Rx,
    pub legal_k: HashSet<String>,
    pub legal_strong: HashSet<String>,
    pub legal_form: HashSet<String>,
    pub san: HashSet<String>,
    pub tic: HashSet<String>,
    pub legal_pair: HashSet<String>,
    pub legal_glued: Rx,
    pub as_: Rx,
    pub as_q: Rx,
    pub firm_tail: Rx,
    pub firm_hyph: Rx,
    pub ilan_place: HashSet<String>,
    pub ilan: HashSet<String>,
    pub kin: HashSet<String>,
    pub kin_join: HashSet<String>,
    pub firm_func: HashSet<String>,
    pub firm_stop: HashSet<String>,
    pub firm_category: HashSet<String>,
    /// words between a trade name and its legal form that the company label covers (issue #5)
    pub firm_descriptive: HashSet<String>,
    pub hon_base: HashSet<String>,
    pub hon_sg: Rx,
    pub addr_adj: HashSet<String>,
    pub unit_names: HashSet<String>,
    pub unit_subjects: HashSet<String>,
    pub unit_after: HashSet<String>,
    pub unit_before: HashSet<String>,
    pub contraction: HashSet<String>,
    /// what stands before a name ('ask for', 'from'; issue #5), up to the name
    pub name_ask: Rx,
    pub name_after: Rx,
    pub name_ask_stop: HashSet<String>,
    /// what joins two names ('Pat and Chris'; issue #5)
    pub name_join: Rx,
    /// verbs after a name ('Ben said'; issue #5), as keys
    pub name_verbs: HashSet<String>,
    pub name_verbs_unsure: HashSet<String>,
    /// words that a single letter follows ('plan B'): it is no initial (issue #5)
    pub letter_words: HashSet<String>,
    pub route_load: Rx,
    pub route_from: Rx,
    pub route_to: Rx,
    pub route_from_k: Vec<String>,
    pub route_to_k: Vec<String>,
    pub route_contact: Rx,
    pub route_contact_end: Rx,
    // _build_label_patterns
    pub person_word: String,
    pub person_prefix: String,
    pub unknown: String,
    pub tel: String,
    pub firma: String,
    pub label_after: Rx,
    pub label_at: Rx,
    pub label_end: Rx,
    pub label_before: Rx,
    pub phone_ctx: Rx,
    pub tel_mask: Rx,
    pub url_labels: String,
    pub sig_tail: Rx,
    pub surname_pos: Rx,
    // dictionaries and caches
    pub lists: Lists,
    key_cache: RefCell<HashMap<String, String>>,
    sector_cache: RefCell<HashMap<String, (bool, bool)>>,
    ordinary_cache: RefCell<HashMap<String, bool>>,
    pub title_evt_cache: RefCell<HashMap<String, bool>>,
    rx_cache: RefCell<HashMap<String, Rc<Rx>>>,
}

/// The word as it is written, in Turkish lower case: unlike the key it tells ı from i and ç from c.
fn written(w: &str) -> Vec<char> {
    nfc(w).chars().map(crate::suffix::lower).collect()
}

fn key_raw(table: &HashMap<char, String>, s: &str) -> String {
    let n = nfc(s);
    let mut out = String::with_capacity(n.len());
    for c in n.chars() {
        match table.get(&c) {
            Some(r) => out.push_str(r),
            None => out.push(c),
        }
    }
    lower(&out)
}

struct Fold {
    fold_i: Vec<char>,
    fold_pairs: HashMap<String, Vec<char>>,
    to_base: HashMap<char, String>,
    i_any: String,
    i_cap: String,
}

fn name_regex(f: &Fold, name: &str, cap: bool) -> String {
    let mut out = String::new();
    let mut head = true;
    for c in nfc(name).chars() {
        if f.fold_i.contains(&c) {
            out.push_str(if cap && head { &f.i_cap } else { &f.i_any });
        } else if uni::is_space(c) {
            out.push_str(r"\s+");
            head = true;
            continue;
        } else if uni::is_alpha(c) {
            let cs = c.to_string();
            let b = f.to_base.get(&c).cloned().unwrap_or_else(|| lower(&cs));
            let mut cls: BTreeSet<Vec<char>> = BTreeSet::new();
            if let Some(pairs) = f.fold_pairs.get(&b) {
                cls.insert(cv(&b));
                cls.insert(cv(&upper(&b)));
                for x in pairs {
                    cls.insert(vec![*x]);
                }
            } else {
                cls.insert(vec![c]);
                cls.insert(cv(&lower(&cs)));
                cls.insert(cv(&upper(&cs)));
            }
            if cap && head {
                let up: BTreeSet<Vec<char>> = cls.iter().filter(|x| is_upper(&st(x))).cloned().collect();
                if !up.is_empty() {
                    cls = up;
                }
            }
            out.push('[');
            for x in &cls {
                if x.len() == 1 {
                    out.push_str(&re_escape(&st(x)));
                }
            }
            out.push(']');
        } else {
            out.push_str(&re_escape(&c.to_string()));
        }
        head = false;
    }
    out
}

fn alt(f: &Fold, items: &[String]) -> String {
    let set: BTreeSet<String> = items.iter().map(|x| name_regex(f, x, false)).collect();
    format!("(?:{})", sorted_len_desc(set).join("|"))
}

struct Node {
    children: Vec<(String, usize)>,
    end: bool,
}

fn first_alt_with(f: &dyn Fn(&str) -> String, names: &[String]) -> String {
    let mut nodes = vec![Node { children: Vec::new(), end: false }];
    let mut tok: HashMap<char, String> = HashMap::new();
    for n in names {
        let mut node = 0usize;
        for c in nfc(n).chars() {
            let t = tok.entry(c).or_insert_with(|| f(&c.to_string())).clone();
            node = match nodes[node].children.iter().find(|(k, _)| *k == t) {
                Some((_, i)) => *i,
                None => {
                    nodes.push(Node { children: Vec::new(), end: false });
                    let i = nodes.len() - 1;
                    nodes[node].children.push((t, i));
                    i
                }
            };
        }
        if node != 0 {
            nodes[node].end = true;
        }
    }
    let mut depth = vec![0usize; nodes.len()];
    for i in (0..nodes.len()).rev() {
        // children always have a larger index than their parent
        depth[i] = nodes[i].children.iter().map(|(_, c)| depth[*c] + 1).max().unwrap_or(0);
    }
    fn gen(nodes: &[Node], depth: &[usize], i: usize) -> String {
        let mut ch: Vec<&(String, usize)> = nodes[i].children.iter().collect();
        ch.sort_by(|a, b| depth[b.1].cmp(&depth[a.1]));
        if ch.is_empty() {
            return String::new();
        }
        let alts: Vec<String> = ch.iter().map(|(t, c)| format!("{}{}", t, gen(nodes, depth, *c))).collect();
        let body = if alts.len() == 1 { alts[0].clone() } else { format!("(?:{})", alts.join("|")) };
        if nodes[i].end {
            format!("(?:{body})?")
        } else {
            body
        }
    }
    gen(&nodes, &depth, 0)
}

/// `_windows`
pub fn windows(toks: &[String], min_len: usize) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = Vec::new();
    for i in 0..toks.len() {
        for j in i + 2..=toks.len() {
            let w = &toks[i..j];
            if w.iter().all(|t| t.chars().count() >= min_len) && w.iter().map(|t| t.chars().count()).sum::<usize>() >= CAT_MIN {
                let mut r = w.to_vec();
                for _ in 0..2 {
                    if !out.contains(&r) {
                        out.push(r.clone());
                    }
                    r.reverse();
                }
            }
        }
    }
    out
}

/// `_part_combos`
pub fn part_combos(toks: &[String]) -> Vec<Vec<String>> {
    let mut out = windows(toks, 2);
    let idx: Vec<usize> = toks.iter().take(6).enumerate()
        .filter(|(_, t)| t.chars().count() >= 2 && first_alpha(t)).map(|(i, _)| i).collect();
    let n = idx.len();
    for r in 2..=n {
        // itertools.combinations(idx, r) in lexicographic order
        let mut c: Vec<usize> = (0..r).collect();
        loop {
            let f: Vec<String> = c.iter().map(|&i| toks[idx[i]].clone()).collect();
            if !out.contains(&f) {
                out.push(f);
            }
            let mut i = r;
            let mut found = false;
            while i > 0 {
                i -= 1;
                if c[i] != i + n - r {
                    found = true;
                    break;
                }
            }
            if !found {
                break;
            }
            c[i] += 1;
            for j in i + 1..r {
                c[j] = c[j - 1] + 1;
            }
        }
    }
    out
}

fn keys_of(key: &dyn Fn(&str) -> String, words: &[String]) -> HashSet<String> {
    words.iter().map(|x| key(x)).collect()
}

impl Active {
    pub fn build(k: Rc<Statics>, p: Rc<Pack>, data: &PackData, set_key: &str, absent: &HashSet<String>) -> Result<Active, String> {
        let never = data.never.clone();
        // ---- _build_export
        let attach_android = Rx::new_i(&format!(r"^(.+?)\s+\((?:{})\)\s*$", p.s("attach_android")))?;
        let attach_ios = Rx::new_i(&format!(r"<(?:{}):\s*([^>]+?)\s*>", p.s("attach_ios")))?;
        let omitted = Rx::new_i(&format!(r"^<?[^<>]{{0,30}}(?:{})>?$", p.s("omitted")))?;
        // ---- _build_phone_ids
        let ext = if p.s("phone_extension") == never { String::new() } else { format!("(?:{})?", p.s("phone_extension")) };
        let mut nat: Vec<String> = Vec::new();
        let push = |x: String, nat: &mut Vec<String>| {
            if !nat.contains(&x) {
                nat.push(x);
            }
        };
        for x in p.list("phone_national") {
            push(x, &mut nat);
        }
        for c in &data.order {
            for x in data.pack(c)?.list("phone_mobile") {
                push(x, &mut nat);
            }
        }
        let dg0v = dg0();
        let phone = format!(r"(?=[\d+(])(?<![\d+])(?!{TWO_GROUPS})(?!{THOUSANDS})(?:{}){ext}(?!{dg0v})(?![.,]\d)",
                            [nat.clone(), phone_universal()].concat().join("|"));
        let phone_rx = Rx::new(&phone)?;
        let (iban, tckn, plaka) = (p.s("iban").to_string(), p.s("national_id").to_string(), p.s("plate").to_string());
        // ---- _build_fold
        let fold_i: Vec<char> = p.s("fold_i").chars().collect();
        let pairs = p.fold_pairs();
        let mut to_base: HashMap<char, String> = HashMap::new();
        for (b, xs) in &pairs {
            for x in xs {
                to_base.insert(*x, b.clone());
            }
        }
        let mut key_table: HashMap<char, String> = fold_i.iter().map(|c| (*c, "i".to_string())).collect();
        for (x, b) in &to_base {
            key_table.insert(*x, b.clone());
        }
        let fold = Fold {
            i_any: format!("[{}]", p.s("fold_i")),
            i_cap: format!("[{}]", fold_i.iter().filter(|c| uni::is_upper(**c)).collect::<String>()),
            fold_i: fold_i.clone(),
            fold_pairs: pairs.into_iter().collect(),
            to_base: to_base.clone(),
        };
        let kt = key_table.clone();
        let key = move |s: &str| key_raw(&kt, s);
        let keyset = |name: &str| keys_of(&key, &p.list(name));
        let nrx = |x: &str| name_regex(&fold, x, false);
        // ---- _build_trade
        let sector_w = p.list("sector_words");
        let sector_generic = p.set("sector_generic");
        let sector_sfx_w = p.list("sector_suffixes");
        let sfx = sorted_len_desc(sector_sfx_w.iter().map(|w| key(w)).collect()).join("|");
        let sector_key = Rx::new(&format!("(?:{})(?:{sfx})?",
                                          sorted_len_desc(sector_w.iter().map(|w| key(w)).collect()).join("|")))?;
        let mut sector_weak = sector_generic.clone();
        sector_weak.extend(p.list("sector_weak_extra"));
        let sector_strong_key = Rx::new(&format!("(?:{})(?:{sfx})?", sorted_len_desc(
            sector_w.iter().filter(|w| !sector_weak.contains(*w)).map(|w| key(w)).collect()).join("|")))?;
        let web_keys = sorted_len_desc(sector_w.iter().filter(|w| !sector_generic.contains(*w)).map(|w| key(w)).collect());
        let web_sq = Rx::new(&web_keys.join("|"))?;
        let weak_k: HashSet<String> = sector_weak.iter().map(|x| key(x)).collect();
        let web_strong = Rx::new(&web_keys.iter().filter(|w| !weak_k.contains(*w)).cloned().collect::<Vec<_>>().join("|"))?;
        let web = format!(r"(?i:(?<![\w\-.@/%])(?P<wbp>(?:https?://)?)(?P<wbh>(?:[\w\-]+\.)*?[\w\-]+)(?P<wbt>{})(?![\w\-]|\.\w))",
                          p.s("web_tld"));
        let web_rx = Rx::new(&web)?;
        let web_q = Rx::new(&format!(r"(?i:{}(?![\w\-]))", p.s("web_tld_quick")))?;
        // ---- _build_suffix
        let sfx_rx = format!("(?:{})", p.name_suffixes().iter().map(|g| format!("{}?", alt(&fold, g))).collect::<String>());
        // ---- _build_secrets
        let link = if p.s("secret_link") == never { String::new() } else { format!(r"[ \t]+(?:{})[ \t]+|", p.s("secret_link")) };
        let kw_sep = format!(r"(?P<sep>[ \t]*[:=][ \t]*|[ \t]+[-–—][ \t]+|{link}[ \t]+)");
        let kw = format!(r"(?<!\w)(?:{}(?:['’]?\w*)|{}s?)(?!\w)", alt(&fold, &p.list("secret_keywords")),
                         alt(&fold, &p.list("secret_keywords_exact")));
        let kw_rx = Rx::new(&format!("{kw}{kw_sep}"))?;
        let kw_end = Rx::new(&format!(r"{kw}[ \t]*[:=\-–—]?[ \t]*$"))?;
        let kw_any = Rx::new(&kw)?;
        let otp_kw = Rx::new(&format!(r"(?<!\w)(?:{}|{})(?!\w)",
                                      p.list("otp_words").iter().map(|x| format!(r"{}\w*", nrx(x))).collect::<Vec<_>>().join("|"),
                                      p.s("otp_extra")))?;
        let otp_num = Rx::new(&format!(r"(?<![\w.,:/\-+])\d{{4,8}}(?!\w|[.,:/]\d|\s?(?:{})\b)", p.s("otp_units")))?;
        let otp_short = Rx::new(&format!(r"(?<!\w)(?:{})", p.s("otp_short")))?;
        // ---- _build_units
        let units = format!("(?:{})", p.s("units"));
        let not_secret = Rx::new(&format!(
            r"(?i:\d[\d.,]*\+?{units}|[\d.,:/\-+]+|\d{{1,2}}[./-]\d{{1,2}}[./-]\d{{2,4}}|#\d+)|[0-9a-f]{{7,12}}"))?;
        let stop = keyset("secret_stop");
        let code_ctx = Rx::new(p.s("code_context"))?;
        // ---- _build_system
        let mut sys_patterns = Vec::new();
        for x in p.list("system_patterns") {
            sys_patterns.push(Rx::new_i(&x)?);
        }
        let mut grp_only = Vec::new();
        for x in p.list("group_only_patterns") {
            grp_only.push(Rx::new_i(&x)?);
        }
        let grp_weak = Rx::new_i(&format!(r"^(?P<s>.+?),? (?:{})\.?$", p.s("group_weak")))?;
        // ---- _build_names
        let d = dash();
        let closing = p.s("closing_phrases");
        let sign_off = if closing == never {
            None
        } else {
            Some(Rx::new(&format!(
                r"[ \t]*(?i:{closing})[ \t]*[,.!\-\u2013\u2014]?[ \t]+(?P<w>[^\W\d_][^\W\d_'’\-]{{1,14}})[ \t]*[.!]*[ \t]*"))?)
        };
        let sign_alone = Rx::new(&format!(r"[ \t]*(?i:{closing})[ \t]*[,.!\-\u2013\u2014]?[ \t]*"))?;
        let sign_lone = Rx::new(r"[ \t]*(?P<w>[^\W\d_][^\W\d_'’\-]{1,14})[ \t]*[.!]*[ \t]*")?;
        let inst_any_k: Vec<String> = p.list("institution_any").iter().map(|x| key(x)).collect();
        let inst_cap_l: Vec<String> = p.list("institution_cap").iter().map(|x| key(x)).collect();
        let inst_any = Rx::new(&format!("^(?:{})", inst_any_k.join("|")))?;
        let inst_cap = Rx::new(&format!("^(?:{})$", inst_cap_l.join("|")))?;
        let contact_w = p.list("contact_words");
        let filler_w = p.list("filler_words");
        let contact_field = Rx::new(&format!(
            r"(?<![\w.\-/@]){}(?!\w)(?:[ \t]+{}(?!\w)){{0,2}}(?:[ \t]*\([^()\n]{{1,24}}\))?[ \t]*{FIELD_SEP}",
            alt(&fold, &contact_w), alt(&fold, &filler_w)))?;
        let legal_w = p.list("legal_words");
        let legal_special = p.s("legal_special");
        let as_ = Rx::new(&format!(r"(?<!\w){legal_special}\.?(?!\w)"))?;
        let lsc = p.s("legal_special_chars");
        let as_q = Rx::new(&if lsc.is_empty() { never.clone() } else { format!("[{}]", re_escape(lsc)) })?;
        let firm_item = format!(r"(?:(?:{})(?:['\u2019]\w+|{})?|{}|{legal_special})\.?(?!\w)", alt(&fold, &sector_w),
                                alt(&fold, &sector_sfx_w), alt(&fold, &legal_w));
        let firm_tail = Rx::new(&format!(r"(?<!\w){firm_item}(?:[ \t.]*{firm_item})*"))?;
        let firm_hyph = Rx::new(&format!(r"[^\W\d_][{d}](?={firm_item})"))?;
        let ilan_place = keyset("listing_places");
        let mut ilan = ilan_place.clone();
        ilan.extend(keyset("listing_words"));
        let firm_func = keyset("firm_func");
        let mut firm_stop = firm_func.clone();
        firm_stop.extend(keyset("firm_stop"));
        let route_load = Rx::new(&format!(r"[ \t]+{}(?!\w)", alt(&fold, &p.list("route_load"))))?;
        let route_from = Rx::new(&format!(r"([^\W\d_]+)['\u2019](?:{})(?!\w)", p.s("route_from")))?;
        let route_to = Rx::new(&format!(r"([^\W\d_]+)['\u2019](?:{})(?!\w)", p.s("route_to")))?;
        let route_contact = Rx::new(&format!(r"(?<!\w){}(?!\w)", alt(&fold, &contact_w)))?;
        let route_contact_end = Rx::new(&format!(r"(?<!\w){}$", alt(&fold, &contact_w)))?;
        // ---- _build_label_patterns
        let l = &p.labels;
        let (person_word, person_prefix, unknown) =
            (l.person_word.clone(), format!("{}{}", l.person_word, l.person_sep), l.person_unknown());
        let (tel_s, firma) = (l.mask("phone").to_string(), l.mask("company").to_string());
        let (pw, ps, unk, tel) = (rx_lit(&l.person_word), rx_lit(&l.person_sep), rx_lit(&l.unknown_mark), rx_lit(&tel_s));
        let label_after = Rx::new(&format!(r"{ps}(?:\d|{unk})"))?;
        let label_at = Rx::new(&format!(r"{pw}{ps}(\d+)"))?;
        let label_end = Rx::new(&format!(r"{pw}{ps}(?:\d+|{unk})(?:(?:[ \t]+(?:{}))?[ \t]+|[{d}])$",
                                         p.list("kin_join").join("|")))?;
        let label_before = Rx::new(&format!(r"({pw}{ps}\d+)(?:[ \t]{{0,2}}[+&][ \t]{{0,2}}|[ \t])$"))?;
        let phone_ctx = Rx::new(&format!("{tel}|{phone}"))?;
        let tel_mask = Rx::new(&tel)?;
        let url_labels = format!(r"{pw}[{ps}\-](?:\d+|{unk})|{}", rx_lit(&firma));
        let sig_tail = Rx::new(&format!(r"[\s\-\u2013\u2014:.,/|()]*(?:{tel}[\s\-\u2013\u2014:.,/|()]*)*"))?;
        let surname_pos = Rx::new(&format!(r"[ \t]*(?:$|[:\-\u2013\u2014,/|(]|\.(?!\w)|{tel})"))?;
        let lists = Lists::build(&p, data, absent, &ilan, &key)?;
        Ok(Active {
            k,
            set_key: set_key.to_string(),
            never: never.clone(),
            lcc: p.b("lower_case_context"),
            attach_android,
            attach_ios,
            omitted,
            phone,
            phone_rx,
            iban_rx: Rx::new(&iban)?,
            tckn_rx: Rx::new(&tckn)?,
            plaka_rx: Rx::new(&plaka)?,
            iban,
            tckn,
            plaka,
            fold_i,
            i_any: fold.i_any.clone(),
            i_cap: fold.i_cap.clone(),
            fold_pairs: fold.fold_pairs.clone(),
            to_base,
            key_table,
            sector_key,
            sector_strong_key,
            web_keys,
            web_affix: p.set("web_affixes"),
            web_pre: p.set("web_prefixes"),
            web_sq,
            web_strong,
            tr_sld_nc: p.set("web_noncommercial"),
            web_rx,
            web_q,
            sfx_rx,
            kw_rx,
            kw_end,
            kw_any,
            otp_kw,
            otp_num,
            otp_short,
            not_secret,
            stop,
            code_ctx,
            sys_patterns,
            subject: Rx::new_i(p.s("subject_change"))?,
            sys_split: Rx::new(p.s("system_split"))?,
            sys_not: p.set("system_not_person"),
            sys_bad: Rx::new_i(p.s("system_bad"))?,
            sys_notice: Rx::new_i(p.s("system_notice"))?,
            group_evt: Rx::new_i(p.s("group_event"))?,
            grp_only,
            grp_weak,
            evt_words: p.list("event_words"),
            self_refs: p.set("self_refs"),
            name_sfx_strip: Rx::new(p.s("name_suffix_strip"))?,
            takvim: keyset("calendar_words"),
            cal_names: keyset("calendar_names"),
            sign_off,
            sign_alone,
            sign_lone,
            capword: keyset("capitalized_words"),
            hon: Rx::new(p.s("honorific_after"))?,
            hon_org: Rx::new(p.s("honorific_org"))?,
            hon_stop: keyset("honorific_stop"),
            hon_name: Rx::new(p.s("honorific_name"))?,
            hon_name_stop: keyset("honorific_name_stop"),
            hon_name_stem: p.list("honorific_name_stop").iter().map(|w| st(&written(w))).collect(),
            hon_name_unit: keyset("honorific_name_unit"),
            hon_unit_stem: p.list("honorific_name_unit").iter().map(|w| st(&written(w))).collect(),
            line_stop: keyset("name_line_stop"),
            line_stop_stem: p.list("name_line_stop").iter().map(|w| st(&written(w))).collect(),
            hon_name_look: keyset("honorific_name_lookalike"),
            hon_name_ending: Rx::new(p.s("honorific_name_ending"))?,
            hon_name_soft: p.list("honorific_name_soft").iter()
                .filter_map(|x| { let mut c = x.chars(); Some((c.next()?, c.next()?)) }).collect(),
            hon_name_verb: Rx::new(p.s("honorific_name_verb"))?,
            hon_name_unsure: Rx::new(p.s("honorific_name_unsure"))?,
            inst_any,
            inst_cap,
            inst_cap_k: inst_cap_l.into_iter().collect(),
            inst_any_k,
            lm_hz: Rx::new(p.s("landmark_before"))?,
            surname_sfx: Rx::new(p.s("surname_suffix"))?,
            family: keyset("family_words"),
            title_stop: keyset("chat_title_stop"),
            sayin: p.set("title_before"),
            not_name_sfx: Rx::new(p.s("title_not_name_suffix"))?,
            sayin_stop: keyset("title_stop"),
            org_unit: Rx::new(p.s("org_unit"))?,
            contact: keys_of(&key, &contact_w),
            filler: keys_of(&key, &filler_w),
            ord_sfx: Rx::new(p.s("ordinary_suffix"))?,
            ord_w: keyset("ordinary_words"),
            filler_pfx: p.list("filler_prefixes").iter().map(|x| key(x)).collect(),
            contact_field,
            legal_k: keys_of(&key, &legal_w),
            legal_strong: keyset("legal_strong"),
            legal_form: keyset("legal_form"),
            san: keyset("legal_san"),
            tic: keyset("legal_tic"),
            legal_pair: keyset("legal_pair"),
            legal_glued: Rx::new(p.s("legal_glued"))?,
            as_,
            as_q,
            firm_tail,
            firm_hyph,
            ilan_place,
            ilan,
            kin: keyset("kin"),
            kin_join: keyset("kin_join"),
            firm_func,
            firm_stop,
            firm_category: keyset("firm_category"),
            firm_descriptive: keyset("firm_descriptive"),
            hon_base: keyset("hon_base"),
            hon_sg: Rx::new(p.s("hon_singular"))?,
            addr_adj: keyset("address_adjectives"),
            unit_names: keyset("unit_names"),
            unit_subjects: keyset("unit_subjects"),
            unit_after: keyset("unit_after"),
            unit_before: keyset("unit_before"),
            contraction: keyset("contraction_suffixes"),
            name_ask: Rx::new(&format!(r"(?:{})[ \t]*:?[ \t]+\Z", p.s("name_ask")))?,
            name_after: Rx::new(&format!(r"(?:{})[ \t]*:?[ \t]+\Z", p.s("name_after")))?,
            name_ask_stop: keyset("name_ask_stop"),
            name_join: Rx::new(p.s("name_join"))?,
            name_verbs: keyset("name_verbs"),
            name_verbs_unsure: keyset("name_verbs_unsure"),
            letter_words: keyset("letter_words"),
            route_load,
            route_from,
            route_to,
            route_from_k: p.list("route_from_keys"),
            route_to_k: p.list("route_to_keys"),
            route_contact,
            route_contact_end,
            person_word,
            person_prefix,
            unknown,
            tel: tel_s,
            firma,
            label_after,
            label_at,
            label_end,
            label_before,
            phone_ctx,
            tel_mask,
            url_labels,
            sig_tail,
            surname_pos,
            lists,
            sector_w,
            sector_sfx_w,
            p: p.clone(),
            key_cache: RefCell::new(HashMap::new()),
            sector_cache: RefCell::new(HashMap::new()),
            ordinary_cache: RefCell::new(HashMap::new()),
            title_evt_cache: RefCell::new(HashMap::new()),
            rx_cache: RefCell::new(HashMap::new()),
        })
    }

    /// compiled chat pattern by source (many chats share one; the source decides, so this equals `re.compile`)
    pub fn compile_cached(&self, src: &str) -> Result<Rc<Rx>, String> {
        if let Some(r) = self.rx_cache.borrow().get(src) {
            return Ok(r.clone());
        }
        let r = Rc::new(Rx::new(src)?);
        let mut c = self.rx_cache.borrow_mut();
        if c.len() >= 64 {
            c.clear();
        }
        c.insert(src.to_string(), r.clone());
        Ok(r)
    }

    /// `_key`
    pub fn key(&self, s: &str) -> String {
        if let Some(v) = self.key_cache.borrow().get(s) {
            return v.clone();
        }
        let v = key_raw(&self.key_table, s);
        let mut c = self.key_cache.borrow_mut();
        if c.len() >= 1 << 16 {
            c.clear();
        }
        c.insert(s.to_string(), v.clone());
        v
    }

    pub fn key_c(&self, s: &[char]) -> String {
        self.key(&st(s))
    }

    fn fold(&self) -> Fold {
        Fold { fold_i: self.fold_i.clone(), fold_pairs: self.fold_pairs.clone(), to_base: self.to_base.clone(),
               i_any: self.i_any.clone(), i_cap: self.i_cap.clone() }
    }

    /// `_name_regex`
    pub fn name_regex(&self, name: &str, cap: bool) -> String {
        name_regex(&self.fold(), name, cap)
    }

    /// `_first_alt`
    pub fn first_alt(&self, names: &[String]) -> String {
        let f = self.fold();
        first_alt_with(&|c: &str| name_regex(&f, c, false), names)
    }

    fn sector(&self, k: &str) -> (bool, bool) {
        if let Some(v) = self.sector_cache.borrow().get(k) {
            return *v;
        }
        let v = (self.sector_key.full_s(k), self.sector_strong_key.full_s(k));
        self.sector_cache.borrow_mut().insert(k.to_string(), v);
        v
    }

    /// `_is_sector`
    pub fn is_sector(&self, k: &str) -> bool {
        self.sector(k).0
    }

    /// `_is_strong_sector`
    pub fn is_strong_sector(&self, k: &str) -> bool {
        self.sector(k).1
    }

    /// `_web_distinct`
    pub fn web_distinct(&self, k: &str) -> bool {
        let mut rest = self.k.web_strip.sub_lit(k, "");
        for w in &self.web_keys {
            if !w.is_empty() {
                rest = rest.replace(w.as_str(), "");
            }
        }
        !self.web_affix.contains(&rest)
    }

    /// `_concat_forms`
    pub fn concat_forms(&self, name: &str) -> Vec<Vec<String>> {
        let toks: Vec<String> = split_ws(&nfc(name)).iter().map(|t| self.k.not_word.sub_lit(t, ""))
            .filter(|t| !t.is_empty()).collect();
        let mut forms = windows(&toks, 2);
        if toks.len() > 2 {
            let (a, b) = (toks[0].clone(), toks[toks.len() - 1].clone());
            for f in [vec![a.clone(), b.clone()], vec![b, a]] {
                if !forms.contains(&f) && f.iter().all(|t| t.chars().count() >= 2)
                    && f.iter().map(|t| t.chars().count()).sum::<usize>() >= CAT_MIN
                {
                    forms.push(f);
                }
            }
        }
        forms
    }

    /// `_inst`
    pub fn inst(&self, wk: &str) -> bool {
        self.inst_any_k.iter().any(|p| wk.starts_with(p.as_str())) || self.inst_cap_k.contains(wk)
    }

    /// `_inst_word`
    pub fn inst_word(&self, w: &str) -> bool {
        let a = w.split('\'').next().unwrap_or("");
        let b = a.split('’').next().unwrap_or("");
        self.inst(&self.key(b))
    }

    pub fn filler_pfx_hit(&self, k: &str) -> bool {
        self.filler_pfx.iter().any(|p| k.starts_with(p.as_str()))
    }

    /// `_pure_place`
    pub fn pure_place(&self, k: &str) -> bool {
        self.lists.pure.contains(k)
    }

    /// `_route_place`
    pub fn route_place(&self, w: &str) -> bool {
        let k = self.key(w);
        self.lists.p.contains_key(&k) || self.ilan_place.contains(&k)
    }

    /// Is the word `base` (key `k`) a name because of the title after it, though no list has it (issue #40)? Not an ordinary
    /// word, not on the rule's stop list, also with an ending ('müdürün hanımı', 'yemeği hanım yaptı'), and no verb form.
    /// First come the names that look like such a word ('Sakine'); a listed surname is not taken for a word with an ending.
    /// The endings of `ordinary` are no proof here: 'Kristin' and 'Jodi' have them. Before an office title (`office_title`,
    /// issue #49) the words of an office are no names either ('satış müdürü'), nor is the second word of an office of two
    /// words after its first one ('satın alma müdürü'; `prev`: the key of the word before, if it is in the same phrase).
    pub fn name_before_title(&self, base: &str, k: &str, title: &str, prev: Option<&str>) -> bool {
        if BARE_OFF.with(|x| x.get()) || !self.hon_name.full_s(title) {
            return false;
        }
        let office = self.office_title(title);
        if office && (self.hon_name_unit.contains(k) || prev.map_or(false, |p| self.hon_name_unit.contains(&format!("{p} {k}")))) {
            return false;
        }
        if self.hon_name_look.contains(k) {
            return true;
        }
        if self.hon_name_stop.contains(k) || self.ordinary_word(k) {
            return false;
        }
        let w = written(base);
        self.lists.f.contains(k) || !(self.hon_name_verb.fullmatch(&w).is_some() || self.inflected(&w, &self.hon_name_stem)
            || (office && self.inflected(&w, &self.hon_unit_stem)))
    }

    /// A title of `honorific_name` that is no form of address ('müdür'): it can also follow the name of an office.
    pub fn office_title(&self, title: &str) -> bool {
        !self.hon.full_s(title)
    }

    /// Is the word one of `stems` (words of `honorific_name_stop`, as written) with an ending? Tries every place where the
    /// ending may begin.
    fn inflected(&self, c: &[char], stems: &HashSet<String>) -> bool {
        (2..c.len()).filter(|&cut| self.hon_name_ending.match_at(c, cut).is_some()).any(|cut| {
            let mut stem = c[..cut].to_vec();
            if stems.contains(&st(&stem)) {
                return true;
            }
            // a hard last letter is soft before a vowel: 'yemek', 'yemeği'
            match self.hon_name_soft.iter().find(|(soft, _)| *soft == c[cut - 1]) {
                Some((_, hard)) if "aeıioöuü".contains(c[cut]) => {
                    stem[cut - 1] = *hard;
                    stems.contains(&st(&stem))
                }
                _ => false,
            }
        })
    }

    /// The first word of a name that was found in the chat, when it is an everyday word too (issue #9): its key, if the place
    /// is evidence that the word is a person here. `alone`: nothing but a capital or an apostrophe speaks for it; for a very
    /// common word ('Güzel', 'Bilgi') and one that is always capitalised ('Ege', 'Türk') that is not enough.
    pub fn word_person(&self, disp: &str, alone: bool) -> Option<String> {
        if WORDS_OFF.with(|x| x.get()) || !self.lcc {
            return None;
        }
        let words = split_ws(disp);
        let k = self.key(words.first()?);
        let common = alone && words.len() == 1 && (self.ordinary_word(&k) || self.hon_name_stop.contains(&k));
        (self.lists.g.contains(&k) && self.lists.a.contains(&k) && !self.lists.gcap.contains(&k) && !common).then_some(k)
    }

    /// Are these words, alone in a line, a full name (issue #49)? `person`: is this key a name part of a participant? Yes when
    /// none is an everyday word, and one is a known name or all are in no list. An everyday word of the closed lists, also
    /// with an ending, makes the line a heading. A name that is a word too ('Nur', 'Kaya') is neither proof nor obstacle next to
    /// a known name; without one it counts as a name when it is a given name and on none of the lists of everyday words.
    /// `sure`: only a line with a given name of a pack with this rule counts (a chat in several languages: 'Ask Emily Tarvo').
    pub fn name_line(&self, words: &[String], sure: bool, person: &dyn Fn(&str) -> bool) -> bool {
        if LINES_OFF.with(|x| x.get()) || self.line_stop.is_empty() || !words.iter().all(|w| first_upper(w)) {
            return false;
        }
        let (g, f, al) = (&self.lists.g, &self.lists.f, &self.lists.a);
        let (mut known, mut unknown, mut word, mut soft) = (false, false, false, false);
        for (i, w) in words.iter().enumerate() {
            let k = self.key(w);
            let c = written(w);
            let listed = g.contains(&k) || f.contains(&k);
            let heading = self.hon_name_unit.contains(&k) || self.line_stop.contains(&k);
            let everyday = heading || self.ordinary_word(&k) || self.hon_name_stop.contains(&k);
            if person(&k) {
                // 'Velko Tarvo' belongs to the participant Velko: the join rule masks it
                if words.len() == 2 {
                    return false;
                }
                known |= !sure;
                unknown = true;
            } else if al.contains(&k) {
                word |= everyday || !g.contains(&k);
            } else if listed && !self.ordinary_word(&k) {
                // 'Çoban', 'Terzi': a surname and a job
                if everyday {
                    word = true;
                } else if sure && (!g.contains(&k) || self.lists.gcap.contains(&k)) {
                    unknown = true;
                } else {
                    known = true;
                }
            } else if self.hon_name_look.contains(&k) && !heading {
                unknown = true;
            } else if everyday || self.hon_name_verb.fullmatch(&c).is_some()
                || [&self.hon_name_stem, &self.hon_unit_stem, &self.line_stop_stem].iter().any(|s| self.inflected(&c, s))
            {
                return false;
            } else {
                unknown = true;
                // only the ending says that it is no name: a surname after a given name may have it
                soft |= self.ordinary(&k) && !(i > 0 && g.contains(&self.key(&words[0])) && !al.contains(&self.key(&words[0])));
            }
        }
        !soft && (known || (!sure && unknown && !word))
    }

    /// Do the rules of issue #5 apply? They belong to the packs that write names with a capital (English).
    pub fn cap_rules(&self) -> bool {
        self.lists.cap && !CAP_OFF.with(|x| x.get())
    }

    /// A word that no list has, neither as a name nor as an ordinary word or a place, also not as the plural of a word.
    pub fn unlisted(&self, k: &str) -> bool {
        let l = &self.lists;
        !(l.g.contains(k) || l.f.contains(k) || l.a.contains(k) || l.c.contains(k) || l.p.contains_key(k) || self.ordinary_word(k)
            || k.strip_suffix('s').map_or(false, |x| l.c.contains(x)))
    }

    /// `_ordinary`
    pub fn ordinary(&self, k: &str) -> bool {
        if let Some(v) = self.ordinary_cache.borrow().get(k) {
            return *v;
        }
        let v = self.ordinary_raw(k);
        self.ordinary_cache.borrow_mut().insert(k.to_string(), v);
        v
    }

    /// The part of `ordinary` that the word lists decide, without its endings.
    fn ordinary_word(&self, k: &str) -> bool {
        self.ord_w.contains(k) || self.hon_stop.contains(k) || self.filler.contains(k) || self.filler_pfx_hit(k)
            || self.contact.contains(k) || self.legal_k.contains(k) || self.takvim.contains(k) || self.capword.contains(k)
            || self.sayin_stop.contains(k) || self.hon.full_s(k) || self.inst(k) || self.is_sector(k)
            || self.lists.ilan.contains(k) || self.pure_place(k)
    }

    fn ordinary_raw(&self, k: &str) -> bool {
        if self.ordinary_word(k) {
            return true;
        }
        if self.lists.g.contains(k) || self.lists.f.contains(k) {
            return false;
        }
        match self.ord_sfx.search(&cv(k)) {
            Some(m) => m.start() >= 2,
            None => false,
        }
    }

    /// Pattern sources by Python name (drift check against wa2md.py: core/tools, see NOTES-port.md).
    pub fn sources(&self) -> Vec<(&'static str, String)> {
        let k = &self.k;
        let mut v: Vec<(&'static str, String)> = vec![
            ("INVISIBLE", k.invisible.src.clone()), ("_DASH_RX", k.dash_rx.src.clone()),
            ("_COMPOUND_SURNAME", k.compound_surname.src.clone()), ("_INITIAL_BEFORE", k.initial_before.src.clone()),
            ("_HANDLE", k.handle.src.clone()), ("_URL_Q", k.url_q.src.clone()), ("_SECRET", k.secret.src.clone()),
            ("_RANDOM", k.random.src.clone()), ("_BEARER", k.bearer.src.clone()), ("_WA_MEDIA", k.wa_media.src.clone()),
            ("_QUOTED", k.quoted.src.clone()), ("_WORD", k.word.src.clone()), ("_APOS", k.apos.src.clone()),
            ("_GAP_INI", k.gap_ini.src.clone()), ("_LM_NEXT", k.lm_next.src.clone()), ("_FIRM_PREV", k.firm_prev.src.clone()),
            ("_JOIN_GAP", k.join_gap.src.clone()), ("_GAP_WS", k.gap_ws.src.clone()), ("_PHONE_Q", k.phone_q.src.clone()),
            ("_CTX_GAP_AFTER", k.ctx_gap_after.src.clone()), ("_CTX_GAP_BEFORE", k.ctx_gap_before.src.clone()),
            ("_COLON", k.colon.src.clone()), ("_HWS", k.hws.src.clone()), ("_ALNUM", k.alnum.src.clone()),
            ("_ROUTE_PRE", k.route_pre.src.clone()), ("_ROUTE_POST", k.route_post.src.clone()),
            ("_TITLE_LINE", k.title_line.src.clone()), ("_EMAIL", k.email.src.clone()),
            ("_SOCIAL", social()), ("_WAME", WAME.to_string()), ("_IBAN_ANY", IBAN_ANY.to_string()),
        ];
        let mut add = |n: &'static str, r: &Rx| v.push((n, r.src.clone()));
        add("ATTACH_ANDROID", &self.attach_android);
        add("ATTACH_IOS", &self.attach_ios);
        add("OMITTED", &self.omitted);
        add("_PHONE_RX", &self.phone_rx);
        add("_SECTOR_KEY", &self.sector_key);
        add("_SECTOR_STRONG_KEY", &self.sector_strong_key);
        add("_WEB_SQ", &self.web_sq);
        add("_WEB_STRONG", &self.web_strong);
        add("_WEB_RX", &self.web_rx);
        add("_WEB_Q", &self.web_q);
        add("_KW_RX", &self.kw_rx);
        add("_KW_END", &self.kw_end);
        add("_KW_ANY", &self.kw_any);
        add("_OTP_KW", &self.otp_kw);
        add("_OTP_NUM", &self.otp_num);
        add("_OTP_SHORT", &self.otp_short);
        add("_NOT_SECRET", &self.not_secret);
        add("_CODE_CTX", &self.code_ctx);
        add("_SUBJECT", &self.subject);
        add("_SYS_SPLIT", &self.sys_split);
        add("_SYS_BAD", &self.sys_bad);
        add("_SYS_NOTICE", &self.sys_notice);
        add("_GROUP_EVT", &self.group_evt);
        add("_GRP_WEAK", &self.grp_weak);
        add("_NAME_SFX_STRIP", &self.name_sfx_strip);
        if let Some(r) = &self.sign_off {
            add("_SIGN_OFF", r);
        }
        add("_SIGN_ALONE", &self.sign_alone);
        add("_SIGN_LONE", &self.sign_lone);
        add("_HON", &self.hon);
        add("_HON_ORG", &self.hon_org);
        add("_INST_ANY", &self.inst_any);
        add("_INST_CAP", &self.inst_cap);
        add("_LM_HZ", &self.lm_hz);
        add("_SURNAME_SFX", &self.surname_sfx);
        add("_NOT_NAME_SFX", &self.not_name_sfx);
        add("_ORG_UNIT", &self.org_unit);
        add("_ORD_SFX", &self.ord_sfx);
        add("_CONTACT_FIELD", &self.contact_field);
        add("_LEGAL_GLUED", &self.legal_glued);
        add("_AS", &self.as_);
        add("_AS_Q", &self.as_q);
        add("_FIRM_TAIL", &self.firm_tail);
        add("_FIRM_HYPH", &self.firm_hyph);
        add("_HON_SG", &self.hon_sg);
        add("_ROUTE_LOAD", &self.route_load);
        add("_ROUTE_FROM", &self.route_from);
        add("_ROUTE_TO", &self.route_to);
        add("_ROUTE_CONTACT", &self.route_contact);
        add("_ROUTE_CONTACT_END", &self.route_contact_end);
        add("_LABEL_AFTER", &self.label_after);
        add("_LABEL_AT", &self.label_at);
        add("_LABEL_END", &self.label_end);
        add("_LABEL_BEFORE", &self.label_before);
        add("_PHONE_CTX", &self.phone_ctx);
        add("_TEL_MASK", &self.tel_mask);
        add("_SIG_TAIL", &self.sig_tail);
        add("_SURNAME_POS", &self.surname_pos);
        v.push(("_SFX_RX", self.sfx_rx.clone()));
        v.push(("_URL_LABELS", self.url_labels.clone()));
        v.push(("_IBAN", self.iban.clone()));
        v.push(("_TCKN", self.tckn.clone()));
        v.push(("_PLAKA", self.plaka.clone()));
        for (i, r) in self.sys_patterns.iter().enumerate() {
            v.push(("_SYS_PATTERNS", format!("{i}:{}", r.src)));
        }
        for (i, r) in self.grp_only.iter().enumerate() {
            v.push(("_GRP_ONLY", format!("{i}:{}", r.src)));
        }
        v
    }
}
