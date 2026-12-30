use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use aratu::system::data_directory;
use aratu::{Ignorable, listen, reply, work_guard};
use serde::de::DeserializeOwned;

use crate::jobs::{Job, Jobs, Migrations};
use crate::live::LiveParams;
use crate::open_files::{self, File};
use crate::store::{Changes, Store, Transaction};
use crate::worker::Worker;
use crate::{Error, Live, Params, Pending, live, runtime};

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

    /// Runs a statement that returns no rows. It runs even if the result is not awaited.
    pub fn execute(&self, sql: impl Into<String>, params: impl Into<Params>) -> Pending<Changes> {
        let (sql, params) = (sql.into(), params.into());
        self.run(move |store| store.execute(&sql, &params))
    }

    /// Returns the rows of a query. A struct takes the columns by name and a tuple by position, and
    /// a list or a struct inside of them is read from JSON.
    pub fn query<T: DeserializeOwned + Send + 'static>(
        &self,
        sql: impl Into<String>,
        params: impl Into<Params>,
    ) -> Pending<Vec<T>> {
        let (sql, params) = (sql.into(), params.into());
        self.run(move |store| store.query(&sql, &params, |_| Ok(())))
    }

    /// Runs several statements on the thread of the database. An error undoes all of them.
    pub fn transaction<T: Send + 'static>(
        &self,
        statements: impl FnOnce(&mut Transaction<'_>) -> Result<T, Error> + Send + 'static,
    ) -> Pending<T> {
        self.run(move |store| store.transaction(statements))
    }

    /// Runs statements that change tables, as `transaction` does and without foreign keys. A table that is created again
    /// then keeps the rows that refer to it.
    pub fn migrate<T: Send + 'static>(
        &self,
        statements: impl FnOnce(&mut Transaction<'_>) -> Result<T, Error> + Send + 'static,
    ) -> Pending<T> {
        self.run(move |store| store.without_foreign_keys(|store| store.transaction(statements)))
    }

    /// Returns the rows of a query, which follow the changes made through this database until the scope
    /// ends. The parameters can be a closure that reads signals.
    pub fn live<T: DeserializeOwned + Send + 'static, Kind>(
        &self,
        sql: &str,
        params: impl LiveParams<Kind>,
    ) -> Live<T> {
        let (sql, params) = (Arc::<str>::from(sql), params.into_closure());
        live::live(self, move || (Arc::clone(&sql), params()))
    }

    /// Returns the rows as `live` does, for a statement that changes too, as by the order that the user chose. The
    /// closure reads signals, and returns it with its parameters. The rows stay until the new ones are there.
    pub fn live_with<T, Sql, P>(&self, statement: impl Fn() -> (Sql, P) + 'static) -> Live<T>
    where
        T: DeserializeOwned + Send + 'static,
        Sql: Into<Arc<str>>,
        P: Into<Params>,
    {
        live::live(self, move || {
            let (sql, params) = statement();
            (sql.into(), params.into())
        })
    }

    /// Calls `handler` with the names of the tables that were written through this database, once for a burst of
    /// writes, until its scope ends. A `live` query needs none of this.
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
                    eprintln!("the database refused a change: {error}");
                }
                sender.send(result);
            });
        });
        Pending::new(reply)
    }

    pub(crate) fn send(&self, job: impl FnOnce(&mut Worker) + Send + 'static) {
        let guard = work_guard();
        let run = move |worker: &mut Worker| {
            job(worker);
            worker.keep(guard);
        };
        self.jobs.send(Job {
            run: Box::new(run),
            is_alone: runtime::is_recorded(),
        });
    }
}
