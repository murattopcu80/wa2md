//! The plain form of a text (issue #37): what a reader sees when characters that show nothing (zero-width characters,
//! soft hyphen, direction marks), combining marks and look-alike letters (`𝐀`, `Ａ`, `ⓐ`) stand inside its words. The plain
//! form is only compared: the engine masks a text in both forms and unites the masks (`unite`), the leak check counts in
//! both forms. The text itself keeps its characters, so emoji sequences stay as they are.

use crate::uni;
use unicode_normalization::UnicodeNormalization;

/// How a letter with combining marks is read: `Composed` (`o` + diaeresis = `ö`) or `Bare` (the letter alone).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Form {
    Composed,
    Bare,
}

pub const FORMS: [Form; 2] = [Form::Composed, Form::Bare];

/// A text in plain form; `at[i]` is the position in the original of the character that gave character i.
pub struct Plain {
    pub c: Vec<char>,
    pub at: Vec<usize>,
}

/// Characters that show nothing
pub fn is_hidden(c: char) -> bool {
    matches!(c as u32, 0xAD | 0x34F | 0x61C | 0x115F | 0x1160 | 0x17B4 | 0x17B5 | 0x180B..=0x180F | 0x200B..=0x200F
        | 0x202A..=0x202E | 0x2060..=0x206F | 0x3164 | 0xFE00..=0xFE0F | 0xFEFF | 0xFFA0 | 0xFFF9..=0xFFFB
        | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A | 0xE0000..=0xE0FFF)
}

/// Combining marks that belong to no writing system of their own (the marks of Arabic, Hebrew or Indic words stay)
pub fn is_mark(c: char) -> bool {
    matches!(c as u32, 0x300..=0x34E | 0x350..=0x36F | 0x483..=0x489 | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
}

/// The letters and digits a look-alike stands for (NFKC); `²`, `³`, `¹`, `ª`, `º` are ordinary text.
fn look_alike(c: char) -> Option<Vec<char>> {
    let u = c as u32;
    if u < 0x132 {
        return None;
    }
    let width = matches!(u, 0xFF01..=0xFF5E | 0xFE50..=0xFE6B);
    if !width && !uni::is_alnum(c) && !matches!(u, 0x2460..=0x24FF | 0x1F100..=0x1F16B) {
        return None;
    }
    let n: Vec<char> = std::iter::once(c).nfkc().collect();
    if n.len() == 1 && n[0] == c || !width && !n.iter().all(|x| uni::is_alnum(*x)) {
        return None;
    }
    Some(n)
}

/// The plain form of a text, or None when it is the text itself (`Bare`: also when it is the same as `Composed`).
pub fn plain(s: &[char], form: Form) -> Option<Plain> {
    if !s.iter().any(|c| (*c as u32) >= 0xAD && (is_hidden(*c) || is_mark(*c) || look_alike(*c).is_some())) {
        return None;
    }
    if form == Form::Bare && !s.iter().any(|c| is_mark(*c)) {
        return None;
    }
    let wordy = |x: Option<char>| x.map_or(false, |x| uni::is_alnum(x) || is_mark(x));
    let texty = |x: Option<char>| x.map_or(true, |x| x.is_ascii() || uni::is_alnum(x) || is_mark(x) || uni::is_space(x));
    let mut p = Plain { c: Vec::with_capacity(s.len()), at: Vec::with_capacity(s.len()) };
    let mut left: Option<char> = None;      // the last character that is not hidden
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        if is_hidden(c) {
            let mut j = i;
            while j < s.len() && is_hidden(s[j]) {
                j += 1;
            }
            let right = s.get(j).copied();
            // inside or next to a word it goes; between two emoji it is part of the emoji
            if !(texty(left) && texty(right) && (wordy(left) || wordy(right))) {
                for k in i..j {
                    p.c.push(s[k]);
                    p.at.push(k);
                }
            }
            i = j;
            continue;
        }
        left = Some(c);
        if is_mark(c) {
            // a mark after a letter or digit joins it or goes; after anything else (an emoji) it stays
            match p.c.last().copied().filter(|b| uni::is_alnum(*b)) {
                Some(b) if form == Form::Composed => {
                    let mut n = [b, c].into_iter().nfc();
                    if let (Some(x), None) = (n.next(), n.next()) {
                        *p.c.last_mut().unwrap() = x;
                    }
                }
                Some(_) => {}
                None => {
                    p.c.push(c);
                    p.at.push(i);
                }
            }
        } else {
            match look_alike(c) {
                Some(n) => for x in n {
                    p.c.push(x);
                    p.at.push(i);
                },
                None => {
                    p.c.push(c);
                    p.at.push(i);
                }
            }
        }
        i += 1;
    }
    if p.c == s { None } else { Some(p) }
}

