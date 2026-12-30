//! The queue of a database, and the thread that runs its jobs.

use std::path::Path;
use std::sync::mpsc::{Sender, channel};
use std::thread;

use crate::runtime::{self, IS_SQLITE_IN_THE_APP};
use crate::turns::Turns;
use crate::worker::Worker;

pub(crate) type Migrations = Option<&'static [&'static str]>;

pub(crate) struct Job {
    pub(crate) run: Box<dyn FnOnce(&mut Worker) + Send>,
    pub(crate) is_alone: bool,
}

#[derive(Debug)]
pub(crate) struct Jobs {
    sender: Sender<Job>,
    code_version: u32,
}

impl Jobs {
    pub(crate) fn start(path: &Path, migrations: Migrations) -> Self {
        let (sender, received) = channel();
        let path = path.to_owned();
        let work = move || {
            let turns = Turns::at(&path);
            let mut worker = turns.take(|| Worker::open(&path, migrations));
            while let Ok(job) = received.recv() {
                turns.take(|| worker.run_burst(job, &received));
                worker.answer();
            }
            worker.close();
        };
        let thread = thread::Builder::new().name("aratu-database".into());
        thread.spawn(work).expect("a thread for the database");
        Self {
            sender,
            code_version: runtime::code_version(),
        }
    }

    pub(crate) fn send(&self, job: Job) {
        let _ = self.sender.send(job);
    }
}

// After a reload, the old copy of SQLite does not know of the new one. As the last user of the file it would delete the
// `-wal` that the new copy writes to, and those writes would be lost.
impl Drop for Jobs {
    fn drop(&mut self) {
        if IS_SQLITE_IN_THE_APP && self.code_version != runtime::code_version() {
            self.send(Job {
                run: Box::new(|worker| worker.stays_open = true),
                is_alone: true,
            });
        }
    }
}
