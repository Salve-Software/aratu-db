//! Reads a table page by page, with every order that its columns allow.

use aratu_db_core::{Count, Order, Position, Query, ranges_after};
use rusqlite::{Connection, params_from_iter};

type Row = (Option<i64>, i64, String);

const COLUMNS: &str = "a, b, id";
const PAGE: usize = 7;

fn table() -> Connection {
    let connection = Connection::open_in_memory().expect("a database");
    let script = "CREATE TABLE t (id TEXT PRIMARY KEY NOT NULL, a INTEGER, b INTEGER NOT NULL, deleted_at TEXT);
        CREATE INDEX t_a ON t (a, id); CREATE INDEX t_b ON t (b, id);
        WITH RECURSIVE n(i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < 199)
        INSERT INTO t SELECT printf('%03d', i * 73 % 200), nullif(i * 7 % 5, 0), i % 3, NULL FROM n";
    connection.execute_batch(script).expect("the table");
    connection
}

fn read(
    connection: &Connection,
    mut query: Query<rusqlite::types::Value>,
    limit: usize,
) -> Vec<Row> {
    query.limit = Some(Count::Fixed(limit as i64));
    let statement = query.into_statement("t", COLUMNS);
    let mut prepared = connection.prepare(&statement.sql).expect("a query");
    let rows = prepared.query_map(params_from_iter(statement.params), |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?))
    });
    rows.expect("rows").collect::<Result<_, _>>().expect("rows")
}

fn position(order: &[Order], row: &Row) -> Vec<Position<rusqlite::types::Value>> {
    let position = order.iter().map(|order| {
        let value = match order.column {
            "a" => row.0.map(Into::into),
            "b" => Some(row.1.into()),
            _ => Some(row.2.clone().into()),
        };
        Position {
            column: order.column,
            is_descending: order.is_descending,
            is_nullable: order.column == "a",
            value,
        }
    });
    position.collect()
}

fn read_by_pages(connection: &Connection, order: &[Order]) -> Vec<Row> {
    let query = Query {
        order: order.to_vec(),
        ..Query::default()
    };
    let mut rows = read(connection, query.clone(), PAGE);
    loop {
        let mut page = Vec::new();
        for range in ranges_after(&position(order, rows.last().expect("a page"))) {
            let mut query = query.clone();
            query.filter(range);
            page.extend(read(connection, query, PAGE - page.len()));
            if page.len() == PAGE {
                break;
            }
        }
        if page.is_empty() {
            return rows;
        }
        rows.extend(page);
    }
}

#[test]
fn pages_have_every_row_once_and_in_order() {
    let connection = table();
    let orders: [&[&str]; 5] = [
        &["id"],
        &["a", "id"],
        &["b", "id"],
        &["a", "b", "id"],
        &["b", "a", "id"],
    ];
    for columns in orders {
        for directions in 0..1 << columns.len() {
            let order = columns.iter().enumerate();
            let order: Vec<_> = order
                .map(|(index, column)| Order {
                    column,
                    is_descending: directions >> index & 1 == 1,
                })
                .collect();
            let all = read(
                &connection,
                Query {
                    order: order.clone(),
                    ..Query::default()
                },
                1_000,
            );
            assert_eq!(all.len(), 200);
            assert_eq!(read_by_pages(&connection, &order), all, "{order:?}");
        }
    }
}

#[test]
fn a_page_seeks_the_index_and_sorts_nothing() {
    let connection = table();
    for (column, is_descending) in [("a", false), ("a", true), ("b", false), ("b", true)] {
        let order = [column, "id"].map(|column| Order {
            column,
            is_descending,
        });
        for value in [None, Some(2)] {
            let row = (value, 1, "100".to_owned());
            for range in ranges_after(&position(&order, &row)) {
                let mut query = Query {
                    order: order.to_vec(),
                    ..Query::default()
                };
                query.filter(range);
                let statement = query.into_statement("t", COLUMNS);
                let sql = format!("EXPLAIN QUERY PLAN {}", statement.sql);
                let mut plan = connection.prepare(&sql).expect("a plan");
                let steps = plan.query_map(params_from_iter(statement.params), |row| {
                    row.get::<_, String>(3)
                });
                let steps: Vec<_> = steps
                    .expect("steps")
                    .map(|step| step.expect("a step"))
                    .collect();
                assert!(
                    steps.len() == 1 && steps[0].starts_with("SEARCH t USING INDEX"),
                    "{sql}: {steps:?}"
                );
            }
        }
    }
}
