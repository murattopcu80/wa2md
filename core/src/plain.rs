//! The plain form of a text (issue #37): what a reader sees when characters that show nothing (zero-width characters,
//! soft hyphen, direction marks), combining marks and look-alike letters (`𝐀`, `Ａ`, `ⓐ`) stand inside its words. The plain
//! form is only compared: the engine masks a text in both forms and unites the masks (`unite`), the leak check counts in
//! both forms. The text itself keeps its characters, so emoji sequences stay as they are.

use crate::uni;
use unicode_normalization::char::is_combining_mark;
use unicode_normalization::UnicodeNormalization;

/// How a letter with combining marks is read: `Composed` (`o` + diaeresis = `ö`; a mark that does not compose is left out) or
/// `Bare` (the letter alone; also the other letters of that word, so `O` + diaeresis + `zve` + grave + `x` is `Ozvex`).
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

/// Combining marks
pub fn is_mark(c: char) -> bool {
    !c.is_ascii() && !is_hidden(c) && is_combining_mark(c)
}

/// A character of a word as the leak check of the tab round clears one (crate::tab) and as the rule for typed surnames
/// takes one (issue #58): combining marks and invisible characters belong to the word they stand in.
pub fn word(x: char) -> bool {
    uni::is_alnum(x) || x == '_' || (!x.is_ascii() && uni::is_case_ignorable(x) && !matches!(x, '\u{2018}' | '\u{2019}' | '\u{b7}'))
}

/// The whole word around `a..b` of `s`: as it is written and as it is read in each of `forms` (the plain forms of `s`), so
/// with the look-alike letters and digits glued to it. This is what the leak check clears around a name.
pub fn word_around(s: &[char], forms: &[Plain], a: usize, b: usize) -> (usize, usize) {
    let grow = |c: &[char], mut x: usize, mut y: usize| {
        while x > 0 && word(c[x - 1]) {
            x -= 1;
        }
        while y < c.len() && word(c[y]) {
            y += 1;
        }
        (x, y)
    };
    let (mut a, mut b) = (a, b);
    loop {
        let (mut x, mut y) = grow(s, a, b);
        for p in forms {
            let (i, j) = (p.at.partition_point(|k| *k < x), p.at.partition_point(|k| *k < y));
            if i < j {
                let (i, j) = grow(&p.c, i, j);
                let (st, en) = origin(s, p, i, j);
                (x, y) = (x.min(st), y.max(en));
            }
        }
        if (x, y) == (a, b) {
            return (a, b);
        }
        (a, b) = (x, y);
    }
}

/// Letters and digits that take no mark of their own (Latin, Greek, Cyrillic, Armenian): a mark that does not compose with
/// one of them is decoration. In other scripts (Arabic, Hebrew, Indic, Thai) marks and joiners are part of the spelling.
fn takes_no_mark(c: char) -> bool {
    uni::is_alnum(c) && (matches!(c as u32, 0..=0x58F | 0x1E00..=0x1FFF | 0x2C60..=0x2C7F | 0xA720..=0xA7FF) || !uni::is_alpha(c))
}

