//! Queries that run again when their tables change.

use std::fmt;
use std::marker::PhantomData;
use std::mem;
use std::ops::Deref;
use std::sync::Arc;

use aratu::{Fixed, FromSignal, IntoItems, Items, Reactive, Signal, batch, effect, signal};
use serde::de::DeserializeOwned;

use crate::follow::{Query, follow};
use crate::row::Columns;
use crate::store::{RowsHasher, Store};
use crate::{Database, Error, Params};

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

struct Rows<T> {
    sql: Arc<str>,
    params: Params,
    columns: Columns,
    hash_of_sent: Option<u64>,
    row: PhantomData<fn() -> T>,
}

impl<T: DeserializeOwned + Send + 'static> Query for Rows<T> {
    type Answer = Vec<T>;

    fn sql(&self) -> &str {
        &self.sql
    }

    fn read(&mut self, store: &mut Store, _has_changed: bool) -> Result<Option<Vec<T>>, Error> {
        let before = self.hash_of_sent.take();
        let mut hasher = RowsHasher::default();
        let rows = store.query(&self.sql, &self.params, self.columns, |row| hasher.add(row))?;
        self.hash_of_sent = Some(hasher.finish());
        Ok((self.hash_of_sent != before).then_some(rows))
    }
}

pub(crate) fn live<T: DeserializeOwned + Send + 'static>(
    database: &Database,
    columns: Columns,
    statement: impl Fn() -> (Arc<str>, Params) + 'static,
) -> Live<T> {
    let live = Live::new();
    let rows = Rows {
        sql: "".into(),
        params: Params::default(),
        columns,
        hash_of_sent: None,
        row: PhantomData,
    };
    let taker = database.clone();
    let take = move |answer| taker.drop_rows(live.take(answer));
    follow(database, rows, take, |follow| {
        effect(move || {
            let (sql, params) = statement();
            follow.update(move |rows| {
                rows.sql = sql;
                rows.params = params;
            });
        });
    });
    live
}
