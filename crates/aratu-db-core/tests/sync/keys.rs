use aratu_db_core::{column_bit, queue_children, replace_key};
use rusqlite::params;

use crate::database::{Database, PROJECTS, TASKS, entry};

const TABLES: [&aratu_db_core::TableSchema; 2] = [&PROJECTS, &TASKS];

fn give_project_the_key_7(database: &Database) {
    for sql in replace_key(&TABLES, &PROJECTS) {
        database
            .0
            .execute(&sql, params!["7", "a"])
            .expect("another key");
    }
}

#[test]
fn rows_that_refer_to_a_row_get_its_new_key() {
    let database = Database::new();
    database.run("INSERT INTO projects (id, name) VALUES ('a', 'Home')");
    database.run(
        "INSERT INTO tasks (id, project_id, title, updated_at) VALUES ('t', 'a', 'Milk', '1')",
    );
    database.run("UPDATE _aratu_db_writer SET is_app = 0");
    give_project_the_key_7(&database);
    assert_eq!(database.texts("SELECT id FROM projects"), ["7"]);
    assert_eq!(database.texts("SELECT project_id FROM tasks"), ["7"]);
    let keys: Vec<_> = database.queue().into_iter().map(|entry| entry.1).collect();
    assert_eq!(keys, ["7", "t"]);
    let kept = database
        .texts("SELECT table_name || ' ' || old_key || ' ' || new_key FROM _aratu_db_replaced");
    assert_eq!(kept, ["projects a 7"]);
}

#[test]
fn a_server_that_has_the_row_already_gets_to_know_the_new_key() {
    let database = Database::new();
    database.run(
        "INSERT INTO tasks (id, project_id, title, updated_at) VALUES ('t', '7', 'Milk', '1')",
    );
    database.is_synced();
    let sql = queue_children(&TASKS, "project_id");
    let bits = column_bit(0);
    database
        .0
        .execute(&sql, params!["7", bits])
        .expect("the task");
    assert_eq!(database.queue(), [entry("tasks", "t", "update", bits)]);
}
