use aratu_db_core::{ColumnSchema, DefaultValue, TableSchema};

use crate::database::{Database, ID, ITEMS, NOTE, SIZE, TITLE};

const COUNT: ColumnSchema = ColumnSchema {
    name: "count",
    default: Some(DefaultValue {
        source: "7",
        literal: || "7".into(),
    }),
    ..SIZE
};

#[test]
fn existing_rows_get_null_zero_or_the_default_in_new_columns() {
    let database = Database::with(ITEMS);
    database.run("INSERT INTO items (id, title) VALUES ('a', 'Milk')");
    database.migrate(TableSchema {
        columns: &[ID, TITLE, NOTE, SIZE, COUNT],
        ..ITEMS
    });
    let sql = "SELECT concat_ws('|', title, note IS NULL, size, count) FROM items";
    assert_eq!(database.texts(sql), ["Milk|1|0|7"]);
}

#[test]
fn a_table_that_the_app_created_itself_is_adopted() {
    let database = Database::new();
    database.run("CREATE TABLE Items (id VARCHAR(36) NOT NULL PRIMARY KEY, size BIGINT NOT NULL)");
    database.run("INSERT INTO items VALUES ('a', 3)");
    database.migrate(TableSchema {
        columns: &[ID, SIZE, TITLE],
        ..ITEMS
    });
    assert_eq!(database.columns(), ["id", "size", "title", "deleted_at"]);
    assert_eq!(database.texts("SELECT size || title FROM items"), ["3"]);
}
