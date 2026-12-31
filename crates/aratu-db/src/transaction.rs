use std::fmt;

use aratu::Moment;
use aratu_db_engine::{Changes, Error, Params, Value};
use serde::de::DeserializeOwned;

use crate::keys::Keys;
use crate::{Row, Select, Table, UnfilteredDelete, Update};

/// Statements that are applied together or not at all. It has the methods of `Db`, but they return their results at once.
pub struct Transaction<'a, 'b> {
    inner: &'a mut aratu_db_engine::Transaction<'b>,
    now: Moment,
    pub(crate) keys: Keys,
}

impl<'a, 'b> Transaction<'a, 'b> {
    pub(crate) fn new(
        inner: &'a mut aratu_db_engine::Transaction<'b>,
        now: Moment,
        keys: Keys,
    ) -> Self {
        Self { inner, now, keys }
    }

    /// Returns when the transaction was requested, which its `updated_at` and `deleted_at` are set to.
    pub fn now(&self) -> Moment {
        self.now
    }

    pub fn select<R: Row>(&mut self) -> Select<R::Table, R, &mut Self> {
        let keys = self.keys.of::<R::Table>();
        Select::new(self, R::COLUMNS, keys)
    }

    pub fn insert<T: Table>(&mut self, row: T) -> Result<Changes, Error> {
        let sql = self.keys.insert::<T>();
        self.inner.execute(sql, row.into_values())
    }

    pub fn insert_all<T: Table>(&mut self, rows: impl IntoIterator<Item = T>) -> Result<(), Error> {
        rows.into_iter()
            .try_for_each(|row| self.insert(row).map(drop))
    }

    /// Inserts a row, or replaces the one with its primary key, even if that was deleted.
    pub fn upsert<T: Table>(&mut self, row: T) -> Result<Changes, Error> {
        let sql = self.keys.upsert::<T>();
        self.inner.execute(sql, row.into_values())
    }

    pub fn upsert_all<T: Table>(&mut self, rows: impl IntoIterator<Item = T>) -> Result<(), Error> {
        rows.into_iter()
            .try_for_each(|row| self.upsert(row).map(drop))
    }

    pub fn update<T: Table>(&mut self) -> Update<T, &mut Self> {
        Update::new(self)
    }

    pub fn delete<T: Table>(&mut self) -> UnfilteredDelete<T, &mut Self> {
        UnfilteredDelete::new(self)
    }

    /// Runs SQL that returns no rows.
    pub fn execute(&mut self, sql: &str, params: impl Into<Params>) -> Result<Changes, Error> {
        self.inner.execute(sql, params)
    }

    /// Runs SQL that returns rows. It also finds deleted rows, unless it says `deleted_at IS NULL`.
    pub fn query<R: DeserializeOwned>(
        &mut self,
        sql: &str,
        params: impl Into<Params>,
    ) -> Result<Vec<R>, Error> {
        self.inner.query(sql, params)
    }

    pub(crate) fn query_in_order<R: DeserializeOwned>(
        &mut self,
        sql: &str,
        params: Vec<Value>,
    ) -> Result<Vec<R>, Error> {
        self.inner.query_in_order(sql, params)
    }
}

impl fmt::Debug for Transaction<'_, '_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Transaction")
            .field("now", &self.now)
            .finish_non_exhaustive()
    }
}
