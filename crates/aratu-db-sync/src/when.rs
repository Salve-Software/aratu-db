//! When a database syncs without being asked.

use std::cell::Cell;
use std::rc::{Rc, Weak};
use std::time::Duration;

use aratu::{Moment, Timer, after, effect, is_online, on_resume, unowned, untrack};
use aratu_db_core::QUEUE;

use crate::engine::Engine;
use crate::queue::Rest;
use crate::session::Order;

const FIRST_PAUSE: Duration = Duration::from_mins(1);
const LONGEST_PAUSE: Duration = Duration::from_hours(1);

/// When a database syncs by itself. Each of these can be left out: `When { read: None, ..When::default() }`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct When {
    /// As the app opens, and as it comes back to the front.
    pub app_opens: bool,
    /// As the network comes back.
    pub network_returns: bool,
    /// So long after the last write, which is a second at first. Only what waits is sent then, and what could not be sent is
    /// tried again after a minute, and then less often.
    pub written: Option<Duration>,
    /// As a screen reads a table that was not fetched for so long, which is a minute at first.
    pub read: Option<Duration>,
}

impl Default for When {
    fn default() -> Self {
        Self {
            app_opens: true,
            network_returns: true,
            written: Some(Duration::from_secs(1)),
            read: Some(Duration::from_mins(1)),
        }
    }
}

impl When {
    /// Only syncs when the app says so.
    pub const NEVER: Self = Self {
        app_opens: false,
        network_returns: false,
        written: None,
        read: None,
    };
}

pub(crate) struct Triggers {
    when: When,
    sending: Cell<Option<Timer>>,
    rest: Cell<Rest>,
    has_news: Cell<bool>,
    failures: Cell<u32>,
}

impl Triggers {
    pub(crate) fn new(when: When) -> Self {
        Self {
            when,
            sending: Cell::new(None),
            rest: Cell::new(Rest::default()),
            has_news: Cell::new(false),
            failures: Cell::new(0),
        }
    }

    pub(crate) fn follow(engine: &Rc<Engine>) {
        let (when, weak) = (engine.triggers.when, Rc::downgrade(engine));
        if when.app_opens {
            drop(engine.ask(engine.order_for_all(false)));
            let weak = weak.clone();
            on_resume(move || ask_for_all(&weak));
        }
        if when.network_returns {
            follow_the_network(weak.clone());
        }
        if let Some(pause) = when.written {
            engine.database.on_change(move |tables| {
                if tables.iter().any(|table| table == QUEUE) {
                    send_after(&weak, pause);
                }
            });
        }
    }

    pub(crate) fn send_the_rest(&self, engine: &Weak<Engine>, rest: Rest, is_reached: bool) {
        let failures = self.failures.get() + 1;
        self.failures.set(if is_reached { 0 } else { failures });
        let has_news = self.has_news.replace(false);
        let is_new = self.rest.replace(rest) != rest || has_news;
        let Some(written) = self.when.written else {
            return;
        };
        let pause = if is_reached {
            pause_before(rest, if is_new { written } else { FIRST_PAUSE }, is_new)
        } else {
            let is_waiting = rest.untried > 0 || rest.next_try_at.is_some();
            let pause = FIRST_PAUSE * 2_u32.pow(failures.min(8) - 1);
            is_waiting.then(|| pause.min(LONGEST_PAUSE))
        };
        if let Some(pause) = pause {
            send_after(engine, pause);
        }
    }

    pub(crate) fn is_old(&self, since_asked: Option<Duration>) -> bool {
        let longest = self.when.read;
        longest.is_some_and(|longest| since_asked.is_none_or(|age| age >= longest))
    }
}

fn follow_the_network(engine: Weak<Engine>) {
    let was_online = Cell::new(untrack(is_online));
    effect(move || {
        let is_online = is_online();
        let is_back = is_online && !was_online.get();
        was_online.set(is_online);
        if is_back {
            untrack(|| ask_for_all(&engine));
        }
    });
}

// What is the same after two sessions would not change by a third, but for what the server refused a while ago.
fn pause_before(rest: Rest, shortest: Duration, is_new: bool) -> Option<Duration> {
    if is_new && rest.untried > 0 {
        return Some(shortest);
    }
    let left = rest.next_try_at? - Moment::now().unix_millis();
    let left = Duration::from_millis(left.max(0).unsigned_abs());
    Some(left.max(shortest))
}

fn ask_for_all(engine: &Weak<Engine>) {
    if let Some(engine) = engine.upgrade() {
        drop(engine.ask(engine.order_for_all(false)));
    }
}

// Each write begins the pause again, so that a text that is typed is sent once.
fn send_after(engine: &Weak<Engine>, pause: Duration) {
    let Some(engine) = engine.upgrade() else {
        return;
    };
    if untrack(|| engine.is_running.get()) {
        engine.triggers.has_news.set(true);
        return;
    }
    if let Some(timer) = engine.triggers.sending.take() {
        timer.cancel();
    }
    let weak = Rc::downgrade(&engine);
    let send = move || {
        if let Some(engine) = weak.upgrade() {
            let order = Order {
                fetches: false,
                ..engine.order_for_all(false)
            };
            drop(engine.ask(order));
        }
    };
    let timer = unowned(|| after(pause, send));
    engine.triggers.sending.set(Some(timer));
}
