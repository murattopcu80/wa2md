//! Small helpers that behave like the Python `str` methods the engine uses (CPython 3.12).
//! Strings are `String` where Python only passes them around and `&[char]` where it indexes: all offsets are code points.

use crate::uni;
use unicode_normalization::UnicodeNormalization;

pub fn cv(s: &str) -> Vec<char> {
    s.chars().collect()
}

pub fn st(c: &[char]) -> String {
    c.iter().collect()
}

/// `unicodedata.normalize("NFC", s)`
pub fn nfc(s: &str) -> String {
    if s.is_ascii() {
        return s.to_string();
    }
    s.nfc().collect()
}

/// Lt (titlecase letters): `str.istitle()` of one character.
pub fn is_title_char(c: char) -> bool {
    matches!(c as u32, 0x01C5 | 0x01C8 | 0x01CB | 0x01F2 | 0x1F88..=0x1F8F | 0x1F98..=0x1F9F | 0x1FA8..=0x1FAF
        | 0x1FBC | 0x1FCC | 0x1FFC)
}

/// `s.isupper()`: at least one cased character and no lower-case or title-case one.
pub fn is_upper(s: &str) -> bool {
    let mut cased = false;
    for c in s.chars() {
        if uni::is_lower(c) || is_title_char(c) {
            return false;
        }
        if !cased && uni::is_upper(c) {
            cased = true;
        }
    }
    cased
}

/// `s.islower()`
pub fn is_lower(s: &str) -> bool {
    let mut cased = false;
    for c in s.chars() {
        if uni::is_upper(c) || is_title_char(c) {
            return false;
        }
        if !cased && uni::is_lower(c) {
            cased = true;
        }
    }
    cased
}

/// `s[:1].isupper()`
pub fn first_upper(s: &str) -> bool {
    s.chars().next().map_or(false, uni::is_upper)
}

/// `s[:1].isalpha()` / `s[0].isalpha()` (false for the empty string)
pub fn first_alpha(s: &str) -> bool {
    s.chars().next().map_or(false, uni::is_alpha)
}

/// `s.isalpha()`
pub fn is_alpha(s: &str) -> bool {
    !s.is_empty() && s.chars().all(uni::is_alpha)
}

/// `s.lower()`
pub fn lower(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_lowercase();
    }
    st(&uni::py_lower(&cv(s)))
}

/// `s.upper()`
pub fn upper(s: &str) -> String {
    if s.is_ascii() {
        return s.to_ascii_uppercase();
    }
    st(&uni::py_upper(&cv(s)))
}

/// `s.split()`
pub fn split_ws(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if uni::is_space(c) {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// `len(s.split())`
pub fn count_ws(s: &str) -> usize {
    let (mut n, mut inw) = (0, false);
    for c in s.chars() {
        let sp = uni::is_space(c);
        if !sp && !inw {
            n += 1;
        }
        inw = !sp;
    }
    n
}

/// `" ".join(s.split())`
pub fn join_ws(s: &str) -> String {
    split_ws(s).join(" ")
}

/// `s.strip()`
pub fn strip(s: &str) -> &str {
    s.trim_matches(uni::is_space)
}

pub fn lstrip(s: &str) -> &str {
    s.trim_start_matches(uni::is_space)
}

pub fn rstrip(s: &str) -> &str {
    s.trim_end_matches(uni::is_space)
}

/// `s.strip(chars)`
pub fn strip_of<'a>(s: &'a str, chars: &str) -> &'a str {
    s.trim_matches(|c| chars.contains(c))
}

pub fn lstrip_of<'a>(s: &'a str, chars: &str) -> &'a str {
    s.trim_start_matches(|c| chars.contains(c))
}

pub fn rstrip_of<'a>(s: &'a str, chars: &str) -> &'a str {
    s.trim_end_matches(|c| chars.contains(c))
}

/// `not s.strip()` for a slice of code points
pub fn blank(c: &[char]) -> bool {
    c.iter().all(|&x| uni::is_space(x))
}

