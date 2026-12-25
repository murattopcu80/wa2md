//! The clock and the check of the linear-time tests: the same work on a text and on four times the text, the best of
//! three each, and four times the text takes less than eight times the time.
//!
//! On 64-bit Linux the time is the CPU time of the calling thread (the engine works on the thread that calls it), so the
//! pauses of a CPU quota and the work of other threads and processes do not count. Everywhere else (macOS, Windows,
//! 32-bit) it is the wall clock; the check has not been run there.

use std::time::Duration;

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod cpu {
    use std::time::Duration;

    /// `struct timespec`: `time_t` and `long`, both 64 bits wide on 64-bit Linux (LP64: x86_64 and aarch64; the x32 ABI
    /// has 32-bit pointers and takes the wall clock)
    #[repr(C)]
    struct Timespec {
        seconds: i64,
        nanoseconds: i64,
    }

    extern "C" {
        /// From the C library that `std` links already; `clockid_t` is an `int`
        fn clock_gettime(clock: i32, time: *mut Timespec) -> i32;
    }

    /// `<linux/time.h>`, the same number on every architecture
    const CLOCK_THREAD_CPUTIME_ID: i32 = 3;

    fn now() -> Duration {
        let mut t = Timespec { seconds: 0, nanoseconds: 0 };
        // SAFETY: `t` is a valid `timespec` that the call only writes to
        let failed = unsafe { clock_gettime(CLOCK_THREAD_CPUTIME_ID, &mut t) };
        assert_eq!(failed, 0, "clock_gettime: {}", std::io::Error::last_os_error());
        Duration::new(t.seconds as u64, t.nanoseconds as u32)
    }

    pub fn timed<T>(work: impl FnOnce() -> T) -> (T, Duration) {
        let start = now();
        let out = work();
        (out, now() - start)
    }
}

#[cfg(not(all(target_os = "linux", target_pointer_width = "64")))]
mod cpu {
    use std::time::{Duration, Instant};

    pub fn timed<T>(work: impl FnOnce() -> T) -> (T, Duration) {
        let start = Instant::now();
        let out = work();
        (out, start.elapsed())
    }
}

/// What `work` returns, and the time it took
pub fn timed<T>(work: impl FnOnce() -> T) -> (T, Duration) {
    cpu::timed(work)
}

/// The times of a text and of four times the text
pub struct Ratio {
    small: Duration,
    large: Duration,
    times: f64,
}

impl Ratio {
    /// Four times the text takes about four times the time, not eight times or more
    pub fn linear(&self) -> bool {
        self.times < 8.0
    }
}

impl std::fmt::Display for Ratio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}, four times the text {:?}, {:.1} times", self.small, self.large, self.times)
    }
}

/// `measure(n)` does the work on `n` times the text once and returns what `timed` took of it
pub fn ratio(mut measure: impl FnMut(usize) -> Duration) -> Ratio {
    let [small, large] = [1, 4].map(|n| (0..3).map(|_| measure(n)).min().unwrap());
    Ratio { small, large, times: large.as_secs_f64() / small.as_secs_f64() }
}
