use aratu_db_core::{ColumnKind, ColumnSchema, IndexSchema, RelationSchema, TableSchema};

use crate::database::{Database, ID, ITEMS, NOTE, TITLE};

const NUMBER: ColumnSchema = ColumnSchema {
    kind: ColumnKind::Integer,
    ..ID
};
const COUNT: &str = "SELECT count(*) FROM items WHERE deleted_at IS NULL AND title = 'Milk'";

fn index_on(columns: &'static [&'static str]) -> IndexSchema {
    IndexSchema {
        columns,
        is_unique: false,
    }
}

fn unique_on(columns: &'static [&'static str]) -> IndexSchema {
    IndexSchema {
        columns,
        is_unique: true,
    }
}

fn items_with<const N: usize>(indexes: [IndexSchema; N]) -> TableSchema {
    TableSchema {
        columns: &[ID, TITLE, NOTE],
        indexes: Box::leak(Box::new(indexes)),
        ..ITEMS
    }
}

#[test]
fn a_new_table_has_the_declared_indexes() {
    let indexes = [index_on(&["title", "note"]), unique_on(&["title"])];
    let database = Database::with(items_with(indexes));
    assert_eq!(
        database.indexes(),
        ["items__title__note__index", "items__title__unique"]
    );
}

#[test]
fn a_relation_gets_an_index_unless_one_starts_with_its_column() {
    let related = TableSchema {
        relations: &[RelationSchema {
            column: "title",
            parent: "titles",
        }],
        ..items_with([])
    };
    assert_eq!(Database::with(related).indexes(), ["items__title__index"]);
    let covered = TableSchema {
        indexes: Box::leak(Box::new([index_on(&["title", "id"])])),
        ..related
    };
    assert_eq!(
        Database::with(covered).indexes(),
        ["items__title__id__index"]
    );
}

#[test]
fn an_existing_table_gets_new_indexes_and_loses_old_ones() {
    let database = Database::with(items_with([]));
    assert!(database.indexes().is_empty());
    database.migrate(items_with([index_on(&["title"])]));
    assert_eq!(database.indexes(), ["items__title__index"]);
    database.migrate(items_with([unique_on(&["title"])]));
    assert_eq!(database.indexes(), ["items__title__unique"]);
    database.migrate(items_with([]));
    assert!(database.indexes().is_empty());
}

#[test]
fn an_index_that_the_app_created_itself_is_kept() {
    let database = Database::with(items_with([]));
    database.run("CREATE INDEX own_index ON items (title, id)");
    database.migrate(items_with([index_on(&["title"])]));
    database.migrate(items_with([]));
    assert_eq!(database.indexes(), ["own_index"]);
}

#[test]
fn a_unique_index_over_duplicates_changes_nothing() {
    let database = Database::with(ITEMS);
    database.run("INSERT INTO items (id, title) VALUES ('a', 'Milk'), ('b', 'Milk')");
    let unique = items_with([unique_on(&["title"])]);
    let error = database.try_migrate(unique).expect_err("duplicates");
    let expected = "UNIQUE constraint failed: items.title";
    assert!(error.contains(expected), "{error}");
    assert_eq!(database.columns(), ["id", "title", "deleted_at"]);
}

#[test]
fn a_unique_index_ignores_deleted_rows() {
    let database = Database::with(ITEMS);
    database.run("INSERT INTO items (id, title) VALUES ('a', 'Milk'), ('b', 'Milk')");
    database.run("UPDATE items SET deleted_at = 'now' WHERE id = 'b'");
    database.migrate(items_with([unique_on(&["title"])]));
    assert_eq!(database.indexes(), ["items__title__unique"]);
}

#[test]
fn rows_are_counted_in_an_index_alone() {
    let database = Database::with(items_with([index_on(&["title"])]));
    let plan = database.plan(COUNT);
    assert!(
        plan.contains("USING COVERING INDEX items__title__index"),
        "{plan}"
    );
}

#[test]
fn rows_with_a_number_as_their_key_are_in_order_without_a_sort() {
    for columns in [&["title"][..], &["title", "id"]] {
        let numbered = TableSchema {
            columns: &[NUMBER, TITLE],
            ..items_with([index_on(columns)])
        };
        let query = "SELECT * FROM items WHERE deleted_at IS NULL ORDER BY title DESC, id DESC";
        let plan = Database::with(numbered).plan(query);
        assert!(!plan.contains("ORDER BY"), "{plan}");
    }
}

#[test]
fn an_index_of_an_earlier_version_is_made_again() {
    let database = Database::with(items_with([]));
    database.run("CREATE INDEX \"items__title__index\" ON \"items\" (\"title\")");
    database.migrate(items_with([index_on(&["title"])]));
    let plan = database.plan(COUNT);
    assert!(plan.contains("COVERING INDEX"), "{plan}");
}