/// `" ".join(c.split())` for a slice of code points
pub fn join_ws_c(c: &[char]) -> String {
    join_ws(&st(c))
}

/// `re.escape(s)` (Python 3.7+)
pub fn re_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        if matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | '?' | '*' | '+' | '-' | '|' | '^' | '$' | '\\' | '.' | '&'
            | '~' | '#' | ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c')
        {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `os.path.splitext(p)` (POSIX)
pub fn splitext(p: &str) -> (String, String) {
    let c = cv(p);
    let sep = c.iter().rposition(|&x| x == '/').map(|i| i as isize).unwrap_or(-1);
    let dot = c.iter().rposition(|&x| x == '.').map(|i| i as isize).unwrap_or(-1);
    if dot > sep {
        let mut f = sep + 1;
        while f < dot {
            if c[f as usize] != '.' {
                return (st(&c[..dot as usize]), st(&c[dot as usize..]));
            }
            f += 1;
        }
    }
    (p.to_string(), String::new())
}

/// `os.path.basename(p.replace("\\", "/"))`
pub fn basename_any(p: &str) -> String {
    let r = p.replace('\\', "/");
    match r.rfind('/') {
        Some(i) => r[i + 1..].to_string(),
        None => r,
    }
}

/// `hay.count(needle)` (non-overlapping)
pub fn count_sub(hay: &str, needle: &str) -> usize {
    if needle.is_empty() {
        return hay.chars().count() + 1;
    }
    hay.matches(needle).count()
}

/// `s.split("\n")`
pub fn lines(s: &str) -> Vec<String> {
    s.split('\n').map(|x| x.to_string()).collect()
}

/// Lines of a text file as Python's text mode yields them (universal newlines), without the line end.
pub fn file_lines(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let b = text.as_bytes();
    let (mut i, mut start) = (0, 0);
    while i < b.len() {
        if b[i] == b'\n' {
            out.push(&text[start..i]);
            start = i + 1;
        } else if b[i] == b'\r' {
            out.push(&text[start..i]);
            if i + 1 < b.len() && b[i + 1] == b'\n' {
                i += 1;
            }
            start = i + 1;
        }
        i += 1;
    }
    if start < b.len() {
        out.push(&text[start..]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // expected values produced by python3.12 (see core/NOTES-port.md)
    #[test]
    fn split_and_strip() {
        assert_eq!(split_ws(" a\u{a0}b\u{2009}c\t\nd\u{200b}e \u{1f}f"), vec!["a", "b", "c", "d\u{200b}e", "f"]);
        assert_eq!(strip("\u{3000} x y\u{85}"), "x y");
        assert_eq!(count_ws("  a  b "), 2);
        assert_eq!(join_ws(" a \n b "), "a b");
    }

    #[test]
    fn case() {
        assert!(is_upper("ABC 1"));
        assert!(!is_upper("ABc"));
        assert!(!is_upper("123"));
        assert!(!is_upper("\u{1c5}A"));
        assert!(is_upper("İŞ"));
        assert!(is_lower("abc 1"));
        assert!(!is_lower("1"));
        assert_eq!(lower("İSTANBUL"), "i\u{307}stanbul");
        assert_eq!(lower("ΟΔΟΣ"), "οδος");
        assert_eq!(upper("straße"), "STRASSE");
    }

    #[test]
    fn paths() {
        assert_eq!(splitext("a.b/c"), ("a.b/c".to_string(), String::new()));
        assert_eq!(splitext(".bashrc"), (".bashrc".to_string(), String::new()));
        assert_eq!(splitext("..x.y"), ("..x".to_string(), ".y".to_string()));
        assert_eq!(splitext("x.tar.gz"), ("x.tar".to_string(), ".gz".to_string()));
        assert_eq!(splitext("x."), ("x".to_string(), ".".to_string()));
        assert_eq!(basename_any("a\\b/c.txt"), "c.txt");
        assert_eq!(re_escape("a b.c-d_é&~#"), "a\\ b\\.c\\-d_é\\&\\~\\#");
        assert_eq!(count_sub("aaaa", "aa"), 2);
    }
}
