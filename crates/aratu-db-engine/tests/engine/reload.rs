//! What happens to the file when `aratu run` puts a new version of the app in place of the old one.

use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use aratu::system::data_directory;
use aratu::{Headless, show, signal, text};
use aratu_db_engine::Database;

use crate::app::{INSERT, NOTES};

const TIME_TO_CLOSE: Duration = Duration::from_millis(200);

fn wal() -> PathBuf {
    data_directory().join("notes.db-wal")
}

fn write_a_note() {
    let database = Database::open("notes.db", NOTES);
    database.execute(INSERT, ("Milk",));
}

#[test]
fn a_database_deletes_its_wal_as_it_closes() {
    let is_open = signal(true);
    let screen = || {
        write_a_note();
        text("Notes")
    };
    let mut app = Headless::new(100.0, 100.0, 1.0, move || show(is_open, screen));
    app.settle();
    is_open.set(false);
    app.settle();
    thread::sleep(TIME_TO_CLOSE);
    assert!(!wal().exists());
}

#[test]
fn a_reload_keeps_the_wal_for_the_new_version() {
    let mut app = Headless::new(100.0, 100.0, 1.0, || {
        let database = Database::open("notes.db", NOTES);
        database.execute(INSERT, ("Milk",));
        text("Old").on_tap(move || drop(database.execute(INSERT, ("Bread",))))
    });
    app.settle();
    app.reload(|| text("New"));
    app.settle();
    thread::sleep(TIME_TO_CLOSE);
    assert!(wal().exists());
}
