//! The files that are open in this process. A file that is opened again gives the same database, so that the live queries
//! of each part of an app follow the writes of all others.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use crate::worker::Jobs;

static OPEN: Mutex<BTreeMap<PathBuf, Weak<Jobs>>> = Mutex::new(BTreeMap::new());

pub(crate) enum File {
    New(Arc<Jobs>),
    AlreadyOpen(Arc<Jobs>),
}

pub(crate) fn open(path: PathBuf, start: impl FnOnce(&Path) -> Jobs) -> File {
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(jobs) = open.get(&path).and_then(Weak::upgrade) {
        return File::AlreadyOpen(jobs);
    }
    let jobs = Arc::new(start(&path));
    open.retain(|_, jobs| jobs.strong_count() > 0);
    open.insert(path, Arc::downgrade(&jobs));
    File::New(jobs)
}
