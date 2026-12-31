//! Warns in development about the queries that get slower with every row, once for each.

mod problem;

use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard, PoisonError};

use aratu_db_core::{Condition, Query, Statement};

use crate::operand::with_current_values;
use crate::{Db, Operand, Table};
use problem::{Asked, Finding};

static EXAMINED: Mutex<BTreeSet<String>> = Mutex::new(BTreeSet::new());

fn examined() -> MutexGuard<'static, BTreeSet<String>> {
    EXAMINED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn advise<T: Table>(db: Db, query: &Query<Operand>, columns: &str) {
    if !cfg!(debug_assertions) {
        return;
    }
    let statement = query.clone().into_statement(T::NAME, columns);
    if examined().contains(&statement.sql) {
        return;
    }
    let Statement { sql, params } = with_current_values(statement);
    let condition = query.condition.as_ref();
    let asked = Asked {
        table: T::NAME,
        key: T::KEY.name,
        sql,
        params,
        has_filter: condition.is_some(),
        searched: condition.map_or_else(Vec::new, Condition::searched_columns),
    };
    db.database().transaction(move |tx| {
        if examined().contains(&asked.sql) {
            return Ok(());
        }
        match asked.examine(tx)? {
            Finding::SlowOnceTheTableIsLarge => return Ok(()),
            Finding::Fast => {}
            Finding::Slow(problem) => {
                let Asked { table, sql, .. } = &asked;
                eprintln!("a query on `{table}` {problem}: {sql}");
            }
        }
        examined().insert(asked.sql);
        Ok(())
    });
}
