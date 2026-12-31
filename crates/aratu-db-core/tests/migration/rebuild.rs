use aratu_db_core::{ColumnSchema, IndexSchema, TableSchema};

use crate::database::{Database, ID, ITEMS, NOTE, SIZE, TITLE};

const REQUIRED_NOTE: ColumnSchema = ColumnSchema {
    is_nullable: false,
    zero: Some("''"),
    ..NOTE
};
const OPTIONAL: TableSchema = TableSchema {
    columns: &[ID, TITLE, NOTE],
    indexes: &[IndexSchema {
        columns: &["note"],
        is_unique: false,
    }],
    ..ITEMS
};
const REQUIRED: TableSchema = TableSchema {
    columns: &[ID, TITLE, REQUIRED_NOTE],
    ..OPTIONAL
};

#[test]
fn a_column_can_become_optional_and_required_again() {
    let database = Database::with(REQUIRED);
    let insert = "INSERT INTO items (id, title, note, deleted_at) VALUES";
    database.run(&format!("{insert} ('a', 'Milk', 'two', 'now')"));
    database.migrate(OPTIONAL);
    database.run(&format!("{insert} ('b', 'Bread', NULL, NULL)"));
    database.migrate(REQUIRED);
    let sql = "SELECT concat_ws('|', id, title, note, deleted_at) FROM items ORDER BY id";
    assert_eq!(database.texts(sql), ["a|Milk|two|now", "b|Bread|"]);
    assert_eq!(database.indexes(), ["items__note__index"]);
}

#[test]
fn views_and_triggers_survive_a_rebuild() {
    let database = Database::with(REQUIRED);
    database.run("CREATE VIEW titles AS SELECT title FROM items");
    database.run("CREATE TABLE log (id TEXT)");
    let trigger = "CREATE TRIGGER own_trigger AFTER INSERT ON items BEGIN INSERT INTO log VALUES (new.id); END";
    database.run(trigger);
    database.migrate(OPTIONAL);
    database.run("INSERT INTO items (id, title) VALUES ('a', 'Milk')");
    assert_eq!(database.texts("SELECT title FROM titles"), ["Milk"]);
    assert_eq!(database.texts("SELECT id FROM log"), ["a"]);
}

#[test]
fn an_undeclared_column_is_kept_and_does_not_block_inserts() {
    let with_size = TableSchema {
        columns: &[ID, TITLE, SIZE],
        ..ITEMS
    };
    let database = Database::with(with_size);
    database.run("INSERT INTO items (id, title, size) VALUES ('a', 'Milk', 3)");
    database.migrate(ITEMS);
    assert_eq!(database.columns(), ["id", "title", "deleted_at", "size"]);
    database.run("INSERT INTO items (id, title) VALUES ('b', 'Bread')");
    let sizes = "SELECT ifnull(size, 'none') || '' FROM items ORDER BY id";
    assert_eq!(database.texts(sizes), ["3", "none"]);
    database.migrate(with_size);
    assert_eq!(database.texts(sizes), ["3", "0"]);
}
