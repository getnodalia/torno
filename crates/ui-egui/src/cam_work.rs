// SPDX-License-Identifier: MIT OR Apache-2.0
//! The Manufacture window's answers, worked out beside the window: a program of a million moves
//! with its simulation takes seconds, and one is asked for with every number typed. One runs at a
//! time, on a copy of the session; when what it was asked changes it is told to stop
//! ([`torno_engine::doc::progress`]) and the new one starts.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::Duration;

use torno_engine::doc::progress::{Progress, watch};

/// How long the window waits for a new answer before it goes on without it. Most come within a
/// frame, and the numbers then follow the typing with nothing in between.
#[cfg(not(target_arch = "wasm32"))]
const GRACE: Duration = Duration::from_millis(8);

/// An answer being worked out for what `K` says, if any is.
pub(crate) struct Later<K, A>(Option<Running<K, A>>);

struct Running<K, A> {
    key: K,
    reply: Receiver<A>,
    progress: Arc<Progress>,
    since: web_time::Instant,
}

impl<K, A> Default for Later<K, A> {
    fn default() -> Self {
        Self(None)
    }
}

impl<K, A> Drop for Running<K, A> {
    fn drop(&mut self) {
        // In or given up: nobody reads what it would still say.
        self.progress.cancel();
    }
}

impl<K: PartialEq, A: Send + 'static> Later<K, A> {
    /// How long the answer has been worked out for, while it is.
    pub(crate) fn waiting(&self) -> Option<Duration> {
        self.0.as_ref().map(|r| r.since.elapsed())
    }

    pub(crate) fn stop(&mut self) {
        self.0 = None;
    }

    /// The answer for `key`: the one being worked out when it is in, or from `work`, started here
    /// when nothing is being worked out for `key` yet. `None` while it is not in; ask again.
    pub(crate) fn answer(&mut self, key: K, work: impl FnOnce() -> A + Send + 'static) -> Option<A> {
        if let Some(running) = self.0.as_ref().filter(|r| r.key == key) {
            match running.reply.try_recv() {
                Ok(answer) => {
                    self.0 = None;
                    return Some(answer);
                }
                Err(TryRecvError::Empty) => return None,
                // Its thread ended without an answer: work it out again.
                Err(TryRecvError::Disconnected) => {}
            }
        }
        self.0 = None;
        let progress = Arc::new(Progress::default());
        let (tx, reply) = std::sync::mpsc::channel();
        let watched = progress.clone();
        let job = move || {
            let _ = tx.send(watch(watched, work));
        };
        // The browser has no threads. A system that gives none now is asked again next time.
        #[cfg(target_arch = "wasm32")]
        let first = {
            job();
            reply.try_recv().ok()
        };
        #[cfg(not(target_arch = "wasm32"))]
        let first = {
            std::thread::Builder::new().name("manufacture".into()).spawn(job).ok()?;
            reply.recv_timeout(GRACE).ok()
        };
        if first.is_none() {
            self.0 = Some(Running { key, reply, progress, since: web_time::Instant::now() });
        }
        first
    }
}

/// Where each line of a program starts, to show any part of it without going through the rest.
pub(crate) fn line_starts(code: &str) -> Vec<usize> {
    std::iter::once(0).chain(code.match_indices('\n').map(|(i, _)| i + 1)).filter(|i| *i < code.len()).collect()
}

/// Lines `range` of the program whose lines start at `starts`, without the last line's end.
pub(crate) fn lines<'a>(code: &'a str, starts: &[usize], range: std::ops::Range<usize>) -> &'a str {
    let Some(from) = starts.get(range.start) else { return "" };
    let to = starts.get(range.end).copied().unwrap_or(code.len());
    code.get(*from..to).unwrap_or_default().trim_end_matches('\n')
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn until<K: PartialEq + Clone, A: Send + 'static>(later: &mut Later<K, A>, key: &K) -> A {
        for _ in 0..2000 {
            if let Some(a) = later.answer(key.clone(), || panic!("it is already being worked out")) {
                return a;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("no answer");
    }

    #[test]
    fn a_slow_answer_comes_later_and_a_newer_question_stops_it() {
        let mut later = Later::default();
        let (told, go) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (tell, wait) = (told.clone(), go.clone());
        let slow = move || {
            while !torno_engine::doc::progress::cancelled() {
                std::thread::sleep(Duration::from_millis(1));
            }
            tell.store(true, Ordering::SeqCst);
            1
        };
        assert_eq!(later.answer("a", slow), None);
        assert!(later.waiting().is_some());
        // The same question again starts nothing.
        assert_eq!(later.answer("a", || 9), None);
        let second = move || {
            while !wait.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
            2
        };
        assert_eq!(later.answer("b", second), None);
        go.store(true, Ordering::SeqCst);
        assert_eq!(until(&mut later, &"b"), 2, "the answer is the last question's");
        assert!(later.waiting().is_none());
        for _ in 0..2000 {
            if told.load(Ordering::SeqCst) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the first one was never told to stop");
    }

    #[test]
    fn any_part_of_a_program_is_found_by_its_lines() {
        let code = "(one)\nG21\n\nM30\n";
        let starts = line_starts(code);
        assert_eq!(starts.len(), 4);
        assert_eq!(lines(code, &starts, 0..2), "(one)\nG21");
        assert_eq!(lines(code, &starts, 1..2), "G21");
        assert_eq!(lines(code, &starts, 3..4), "M30");
        assert_eq!(lines(code, &starts, 3..99), "M30");
        assert_eq!(lines(code, &starts, 9..12), "");
        assert!(line_starts("").is_empty());
    }
}