/// `plain` of a string, as a string
pub fn plain_str(s: &str, form: Form) -> Option<String> {
    if s.is_ascii() {
        return None;
    }
    plain(&s.chars().collect::<Vec<char>>(), form).map(|p| p.c.into_iter().collect())
}

/// The place in the original (`s`) of characters a..b of its plain form, with the marks that follow the last one
pub fn origin(s: &[char], p: &Plain, a: usize, b: usize) -> (usize, usize) {
    if a >= b {
        let x = p.at.get(a).copied().unwrap_or(s.len());
        return (x, x);
    }
    let mut end = p.at[b - 1] + 1;
    let mut j = end;
    while j < s.len() && (is_mark(s[j]) || is_hidden(s[j])) {
        j += 1;
        if is_mark(s[j - 1]) {
            end = j;
        }
    }
    (p.at[a], end)
}

/// One place of a text that masking replaced
#[derive(Clone, Debug, PartialEq)]
pub struct Sub {
    pub st: usize,
    pub en: usize,
    pub to: Vec<char>,
}

/// A piece of a text: (start, end, is it a label)
type Token = (usize, usize, bool);

/// runs of letters, runs of digits, labels and single other characters. A label is `[...]` or a label word with its number
/// (`Kişi 12`, `Kişi-12`, `Kişi ?`), also at the end of a run of letters (`selamKişi-1`).
fn tokens(c: &[char], words: &[Vec<char>]) -> Vec<Token> {
    let digit = |x: char| uni::is_decimal(x);
    let letter = |x: char| !digit(x) && ((uni::is_alnum(x) && !is_hidden(x)) || x == '_' || is_mark(x));
    let run = |from: usize, of: &dyn Fn(char) -> bool| c[from..].iter().position(|x| !of(*x)).map_or(c.len(), |n| from + n);
    let (mut out, mut i) = (Vec::new(), 0);
    while i < c.len() {
        let (mut j, mut label) = (i + 1, false);
        if letter(c[i]) {
            j = run(i, &letter);
            let k = match c.get(j) {
                Some(' ' | '-') if c.get(j + 1) == Some(&'?') => j + 2,
                Some(' ' | '-') => run(j + 1, &digit),
                _ => 0,
            };
            if let Some(w) = words.iter().find(|w| k > j + 1 && !w.is_empty() && c[i..j].ends_with(w)) {
                if j - i > w.len() {
                    out.push((i, j - w.len(), false));
                    i = j - w.len();
                }
                (j, label) = (k, true);
            }
        } else if digit(c[i]) {
            j = run(i, &digit);
        } else if c[i] == '[' {
            let k = run(j, &|x| !matches!(x, '[' | ']' | '\n'));
            if k - i < 60 && c.get(k) == Some(&']') {
                (j, label) = (k + 1, true);
            }
        }
        out.push((i, j, label));
        i = j;
    }
    out
}

