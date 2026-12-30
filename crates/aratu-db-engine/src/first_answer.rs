//! Waits a moment for the first rows of a live query, so that they are there when it is first drawn.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use aratu::Headless;

use crate::runtime;

// About a frame.
const LONGEST_WAIT: Duration = Duration::from_millis(12);
// Until the first frame the user sees the launch screen of the system.
const LONGEST_WAIT_AT_LAUNCH: Duration = Duration::from_millis(100);
const LONGEST_WAIT_IN_TESTS: Duration = Duration::from_secs(1);
const LONGEST_WAIT_AS_IT_IS_PLAYED: Duration = Duration::from_secs(20);

enum State<T> {
    Awaited,
    Arrived(T),
    Late,
}

pub(crate) struct FirstAnswer<T> {
    state: Mutex<State<T>>,
    arrived: Condvar,
}

fn longest_wait() -> Duration {
    if Headless::is_running() {
        LONGEST_WAIT_IN_TESTS
    } else if runtime::is_launching() {
        LONGEST_WAIT_AT_LAUNCH
    } else {
        LONGEST_WAIT
    }
}

impl<T> FirstAnswer<T> {
    pub(crate) fn new() -> Arc<Self> {
        let state = if runtime::has_slow_disk() {
            State::Late
        } else {
            State::Awaited
        };
        Arc::new(Self {
            state: Mutex::new(state),
            arrived: Condvar::new(),
        })
    }

    fn state(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn offer(&self, answer: T) -> Result<(), T> {
        let mut state = self.state();
        if !matches!(*state, State::Awaited) {
            return Err(answer);
        }
        *state = State::Arrived(answer);
        self.arrived.notify_one();
        Ok(())
    }

    pub(crate) fn wait(&self, if_it_was_late: impl FnOnce(T)) -> Option<T> {
        let mut awaited =
            runtime::is_replayed().then(|| self.take_within(LONGEST_WAIT_AS_IT_IS_PLAYED));
        let was_in_time = runtime::recorded_fact("first rows", || {
            awaited
                .get_or_insert_with(|| self.take_within(longest_wait()))
                .is_some()
        });
        let answer = awaited.flatten();
        if was_in_time {
            return answer;
        }
        answer.map(if_it_was_late);
        None
    }

    fn take_within(&self, longest: Duration) -> Option<T> {
        let is_awaited = |state: &mut State<T>| matches!(state, State::Awaited);
        let waited = (self.arrived).wait_timeout_while(self.state(), longest, is_awaited);
        let (mut state, _) = waited.unwrap_or_else(PoisonError::into_inner);
        match std::mem::replace(&mut *state, State::Late) {
            State::Arrived(answer) => Some(answer),
            State::Awaited | State::Late => None,
        }
    }
}
