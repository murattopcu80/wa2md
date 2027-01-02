//! The order of day and month on the tab path when no number above 12 shows it (issue #55, 2 January 2027): WhatsApp
//! Web wrote the stamps of one day month first ("1/2/2027") with a 24-hour clock, and the read of 2 January gave them
//! 1 February. A live read knows its own day: an order that puts a message after that day is impossible.
//! All texts are made up.

mod common;
use common::{call, pin};
use serde_json::{json, Value};
use std::collections::HashMap;

fn row(i: usize, stamp: Option<&str>, divider: Option<&str>) -> Value {
    json!({"id": format!("AC{i:030}"), "system": null, "out": false, "meta": null, "author": null, "text": "a",
           "stamp": stamp.map(|s| format!("[{s}] A: ")), "quote": null, "deleted": false, "forwarded": false,
           "media": [], "divider": divider})
}

/// The days that resolve_when gives the rows with these stamps ("HH:MM, date"), read on `today`.
fn days_of(stamps: &[&str], today: &str) -> Vec<String> {
    days_under(&stamps.iter().map(|s| (*s, None)).collect::<Vec<_>>(), today)
}

fn days_under(rows: &[(&str, Option<&str>)], today: &str) -> Vec<String> {
    let c = pin("pack:tr", &HashMap::new());
    assert!(c["error"].is_null(), "config: {c}");
    let rows: Vec<Value> = rows.iter().enumerate().map(|(i, (s, d))| row(i + 1, Some(s), *d)).collect();
    let got = call(json!({"op": "web", "f": "resolve_when", "a": [rows, today]}));
    assert!(got["error"].is_null(), "resolve_when: {got}");
    got["r"].as_array().unwrap().iter().map(|w| w[0].as_str().unwrap_or("-").to_string()).collect()
}

#[test]
fn one_day_month_first_with_a_24_hour_clock_is_not_a_day_after_today() {
    assert_eq!(days_of(&["08:43, 1/2/2027", "08:50, 1/2/2027", "08:55, 1/2/2027"], "2027-01-02"),
               vec!["2027-01-02"; 3]);
}

#[test]
fn every_one_of_the_first_twelve_days_reads_right_in_both_orders() {
    for d in 1..=12 {
        let today = format!("2027-01-{d:02}");
        let (mdy, dmy) = (format!("09:00, 1/{d}/2027"), format!("09:00, {d}/1/2027"));
        assert_eq!(days_of(&[&mdy, &mdy], &today), vec![today.clone(); 2], "month first, day {d}");
        assert_eq!(days_of(&[&dmy, &dmy], &today), vec![today.clone(); 2], "day first, day {d}");
    }
}

#[test]
fn the_change_of_month_and_year() {
    // month first: 2 December 2026 and 3 January 2027; day first the second would be 1 March, after today
    assert_eq!(days_of(&["22:10, 12/2/2026", "07:05, 1/3/2027"], "2027-01-03"), vec!["2026-12-02", "2027-01-03"]);
    // day first: 2 December 2026 and 3 January 2027
    assert_eq!(days_of(&["22:10, 2/12/2026", "07:05, 3/1/2027"], "2027-01-03"), vec!["2026-12-02", "2027-01-03"]);
    // the first of a month: 31 January month first has a number above 12 anyway
    assert_eq!(days_of(&["23:59, 1/31/2027", "00:01, 2/1/2027"], "2027-02-01"), vec!["2027-01-31", "2027-02-01"]);
}

#[test]
fn both_orders_possible_the_page_decides() {
    // no order is after today (5 March): the stamps go forward in time in one order only
    assert_eq!(days_of(&["10:00, 3/1/2027", "10:00, 2/2/2027"], "2027-03-05"), vec!["2027-01-03", "2027-02-02"]);
    assert_eq!(days_of(&["10:00, 1/3/2027", "10:00, 2/2/2027"], "2027-03-05"), vec!["2027-01-03", "2027-02-02"]);
    // a stamp under the heading "Dün" (3 April, read on 4 April) that is that day in one order only
    assert_eq!(days_under(&[("10:00, 3/4/2027", Some("Dün"))], "2027-04-04"), vec!["2027-04-03"]);
    assert_eq!(days_under(&[("10:00, 4/3/2027", Some("Dün"))], "2027-04-04"), vec!["2027-04-03"]);
    // a day divider of the page is one of the dates: "3/4/2027" is 3 April day first (after today), so month first
    assert_eq!(days_under(&[("10:00, 2/3/2027", None), ("11:00, 3/4/2027", Some("3/4/2027"))], "2027-03-05"),
               vec!["2027-02-03", "2027-03-04"]);
    // nothing decides: day first, as before
    assert_eq!(days_of(&["10:00, 3/2/2027"], "2027-03-05"), vec!["2027-02-03"]);
}

#[test]
fn a_number_above_12_still_decides() {
    assert_eq!(days_of(&["09:00, 13/1/2027", "09:00, 1/2/2027"], "2027-03-01"), vec!["2027-01-13", "2027-02-01"]);
    assert_eq!(days_of(&["09:00, 1/13/2027", "09:00, 1/2/2027"], "2027-03-01"), vec!["2027-01-13", "2027-01-02"]);
}
