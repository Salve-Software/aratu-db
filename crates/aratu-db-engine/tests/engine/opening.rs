use aratu::{Config, Headless, text};
use aratu_db_engine::{Database, Error, Live};

use crate::app::{INSERT, NOTES, Note, app, app_with_notes, wait};

fn run() -> Result<(), aratu::Error> {
    aratu::run(Config::default(), || {
        let database = Database::open("notes.db", NOTES);
        let notes: Live<Note> = database.live("SELECT * FROM notes", ());
        let add = move || database.execute(INSERT, (notes.with(Vec::len).to_string(),));
        text(move || format!("{} notes", notes.with(Vec::len))).on_tap(add)
    })
}

#[test]
fn the_rows_are_still_there_after_a_restart() {
    let mut app = Headless::launch(run);
    app.settle();
    for count in 0..3 {
        app.tap(&format!("{count} notes"));
        app.relaunch(run);
        app.settle();
    }
    assert!(app.find("3 notes").is_some());
}

#[test]
fn a_file_that_is_already_open_gives_the_same_database() {
    let mut app = app();
    let [list, editor] = [(); 2].map(|()| Database::open("shared.db", NOTES));
    let titles: Live<String> = list.live("SELECT title FROM notes", ());
    wait(&mut app, editor.execute(INSERT, ("Bread",))).expect("a new note");
    assert_eq!(titles.get(), ["Bread"]);
    let other = Database::open("other.db", NOTES);
    let count = other.query::<i64>("SELECT count(*) FROM notes", ());
    assert_eq!(wait(&mut app, count), Ok(vec![0]));
}

#[test]
fn an_open_database_runs_the_migrations_that_it_lacks() {
    let mut app = app();
    let first = Database::open("notes.db", &NOTES[..1]);
    let tags: Live<String> = first.live("SELECT name FROM tags", ());
    app.settle();
    assert!(tags.error().is_some());
    let _second = Database::open("notes.db", NOTES);
    app.settle();
    assert_eq!((tags.error(), tags.is_empty()), (None, true));
}

#[test]
fn only_the_new_migrations_run() {
    let mut app = app();
    let first = Database::open("notes.db", &NOTES[..1]);
    wait(&mut app, first.execute(INSERT, ("Milk",))).expect("a new note");
    let tag = "INSERT INTO tags VALUES (1, 'food')";
    wait(&mut app, first.execute(tag, ())).expect_err("no table yet");
    drop(first);

    let second = Database::open("notes.db", NOTES);
    wait(&mut app, second.execute(tag, ())).expect("a new tag");
    let titles = second.query::<String>("SELECT title FROM notes", ());
    assert_eq!(wait(&mut app, titles), Ok(vec!["Milk".to_owned()]));
}

#[test]
fn a_migration_can_create_a_parent_table_again() {
    const RECREATED: &str = "CREATE TABLE copy AS SELECT * FROM notes;
        DROP TABLE notes;
        CREATE TABLE notes (id INTEGER PRIMARY KEY, title TEXT NOT NULL, done INTEGER);
        INSERT INTO notes SELECT * FROM copy;
        DROP TABLE copy;";
    const MIGRATIONS: &[&str] = &[NOTES[0], NOTES[1], RECREATED];
    let mut app = app();
    let first = Database::open("notes.db", NOTES);
    wait(&mut app, first.execute(INSERT, ("Milk",))).expect("a new note");
    let tag = first.execute("INSERT INTO tags VALUES (1, 'food')", ());
    wait(&mut app, tag).expect("a new tag");
    drop(first);

    let second = Database::open("notes.db", MIGRATIONS);
    let tags = second.query::<String>("SELECT name FROM tags", ());
    assert_eq!(wait(&mut app, tags), Ok(vec!["food".to_owned()]));
    let orphan = second.execute("INSERT INTO tags VALUES (7, 'food')", ());
    assert!(matches!(wait(&mut app, orphan), Err(Error::Constraint(_))));
}

#[test]
fn an_unversioned_database_opens_a_file_with_migrations() {
    let mut app = app();
    let versioned = Database::open("notes.db", NOTES);
    wait(&mut app, versioned.execute(INSERT, ("Milk",))).expect("a new note");
    drop(versioned);
    let unversioned = Database::open_unversioned("notes.db");
    let titles = unversioned.query::<String>("SELECT title FROM notes", ());
    assert_eq!(wait(&mut app, titles), Ok(vec!["Milk".to_owned()]));
    drop(unversioned);
    let versioned = Database::open("notes.db", NOTES);
    let version = versioned.query::<i64>("PRAGMA user_version", ());
    assert_eq!(wait(&mut app, version), Ok(vec![2]));
}

#[test]
fn an_older_version_of_the_app_cannot_open_a_newer_file() {
    let mut app = app();
    let newer = Database::open("notes.db", NOTES);
    wait(&mut app, newer.execute(INSERT, ("Milk",))).expect("a new note");
    drop(newer);
    let older = Database::open("notes.db", &NOTES[..1]);
    let answer = wait(&mut app, older.execute("SELECT 1", ()));
    assert!(matches!(answer, Err(Error::Open(_))), "{answer:?}");
}

#[test]
fn a_database_that_cannot_open_answers_with_the_reason() {
    let mut app = app();
    let database = Database::open("notes.db", &["CREATE TABLE"]);
    let answer = wait(&mut app, database.execute("SELECT 1", ()));
    assert!(matches!(answer, Err(Error::Open(_))), "{answer:?}");
    let notes: Live<Note> = database.live("SELECT * FROM notes", ());
    assert!(matches!(notes.error(), Some(Error::Open(_))));
}

#[test]
fn a_checkpoint_waits_until_the_disk_has_it() {
    let (mut app, database) = app_with_notes(&["Milk"]);
    let is_awaited = database.query::<bool>("PRAGMA checkpoint_fullfsync", ());
    assert_eq!(wait(&mut app, is_awaited), Ok(vec![true]));
}
