use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use aratu::system::data_directory;
use aratu::{Ignorable, is_taped, listen, reply, work_guard};
use serde::de::DeserializeOwned;

use crate::jobs::{Job, Jobs, Migrations};
use crate::live::LiveParams;
use crate::open_files::{self, File};
use crate::row::Columns;
use crate::store::{Changes, Store, Transaction};
use crate::worker::Worker;
use crate::{Error, Live, PagedQuery, Pages, Params, Pending, live, pages};

// For fewer rows it takes longer to wake the other thread.
const LONG_LIST: usize = 100;

/// A SQLite database. Its clones share one connection, which closes with the last of them.
#[derive(Clone, Debug)]
pub struct Database {
    jobs: Arc<Jobs>,
}

impl Database {
    /// Opens or creates the file with this name in the data directory of the app. Each migration runs once, in order: a new
    /// version of the app adds its own at the end. A file that is already open gives the same database.
    pub fn open(name: &str, migrations: &'static [&'static str]) -> Self {
        Self::open_with(name, Some(migrations))
    }

    /// Opens or creates a file like `open`, and leaves its tables as they are, whatever migrations it had. This is for a
    /// layer that calls `migrate`.
    pub fn open_unversioned(name: &str) -> Self {
        Self::open_with(name, None)
    }

    fn open_with(name: &str, migrations: Migrations) -> Self {
        let path = data_directory().join(name);
        match open_files::open(path, |path| Jobs::start(path, migrations)) {
            File::New(jobs) => Self { jobs },
            File::AlreadyOpen(jobs) => {
                let database = Self { jobs };
                database.send(move |worker| worker.migrate(migrations));
                database
            }
        }
    }

    /// Runs a statement that returns no rows, even if the result is not awaited.
    pub fn execute(&self, sql: impl Into<String>, params: impl Into<Params>) -> Pending<Changes> {
        let (sql, params) = (sql.into(), params.into());
        self.run(move |store| store.execute(&sql, &params))
    }

    /// Runs a query. A struct takes the columns by name, and a tuple by position. A list or a struct in a column is read from
    /// JSON.
    pub fn query<T: DeserializeOwned + Send + 'static>(
        &self,
        sql: impl Into<String>,
        params: impl Into<Params>,
    ) -> Pending<Vec<T>> {
        self.read(sql.into(), params.into(), Columns::ByName)
    }

    /// Runs a query whose columns have the order of the fields of the struct, which is quicker than to find each by its name.
    pub fn query_in_order<T: DeserializeOwned + Send + 'static>(
        &self,
        sql: impl Into<String>,
        params: impl Into<Params>,
    ) -> Pending<Vec<T>> {
        self.read(sql.into(), params.into(), Columns::InOrder)
    }

    fn read<T: DeserializeOwned + Send + 'static>(
        &self,
        sql: String,
        params: Params,
        columns: Columns,
    ) -> Pending<Vec<T>> {
        self.run(move |store| store.query(&sql, &params, columns, |_| Ok(())))
    }

    /// Runs several statements on the thread of the database. An error undoes all of them.
    pub fn transaction<T: Send + 'static>(
        &self,
        statements: impl FnOnce(&mut Transaction<'_>) -> Result<T, Error> + Send + 'static,
    ) -> Pending<T> {
        self.run(move |store| store.transaction(statements))
    }

    /// Runs statements that change tables, in a transaction without foreign keys. To drop a table does not delete the rows
    /// that refer to it then.
    pub fn migrate<T: Send + 'static>(
        &self,
        statements: impl FnOnce(&mut Transaction<'_>) -> Result<T, Error> + Send + 'static,
    ) -> Pending<T> {
        self.run(move |store| store.without_foreign_keys(|store| store.transaction(statements)))
    }

    /// Returns the rows of a query as a signal. It follows the tables that the query reads until its scope ends. The
    /// parameters can be a closure that reads signals.
    pub fn live<T: DeserializeOwned + Send + 'static, Kind>(
        &self,
        sql: &str,
        params: impl LiveParams<Kind>,
    ) -> Live<T> {
        let (sql, params) = (Arc::<str>::from(sql), params.into_closure());
        live::live(self, Columns::ByName, move || (Arc::clone(&sql), params()))
    }

    /// Returns rows like `live`, for a statement that changes too, such as an order that the user chooses. The closure reads
    /// signals and returns the SQL with its parameters. The old rows stay until the new ones are read.
    pub fn live_with<T, Sql, P>(&self, statement: impl Fn() -> (Sql, P) + 'static) -> Live<T>
    where
        T: DeserializeOwned + Send + 'static,
        Sql: Into<Arc<str>>,
        P: Into<Params>,
    {
        live::live(self, Columns::ByName, move || {
            let (sql, params) = statement();
            (sql.into(), params.into())
        })
    }

    /// Returns rows like `live_with`, for columns that have the order of the fields of the struct.
    pub fn live_in_order<T, Sql, P>(&self, statement: impl Fn() -> (Sql, P) + 'static) -> Live<T>
    where
        T: DeserializeOwned + Send + 'static,
        Sql: Into<Arc<str>>,
        P: Into<Params>,
    {
        live::live(self, Columns::InOrder, move || {
            let (sql, params) = statement();
            (sql.into(), params.into())
        })
    }

    /// Returns the rows of a query page by page, and follows the tables that it reads until its scope ends. The closure can read
    /// signals: another query begins again with its first page.
    pub fn pages<T: DeserializeOwned + Send + 'static, Q: PagedQuery>(
        &self,
        page: usize,
        query: impl Fn() -> Q + 'static,
    ) -> Pages<T> {
        pages::pages(self, page, query)
    }

    /// Calls `handler` with the names of the tables that were written, once for a burst of writes, until its scope ends. The
    /// live queries are up to date by then.
    pub fn on_change<R: Ignorable>(&self, mut handler: impl FnMut(&[String]) -> R + 'static) {
        let listener = listen(move |tables: Vec<String>| {
            handler(&tables);
        });
        self.send(move |worker| worker.add_listener(listener));
    }

    fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Store) -> Result<T, Error> + Send + 'static,
    ) -> Pending<T> {
        let (sender, reply) = reply();
        self.send(move |worker| {
            let result = match &mut worker.store {
                Ok(store) => catch_unwind(AssertUnwindSafe(|| work(store))),
                Err(error) => Ok(Err(error.clone())),
            };
            let result = result.unwrap_or(Err(Error::Panicked));
            worker.answer_later(move || {
                if let Some(error) = result.as_ref().err().filter(|_| !sender.is_awaited()) {
                    eprintln!("a write to the database failed: {error}");
                }
                sender.send(result);
            });
        });
        Pending::new(reply)
    }

    // To free the memory of a long list takes longer than all else that the UI thread does with it.
    pub(crate) fn drop_rows<T: Send + 'static>(&self, rows: Vec<T>) {
        if rows.len() >= LONG_LIST {
            self.jobs.send(Job {
                run: Box::new(move |_| drop(rows)),
                is_alone: is_taped(),
            });
        }
    }

    pub(crate) fn send(&self, job: impl FnOnce(&mut Worker) + Send + 'static) {
        let guard = work_guard();
        let run = move |worker: &mut Worker| {
            job(worker);
            worker.keep(guard);
        };
        self.jobs.send(Job {
            run: Box::new(run),
            is_alone: is_taped(),
        });
    }
}
