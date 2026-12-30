//! Queries that run again when their tables change.

use std::fmt;
use std::mem;
use std::ops::Deref;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use aratu::{
    Fixed, FromSignal, IntoItems, Items, Reactive, Signal, batch, effect, listen, on_cleanup,
    signal,
};
use serde::de::DeserializeOwned;

use crate::first_answer::FirstAnswer;
use crate::row::Columns;
use crate::store::{RowsHasher, Store};
use crate::worker::{HashOfRowsSent, LiveQuery};
use crate::{Database, Error, Params, runtime};

/// Lets every live query of a test start without rows and get them a moment later, as on a phone with a slow disk.
pub fn delay_first_rows() {
    runtime::set_slow_disk(true);
}

/// Fixed parameters, or a closure that reads signals.
pub trait LiveParams<Kind> {
    #[doc(hidden)]
    fn into_closure(self) -> Box<dyn Fn() -> Params>;
}

impl<P: Into<Params>> LiveParams<Fixed> for P {
    fn into_closure(self) -> Box<dyn Fn() -> Params> {
        let params = self.into();
        Box::new(move || params.clone())
    }
}

impl<P: Into<Params>, F: Fn() -> P + 'static> LiveParams<Reactive> for F {
    fn into_closure(self) -> Box<dyn Fn() -> Params> {
        Box::new(move || self().into())
    }
}

type Answer<T> = Result<Vec<T>, Error>;

#[derive(Clone, Debug, PartialEq)]
enum Progress {
    Loading,
    Read,
    Failed(Error),
}

/// The rows of a query, as a signal that `list_of` accepts. It also tells whether they are loading, empty or cannot be
/// read.
pub struct Live<T: 'static> {
    rows: Signal<Vec<T>>,
    progress: Signal<Progress>,
}

impl<T> Live<T> {
    fn new() -> Self {
        Self {
            rows: signal(Vec::new()),
            progress: signal(Progress::Loading),
        }
    }

    /// Returns whether the query has no rows, for a screen that says so. It is `false` while they are loading. Reactive.
    pub fn is_empty(self) -> bool {
        let is_read = self.progress.with(|progress| *progress == Progress::Read);
        is_read && self.rows.with(Vec::is_empty)
    }

    /// Returns whether the first rows are still loading. They usually are in the first frame, unless the disk is slow.
    /// Reactive.
    pub fn is_loading(self) -> bool {
        self.progress
            .with(|progress| *progress == Progress::Loading)
    }

    /// Returns why the last read failed. The rows from before stay. Reactive.
    pub fn error(self) -> Option<Error> {
        self.progress.with(|progress| match progress {
            Progress::Failed(error) => Some(error.clone()),
            Progress::Loading | Progress::Read => None,
        })
    }

    fn take(self, answer: Answer<T>) -> Vec<T> {
        let mut old = Vec::new();
        batch(|| {
            let progress = match answer {
                Ok(new) => {
                    self.rows.update(|rows| old = mem::replace(rows, new));
                    Progress::Read
                }
                Err(error) => Progress::Failed(error),
            };
            let is_new = self.progress.with_untracked(|before| *before != progress);
            if is_new {
                self.progress.set(progress);
            }
        });
        old
    }
}

impl<T> Clone for Live<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Live<T> {}

impl<T> fmt::Debug for Live<T> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_struct("Live").finish_non_exhaustive()
    }
}

impl<T> Deref for Live<T> {
    type Target = Signal<Vec<T>>;

    fn deref(&self) -> &Self::Target {
        &self.rows
    }
}

impl<T: Clone + 'static> IntoItems<T, FromSignal> for Live<T> {
    fn into_items(self) -> Items<T> {
        self.rows.into_items()
    }

    fn into_item_reader(self) -> impl Fn() -> Vec<T> + 'static {
        self.rows.into_item_reader()
    }
}

struct Query<T> {
    sql: Arc<str>,
    params: Params,
    columns: Columns,
    deliver: Box<dyn Fn(Answer<T>) + Send>,
}

impl<T: DeserializeOwned> Query<T> {
    fn run(&mut self, store: Result<&mut Store, Error>, sent: &mut HashOfRowsSent) {
        let mut hasher = RowsHasher::default();
        let answer = store.and_then(|store| {
            let read = || store.query(&self.sql, &self.params, self.columns, |row| hasher.add(row));
            catch_unwind(AssertUnwindSafe(read)).unwrap_or(Err(Error::Panicked))
        });
        if let Err(error) = &answer {
            eprintln!("the live query `{}` failed: {error}", self.sql);
        }
        let hash = answer.is_ok().then(|| hasher.finish());
        let is_the_same = hash.is_some() && hash == *sent;
        *sent = hash;
        if !is_the_same {
            (self.deliver)(answer);
        }
    }
}

pub(crate) fn live<T: DeserializeOwned + Send + 'static>(
    database: &Database,
    columns: Columns,
    statement: impl Fn() -> (Arc<str>, Params) + 'static,
) -> Live<T> {
    static LAST_ID: AtomicU64 = AtomicU64::new(0);
    let id = LAST_ID.fetch_add(1, Ordering::Relaxed);
    let live = Live::new();
    let first = FirstAnswer::new();
    let taker = database.clone();
    let later = listen(move |answer| taker.drop_rows(live.take(answer)));

    let (watcher, awaited, last) = (database.clone(), Arc::clone(&first), later.clone());
    effect(move || {
        let (awaited, later) = (Arc::clone(&awaited), later.clone());
        let deliver = move |answer| {
            if let Err(answer) = awaited.offer(answer) {
                later.send(answer);
            }
        };
        let (sql, params) = statement();
        let mut query = Query {
            sql: Arc::clone(&sql),
            params,
            columns,
            deliver: Box::new(deliver),
        };
        let query = LiveQuery::new(id, sql, move |store, sent| query.run(store, sent));
        watcher.send(move |worker| worker.set_live(query));
    });
    let watcher = database.clone();
    on_cleanup(move || watcher.send(move |worker| worker.remove_live(id)));

    if let Some(answer) = first.wait(|answer| last.send(answer)) {
        live.take(answer);
    }
    live
}
