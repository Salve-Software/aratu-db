//! Lets the two copies of SQLite of a reloaded app use one file.
//!
//! `aratu run` loads the new version of an app beside the old one, and each has its own SQLite. The locks of SQLite do not
//! work between two copies in one process, so both would write at once and damage the file. They take turns here.

use std::fs::File;
use std::io;
use std::path::Path;

// On Apple platforms SQLite is a library of the system, and all code in a process uses the same one.
const IS_SQLITE_IN_THE_APP: bool = cfg!(any(feature = "bundled", not(target_vendor = "apple")));

pub(crate) const CAN_RELOAD: bool = cfg!(debug_assertions) && IS_SQLITE_IN_THE_APP;

pub(crate) struct Turns(Option<File>);

impl Turns {
    pub(crate) fn at(database: &Path) -> Self {
        if CAN_RELOAD {
            Self::with_lock_beside(database)
        } else {
            Self(None)
        }
    }

    fn with_lock_beside(database: &Path) -> Self {
        let mut path = database.as_os_str().to_owned();
        path.push("-lock");
        Self(File::create(path).ok())
    }

    pub(crate) fn take<R>(&self, work: impl FnOnce() -> R) -> R {
        let Some(file) = &self.0 else {
            return work();
        };
        let is_locked = lock(file).is_ok();
        let result = work();
        if is_locked {
            let _ = unlock(file);
        }
        result
    }
}

#[cfg(not(target_os = "android"))]
fn lock(file: &File) -> io::Result<()> {
    file.lock()
}

#[cfg(not(target_os = "android"))]
fn unlock(file: &File) -> io::Result<()> {
    file.unlock()
}

// The standard library has no file locks on Android.
#[cfg(target_os = "android")]
fn lock(file: &File) -> io::Result<()> {
    Ok(rustix::fs::flock(
        file,
        rustix::fs::FlockOperation::LockExclusive,
    )?)
}

#[cfg(target_os = "android")]
fn unlock(file: &File) -> io::Result<()> {
    Ok(rustix::fs::flock(file, rustix::fs::FlockOperation::Unlock)?)
}

#[cfg(test)]
mod tests {
    use std::env::temp_dir;
    use std::fs;
    use std::process;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::Duration;

    use super::*;

    #[test]
    fn two_copies_never_work_at_the_same_time() {
        static IS_WORKING: AtomicBool = AtomicBool::new(false);
        let database = temp_dir().join(format!("aratu-db-turns-{}.db", process::id()));
        let work = || {
            let turns = Turns::with_lock_beside(&database);
            for _ in 0..50 {
                turns.take(|| {
                    assert!(!IS_WORKING.swap(true, Ordering::SeqCst), "both work");
                    thread::sleep(Duration::from_micros(20));
                    IS_WORKING.store(false, Ordering::SeqCst);
                });
            }
        };
        thread::scope(|scope| {
            scope.spawn(work);
            scope.spawn(work);
        });
        let mut lock = database.into_os_string();
        lock.push("-lock");
        fs::remove_file(lock).expect("the file of the lock");
    }
}
