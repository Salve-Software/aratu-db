use std::sync::mpsc::channel;
use std::time::Instant;

use aratu::scope;
use aratu_db::database::Database;
use aratu_db::macros::{ColumnKind, ColumnSchema, IndexSchema, TableSchema};
use aratu_db::{Db, Schema};

use crate::samples::{Pair, Samples};

fn schema_with(count: usize) -> Schema {
    let column = |index: usize| ColumnSchema {
        name: Box::leak(format!("column_{index}").into_boxed_str()),
        kind: ColumnKind::Text,
        is_nullable: index > 0,
        default: None,
        zero: Some("''"),
    };
    let columns: &'static [ColumnSchema] = Box::leak((0..12).map(column).collect());
    let table = |index: usize| -> &'static TableSchema {
        Box::leak(Box::new(TableSchema {
            name: Box::leak(format!("table_{index}").into_boxed_str()),
            primary_key: "column_0",
            columns,
            indexes: &[IndexSchema {
                columns: &["column_1"],
                is_unique: false,
            }],
            relations: &[],
            can_recreate: false,
        }))
    };
    Schema::new(Box::leak((0..count).map(table).collect()))
}

// The scope ends with the round, so that the next one opens the file again.
fn open_typed(name: &str, schema: Schema) {
    let (scope, db) = scope(|| Db::open(name, schema));
    await_first_query(&db.database());
    scope.dispose();
}

fn await_first_query(database: &Database) {
    let (sender, receiver) = channel();
    database.transaction(move |tx| {
        let rows = tx.query::<i64>("SELECT count(*) FROM table_0", ());
        sender.send(()).expect("a receiver");
        rows
    });
    receiver.recv().expect("an answer");
}

pub(crate) fn run() {
    for count in [1, 25, 125] {
        let (schema, name) = (schema_with(count), format!("opening-{count}.db"));
        let start = Instant::now();
        open_typed(&name, schema);
        Samples::once(start.elapsed()).print(&format!("create {count} tables (once)"));
        let by_hand = || await_first_query(&Database::open(&name, &[]));
        let typed = || open_typed(&name, schema);
        Pair::measure(200, by_hand, typed).print(&format!("open {count} tables and run a query"));
    }
}
