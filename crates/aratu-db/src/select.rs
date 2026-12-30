//! Builds the queries on a table. `on_database` runs them.

mod on_database;

use std::marker::PhantomData;

use aratu_db_core::{Query, Statement};
use aratu_db_engine::Value;

use crate::operand::with_current_values;
use crate::{Condition, Operand, Order, Table};

/// A query on the table `T` that reads each row into an `R`. Deleted rows are never found.
#[must_use = "a query does not run until `all`"]
pub struct Select<T, R, Executor> {
    executor: Executor,
    query: Query<Operand>,
    columns: &'static str,
    marker: PhantomData<fn() -> (T, R)>,
}

impl<T: Table, R, Executor> Select<T, R, Executor> {
    pub(crate) fn new(executor: Executor, columns: &'static str) -> Self {
        Self {
            executor,
            query: Query::default(),
            columns,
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

    /// Returns the SQL of the query with its current parameters.
    pub fn to_sql(&self) -> Statement<Value> {
        let query = self.query.clone();
        with_current_values(query.into_statement(T::NAME, self.columns))
    }

    fn into_statement(self) -> (Executor, Statement<Operand>) {
        let statement = self.query.into_statement(T::NAME, self.columns);
        (self.executor, statement)
    }
}
