//! The databases that are open in the screens that another app shows. They stay open for the next screen.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use crate::Database;

static OPEN: Mutex<Vec<(PathBuf, Database)>> = Mutex::new(Vec::new());

pub(crate) fn open(path: PathBuf, start: impl FnOnce(PathBuf) -> Database) -> Database {
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, database)) = open.iter().find(|(known, _)| *known == path) {
        return database.clone();
    }
    let database = start(path.clone());
    open.push((path, database.clone()));
    database
}
