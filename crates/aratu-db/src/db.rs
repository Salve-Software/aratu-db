use std::fmt;
use std::marker::PhantomData;

use aratu::{Ignorable, Moment, Signal, signal, spawn};
use aratu_db_core::Schema;
use aratu_db_engine::{Changes, Database, Error, Live, LiveParams, Params, Pending};
#[cfg(feature = "sync")]
use aratu_db_sync::Syncing;
use serde::de::DeserializeOwned;

use crate::keys::Keys;
use crate::open::{self, Tables};
use crate::{Row, Select, Table, Transaction, UnfilteredDelete, Update};

/// The database of an app. It is `Copy`, like a signal, so any closure can use it. Open it once, above the `stack`.
///
/// ```no_run
/// # use aratu_db::prelude::*;
/// # use serde::Deserialize;
/// # #[derive(Clone, PartialEq, Deserialize, Table)]
/// # #[table(name = "tasks")]
/// # struct Task { #[column(primary_key)] id: i64, title: String, is_done: bool }
/// # fn example(search: aratu::Signal<String>) {
/// let db = Db::open("tasks.db", tables![Task]);
/// let open_tasks = db
///     .select::<Task>()
///     .filter(Task::is_done.eq(false).and(Task::title.contains(search)))
///     .order_by(Task::title.asc())
///     .limit(100)
///     .live();
/// db.insert(Task { id: 1, title: "Milk".into(), is_done: false });
/// db.update::<Task>().set(Task::is_done, true).filter(Task::id.eq(1)).run();
/// db.delete::<Task>().filter(Task::id.eq(1)).run();
/// # }
/// ```
#[derive(Clone, Copy)]
pub struct Db {
    database: Signal<Database>,
    opening: Signal<Opening>,
    keys: Option<Signal<Keys>>,
    #[cfg(feature = "sync")]
    pub(crate) syncing: Signal<Option<Syncing>>,
    not_send: PhantomData<*const ()>,
}

#[derive(Clone, PartialEq)]
enum Opening {
    Underway,
    Done,
    Failed(Error),
}

impl fmt::Debug for Db {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Db").finish_non_exhaustive()
    }
}

impl Db {
    /// Opens or creates the database file with this name, and migrates its tables if the declared ones changed. Queries can
    /// start at once: they wait for the migration.
    pub fn open(name: &str, schema: Schema) -> Self {
        let database = Database::open_unversioned(name);
        Self::open_with(name, database, schema, None, |_, tables| Ok(tables))
    }

    pub(crate) fn open_with(
        name: &str,
        database: Database,
        schema: Schema,
        keys: Option<Keys>,
        prepare: impl FnOnce(&mut aratu_db_engine::Transaction<'_>, Tables) -> Result<Tables, Error>
        + Send
        + 'static,
    ) -> Self {
        let migration = open::migrate(&database, schema, prepare);
        open::show_in_studio(name, &database, schema);
        let db = Self {
            database: signal(database),
            opening: signal(Opening::Underway),
            keys: keys.map(signal),
            #[cfg(feature = "sync")]
            syncing: signal(None),
            not_send: PhantomData,
        };
        spawn(async move {
            let result = migration.await;
            db.opening
                .set(result.map_or_else(Opening::Failed, |()| Opening::Done));
        });
        db
    }

    /// Returns whether the database is open and migrated. Queries do not have to wait for it. Reactive.
    pub fn is_ready(self) -> bool {
        self.opening.with(|opening| *opening == Opening::Done)
    }

    /// Returns why the database could not be opened or migrated. Reactive.
    pub fn error(self) -> Option<Error> {
        self.opening.with(|opening| match opening {
            Opening::Failed(error) => Some(error.clone()),
            Opening::Underway | Opening::Done => None,
        })
    }

    /// Starts a query on a table, or on some of its columns with a struct that derives `Row`.
    pub fn select<R: Row>(self) -> Select<R::Table, R, Self> {
        Select::new(self, R::COLUMNS, self.keys().of::<R::Table>())
    }

    /// Inserts a row, even if the result is not awaited. It fails if the primary key already exists.
    pub fn insert<T: Table>(self, row: T) -> Pending<Changes> {
        let sql = self.keys().insert::<T>().to_owned();
        self.database().execute(sql, row.into_values())
    }

    /// Inserts all rows, or none of them if one fails.
    pub fn insert_all<T: Table>(self, rows: Vec<T>) -> Pending<()> {
        self.transaction(move |tx| tx.insert_all(rows))
    }

    /// Inserts a row, or replaces the one with its primary key, even if that was deleted.
    pub fn upsert<T: Table>(self, row: T) -> Pending<Changes> {
        let sql = self.keys().upsert::<T>().to_owned();
        self.database().execute(sql, row.into_values())
    }

    /// Inserts or replaces all rows, or none of them if one fails.
    pub fn upsert_all<T: Table>(self, rows: Vec<T>) -> Pending<()> {
        self.transaction(move |tx| tx.upsert_all(rows))
    }

    /// Starts an update. It also sets the `updated_at` column, unless `set` does.
    pub fn update<T: Table>(self) -> Update<T, Self> {
        Update::new(self)
    }

    /// Starts a deletion. A deleted row stays in the table with a `deleted_at`, and typed queries no longer find it.
    pub fn delete<T: Table>(self) -> UnfilteredDelete<T, Self> {
        UnfilteredDelete::new(self)
    }

    /// Runs several statements on the thread of the database. An error undoes all of them.
    pub fn transaction<A: Send + 'static>(
        self,
        statements: impl FnOnce(&mut Transaction<'_, '_>) -> Result<A, Error> + Send + 'static,
    ) -> Pending<A> {
        let (now, keys) = (Moment::now(), self.keys());
        self.database()
            .transaction(move |tx| statements(&mut Transaction::new(tx, now, keys)))
    }

    /// Runs SQL that returns no rows, even if the result is not awaited.
    pub fn execute(self, sql: impl Into<String>, params: impl Into<Params>) -> Pending<Changes> {
        self.database().execute(sql, params)
    }

    /// Runs SQL that returns rows. It also finds deleted rows, unless it says `deleted_at IS NULL`.
    pub fn query<R: DeserializeOwned + Send + 'static>(
        self,
        sql: impl Into<String>,
        params: impl Into<Params>,
    ) -> Pending<Vec<R>> {
        self.database().query(sql, params)
    }

    /// Returns the rows of a query like `query`, and follows the tables that it reads until its scope ends.
    pub fn live<R: DeserializeOwned + Send + 'static, Kind>(
        self,
        sql: &str,
        params: impl LiveParams<Kind>,
    ) -> Live<R> {
        self.database().live(sql, params)
    }

    /// Calls `handler` with the names of the tables that were written, once for a burst of writes, until its scope ends.
    pub fn on_change<R: Ignorable>(self, handler: impl FnMut(&[String]) -> R + 'static) {
        self.database().on_change(handler);
    }

    /// Calls `handler` when rows of the table `T` were written, once for a burst of writes, until its scope ends. The live
    /// queries have the new rows by then.
    pub fn on_change_of<T: Table>(self, mut handler: impl FnMut() + 'static) {
        self.on_change(move |tables| {
            if tables.iter().any(|table| table == T::NAME) {
                handler();
            }
        });
    }

    pub(crate) fn keys(self) -> Keys {
        self.keys.map_or_else(Keys::default, Signal::get_untracked)
    }

    /// Returns the database below this one, for code that takes a `Database`.
    pub fn database(self) -> Database {
        self.database.get_untracked()
    }
}
