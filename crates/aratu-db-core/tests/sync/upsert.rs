use aratu_db_core::{delete_as_server, upsert_columns};
use rusqlite::params;

use crate::database::{Database, TASKS};

const TASK: &str =
    "SELECT id || ' ' || title || ' ' || priority || ' ' || ifnull(deleted_at, '-') FROM tasks";

#[test]
fn a_new_row_gets_the_defaults_of_what_the_server_did_not_send() {
    let database = Database::new();
    let sql = upsert_columns(&TASKS, &[0, 2]);
    database
        .0
        .execute(&sql, params!["a", "Milk"])
        .expect("a row");
    assert_eq!(database.texts(TASK), ["a Milk 3 -"]);
}

#[test]
fn a_known_row_keeps_what_the_server_did_not_send() {
    let database = Database::new();
    database.add_task("a");
    database.run("UPDATE tasks SET priority = 1");
    let sql = upsert_columns(&TASKS, &[2, 0]);
    database
        .0
        .execute(&sql, params!["Bread", "a"])
        .expect("a row");
    assert_eq!(database.texts(TASK), ["a Bread 1 -"]);
}

#[test]
fn a_row_that_is_the_same_is_not_written() {
    let database = Database::new();
    database.add_task("a");
    let sql = upsert_columns(&TASKS, &[0, 2, 4]);
    let written = database.0.execute(&sql, params!["a", "Milk", "1"]);
    assert_eq!(written, Ok(0));
}

#[test]
fn a_row_that_the_server_has_again_is_restored() {
    let database = Database::new();
    database.add_task("a");
    let deleted = database
        .0
        .execute(&delete_as_server(&TASKS), params!["9", "a"]);
    assert_eq!(deleted, Ok(1));
    assert_eq!(database.texts(TASK), ["a Milk 3 9"]);
    let sql = upsert_columns(&TASKS, &[0]);
    database.0.execute(&sql, params!["a"]).expect("a row");
    assert_eq!(database.texts(TASK), ["a Milk 3 -"]);
}
