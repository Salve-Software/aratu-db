use aratu_db_core::{ALL_COLUMNS, column_bit, queue_all_rows};

use crate::database::{Database, TASKS, entry};

const DELETE: &str = "UPDATE tasks SET deleted_at = '2', updated_at = '2' WHERE id = 'a'";
const RESTORE: &str = "UPDATE tasks SET deleted_at = NULL, title = 'Bread' WHERE id = 'a'";

#[test]
fn a_new_row_waits_with_all_its_columns() {
    let database = Database::new();
    database.add_task("a");
    assert_eq!(
        database.queue(),
        [entry("tasks", "a", "insert", ALL_COLUMNS)]
    );
}

#[test]
fn an_update_waits_with_the_columns_that_changed() {
    let database = Database::new();
    database.add_task("a");
    database.is_synced();
    database.run("UPDATE tasks SET title = 'Bread', priority = 3, updated_at = '2'");
    let columns = column_bit(1) | column_bit(3);
    assert_eq!(database.queue(), [entry("tasks", "a", "update", columns)]);
    database.run("UPDATE tasks SET priority = 1");
    let columns = columns | column_bit(2);
    assert_eq!(database.queue(), [entry("tasks", "a", "update", columns)]);
}

#[test]
fn an_update_that_changes_nothing_but_the_date_does_not_wait() {
    let database = Database::new();
    database.add_task("a");
    database.is_synced();
    database.run("UPDATE tasks SET title = 'Milk', updated_at = '2'");
    assert!(database.queue().is_empty());
}

#[test]
fn several_changes_of_a_row_are_one() {
    let database = Database::new();
    database.add_task("a");
    database.add_task("b");
    database.run("UPDATE tasks SET title = 'Bread' WHERE id = 'a'");
    let expected = ["a", "b"].map(|key| entry("tasks", key, "insert", ALL_COLUMNS));
    assert_eq!(database.queue(), expected);
}

#[test]
fn a_row_that_was_made_and_deleted_is_nothing() {
    let database = Database::new();
    database.add_task("a");
    database.run(DELETE);
    assert_eq!(database.changes(), ["absent"]);
    database.run(RESTORE);
    assert_eq!(database.changes(), ["insert"]);
}

#[test]
fn a_row_that_the_server_has_is_deleted_there() {
    let database = Database::new();
    database.add_task("a");
    database.is_synced();
    database.run(DELETE);
    assert_eq!(database.changes(), ["delete"]);
    database.run(RESTORE);
    assert_eq!(
        database.queue(),
        [entry("tasks", "a", "update", ALL_COLUMNS)]
    );
}

#[test]
fn a_deleted_row_that_the_server_knows_of_is_made_anew() {
    let database = Database::new();
    database.add_task("a");
    database.run(DELETE);
    database.is_synced();
    database.run("UPDATE tasks SET title = 'Bread'");
    assert!(database.queue().is_empty());
    database.run(RESTORE);
    assert_eq!(
        database.queue(),
        [entry("tasks", "a", "insert", ALL_COLUMNS)]
    );
}

#[test]
fn a_new_row_that_the_server_may_have_is_not_forgotten() {
    let database = Database::new();
    database.add_task("a");
    database.is_sent();
    database.run(DELETE);
    assert_eq!(database.changes(), ["insert"]);
    let versions = database.texts("SELECT sent || ' of ' || version FROM _aratu_db_queue");
    assert_eq!(versions, ["2 of 3"]);
}

#[test]
fn rows_that_are_removed_by_hand_are_deleted_on_the_server() {
    let database = Database::new();
    database.add_task("a");
    database.is_synced();
    database.add_task("b");
    database.run("DELETE FROM tasks");
    assert_eq!(database.changes(), ["absent", "delete"]);
}

#[test]
fn a_row_that_was_deleted_long_ago_can_be_removed() {
    let database = Database::new();
    database.add_task("a");
    database.run(DELETE);
    database.is_synced();
    database.run("DELETE FROM tasks");
    assert!(database.queue().is_empty());
}

#[test]
fn a_row_with_another_key_is_another_row() {
    let database = Database::new();
    database.add_task("a");
    database.is_synced();
    database.run("UPDATE tasks SET id = 'b', title = 'Bread'");
    let expected = [
        entry("tasks", "a", "delete", 0),
        entry("tasks", "b", "insert", ALL_COLUMNS),
    ];
    assert_eq!(database.queue(), expected);
}

#[test]
fn what_the_sync_writes_does_not_wait() {
    let database = Database::new();
    database.write_as_sync("INSERT INTO tasks (id, title, updated_at) VALUES ('a', 'Milk', '1')");
    database.write_as_sync("UPDATE tasks SET title = 'Bread'");
    database.write_as_sync("DELETE FROM tasks");
    assert!(database.queue().is_empty());
    database.add_task("a");
    assert_eq!(database.changes(), ["insert"]);
}

#[test]
fn what_is_undone_does_not_wait() {
    let database = Database::new();
    database.run("BEGIN");
    database.add_task("a");
    database.run("ROLLBACK");
    assert!(database.queue().is_empty());
}

#[test]
fn a_change_after_an_error_is_tried_at_once() {
    let database = Database::new();
    database.add_task("a");
    database.run("UPDATE _aratu_db_queue SET error = 'too long', attempts = 3, tried_at = 5");
    database.run("UPDATE tasks SET title = 'Bread'");
    let sql = "SELECT attempts || ' ' || ifnull(error, '-') || ' ' || ifnull(tried_at, '-') FROM _aratu_db_queue";
    assert_eq!(database.texts(sql), ["0 - -"]);
}

#[test]
fn a_table_that_begins_to_sync_sends_the_rows_that_it_has() {
    let database = Database::new();
    database.write_as_sync("INSERT INTO tasks (id, title, updated_at) VALUES ('a', 'Milk', '1')");
    database.write_as_sync(
        "INSERT INTO tasks (id, title, updated_at, deleted_at) VALUES ('b', 'Milk', '1', '2')",
    );
    database.run(&queue_all_rows(&TASKS));
    assert_eq!(
        database.queue(),
        [entry("tasks", "a", "insert", ALL_COLUMNS)]
    );
}

#[test]
fn the_last_columns_of_a_wide_table_share_a_bit() {
    assert_eq!(column_bit(0), 1);
    assert_eq!(column_bit(62), i64::MAX / 2 + 1);
    assert_eq!(column_bit(80), column_bit(62));
}
