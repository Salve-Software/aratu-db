//! SQLite on a thread of its own, with queries whose results follow the changes of the tables.

mod error;
mod first_answer;
mod live;
mod row;
mod runtime;
#[cfg(feature = "hosted")]
mod shared;
mod store;
#[cfg(test)]
mod tests;
mod value;
mod worker;

use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::task::{Context, Poll};
use std::thread;

use aratu::system::data_directory;
use aratu::{Ignorable, MayBeIgnored, Reply, listen, reply, work_guard};
use serde::de::DeserializeOwned;

pub use error::Error;
pub use live::{Live, LiveParams, delay_first_rows};
use store::Store;
pub use store::{Changes, Transaction};
pub use value::{Params, Value};
use worker::{Job, Worker};

/// A SQLite database. The clones are of the same one, and it closes with the last of them.
#[derive(Clone, Debug)]
pub struct Database {
    jobs: Sender<Job>,
}

impl Database {
    /// Opens the database with this file name in the data directory of the app, or creates it. Each
    /// migration runs once, in order: a new version of the app adds more at the end.
    pub fn open(name: &str, migrations: &'static [&'static str]) -> Self {
        let path = data_directory().join(name);
        #[cfg(feature = "hosted")]
        return shared::open(path, |path| Self::start(path, migrations));
        #[cfg(not(feature = "hosted"))]
        Self::start(path, migrations)
    }

    fn start(path: PathBuf, migrations: &'static [&'static str]) -> Self {
        let (jobs, received) = channel();
        let thread = thread::Builder::new().name("aratu-database".into());
        let work = move || Worker::open(&path, migrations).run(&received);
        thread.spawn(work).expect("a thread for the database");
        Self { jobs }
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
        Pending(reply)
    }

    pub(crate) fn send(&self, job: impl FnOnce(&mut Worker) + Send + 'static) {
        let guard = work_guard();
        let run = move |worker: &mut Worker| {
            job(worker);
            worker.keep(guard);
        };
        let _ = self.jobs.send(Job {
            run: Box::new(run),
            is_alone: runtime::is_recorded(),
        });
    }
}

/// The result of a statement, for who awaits it. A handler may end with it: the statement runs all the
/// same.
#[derive(Debug)]
pub struct Pending<T>(Reply<Result<T, Error>>);

impl<T> MayBeIgnored for Pending<T> {}

impl<T> Future for Pending<T> {
    type Output = Result<T, Error>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let result = Pin::new(&mut self.0).poll(context);
        result.map(|result| result.unwrap_or(Err(Error::Closed)))
    }
}