/// Scripts in which ZWNJ and ZWJ are part of the spelling
fn joins(c: char) -> bool {
    matches!(c as u32, 0x590..=0x109F | 0x1780..=0x18AF)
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

/// The letters of a name alone, every mark left out (`Özvex` -> `Ozvex`)
pub fn bare_name(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let p = plain(&c, Form::Composed).map_or(c, |p| p.c);
    p.into_iter().map(bare).collect()
}

/// A letter without its marks
fn bare(c: char) -> char {
    if c.is_ascii() || !takes_no_mark(c) {
        return c;
    }
    let mut n = std::iter::once(c).nfd();
    match (n.next(), n.next()) {
        (Some(b), Some(_)) if takes_no_mark(b) => b,
        _ => c,
    }
}

/// The plain form of a text, or None when it is the text itself. `Bare` differs from `Composed` only in the words that
/// hold a mark as a character of its own: all letters of such a word are without marks. None too when there is none.
pub fn plain(s: &[char], form: Form) -> Option<Plain> {
    read(s, form, false)
}

/// The `Bare` form of a text as it is read when ANOTHER text read with it holds a word with letters and a mark of its
/// own: what `plain(.., Form::Bare)` gives for this text inside any longer text that has such a word behind a line
/// break (the test `bare_among_marks_is_the_bare_form_inside_a_text_with_a_mark`). `plain` decides from the whole text
/// whether the `Bare` form exists (`spelled_out`), so the reading of a word with a mark on a DIGIT (a keycap glued to
/// it, `Özvex1` + U+0301) depends on what else the text holds; this form does not. None when it is the text itself.
/// Used by the web round where it leaves more messages out (crate::tab, `leak_count_read`): what is left of a round
/// is read as the round was.
pub fn bare_among_marks(s: &[char]) -> Option<Plain> {
    read(s, Form::Bare, true)
}

/// `bare_among_marks` of a string, as a string
pub fn bare_among_marks_str(s: &str) -> Option<String> {
    if s.is_ascii() {
        return None;
    }
    bare_among_marks(&s.chars().collect::<Vec<char>>()).map(|p| p.c.into_iter().collect())
}

/// `plain`; with `among_marks` the `Bare` form does not ask whether this text holds a mark on a letter (`bare_among_marks`).
fn read(s: &[char], form: Form, among_marks: bool) -> Option<Plain> {
    if !s.iter().any(|c| (*c as u32) >= 0xAD && (is_hidden(*c) || is_mark(*c) || look_alike(*c).is_some())) {
        return None;
    }
    if form == Form::Bare && !among_marks && !s.iter().any(|c| is_mark(*c)) {
        return None;
    }
    // look-alikes first: what stands next to a hidden character is judged as it is read
    let mut r: Vec<(char, usize)> = Vec::with_capacity(s.len());
    for (i, c) in s.iter().enumerate() {
        match look_alike(*c) {
            Some(n) => r.extend(n.into_iter().map(|x| (x, i))),
            None => r.push((*c, i)),
        }
    }
    // a keycap emoji on its own (`1` + VS16 + U+20E3) is no word; a number written with keycaps is. One pass over the text:
    // a run of these characters can be as long as a message.
    let part = |x: char| matches!(x, '\u{fe0f}' | '\u{20e3}');
    let alone = |x: Option<&(char, usize)>| x.map_or(true, |x| !uni::is_alnum(x.0) && !is_mark(x.0) && !is_hidden(x.0));
    let mut keycap = vec![false; r.len()];
    let mut b = 0;
    while b < r.len() {
        let a = b;
        b += 1;
        if part(r[a].0) {
            continue;
        }
        let mut key = false;
        while b < r.len() && part(r[b].0) {
            key |= r[b].0 == '\u{20e3}';
            b += 1;
        }
        if key && matches!(r[a].0, '0'..='9' | '#' | '*') && alone(a.checked_sub(1).and_then(|k| r.get(k))) && alone(r.get(b)) {
            keycap[a + 1..b].fill(true);
        }
    }
    let wordy = |x: Option<char>| x.map_or(false, |x| uni::is_alnum(x) || is_mark(x));
    let texty = |x: Option<char>| x.map_or(true, |x| x.is_ascii() || uni::is_alnum(x) || is_mark(x) || uni::is_space(x));
    let mut p = Plain { c: Vec::with_capacity(r.len()), at: Vec::with_capacity(r.len()) };
    let mut left: Option<char> = None;      // the last character that is not hidden
    let mut word = 0;                       // where the word that is being written starts in p.c
    let mut marked = false;                 // it holds a mark as a character of its own
    let mut spelled_out = false;            // a word with letters holds one: `Bare` can differ from `Composed`
    let mut i = 0;
    while i <= r.len() {
        if i == r.len() || !(uni::is_alnum(r[i].0) || is_mark(r[i].0) || is_hidden(r[i].0)) {
            if marked && form == Form::Bare {
                for x in &mut p.c[word..] {
                    *x = bare(*x);
                }
            }
            marked = false;
            word = p.c.len() + 1;
            if i == r.len() {
                break;
            }
        }
        let (c, at) = r[i];
        if keycap[i] {
            left = Some(c);
            p.c.push(c);
            p.at.push(at);
            i += 1;
            continue;
        }
        if is_hidden(c) {
            let mut j = i;
            while j < r.len() && is_hidden(r[j].0) {
                j += 1;
            }
            let right = r.get(j).map(|x| x.0);
            // inside or next to a word it goes; between two emoji, and as a joiner of a script that spells with it, it stays
            let spelled = r[i..j].iter().all(|x| matches!(x.0, '\u{200c}' | '\u{200d}'))
                && left.map_or(false, joins) && right.map_or(false, joins);
            if spelled || !(texty(left) && texty(right) && (wordy(left) || wordy(right))) {
                for x in &r[i..j] {
                    p.c.push(x.0);
                    p.at.push(x.1);
                }
            }
            i = j;
            continue;
        }
        left = Some(c);
        i += 1;
        if is_mark(c) {
            if let Some(b) = p.c.last().copied().filter(|b| takes_no_mark(*b)) {
                marked = true;
                spelled_out |= uni::is_alpha(b);
                // it joins its letter, or goes
                let mut n = [b, c].into_iter().nfc();
                if let (Some(x), None) = (n.next(), n.next()) {
                    *p.c.last_mut().unwrap() = x;
                }
                continue;
            }
        }
        p.c.push(c);
        p.at.push(at);
    }
    if p.c == s || (form == Form::Bare && !among_marks && !spelled_out) { None } else { Some(p) }
}

/// A text as the reader of `form` gets it: `Bare` is `Composed` in a text without marks. None when it is the text itself.
pub fn reading(s: &[char], form: Form) -> Option<Plain> {
    plain(s, form).or_else(|| plain(s, Form::Composed))
}

/// Places with only blanks and punctuation between them (more than hidden characters), as one place: between two labels a
/// comparison cannot tell which of the replaced words belongs to which (`Xandor Orhan Yılmaz ORHAN` -> `Kişi 3 Kişi 2`).
/// `all` is in the order of the text.
pub fn neighbours(s: &[char], all: Vec<Sub>) -> Vec<Sub> {
    let mut out: Vec<Sub> = Vec::with_capacity(all.len());
    for x in all {
        match out.last_mut() {
            Some(y) if y.st < y.en && x.st < x.en && !y.to.is_empty() && !x.to.is_empty() && y.en <= x.st
                && s[y.en..x.st].iter().any(|c| !is_hidden(*c))
                && s[y.en..x.st].iter().all(|c| *c != '\n' && *c != '\r' && (is_hidden(*c) || !(uni::is_alnum(*c) || is_mark(*c)))) => {
                y.to.extend_from_slice(&s[y.en..x.st]);
                y.to.extend(x.to);
                y.en = x.en;
            }
            _ => out.push(x),
        }
    }
    out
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

/// What the labels of an engine look like
pub struct LabelShapes {
    /// the words of the numbered labels: `Kişi`, `Sohbet`
    pub words: Vec<Vec<char>>,
    /// the masks as a whole: `[telefon]`
    pub marks: Vec<Vec<char>>,
}

/// A piece of a text: (start, end, is it a label)
pub type Token = (usize, usize, bool);

/// runs of letters, runs of digits, labels and single other characters. A label is a mask of `shapes` or a label word with its
/// number (`Kişi 12`, `Kişi-12`, `Kişi ?`), also at the end of a run of letters (`selamKişi-1`).
pub fn tokens(c: &[char], shapes: &LabelShapes) -> Vec<Token> {
    let digit = |x: char| uni::is_decimal(x);
    let letter = |x: char| !digit(x) && ((uni::is_alnum(x) && !is_hidden(x)) || x == '_' || is_mark(x));
    let run = |from: usize, of: &dyn Fn(char) -> bool| c[from..].iter().position(|x| !of(*x)).map_or(c.len(), |n| from + n);
    let (mut out, mut i) = (Vec::new(), 0);
    while i < c.len() {
        let (mut j, mut label) = (i + 1, false);
        if let Some(m) = shapes.marks.iter().find(|m| m[0] == c[i] && c[i..].starts_with(m)) {
            (j, label) = (i + m.len(), true);
        } else if letter(c[i]) {
            j = run(i, &letter);
            let k = match c.get(j) {
                Some(' ' | '-') if c.get(j + 1) == Some(&'?') => j + 2,
                Some(' ' | '-') => run(j + 1, &digit),
                _ => 0,
            };
            if let Some(w) = shapes.words.iter().find(|w| k > j + 1 && !w.is_empty() && c[i..j].ends_with(w)) {
                if j - i > w.len() {
                    out.push((i, j - w.len(), false));
                    i = j - w.len();
                }
                (j, label) = (k, true);
            }
        } else if digit(c[i]) {
            j = run(i, &digit);
        }
        out.push((i, j, label));
        i = j;
    }
    out
}

/// The place `st..en` of `s` with its replacement, without the text of `s` that a pass kept at its two ends (`Yılmaz0500…`
/// -> `Yılmaz[telefon]`). Of what is left only the labels and the punctuation stay: a replacement never shows a word.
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
    let word = |t: &Token| uni::is_alnum(out[t.0]) || out[t.0] == '_' || is_mark(out[t.0]);
    let to = to[a..b].iter().filter(|t| t.2 || !word(t)).flat_map(|t| out[t.0..t.1].iter().copied()).collect();
    Sub { st, en, to }
}

/// Edits that are compared at once: a text with more is compared piece by piece (memory grows with the square)
const MAX_EDITS: usize = 600;

/// The equal tokens of an edit script with at most MAX_EDITS edits: (how far it got in `ts`, in `to`, the pairs)
fn script(s: &[char], out: &[char], ts: &[Token], to: &[Token]) -> (usize, usize, Vec<(usize, usize)>) {
    let same = |i: usize, j: usize| s[ts[i].0..ts[i].1] == out[to[j].0..to[j].1];
    let (n, m) = (ts.len() as isize, to.len() as isize);
    // forward pass: v[k] = the furthest i on diagonal k = i - j; `trace` keeps v of every number of edits
    let max = MAX_EDITS.min((n + m) as usize) as isize;
    let off = max + 1;
    let mut v = vec![0isize; 2 * max as usize + 3];
    let mut trace: Vec<Vec<isize>> = Vec::new();
    let (mut d, mut end) = (0, (0, 0));
    loop {
        trace.push(v[(off - d - 1) as usize..=(off + d + 1) as usize].to_vec());
        let mut best = (-1, 0);
        for k in (-d..=d).step_by(2) {
            let down = k == -d || (k != d && v[(off + k - 1) as usize] < v[(off + k + 1) as usize]);
            let mut i = if down { v[(off + k + 1) as usize] } else { v[(off + k - 1) as usize] + 1 };
            let mut j = i - k;
            while i < n && j < m && same(i as usize, j as usize) {
                i += 1;
                j += 1;
            }
            v[(off + k) as usize] = i;
            if i <= n && j <= m && i + j > best.0 {
                best = (i + j, k);
                end = (i, j);
            }
        }
        if best.0 == n + m || d == max {
            break;
        }
        d += 1;
    }
    // back through the trace: the pairs of equal tokens
    let mut kept: Vec<(usize, usize)> = Vec::new();
    let (mut i, mut j) = end;
    for d in (0..=d).rev() {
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
    (end.0 as usize, end.1 as usize, kept)
}

/// A place `st..en` of a text and what stands there in the other text
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    pub st: usize,
    pub en: usize,
    pub to_st: usize,
    pub to_en: usize,
}

/// The places where `out` differs from `s`, in the order of the text; between them both are equal.
pub fn changes(s: &[char], out: &[char], shapes: &LabelShapes) -> Vec<Change> {
    if s == out {
        return Vec::new();
    }
    let (ts, to) = (tokens(s, shapes), tokens(out, shapes));
    let start = |t: &[Token], x: usize, len: usize| t.get(x).map_or(len, |p| p.0);
    hunks(s, out, &ts, &to).into_iter().map(|[i0, i1, j0, j1]| Change { st: start(&ts, i0, s.len()), en: start(&ts, i1, s.len()),
        to_st: start(&to, j0, out.len()), to_en: start(&to, j1, out.len()) }).collect()
}

/// The places where `out` differs from `s`, token by token (Myers' shortest edit script): `out` is `s` with these places
/// replaced, but for words that a replacement would show.
pub fn subs(s: &[char], out: &[char], shapes: &LabelShapes) -> Vec<Sub> {
    if s == out {
        return Vec::new();
    }
    let (ts, to) = (tokens(s, shapes), tokens(out, shapes));
    let start = |x: usize| ts.get(x).map_or(s.len(), |p| p.0);
    hunks(s, out, &ts, &to).into_iter().map(|[i0, i1, j0, j1]| mask_only(s, start(i0), start(i1), out, &to[j0..j1]))
        .filter(|x| x.en > x.st || !x.to.is_empty()).collect()
}

/// The runs of tokens that differ: `ts[i0..i1]` became `to[j0..j1]`
fn hunks(s: &[char], out: &[char], ts: &[Token], to: &[Token]) -> Vec<[usize; 4]> {
    let mut kept: Vec<(usize, usize)> = Vec::new();
    let (mut x, mut y) = (0, 0);
    while x < ts.len() || y < to.len() {
        let (n, m, mut k) = script(s, out, &ts[x..], &to[y..]);
        kept.extend(k.drain(..).map(|(i, j)| (x + i, y + j)));
        (x, y) = (x + n, y + m);
    }
    kept.push((ts.len(), to.len()));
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
    r
}

/// `s` with all places replaced; places that overlap are one, with the replacement of the longest.
pub fn unite(s: &[char], mut all: Vec<Sub>) -> Vec<char> {
    all.sort_by_key(|x| (x.st, std::cmp::Reverse(x.en)));
    let numbers = |t: &[char]| t.split(|c| !uni::is_decimal(*c)).filter(|x| !x.is_empty()).count();
    let mut one: Vec<(Sub, usize)> = Vec::new();
    for x in all {
        let n = x.en - x.st;
        match one.last_mut() {
            Some((y, len)) if x.st < y.en || (x.st == y.st && x.en == y.en) => {
                y.en = y.en.max(x.en);
                // the longer one names it; of two over the same place the one that sees fewer people (`Mehmet Yılmaz` as one)
                if (n > *len && !x.to.is_empty()) || y.to.is_empty() || (n == *len && !x.to.is_empty() && numbers(&x.to) < numbers(&y.to)) {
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
                  "\u{0641}\u{064e}\u{0631}", "naïve café", "1\u{fe0f}\u{20e3} Xandor, 2\u{fe0f}\u{20e3}", "#\u{20e3}"] {
            assert_eq!(form(s, Form::Composed), None, "{s}");
            assert_eq!(form(s, Form::Bare), None, "{s}");
        }
        // a number written with keycaps
        assert_eq!(form("0\u{fe0f}\u{20e3}5\u{fe0f}\u{20e3}", Form::Composed).as_deref(), Some("05"));
        assert_eq!(form("0\u{fe0f}\u{20e3}5\u{fe0f}\u{20e3}", Form::Bare), None);
        // what stands next to a hidden character is judged as it is read
        assert_eq!(form("ⓧ\u{200b}ⓐ\u{200b}ⓝⓓⓞⓡ vex＠\u{200b}orn．com", Form::Composed).as_deref(), Some("xandor vex@orn.com"));
        // a mark of another script on a Latin letter; a joiner that the script spells with stays, a zero-width space goes
        assert_eq!(form("Xa\u{64e}n\u{e31}do\u{3099}r", Form::Composed).as_deref(), Some("Xandor"));
        assert_eq!(form("\u{0645}\u{06cc}\u{200c}\u{062e}\u{0648}", Form::Composed), None);
        assert_eq!(form("\u{0645}\u{200b}\u{062e}", Form::Composed).as_deref(), Some("\u{0645}\u{062e}"));
        // all letters of a word with a mark of its own are bare, other words keep theirs
        assert_eq!(form("Özvex O\u{308}zve\u{300}xlar çok", Form::Bare).as_deref(), Some("Özvex Ozvexlar çok"));
        assert_eq!((bare_name("Özvex Işık"), bare_name("O\u{308}zvex")), ("Ozvex Isık".to_string(), "Ozvex".to_string()));
        let s = cv("a\u{200b}b o\u{308}\u{301} c");
        let p = plain(&s, Form::Bare).unwrap();
        assert_eq!((st(&p.c), origin(&s, &p, 0, 2), origin(&s, &p, 3, 4)), ("ab o c".to_string(), (0, 3), (4, 7)));
    }

    #[test]
    fn subs_and_unite() {
        let s = cv("Ali geldi, Ali ve Veli gitti");
        let o = cv("Kişi 1 geldi, Kişi 1 ve Kişi 2 gitti");
        let shapes = LabelShapes { words: vec![cv("Kişi"), cv("Sohbet")], marks: vec![cv("[telefon]"), cv("[1]"), cv("[2]"), cv("[K 1]")] };
        let subs = |a: &[char], b: &[char]| subs(a, b, &shapes);
        let d = subs(&s, &o);
        assert_eq!(d.len(), 3);
        assert_eq!(st(&unite(&s, d)), st(&o));
        assert_eq!(subs(&s, &s), vec![]);
        assert_eq!(st(&unite(&s, subs(&s, &cv("")))), "");
        assert_eq!(subs(&cv(""), &cv("")), vec![]);
        // one label for a name of two words: one place, whichever space the script keeps
        for (a, b, n) in [("Naime Xandor geldi", "Kişi 1 geldi", 1), ("dün Naime Xandor ile Orhan", "dün Kişi 1 ile Kişi 2", 2),
                          ("a Naime Xandor Vexlar b", "a Kişi 1 b", 1)] {
            let d = subs(&cv(a), &cv(b));
            assert_eq!((d.len(), st(&d[0].to)), (n, "Kişi 1".to_string()), "{a}: {d:?}");
        }
        // what a pass kept inside a word is no part of the place
        let d = subs(&cv("Mehmet Yılmaz0500 000 00 00geldi"), &cv("Mehmet Yılmaz[telefon]geldi"));
        assert_eq!(d, vec![Sub { st: 13, en: 27, to: cv("[telefon]") }]);
        let d = subs(&cv("KestelAradı"), &cv("Kişi 2'Aradı"));
        assert_eq!(d, vec![Sub { st: 0, en: 6, to: cv("Kişi 2'") }]);
        let d = subs(&cv("Kestelaliveli dün"), &cv("KestelKişi-1 dün"));
        assert_eq!(d, vec![Sub { st: 6, en: 13, to: cv("Kişi-1") }]);
        let d = subs(&cv("xandorDenemeGrubu"), &cv("xandorSohbet-1"));
        assert_eq!(d, vec![Sub { st: 6, en: 17, to: cv("Sohbet-1") }]);
        assert_eq!(subs(&cv("XandorVexlarXandor"), &cv("[1]Vexlar[2]")), vec![Sub { st: 0, en: 18, to: cv("[1][2]") }]);
        // brackets around raw text are no label
        let d = subs(&cv("[Mehmet geldi]"), &cv("[Kişi 1 geldi]"));
        assert_eq!(d, vec![Sub { st: 1, en: 7, to: cv("Kişi 1") }]);
        // a replacement shows no word, also when it is not at an end of the place
        assert!(!st(&unite(&cv("Mehmet Vexlar ali"), subs(&cv("Mehmet Vexlar ali"), &cv("Kişi 1 Mehmet Kişi 2")))).contains("ali"));
        // more edits than are compared at once
        let (a, b) = (cv(&"Ali Veli geldi, ".repeat(900)), cv(&"Kişi 1 geldi, ".repeat(900)));
        assert_eq!(st(&unite(&a, subs(&a, &b))), st(&b));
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
        for n in 0..400 {
            let (a, b) = (text(n % 23), text((n * 7) % 19));
            assert_eq!(st(&unite(&a, subs(&a, &b))), st(&b));
        }
    }
}
