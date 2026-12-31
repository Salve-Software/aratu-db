use aratu_db_core::{ColumnSchema, TableSchema};

use crate::database::{Database, ID, ITEMS, NOTE, SIZE, TITLE};

const NUMERIC_TITLE: ColumnSchema = ColumnSchema {
    name: "title",
    ..SIZE
};

fn assert_refused(database: &Database, table: TableSchema, expected: &str) {
    let columns = database.columns();
    let error = database.try_migrate(table).expect_err(expected);
    assert!(error.contains(expected), "{error}");
    assert_eq!(database.columns(), columns);
}

#[test]
fn another_primary_key_is_refused() {
    let other_key = TableSchema {
        primary_key: "title",
        ..ITEMS
    };
    let expected = "table `items`: its primary key is `id`, but the app declares `title`";
    assert_refused(&Database::with(ITEMS), other_key, expected);
}

#[test]
fn a_table_without_a_primary_key_is_refused() {
    let database = Database::new();
    database.run("CREATE TABLE items (id TEXT, title TEXT)");
    let expected = "it has no primary key, but the app declares `id`";
    assert_refused(&database, ITEMS, expected);
}

#[test]
fn another_type_is_refused() {
    let other_type = TableSchema {
        columns: &[ID, NUMERIC_TITLE],
        ..ITEMS
    };
    let expected = "the column `title` is TEXT, but the app declares INTEGER";
    assert_refused(&Database::with(ITEMS), other_type, expected);
}

#[test]
fn a_required_column_without_a_value_for_existing_rows_is_refused() {
    const STATE: ColumnSchema = ColumnSchema {
        name: "state",
        zero: None,
        ..ID
    };
    let without_value = TableSchema {
        columns: &[ID, TITLE, STATE],
        ..ITEMS
    };
    let expected = "the existing rows have no value for the required column `state`";
    assert_refused(&Database::with(ITEMS), without_value, expected);
}

#[test]
fn all_problems_are_reported_at_once() {
    let both = TableSchema {
        primary_key: "title",
        columns: &[ID, NUMERIC_TITLE],
        ..ITEMS
    };
    let error = Database::with(ITEMS)
        .try_migrate(both)
        .expect_err("two problems");
    assert_eq!(error.lines().count(), 3, "{error}");
}

#[test]
fn a_table_that_can_be_recreated_loses_its_rows_instead() {
    let database = Database::with(ITEMS);
    database.run("INSERT INTO items (id, title) VALUES ('a', 'Milk')");
    database.migrate(TableSchema {
        primary_key: "title",
        columns: &[ID, NUMERIC_TITLE, NOTE],
        can_recreate: true,
        ..ITEMS
    });
    assert_eq!(database.columns(), ["id", "title", "note", "deleted_at"]);
    assert!(database.texts("SELECT id FROM items").is_empty());
}
