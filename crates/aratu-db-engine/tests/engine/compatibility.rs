//! Opens a file of `aratu::database` 0.1.2, which was copied while its app was running. As after the system ends an app,
//! almost all of it is still in the `-wal`.

use std::fs;

use aratu::Moment;
use aratu::system::data_directory;
use aratu_db_engine::{Database, Error};

use crate::app::{app, wait};

const NOTES: &str = "CREATE TABLE notes (id INTEGER PRIMARY KEY, title TEXT NOT NULL UNIQUE, is_done INTEGER NOT NULL DEFAULT 0, sent TEXT, price REAL, photo BLOB)";
const TAGS: &str = "CREATE TABLE tags (note INTEGER NOT NULL REFERENCES notes (id) ON DELETE CASCADE, name TEXT NOT NULL); CREATE INDEX tags_note ON tags (note)";
const COLORS: &str = "ALTER TABLE tags ADD COLUMN color TEXT NOT NULL DEFAULT 'gray'";

type Note = (
    i64,
    String,
    bool,
    Option<Moment>,
    Option<f64>,
    Option<Vec<u8>>,
);

fn open_old_file(migrations: &'static [&'static str]) -> Database {
    let file = data_directory().join("notes.db");
    let wal = data_directory().join("notes.db-wal");
    fs::write(file, include_bytes!("../files/aratu-0.1.2.db")).expect("the file");
    fs::write(wal, include_bytes!("../files/aratu-0.1.2.db-wal")).expect("its -wal");
    Database::open("notes.db", migrations)
}

#[test]
fn the_rows_of_an_old_file_are_read() {
    let mut app = app();
    let database = open_old_file(&[NOTES, TAGS]);
    let notes = database.query::<Note>("SELECT * FROM notes ORDER BY id", ());
    let sent = Moment::from_unix_millis(1_760_000_000_000);
    let photo = vec![0, 255];
    let expected = [
        (1, "Milk".into(), true, Some(sent), Some(2.5), Some(photo)),
        (2, "Água".into(), false, None, None, None),
    ];
    assert_eq!(wait(&mut app, notes).expect("rows"), expected);
}

#[test]
fn only_the_new_migrations_run_on_an_old_file() {
    let mut app = app();
    let database = open_old_file(&[NOTES, TAGS, COLORS]);
    let tags = database.query::<(String, String)>("SELECT name, color FROM tags", ());
    let expected = vec![("food".to_owned(), "gray".to_owned())];
    assert_eq!(wait(&mut app, tags), Ok(expected));
    let version = database.query::<i64>("PRAGMA user_version", ());
    assert_eq!(wait(&mut app, version), Ok(vec![3]));
}

#[test]
fn an_old_file_keeps_its_foreign_keys_and_its_journal() {
    let mut app = app();
    let database = open_old_file(&[NOTES, TAGS]);
    let orphan = database.execute("INSERT INTO tags VALUES (7, 'food')", ());
    let orphan = wait(&mut app, orphan);
    assert!(matches!(orphan, Err(Error::Constraint(_))), "{orphan:?}");
    let journal = database.query::<String>("PRAGMA journal_mode", ());
    assert_eq!(wait(&mut app, journal), Ok(vec!["wal".to_owned()]));
}
