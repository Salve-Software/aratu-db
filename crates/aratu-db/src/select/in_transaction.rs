//! Queries in a transaction. They return at once, as they already run on the thread of the database.

use aratu_db_core::Statement;
use aratu_db_engine::Error;
use serde::de::DeserializeOwned;

use super::Select;
use crate::operand::with_current_values;
use crate::{Table, Transaction};

impl<T: Table, R: DeserializeOwned, Extent> Select<T, R, &mut Transaction<'_, '_>, Extent> {
    pub fn all(self) -> Result<Vec<R>, Error> {
        let (tx, statement) = self.into_statement();
        let Statement { sql, params } = with_current_values(statement);
        tx.query_in_order(&sql, params)
    }

    pub fn first(self) -> Result<Option<R>, Error> {
        let rows = self.limit(1).all()?;
        Ok(rows.into_iter().next())
    }

    /// Counts the rows that meet the conditions, without the limit.
    pub fn count(self) -> Result<i64, Error> {
        let (tx, statement) = self.into_count();
        let Statement { sql, params } = with_current_values(statement);
        let counts: Vec<i64> = tx.query(&sql, params)?;
        Ok(counts.first().copied().unwrap_or_default())
    }
}
