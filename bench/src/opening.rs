use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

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
            clock: None,
            can_recreate: false,
        }))
    };
    Schema::new(Box::leak((0..count).map(table).collect()))
}

fn open_typed(name: &str, schema: Schema) -> Duration {
    let start = Instant::now();
    let (scope, db) = scope(|| Db::open(name, schema));
    let taken = await_first_query(start, &db.database());
    scope.dispose();
    taken
}

fn open_by_hand(name: &str) -> Duration {
    let start = Instant::now();
    await_first_query(start, &Database::open_unversioned(name))
}

fn await_first_query(start: Instant, database: &Database) -> Duration {
    let (sender, receiver) = channel();
    database.transaction(move |tx| {
        let rows = tx.query::<i64>("SELECT count(*) FROM table_0", ());
        sender.send(()).expect("a receiver");
        rows
    });
    receiver.recv().expect("an answer");
    start.elapsed()
}

pub(crate) fn run() {
    for count in [1, 25, 125] {
        let (schema, name) = (schema_with(count), format!("opening-{count}.db"));
        let created = Samples::once(open_typed(&name, schema));
        created.print(&format!("create {count} tables (once)"));
        let by_hand = Samples::apart(60, || open_by_hand(&name));
        let typed = Samples::apart(60, || open_typed(&name, schema));
        Pair::new(by_hand, typed).print(&format!("open {count} tables and run a query"));
    }
}
