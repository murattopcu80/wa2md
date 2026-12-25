//! The linear-time check itself (`common/clock.rs`): it reports work that is quadratic in the size of the text, lets
//! linear work pass, and on 64-bit Linux does not count the time a thread stands still.

mod common;

use common::clock::{ratio, timed};
use std::hint::black_box;

/// `steps` rounds of work that the compiler cannot leave out
fn work(steps: usize) {
    let mut x = 1u64;
    for i in 0..steps {
        x = black_box(x.wrapping_mul(6364136223846793005) ^ i as u64);
    }
    black_box(x);
}

/// A pass over the whole text at every place of it: sixteen times the work for four times the text
#[test]
fn quadratic_work_is_reported() {
    let r = ratio(|n| {
        let length = 2000 * n;
        timed(|| (0..length).for_each(|_| work(length))).1
    });
    println!("quadratic: {r}");
    assert!(!r.linear(), "quadratic work passes: {r}");
}

#[test]
fn linear_work_passes() {
    let r = ratio(|n| timed(|| work(4_000_000 * n)).1);
    println!("linear: {r}");
    assert!(r.linear(), "linear work is reported: {r}");
}

/// A sleeping thread stands still as one that a CPU quota pauses does: none of that time is its own
#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
#[test]
fn a_pause_is_not_counted() {
    let pause = std::time::Duration::from_millis(200);
    let took = timed(|| std::thread::sleep(pause)).1;
    assert!(took < pause / 4, "{took:?} of a pause of {pause:?} counted");
}
