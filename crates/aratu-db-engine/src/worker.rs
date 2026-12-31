//! What the thread of a database does: it runs the jobs in order, and then the live queries whose tables changed.

use std::mem;
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use aratu::{Sender, WorkGuard};

use crate::Error;
use crate::follow::Run;
use crate::jobs::{Job, Migrations};
use crate::run_mode::RunMode;
use crate::store::{SCHEMA_TABLE, Store, TablesRead};

const LONGEST_BURST: Duration = Duration::from_millis(8);
// The UI thread may be waiting for its first rows.
const LONGEST_BURST_WITH_A_NEW_QUERY: Duration = Duration::from_millis(1);

struct Follower {
    id: u64,
    query: Arc<Mutex<dyn Run>>,
    tables: TablesRead,
    is_due: bool,
}

impl Follower {
    fn run(&mut self, store: &mut Result<Store, Error>, has_changed: bool) {
        let mut query = self.query.lock().unwrap_or_else(PoisonError::into_inner);
        let store = match store {
            Ok(store) => store,
            Err(error) => return query.run(Err(error.clone()), has_changed),
        };
        let tables = store.note_tables_read(|store| query.run(Ok(store), has_changed));
        if !tables.is_empty() {
            self.tables = tables;
        }
    }
}

pub(crate) struct Worker {
    pub(crate) store: Result<Store, Error>,
    followers: Vec<Follower>,
    listeners: Vec<Sender<Vec<String>>>,
    answers: Vec<Box<dyn FnOnce()>>,
    guards: Vec<WorkGuard>,
}

impl Worker {
    pub(crate) fn open(path: &Path, mode: RunMode, migrations: Migrations) -> Self {
        let store = Store::open(path, mode).and_then(|mut store| {
            if let Some(migrations) = migrations {
                store.migrate(migrations)?;
            }
            store.take_changed();
            Ok(store)
        });
        Self {
            store: store.map_err(cannot_open),
            followers: Vec::new(),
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

    pub(crate) fn run_burst(&mut self, first: Job, jobs: &Receiver<Job>) {
        let Job { run, mut is_alone } = first;
        run(self);
        let start = Instant::now();
        while !is_alone
            && start.elapsed() < self.longest_burst()
            && let Ok(next) = jobs.try_recv()
        {
            (next.run)(self);
            is_alone = next.is_alone;
        }
        self.refresh();
    }

    pub(crate) fn answer(&mut self) {
        self.answers.drain(..).for_each(|answer| answer());
        self.guards.clear();
    }

    fn longest_burst(&self) -> Duration {
        if self.followers.iter().any(|follower| follower.is_due) {
            LONGEST_BURST_WITH_A_NEW_QUERY
        } else {
            LONGEST_BURST
        }
    }

    fn refresh(&mut self) {
        let changed = self.store.as_mut().map(Store::take_changed);
        let changed = changed.unwrap_or_default();
        let is_new_schema = changed.tables.contains(SCHEMA_TABLE);
        for follower in &mut self.followers {
            let is_due = mem::take(&mut follower.is_due);
            let has_changed = is_new_schema || follower.tables.have_any_of(&changed.tables);
            if is_due || has_changed {
                follower.run(&mut self.store, has_changed);
            }
        }
        let told = changed.tables.difference(&changed.untold);
        if told.clone().next().is_some() {
            self.listeners.retain(Sender::is_heard);
            for listener in &self.listeners {
                listener.send(told.clone().cloned().collect());
            }
        }
    }

    pub(crate) fn add_listener(&mut self, listener: Sender<Vec<String>>) {
        self.listeners.push(listener);
    }

    // The live queries run first, so that they are up to date when a write is answered.
    pub(crate) fn answer_later(&mut self, answer: impl FnOnce() + 'static) {
        self.answers.push(Box::new(answer));
    }

    pub(crate) fn keep(&mut self, guard: WorkGuard) {
        self.guards.push(guard);
    }

    pub(crate) fn run_soon(&mut self, id: u64, query: Arc<Mutex<dyn Run>>) {
        let mut followers = self.followers.iter_mut();
        if let Some(known) = followers.find(|follower| follower.id == id) {
            known.is_due = true;
            return;
        }
        self.followers.push(Follower {
            id,
            query,
            tables: TablesRead::default(),
            is_due: true,
        });
    }

    pub(crate) fn forget(&mut self, id: u64) {
        self.followers.retain(|follower| follower.id != id);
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
