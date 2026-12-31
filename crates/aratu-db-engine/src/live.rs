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
    pub(crate) fn new() -> Self {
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

    pub(crate) fn replace(self, new: Vec<T>) -> Vec<T> {
        let mut old = Vec::new();
        batch(|| {
            self.rows.update(|rows| old = mem::replace(rows, new));
            self.confirm();
        });
        old
    }

    pub(crate) fn append(self, new: Vec<T>) {
        batch(|| {
            self.rows.update(|rows| rows.extend(new));
            self.confirm();
        });
    }

    pub(crate) fn confirm(self) {
        self.progress.set(Progress::Read);
    }

    pub(crate) fn fail(self, error: Error) {
        self.progress.set(Progress::Failed(error));
    }

    fn take(self, answer: Result<Vec<T>, Error>) -> Vec<T> {
        match answer {
            Ok(rows) => self.replace(rows),
            Err(error) => {
                self.fail(error);
                Vec::new()
            }
        }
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

    fn sql(&self) -> String {
        self.sql.to_string()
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
