//! Warns in development about the queries that scan or sort a large table, once for each.

use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard, PoisonError};

use aratu_db_core::Statement;
use aratu_db_engine::{Database, Error, Transaction, Value};

use crate::Operand;
use crate::operand::with_current_values;

// A scan of fewer rows is about as fast as an index.
const LARGE_TABLE: usize = 1_000;

static EXAMINED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

type Step = (i64, i64, i64, String);

enum Finding {
    Fast,
    Slow(&'static str),
    SlowOnceTheTableIsLarge,
}

fn examined() -> MutexGuard<'static, BTreeSet<String>> {
    EXAMINED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn advise(database: &Database, table: &'static str, statement: &Statement<Operand>) {
    if examined().contains(&statement.sql) {
        return;
    }
    let Statement { sql, params } = with_current_values(statement.clone());
    database.transaction(move |tx| {
        if examined().contains(&sql) {
            return Ok(());
        }
        match examine(tx, table, &sql, params)? {
            Finding::SlowOnceTheTableIsLarge => return Ok(()),
            Finding::Fast => {}
            Finding::Slow(problem) => eprintln!(
                "a query on `{table}` {problem}, so it gets slower with every row. Add an index of the columns in its \
                 filter and order, as in `#[table(index = [project_id, updated_at])]`: {sql}"
            ),
        }
        examined().insert(sql);
        Ok(())
    });
}

fn examine(
    tx: &mut Transaction<'_>,
    table: &str,
    sql: &str,
    params: Vec<Value>,
) -> Result<Finding, Error> {
    let plan = tx.query::<Step>(&format!("EXPLAIN QUERY PLAN {sql}"), params)?;
    let Some(problem) = problem_in(&plan) else {
        return Ok(Finding::Fast);
    };
    let rows = format!("SELECT count(*) FROM (SELECT 1 FROM \"{table}\" LIMIT {LARGE_TABLE})");
    let is_large = tx.query::<usize>(&rows, ())? == [LARGE_TABLE];
    Ok(if is_large {
        Finding::Slow(problem)
    } else {
        Finding::SlowOnceTheTableIsLarge
    })
}

fn problem_in(plan: &[Step]) -> Option<&'static str> {
    let sorts = |step: &str| step.starts_with("USE TEMP B-TREE FOR ORDER BY");
    let scans = |step: &str| {
        step.starts_with("SCAN ") && !step.contains(" INDEX ") && !step.contains("json_each")
    };
    if plan.iter().any(|(.., step)| sorts(step)) {
        Some("sorts all rows that it finds")
    } else if plan.iter().any(|(.., step)| scans(step)) {
        Some("scans the whole table")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_scans_and_sorts_are_problems() {
        let cases = [
            ("SCAN tasks", Some("scans the whole table")),
            (
                "USE TEMP B-TREE FOR ORDER BY",
                Some("sorts all rows that it finds"),
            ),
            ("SCAN tasks USING INDEX tasks__at__index", None),
            ("SCAN json_each VIRTUAL TABLE INDEX 1:", None),
            ("SEARCH tasks USING INDEX tasks__at__index (at>?)", None),
        ];
        for (step, expected) in cases {
            assert_eq!(problem_in(&[(0, 0, 0, step.into())]), expected, "{step}");
        }
    }
}
