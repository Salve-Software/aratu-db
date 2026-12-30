use aratu_db_core::TableSchema;

use crate::database::{Database, ID, ITEMS, NOTE, TITLE};

#[test]
fn a_new_table_has_the_declared_columns_and_deleted_at() {
    let database = Database::with(TableSchema {
        columns: &[ID, TITLE, NOTE],
        ..ITEMS
    });
    assert_eq!(database.columns(), ["id", "title", "note", "deleted_at"]);
    database.run("INSERT INTO items (id, title) VALUES ('a', 'Milk')");
    let required = database.texts("SELECT name FROM pragma_table_info('items') WHERE \"notnull\"");
    assert_eq!(required, ["id", "title"]);
}

#[test]
fn a_dropped_table_is_created_again() {
    let database = Database::with(ITEMS);
    database.run("DROP TABLE items");
    database.migrate(ITEMS);
    assert_eq!(database.columns(), ["id", "title", "deleted_at"]);
}
