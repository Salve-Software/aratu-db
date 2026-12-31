use aratu::Headless;
use aratu_db_engine::{Database, Error};

use crate::app::{INSERT, app_with_notes, wait};

const TAG_NEW_NOTES: &str = "CREATE TEMP TRIGGER IF NOT EXISTS tagged AFTER INSERT ON main.notes \
    BEGIN INSERT INTO tags VALUES (NEW.id, 'new'); END";

fn app_that_tags_new_notes() -> (Headless, Database) {
    let (mut app, database) = app_with_notes(&["Milk"]);
    let needed = database.transaction(|tx| {
        tx.before_first_write("notes", vec![TAG_NEW_NOTES.to_owned()]);
        Ok(())
    });
    wait(&mut app, needed).expect("what notes need");
    (app, database)
}

fn count(app: &mut Headless, database: &Database, sql: &str) -> i64 {
    let counts = wait(app, database.query::<i64>(sql, ()));
    counts.expect("a count")[0]
}

fn tags(app: &mut Headless, database: &Database) -> i64 {
    count(app, database, "SELECT count(*) FROM tags")
}

#[test]
fn a_table_gets_what_it_needs_before_its_first_write() {
    let (mut app, database) = app_that_tags_new_notes();
    let triggers = "SELECT count(*) FROM sqlite_temp_master";
    count(&mut app, &database, "SELECT count(*) FROM notes");
    wait(&mut app, database.execute("DELETE FROM tags", ())).expect("no tags");
    assert_eq!(count(&mut app, &database, triggers), 0);
    wait(&mut app, database.execute(INSERT, ("Bread",))).expect("a new note");
    assert_eq!(count(&mut app, &database, triggers), 1);
    assert_eq!(tags(&mut app, &database), 1);
}

#[test]
fn a_table_gets_it_again_if_the_first_write_is_undone() {
    let (mut app, database) = app_that_tags_new_notes();
    let undone = database.transaction(|tx| {
        tx.execute(INSERT, ("Bread",))?;
        Err::<(), _>(Error::Cancelled("no".into()))
    });
    wait(&mut app, undone).expect_err("it is undone");
    wait(&mut app, database.execute(INSERT, ("Apples",))).expect("a new note");
    assert_eq!(tags(&mut app, &database), 1);
}

#[test]
fn a_table_gets_it_again_if_a_part_of_a_transaction_is_undone() {
    let (mut app, database) = app_that_tags_new_notes();
    let half_undone = database.transaction(|tx| {
        tx.execute("SAVEPOINT here", ())?;
        tx.execute(INSERT, ("Bread",))?;
        tx.execute("ROLLBACK TO here", ())?;
        tx.execute(INSERT, ("Apples",))?;
        tx.execute(INSERT, ("Pears",))
    });
    wait(&mut app, half_undone).expect("two notes");
    assert_eq!(tags(&mut app, &database), 2);
}

#[test]
fn a_write_can_go_without_it() {
    let (mut app, database) = app_that_tags_new_notes();
    let write = database.transaction(|tx| {
        tx.without_preparation(|tx| tx.execute(INSERT, ("Bread",)))?;
        tx.query::<i64>("SELECT count(*) FROM tags", ())
    });
    assert_eq!(wait(&mut app, write), Ok(vec![0]));
}