/// The place `st..en` of `s` with its replacement, without the text of `s` that a pass kept at its two ends (`Yılmaz0500…`
/// -> `Yılmaz[telefon]`). A word of `s` left inside the replacement is taken out: a replacement never shows the text it
/// stands for.
fn mask_only(s: &[char], mut st: usize, mut en: usize, out: &[char], to: &[Token]) -> Sub {
    let (mut a, mut b) = (0, to.len());
    while a < b && !to[a].2 && s[st..en].starts_with(&out[to[a].0..to[a].1]) {
        st += to[a].1 - to[a].0;
        a += 1;
    }
    while a < b && !to[b - 1].2 && s[st..en].ends_with(&out[to[b - 1].0..to[b - 1].1]) {
        en -= to[b - 1].1 - to[b - 1].0;
        b -= 1;
    }
    let shown = |t: &[char]| t.len() > 1 && s[st..en].windows(t.len()).any(|w| w == t);
    let to = to[a..b].iter().filter(|t| t.2 || !shown(&out[t.0..t.1])).flat_map(|t| out[t.0..t.1].iter().copied()).collect();
    Sub { st, en, to }
}

/// More replaced tokens than this are not compared (`subs` answers None).
const MAX_EDITS: usize = 1500;

/// The places where `out` differs from `s`, token by token (Myers' shortest edit script): `out` is `s` with these places
/// replaced. `words`: the words of the numbered labels. None: too many places.
pub fn subs(s: &[char], out: &[char], words: &[Vec<char>]) -> Option<Vec<Sub>> {
    let (ts, to) = (tokens(s, words), tokens(out, words));
    let same = |i: usize, j: usize| s[ts[i].0..ts[i].1] == out[to[j].0..to[j].1];
    let (n, m) = (ts.len() as isize, to.len() as isize);
    // forward pass: v[k] = the furthest i on diagonal k = i - j; `trace` keeps v of every number of edits
    let max = MAX_EDITS.min((n + m) as usize);
    let off = max as isize + 1;
    let mut v = vec![0isize; 2 * max + 3];
    let mut trace: Vec<Vec<isize>> = Vec::new();
    let mut found = None;
    'search: for d in 0..=max as isize {
        trace.push(v[(off - d - 1) as usize..=(off + d + 1) as usize].to_vec());
        for k in (-d..=d).step_by(2) {
            let down = k == -d || (k != d && v[(off + k - 1) as usize] < v[(off + k + 1) as usize]);
            let mut i = if down { v[(off + k + 1) as usize] } else { v[(off + k - 1) as usize] + 1 };
            let mut j = i - k;
            while i < n && j < m && same(i as usize, j as usize) {
                i += 1;
                j += 1;
            }
            v[(off + k) as usize] = i;
            if i >= n && j >= m {
                found = Some(d);
                break 'search;
            }
        }
    }
    // back through the trace: the pairs of equal tokens
    let mut kept: Vec<(usize, usize)> = Vec::new();
    let (mut i, mut j) = (n, m);
    for d in (0..=found?).rev() {
        let t = &trace[d as usize];
        let at = |k: isize| t[(k + d + 1) as usize];
        let k = i - j;
        let down = k == -d || (k != d && at(k - 1) < at(k + 1));
        let pi = if d == 0 { 0 } else if down { at(k + 1) } else { at(k - 1) };
        let pj = if d == 0 { 0 } else { pi - if down { k + 1 } else { k - 1 } };
        let (si, sj) = if d == 0 { (0, 0) } else if down { (pi, pj + 1) } else { (pi + 1, pj) };
        while i > si && j > sj {
            i -= 1;
            j -= 1;
            kept.push((i as usize, j as usize));
        }
        (i, j) = (pi, pj);
    }
    kept.reverse();
    kept.push((ts.len(), to.len()));
    let start = |t: &[Token], x: usize, len: usize| t.get(x).map_or(len, |p| p.0);
    let (mut r, mut pi, mut pj) = (Vec::new(), 0, 0);
    for (i, j) in kept {
        if i > pi || j > pj {
            r.push([pi, i, pj, j]);
        }
        (pi, pj) = (i + 1, j + 1);
    }
    // Equal scripts differ in which of several equal tokens they keep: in `Naime Xandor geldi` -> `Kişi 1 geldi` the first
    // or the second space. A hunk that only removes or only adds is moved to a neighbour it can reach, so that one
    // label stands for the whole name.
    let (st, ot) = (|i: usize| &s[ts[i].0..ts[i].1], |j: usize| &out[to[j].0..to[j].1]);
    let mut h = 0;
    while h < r.len() {
        let [i0, i1, j0, j1] = r[h];
        if (i0 == i1) == (j0 == j1) {
            h += 1;
            continue;
        }
        // the token at `a` equals the one at `b`, on the side that the hunk changes
        let eq = |a: usize, b: usize| if j0 == j1 { st(i0 + a) == st(i0 + b) } else { ot(j0 + a) == ot(j0 + b) };
        let back = |a: usize, b: usize| if j0 == j1 { st(i0 - a) == st(i1 - b) } else { ot(j0 - a) == ot(j1 - b) };
        let len = (i1 - i0) + (j1 - j0);
        if h > 0 {
            let gap = i0 - r[h - 1][1];
            if (1..=gap).all(|k| back(k, k)) {
                r[h - 1] = [r[h - 1][0], i1 - gap, r[h - 1][2], j1 - gap];
                r.remove(h);
                h -= 1;
                continue;
            }
        }
        if h + 1 < r.len() {
            let gap = r[h + 1][0] - i1;
            if (0..gap).all(|k| eq(k, len + k)) {
                r[h + 1] = [i0 + gap, r[h + 1][1], j0 + gap, r[h + 1][3]];
                r.remove(h);
                continue;
            }
        }
        h += 1;
    }
    Some(r.into_iter().map(|[i0, i1, j0, j1]| mask_only(s, start(&ts, i0, s.len()), start(&ts, i1, s.len()), out, &to[j0..j1]))
        .filter(|x| x.en > x.st || !x.to.is_empty()).collect())
}

