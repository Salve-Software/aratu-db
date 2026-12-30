use aratu_db_core::{IndexSchema, RelationSchema, TableSchema};

use crate::database::{Database, ID, ITEMS, NOTE, TITLE};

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
