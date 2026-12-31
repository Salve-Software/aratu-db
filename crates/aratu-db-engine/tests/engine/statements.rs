use aratu_db_engine::{Error, Live};

use crate::app::{INSERT, Note, app_with_notes, wait};

#[test]
fn execute_returns_what_it_changed() {
    let (mut app, database) = app_with_notes(&[]);
    let changes = wait(&mut app, database.execute(INSERT, ("Milk",))).expect("a new note");
    assert_eq!((changes.rows, changes.last_inserted_id), (1, 1));
}

#[test]
fn a_broken_constraint_is_not_a_mistake_in_the_sql() {
    let (mut app, database) = app_with_notes(&["Milk"]);
    let same = wait(&mut app, database.execute(INSERT, ("Milk",)));
    assert!(matches!(same, Err(Error::Constraint(_))), "{same:?}");
    let mistake = wait(&mut app, database.execute("INSERT INTO", ()));
    assert!(matches!(mistake, Err(Error::Sql(_))), "{mistake:?}");
}

#[test]
fn a_transaction_returns_a_value() {
    let (mut app, database) = app_with_notes(&[]);
    let ids = database.transaction(|notes| {
        let milk = notes.execute(INSERT, ("Milk",))?.last_inserted_id;
        let count = notes.query::<i64>("SELECT count(*) FROM notes", ())?;
        Ok((milk, count))
    });
    assert_eq!(wait(&mut app, ids), Ok((1, vec![1])));
}

#[test]
fn a_query_can_stop_after_some_rows() {
    let (mut app, database) = app_with_notes(&["Milk", "Bread", "Butter"]);
    let read = database.transaction(|tx| {
        let endless =
            "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT i FROM n";
        let titles = "SELECT title FROM notes ORDER BY id";
        Ok((
            tx.query_some::<i64>(endless, (), 3)?,
            tx.query_some::<String>(titles, (), 9)?.len(),
        ))
    });
    assert_eq!(wait(&mut app, read), Ok((vec![1, 2, 3], 3)));
}

#[test]
fn a_failed_transaction_changes_nothing() {
    let (mut app, database) = app_with_notes(&[]);
    let notes: Live<Note> = database.live("SELECT * FROM notes", ());
    let failed = database.transaction::<()>(|notes| {
        notes.execute(INSERT, ("Milk",))?;
        Err(Error::Cancelled("no bread".into()))
    });
    let failed = wait(&mut app, failed);
    assert_eq!(failed, Err(Error::Cancelled("no bread".into())));
    assert!(notes.get().is_empty());
}

#[test]
fn migrate_keeps_the_rows_that_refer_to_a_dropped_table() {
    let (mut app, database) = app_with_notes(&["Milk"]);
    let tags: Live<String> = database.live("SELECT name FROM tags", ());
    let tag = database.execute("INSERT INTO tags VALUES (1, 'food')", ());
    wait(&mut app, tag).expect("a new tag");
    let migrated = database.migrate(|notes| {
        notes.execute("CREATE TABLE copy AS SELECT * FROM notes", ())?;
        notes.execute("DROP TABLE notes", ())?;
        notes.execute("ALTER TABLE copy RENAME TO notes", ())
    });
    wait(&mut app, migrated).expect("a new table");
    assert_eq!(tags.get(), ["food"]);
}

#[test]
fn foreign_keys_are_on_again_after_a_failed_migration() {
    let (mut app, database) = app_with_notes(&[]);
    let failed = database.migrate::<()>(|_| Err(Error::Cancelled("stop".into())));
    wait(&mut app, failed).expect_err("the reason");
    let orphan = database.execute("INSERT INTO tags VALUES (7, 'food')", ());
    let refused = wait(&mut app, orphan);
    assert!(matches!(refused, Err(Error::Constraint(_))), "{refused:?}");
}

#[test]
fn a_panic_undoes_its_transaction_and_the_database_goes_on() {
    let (mut app, database) = app_with_notes(&[]);
    let notes: Live<Note> = database.live("SELECT * FROM notes", ());
    let panicked = database.transaction::<()>(|notes| {
        notes.execute(INSERT, ("Milk",))?;
        panic!("a mistake in the test")
    });
    assert_eq!(wait(&mut app, panicked), Err(Error::Panicked));
    assert!(notes.get().is_empty());
    wait(&mut app, database.execute(INSERT, ("Milk",))).expect("a new note");
    assert_eq!(notes.get().len(), 1);
}
