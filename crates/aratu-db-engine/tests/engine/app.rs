//! An app without a window, and the tables of the tests.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use aratu::{Headless, column, spawn, text};
use aratu_db_engine::{Database, Error, Pending};
use serde::Deserialize;

pub(crate) const NOTES: &[&str] = &[
    "CREATE TABLE notes (id INTEGER PRIMARY KEY, title TEXT NOT NULL UNIQUE, done INTEGER)",
    "CREATE TABLE tags (
        note INTEGER NOT NULL REFERENCES notes (id) ON DELETE CASCADE,
        name TEXT NOT NULL
    )",
];
pub(crate) const INSERT: &str = "INSERT INTO notes (title) VALUES (?1)";
const LONGEST_WAIT: Duration = Duration::from_mins(1);

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(crate) struct Note {
    pub(crate) id: i64,
    pub(crate) title: String,
    pub(crate) done: Option<bool>,
}

pub(crate) fn note(id: i64, title: &str) -> Note {
    Note {
        id,
        title: title.into(),
        done: None,
    }
}

pub(crate) fn app() -> Headless {
    Headless::new(100.0, 100.0, 1.0, || column().child(text("App")))
}

pub(crate) fn app_with_notes(titles: &[&str]) -> (Headless, Database) {
    let mut app = app();
    let database = Database::open("notes.db", NOTES);
    for title in titles {
        wait(&mut app, database.execute(INSERT, (*title,))).expect("a new note");
    }
    (app, database)
}

// `settle` alone gives up while many answers come for longer than about a second, as they do on a busy computer.
pub(crate) fn wait<T: 'static>(app: &mut Headless, pending: Pending<T>) -> Result<T, Error> {
    let (answer, start) = (Rc::new(RefCell::new(None)), Instant::now());
    let place = Rc::clone(&answer);
    spawn(async move { *place.borrow_mut() = Some(pending.await) });
    while answer.borrow().is_none() && start.elapsed() < LONGEST_WAIT {
        app.advance(1e-6);
    }
    app.settle();
    answer.take().expect("an answer")
}
