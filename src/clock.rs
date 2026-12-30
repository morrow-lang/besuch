//! Measures how long a script works, without the time it waits for a person.

use std::io::{self, IsTerminal as _, Write as _};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// How often the watcher looks again while the script waits for a person.
const RECHECK: Duration = Duration::from_millis(200);

#[derive(Debug)]
struct State {
    started: Instant,
    waiting_since: Option<Instant>,
    waited: Duration,
    /// A script that draws its own screen shows for itself that it is alive.
    drawing: bool,
}

/// A clock that several threads can read.
#[derive(Debug, Clone)]
pub struct Clock(Arc<Mutex<State>>);

impl Clock {
    pub fn start() -> Self {
        Self(Arc::new(Mutex::new(State {
            started: Instant::now(),
            waiting_since: None,
            waited: Duration::ZERO,
            drawing: false,
        })))
    }

    fn with<T>(&self, change: impl FnOnce(&mut State) -> T) -> T {
        change(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Run `wait`, which waits for a person, off the clock.
    pub fn off<T>(&self, wait: impl FnOnce() -> T) -> T {
        self.with(|state| state.waiting_since = Some(Instant::now()));
        let value = wait();
        self.with(|state| {
            if let Some(since) = state.waiting_since.take() {
                state.waited = state.waited.saturating_add(since.elapsed());
            }
        });
        value
    }

    pub fn set_drawing(&self) {
        self.with(|state| state.drawing = true);
    }

    fn is_drawing(&self) -> bool {
        self.with(|state| state.drawing)
    }

    /// The time the script has worked so far.
    pub fn worked(&self) -> Duration {
        self.with(|state| {
            let waiting = state
                .waiting_since
                .map_or(Duration::ZERO, |since| since.elapsed());
            state
                .started
                .elapsed()
                .saturating_sub(state.waited)
                .saturating_sub(waiting)
        })
    }
}

/// When to say that a run takes unusually long, and what is usual.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alarm {
    pub after: Duration,
    pub usual: Duration,
}

/// Wait until the script has worked for longer than `alarm` allows, then say so once. Ends
/// early when `finished` closes.
pub fn watch(
    clock: &Clock,
    alarm: &Alarm,
    finished: &Receiver<()>,
    say: impl Fn(Duration, &Alarm) -> String,
) {
    loop {
        let worked = clock.worked();
        let left = alarm.after.saturating_sub(worked);
        if left.is_zero() {
            if !clock.is_drawing() {
                let mut err = io::stderr().lock();
                // Clear a status line first. The next status starts on a new line.
                let clear = if err.is_terminal() { "\r\u{1b}[K" } else { "" };
                let _ = err.write_all(format!("{clear}{}", say(worked, alarm)).as_bytes());
            }
            return;
        }
        match finished.recv_timeout(left.max(RECHECK)) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// A duration as people say it: `0.3 s`, `12 s` or `3 min`.
pub fn spoken(time: Duration) -> String {
    let tenths = time.as_millis().saturating_add(50) / 100;
    match tenths {
        0 => String::from("under 0.1 s"),
        1..100 => format!("{}.{} s", tenths / 10, tenths % 10),
        100..1200 => format!("{} s", tenths.saturating_add(5) / 10),
        _ => format!("{} min", tenths.saturating_add(300) / 600),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_naturally() {
        for (ms, expected) in [
            (3, "under 0.1 s"),
            (260, "0.3 s"),
            (1000, "1.0 s"),
            (9940, "9.9 s"),
            (9960, "10 s"),
            (61_000, "61 s"),
            (180_000, "3 min"),
        ] {
            assert_eq!(spoken(Duration::from_millis(ms)), expected, "{ms}");
        }
    }

    #[test]
    fn waiting_for_a_person_is_off_the_clock() {
        let clock = Clock::start();
        clock.off(|| std::thread::sleep(Duration::from_millis(80)));
        assert!(clock.worked() < Duration::from_millis(60));
    }
}
