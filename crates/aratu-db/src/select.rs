//! Builds the queries on a table. `on_database` and `in_transaction` run them.

pub(crate) mod after;
pub(crate) mod answer;
mod in_transaction;
mod on_database;
mod pages;

use std::borrow::Cow;
use std::marker::PhantomData;

use aratu_db_core::{Order as ColumnOrder, Position, Query, ReplacedKeys, Statement};
use aratu_db_engine::Value;

use crate::marker::{Limited, Unlimited};
use crate::operand::with_current_values;
use crate::{Columns, Condition, IntoOperand, Operand, Order, Table};

const COUNT: &str = "count(*)";

/// A query on the table `T` that reads each row into an `R`. Deleted rows are never found.
#[must_use = "a query does not run until `live`, `all`, `first` or `count`"]
pub struct Select<T, R, Executor, Extent = Unlimited> {
    executor: Executor,
    query: Query<Operand>,
    columns: Cow<'static, str>,
    row: PhantomData<fn() -> (T, R)>,
    extent: PhantomData<Extent>,
}

impl<T: Table, R, Executor> Select<T, R, Executor> {
    pub(crate) fn new(executor: Executor, columns: &'static str, keys: ReplacedKeys) -> Self {
        Self {
            executor,
            query: Query {
                keys,
                ..Query::default()
            },
            columns: Cow::Borrowed(columns),
            row: PhantomData,
            extent: PhantomData,
        }
    }
}

impl<T: Table, R, Executor, Extent> Select<T, R, Executor, Extent> {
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

    pub fn limit<Marker>(
        mut self,
        limit: impl IntoOperand<u32, Marker>,
    ) -> Select<T, R, Executor, Limited> {
        self.query.limit = Some(limit.into_operand().into_count());
        self.with_type()
    }

    /// Skips the first rows. SQLite reads them all the same, so for pages use `after`.
    pub fn offset<Marker>(
        mut self,
        offset: impl IntoOperand<u32, Marker>,
    ) -> Select<T, R, Executor, Limited> {
        self.query.offset = Some(offset.into_operand().into_count());
        self.with_type()
    }

    /// Reads only these columns, into a tuple: `columns((Task::id, Task::title))`.
    pub fn columns<C: Columns<T>>(mut self, columns: C) -> Select<T, C::Row, Executor, Extent> {
        self.columns = Cow::Owned(columns.names());
        self.with_type()
    }

    /// Returns the SQL of the query with its current parameters.
    pub fn to_sql(&self) -> Statement<Value> {
        let query = self.query.clone();
        with_current_values(query.into_statement(T::NAME, &self.columns))
    }

    fn with_type<OtherRow, OtherExtent>(self) -> Select<T, OtherRow, Executor, OtherExtent> {
        Select {
            executor: self.executor,
            query: self.query,
            columns: self.columns,
            row: PhantomData,
            extent: PhantomData,
        }
    }

    fn into_statement(self) -> (Executor, Statement<Operand>) {
        let statement = self.query.into_statement(T::NAME, &self.columns);
        (self.executor, statement)
    }

    fn into_count(self) -> (Executor, Statement<Operand>) {
        let query = Query {
            condition: self.query.condition,
            keys: self.query.keys,
            ..Query::default()
        };
        (self.executor, query.into_statement(T::NAME, COUNT))
    }
}

fn position<T: Table, P>(order: &ColumnOrder, value: Value, param: fn(Value) -> P) -> Position<P> {
    let mut columns = T::SCHEMA.columns.iter();
    let column = columns.find(|column| column.name == order.column);
    Position {
        column: order.column,
        is_descending: order.is_descending,
        is_nullable: column.is_none_or(|column| column.is_nullable),
        value: Some(value).filter(|value| *value != Value::Null).map(param),
    }
}
