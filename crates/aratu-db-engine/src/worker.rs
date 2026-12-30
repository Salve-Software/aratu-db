//! The thread of a database: the statements in their order, and the live queries that follow them.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender as JobSender, channel};
use std::thread;
use std::time::{Duration, Instant};

use aratu::{Sender, WorkGuard};

use crate::Error;
use crate::store::Store;

const LONGEST_BURST: Duration = Duration::from_millis(8);

pub(crate) struct Job {
    pub(crate) run: Box<dyn FnOnce(&mut Worker) + Send>,
    pub(crate) is_alone: bool,
}

// The thread of the database ends when this is dropped, after the remaining jobs.
#[derive(Debug)]
pub(crate) struct Jobs(JobSender<Job>);

impl Jobs {
    pub(crate) fn send(&self, job: Job) {
        let _ = self.0.send(job);
    }
}

pub(crate) fn start(path: &Path, migrations: Migrations) -> Jobs {
    let (sender, received) = channel();
    let thread = thread::Builder::new().name("aratu-database".into());
    let path = path.to_owned();
    let work = move || Worker::open(&path, migrations).run(&received);
    thread.spawn(work).expect("a thread for the database");
    Jobs(sender)
}

pub(crate) type Migrations = Option<&'static [&'static str]>;
pub(crate) type HashOfRowsSent = Option<u64>;
type Run = Box<dyn FnMut(Result<&mut Store, Error>, &mut HashOfRowsSent) + Send>;

pub(crate) struct LiveQuery {
    id: u64,
    sql: Arc<str>,
    tables: BTreeSet<String>,
    sent: HashOfRowsSent,
    run: Run,
}

impl LiveQuery {
    pub(crate) fn new(
        id: u64,
        sql: Arc<str>,
        run: impl FnMut(Result<&mut Store, Error>, &mut HashOfRowsSent) + Send + 'static,
    ) -> Self {
        Self {
            id,
            sql,
            tables: BTreeSet::new(),
            sent: None,
            run: Box::new(run),
        }
    }

    fn run(&mut self, store: Result<&mut Store, Error>) {
        (self.run)(store, &mut self.sent);
    }

    fn follow_tables(&mut self, store: &mut Store) {
        self.tables = store.tables_read_by(&self.sql).unwrap_or_default();
    }
}

pub(crate) struct Worker {
    pub(crate) store: Result<Store, Error>,
    live: Vec<LiveQuery>,
    listeners: Vec<Sender<Vec<String>>>,
    answers: Vec<Box<dyn FnOnce()>>,
    guards: Vec<WorkGuard>,
}

impl Worker {
    fn open(path: &Path, migrations: Migrations) -> Self {
        let store = Store::open(path).and_then(|mut store| {
            if let Some(migrations) = migrations {
                store.migrate(migrations)?;
            }
            store.take_changed();
            Ok(store)
        });
        Self {
            store: store.map_err(cannot_open),
            live: Vec::new(),
            listeners: Vec::new(),
            answers: Vec::new(),
            guards: Vec::new(),
        }
    }

    pub(crate) fn migrate(&mut self, migrations: Migrations) {
        if let Some(migrations) = migrations
            && let Ok(store) = &mut self.store
            && let Err(error) = store.migrate(migrations)
        {
            self.store = Err(cannot_open(error));
        }
    }

    fn run(mut self, jobs: &Receiver<Job>) {
        while let Ok(Job { run, mut is_alone }) = jobs.recv() {
            run(&mut self);
            let start = Instant::now();
            while !is_alone
                && start.elapsed() < LONGEST_BURST
                && let Ok(next) = jobs.try_recv()
            {
                (next.run)(&mut self);
                is_alone = next.is_alone;
            }
            self.refresh();
            self.answers.drain(..).for_each(|answer| answer());
            self.guards.clear();
        }
    }

    fn refresh(&mut self) {
        let Ok(store) = &mut self.store else {
            return;
        };
        let changed = store.take_changed();
        let is_new_schema = changed.contains("sqlite_master");
        for query in &mut self.live {
            if is_new_schema {
                query.follow_tables(store);
            }
            if is_new_schema || !query.tables.is_disjoint(&changed) {
                query.run(Ok(store));
            }
        }
        if !changed.is_empty() {
            self.listeners.retain(Sender::is_heard);
            for listener in &self.listeners {
                listener.send(changed.iter().cloned().collect());
            }
        }
    }

    pub(crate) fn add_listener(&mut self, listener: Sender<Vec<String>>) {
        self.listeners.push(listener);
    }

    // After the live queries, so that who waits for a change finds them up to date.
    pub(crate) fn answer_later(&mut self, answer: impl FnOnce() + 'static) {
        self.answers.push(Box::new(answer));
    }

    pub(crate) fn keep(&mut self, guard: WorkGuard) {
        self.guards.push(guard);
    }

    pub(crate) fn set_live(&mut self, mut query: LiveQuery) {
        let before = self.live.iter().position(|known| known.id == query.id);
        if let Some(before) = before {
            query.sent = self.live.remove(before).sent;
        }
        match &mut self.store {
            Ok(store) => {
                query.follow_tables(store);
                query.run(Ok(store));
                self.live.push(query);
            }
            Err(error) => query.run(Err(error.clone())),
        }
    }

    pub(crate) fn remove_live(&mut self, id: u64) {
        self.live.retain(|query| query.id != id);
    }
}

fn cannot_open(error: Error) -> Error {
    let error = match error {
        Error::Open(_) => error,
        other => Error::Open(other.to_string()),
    };
    eprintln!("{error}");
    error
}
