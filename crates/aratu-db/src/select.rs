//! Builds the queries on a table. `on_database` and `in_transaction` run them.

pub(crate) mod after;
pub(crate) mod answer;
mod in_transaction;
mod on_database;

use std::borrow::Cow;
use std::marker::PhantomData;

use aratu_db_core::{Query, Statement};
use aratu_db_engine::Value;

use crate::operand::with_current_values;
use crate::{Columns, Condition, IntoOperand, Operand, Order, Table};

const COUNT: &str = "count(*)";

/// A query on the table `T` that reads each row into an `R`. Deleted rows are never found.
#[must_use = "a query does not run until `live`, `all`, `first` or `count`"]
pub struct Select<T, R, Executor> {
    executor: Executor,
    query: Query<Operand>,
    columns: Cow<'static, str>,
    marker: PhantomData<fn() -> (T, R)>,
}

impl<T: Table, R, Executor> Select<T, R, Executor> {
    pub(crate) fn new(executor: Executor, columns: &'static str) -> Self {
        Self {
            executor,
            query: Query::default(),
            columns: Cow::Borrowed(columns),
            marker: PhantomData,
        }
    }

    /// Finds only the rows that meet the condition. After a second call they have to meet both.
    pub fn filter(mut self, condition: Condition<T>) -> Self {
        self.query.filter(condition.node);
        self
    }

    /// Sorts the rows. A second call sorts those that are equal in the first order.
    pub fn order_by(mut self, order: Order<T>) -> Self {
        self.query.order.push(order.order);
        self
    }

    pub fn limit<Marker>(mut self, limit: impl IntoOperand<u32, Marker>) -> Self {
        self.query.limit = Some(limit.into_operand().into_count());
        self
    }

    /// Skips the first rows. SQLite reads them all the same, so for pages use `after`.
    pub fn offset<Marker>(mut self, offset: impl IntoOperand<u32, Marker>) -> Self {
        self.query.offset = Some(offset.into_operand().into_count());
        self
    }

    /// Reads only these columns, into a tuple: `columns((Task::id, Task::title))`.
    pub fn columns<C: Columns<T>>(self, columns: C) -> Select<T, C::Row, Executor> {
        Select {
            executor: self.executor,
            query: self.query,
            columns: Cow::Owned(columns.names()),
            marker: PhantomData,
        }
    }

    /// Returns the SQL of the query with its current parameters.
    pub fn to_sql(&self) -> Statement<Value> {
        let query = self.query.clone();
        with_current_values(query.into_statement(T::NAME, &self.columns))
    }

    fn into_statement(self) -> (Executor, Statement<Operand>) {
        let statement = self.query.into_statement(T::NAME, &self.columns);
        (self.executor, statement)
    }

    fn into_count(self) -> (Executor, Statement<Operand>) {
        let query = Query {
            condition: self.query.condition,
            ..Query::default()
        };
        (self.executor, query.into_statement(T::NAME, COUNT))
    }
}
