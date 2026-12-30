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
