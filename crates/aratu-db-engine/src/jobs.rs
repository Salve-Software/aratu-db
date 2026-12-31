//! The queue of a database, and the thread that runs its jobs.

use std::path::Path;
use std::sync::mpsc::{Sender, channel};
use std::thread;

use crate::run_mode::RunMode;
use crate::turns::Turns;
use crate::worker::Worker;

pub(crate) type Migrations = Option<&'static [&'static str]>;

pub(crate) struct Job {
    pub(crate) run: Box<dyn FnOnce(&mut Worker) + Send>,
    pub(crate) is_alone: bool,
}

#[derive(Debug)]
pub(crate) struct Jobs(Sender<Job>);

impl Jobs {
    pub(crate) fn start(path: &Path, migrations: Migrations) -> Self {
        let (sender, received) = channel();
        let (path, mode) = (path.to_owned(), RunMode::current());
        let work = move || {
            let turns = Turns::at(&path, mode);
            let mut worker = turns.take(|| Worker::open(&path, mode, migrations));
            while let Ok(job) = received.recv() {
                turns.take(|| worker.run_burst(job, &received));
                worker.answer();
            }
            turns.take(|| drop(worker));
        };
        let thread = thread::Builder::new().name("aratu-database".into());
        thread.spawn(work).expect("a thread for the database");
        Self(sender)
    }

    pub(crate) fn send(&self, job: Job) {
        let _ = self.0.send(job);
    }
}
