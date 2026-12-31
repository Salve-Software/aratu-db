//! Queries of the UI thread. The database answers them from its own thread.

use std::sync::Arc;

use aratu::{Memo, memo};
use aratu_db_core::Statement;
use aratu_db_engine::{Live, Pending};
use serde::de::DeserializeOwned;

use super::Select;
use super::answer::Answer;
use crate::advice::advise;
use crate::operand::with_current_values;
use crate::{Db, Operand, Table};

impl<T: Table, R: DeserializeOwned + Send + 'static, Extent> Select<T, R, Db, Extent> {
    /// Returns the rows as a signal, which `list_of` accepts. It follows the table and the signals of the query until its
    /// scope ends.
    pub fn live(self) -> Live<R> {
        advise::<T>(self.executor, &self.query, &self.columns);
        let (db, statement) = self.into_statement();
        follow(db, statement)
    }

    /// Reads the rows once.
    pub fn all(self) -> Pending<Vec<R>> {
        advise::<T>(self.executor, &self.query, &self.columns);
        let (db, statement) = self.into_statement();
        let Statement { sql, params } = with_current_values(statement);
        db.database().query_in_order(sql, params)
    }

    /// Reads the first row, if there is one.
    pub fn first(self) -> Answer<R, Option<R>> {
        Answer::new(self.limit(1).all(), |rows| rows.into_iter().next())
    }

    /// Counts the rows that meet the conditions, without the limit.
    pub fn count(self) -> Answer<i64, i64> {
        let (db, statement) = self.into_count();
        let Statement { sql, params } = with_current_values(statement);
        Answer::new(db.query(sql, params), |counts| single(&counts))
    }

    /// Counts like `count`, and follows the table and the signals of the query. It is 0 until the first answer.
    pub fn live_count(self) -> Memo<i64> {
        let (db, statement) = self.into_count();
        let counts = follow(db, statement);
        memo(move || counts.with(|counts| single(counts)))
    }
}

fn follow<R: DeserializeOwned + Send + 'static>(db: Db, statement: Statement<Operand>) -> Live<R> {
    let Statement { sql, params } = statement;
    let sql = Arc::<str>::from(sql);
    db.database().live_in_order(move || {
        let params: Vec<_> = params.iter().map(Operand::get).collect();
        (Arc::clone(&sql), params)
    })
}

fn single(counts: &[i64]) -> i64 {
    counts.first().copied().unwrap_or_default()
}
