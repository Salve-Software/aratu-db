//! Queries of the UI thread. The database answers them from its own thread.

use aratu_db_core::Statement;
use aratu_db_engine::Pending;
use serde::de::DeserializeOwned;

use super::Select;
use super::answer::Answer;
use crate::operand::with_current_values;
use crate::{Db, Table};

impl<T: Table, R: DeserializeOwned + Send + 'static> Select<T, R, Db> {
    /// Reads the rows once.
    pub fn all(self) -> Pending<Vec<R>> {
        let (db, statement) = self.into_statement();
        let Statement { sql, params } = with_current_values(statement);
        db.query(sql, params)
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
}

fn single(counts: &[i64]) -> i64 {
    counts.first().copied().unwrap_or_default()
}