/// `s` with all places replaced; places that overlap are one, with the replacement of the longest.
pub fn unite(s: &[char], mut all: Vec<Sub>) -> Vec<char> {
    all.sort_by_key(|x| (x.st, std::cmp::Reverse(x.en)));
    let mut one: Vec<(Sub, usize)> = Vec::new();
    for x in all {
        let n = x.en - x.st;
        match one.last_mut() {
            Some((y, len)) if x.st < y.en || (x.st == y.st && x.en == y.en) => {
                y.en = y.en.max(x.en);
                if (n > *len && !x.to.is_empty()) || y.to.is_empty() {
                    (y.to, *len) = (x.to, n);
                }
            }
            _ => one.push((x, n)),
        }
    }
    let (mut out, mut pos) = (Vec::with_capacity(s.len()), 0);
    for (x, _) in one {
        out.extend_from_slice(&s[pos..x.st]);
        out.extend(x.to);
        pos = x.en;
    }
    out.extend_from_slice(&s[pos..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cv(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    fn st(c: &[char]) -> String {
        c.iter().collect()
    }

    fn form(s: &str, f: Form) -> Option<String> {
        plain_str(s, f)
    }

    #[test]
    fn plain_forms() {
        for c in ['\u{ad}', '\u{200b}', '\u{200c}', '\u{200d}', '\u{200e}', '\u{2060}', '\u{feff}', '\u{202a}', '\u{3164}'] {
            assert_eq!(form(&format!("Xan{c}dor geldi"), Form::Composed).as_deref(), Some("Xandor geldi"), "{:x}", c as u32);
            assert_eq!(form(&format!("Xan{c}dor geldi"), Form::Bare), None);
        }
        assert_eq!(form("O\u{308}zkan", Form::Composed).as_deref(), Some("Özkan"));
        assert_eq!(form("Xa\u{335}ndo\u{300}r", Form::Bare).as_deref(), Some("Xandor"));
        assert_eq!(form("Xa\u{335}ndor", Form::Composed).as_deref(), Some("Xandor"));
        assert_eq!(form("𝐗𝐚𝐧𝐝𝐨𝐫 Ｘａｎｄｏｒ ⓧⓐⓝⓓⓞⓡ １２", Form::Composed).as_deref(), Some("Xandor Xandor xandor 12"));
        // ordinary text and emoji sequences are their own plain form
        for s in ["Işık, İğdır… 5 m² “tamam” – 1½ №5 ™", "👨\u{200d}👩\u{200d}👧 geldi", "tamam ❤\u{fe0f} geldi", "🏴\u{e0067}\u{e0062}\u{e007f}",
                  "\u{0641}\u{064e}\u{0631}", "naïve café"] {
            assert_eq!(form(s, Form::Composed), None, "{s}");
            assert_eq!(form(s, Form::Bare), None, "{s}");
        }
        let s = cv("a\u{200b}b o\u{308}\u{301} c");
        let p = plain(&s, Form::Bare).unwrap();
        assert_eq!((st(&p.c), origin(&s, &p, 0, 2), origin(&s, &p, 3, 4)), ("ab o c".to_string(), (0, 3), (4, 7)));
    }

    #[test]
    fn subs_and_unite() {
        let s = cv("Ali geldi, Ali ve Veli gitti");
        let o = cv("Kişi 1 geldi, Kişi 1 ve Kişi 2 gitti");
        let subs = |a: &[char], b: &[char]| subs(a, b, &[cv("Kişi"), cv("Sohbet")]);
        let d = subs(&s, &o).unwrap();
        assert_eq!(d.len(), 3);
        assert_eq!(st(&unite(&s, d)), st(&o));
        assert_eq!(subs(&s, &s).unwrap(), vec![]);
        assert_eq!(st(&unite(&s, subs(&s, &cv("")).unwrap())), "");
        assert_eq!(subs(&cv(""), &cv("")).unwrap(), vec![]);
        // one label for a name of two words: one place, whichever space the script keeps
        for (a, b, n) in [("Naime Xandor geldi", "Kişi 1 geldi", 1), ("dün Naime Xandor ile Orhan", "dün Kişi 1 ile Kişi 2", 2),
                          ("a Naime Xandor Vexlar b", "a Kişi 1 b", 1)] {
            let d = subs(&cv(a), &cv(b)).unwrap();
            assert_eq!((d.len(), st(&d[0].to)), (n, "Kişi 1".to_string()), "{a}: {d:?}");
        }
        // what a pass kept inside a word is no part of the place
        let d = subs(&cv("Mehmet Yılmaz0500 000 00 00geldi"), &cv("Mehmet Yılmaz[telefon]geldi")).unwrap();
        assert_eq!(d, vec![Sub { st: 13, en: 27, to: cv("[telefon]") }]);
        let d = subs(&cv("KestelAradı"), &cv("Kişi 2'Aradı")).unwrap();
        assert_eq!(d, vec![Sub { st: 0, en: 6, to: cv("Kişi 2'") }]);
        let d = subs(&cv("Kestelaliveli dün"), &cv("KestelKişi-1 dün")).unwrap();
        assert_eq!(d, vec![Sub { st: 6, en: 13, to: cv("Kişi-1") }]);
        let d = subs(&cv("xandorDenemeGrubu"), &cv("xandorSohbet-1")).unwrap();
        assert_eq!(d, vec![Sub { st: 6, en: 17, to: cv("Sohbet-1") }]);
        assert_eq!(subs(&cv("XandorVexlarXandor"), &cv("[1]Vexlar[2]")).unwrap(), vec![Sub { st: 0, en: 18, to: cv("[1][2]") }]);
        // the longer of two places that overlap gives the replacement
        let x = |st: usize, en: usize, to: &str| Sub { st, en, to: cv(to) };
        assert_eq!(st(&unite(&cv("abc def ghi"), vec![x(4, 7, "[2]"), x(0, 7, "[1]"), x(8, 11, "[3]")])), "[1] [3]");
        // the result of the edit script is always the other text
        let words = [",", ";", "[K 1]", " ", "\n", "!", "."];
        let mut seed = 7u32;
        let mut text = |n: usize| -> Vec<char> {
            (0..n).flat_map(|_| {
                seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
                words[(seed >> 16) as usize % words.len()].chars().collect::<Vec<char>>()
            }).collect()
        };
        for n in 0..200 {
            let (a, b) = (text(n % 23), text((n * 7) % 19));
            assert_eq!(st(&unite(&a, subs(&a, &b).unwrap())), st(&b));
        }
    }
}
