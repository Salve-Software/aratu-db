use std::sync::mpsc::channel;

use aratu::{Headless, column};
use aratu_db_core::{Comparison, Condition, Count, Order, Query, Statement};
use aratu_db_engine::{Database, Value};

use super::{Asked, Finding, LARGE_TABLE};

const LARGE: usize = LARGE_TABLE * 5;

fn query(condition: Option<Condition<Value>>, order: &[&'static str]) -> Query<Value> {
    let by = |column: &&'static str| Order {
        column,
        is_descending: true,
    };
    Query {
        condition,
        order: order.iter().map(by).collect(),
        limit: Some(Count::Fixed(31)),
        offset: None,
        ..Query::default()
    }
}

fn text_in(column: &'static str) -> Condition<Value> {
    Condition::Contains(column, "crab".into())
}

// Tasks with a text as their key and five priorities.
fn finding(rows: usize, index: &str, query: Query<Value>) -> Finding {
    let _app = Headless::new(100.0, 100.0, 1.0, column);
    let condition = query.condition.as_ref();
    let searched = condition.map_or_else(Vec::new, Condition::searched_columns);
    let has_filter = condition.is_some();
    let Statement { sql, params } = query.into_statement("tasks", "*");
    let asked = Asked {
        table: "tasks",
        key: "id",
        sql,
        params,
        has_filter,
        searched,
    };
    let index = format!("CREATE INDEX tasks__index ON tasks ({index}, deleted_at)");
    let (sender, receiver) = channel();
    Database::open_unversioned("advice.db").transaction(move |tx| {
        let table = "CREATE TABLE tasks (id TEXT PRIMARY KEY NOT NULL, title TEXT, priority INTEGER, at INTEGER, deleted_at TEXT)";
        tx.execute(table, ())?;
        tx.execute(&index, ())?;
        let numbers = "WITH RECURSIVE numbers (n) AS (SELECT 1 UNION ALL SELECT n + 1 FROM numbers WHERE n < ?1)";
        let insert = format!("{numbers} INSERT INTO tasks SELECT 'id-' || n, 'Task ' || n, n % 5, n, NULL FROM numbers");
        tx.execute(&insert, (rows as i64,))?;
        sender.send(asked.examine(tx)?).expect("a receiver");
        Ok(())
    });
    receiver.recv().expect("a finding")
}

fn problem(finding: Finding) -> String {
    match finding {
        Finding::Slow(problem) => problem,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_query_that_an_index_answers_is_fast() {
    assert_eq!(
        finding(LARGE, "at", query(None, &["at", "id"])),
        Finding::Fast
    );
    let all = Query {
        limit: None,
        ..query(None, &[])
    };
    assert_eq!(finding(LARGE, "at", all), Finding::Fast);
}

#[test]
fn a_filter_or_an_order_without_an_index_is_slow() {
    let by_title = query(None, &["title", "id"]);
    let found = problem(finding(LARGE, "at", by_title.clone()));
    assert!(found.starts_with("sorts all rows"), "{found}");
    assert_eq!(
        finding(10, "at", by_title),
        Finding::SlowOnceTheTableIsLarge
    );

    let urgent = Condition::Compare("priority", Comparison::Equal, 1.into());
    let found = problem(finding(LARGE, "at", query(Some(urgent), &[])));
    assert!(found.starts_with("scans the whole table"), "{found}");
}

#[test]
fn a_text_that_the_index_lacks_is_looked_for_in_each_row() {
    let search = || query(Some(text_in("title")), &["at", "id"]);
    let found = problem(finding(LARGE, "at", search()));
    assert!(found.contains("a text in `title`"), "{found}");
    assert!(found.contains("`#[table(index = [at, title])]`"), "{found}");
    assert_eq!(
        finding(10, "at", search()),
        Finding::SlowOnceTheTableIsLarge
    );
    assert_eq!(finding(LARGE, "at, title", search()), Finding::Fast);
}

#[test]
fn many_rows_with_the_same_value_need_the_key_in_the_index() {
    let by_priority = || query(None, &["priority", "id"]);
    let found = problem(finding(LARGE, "priority", by_priority()));
    assert!(found.contains("have the same `priority`"), "{found}");
    assert!(
        found.contains("`#[table(index = [priority, id])]`"),
        "{found}"
    );
    assert_eq!(
        finding(100, "priority", by_priority()),
        Finding::SlowOnceTheTableIsLarge
    );
    assert_eq!(finding(LARGE, "priority, id", by_priority()), Finding::Fast);
}

#[test]
fn few_rows_that_an_index_finds_are_no_problem() {
    let first = |filter: Condition<Value>| filter.and(Condition::IsNotNull("title"));
    let one = || first(Condition::Compare("at", Comparison::Equal, 7.into()));
    let search = query(Some(one().and(text_in("title"))), &["priority", "id"]);
    assert_eq!(finding(LARGE, "at, priority", search), Finding::Fast);
    let by_priority = query(Some(one()), &["priority", "id"]);
    assert_eq!(finding(LARGE, "at, priority", by_priority), Finding::Fast);
}
