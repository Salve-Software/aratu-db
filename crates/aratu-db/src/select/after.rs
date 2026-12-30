//! Keyset pagination: each page starts after the last row of the one before.

use aratu::untrack;
use aratu_db_core::{Condition, Count, Position, Statement, ranges_after};
use aratu_db_engine::{Error, Pending, Value};
use serde::de::DeserializeOwned;

use super::Select;
use crate::operand::with_current_values;
use crate::{Db, Operand, Table, Transaction};

/// One page of a query, which `Select::after` returns.
#[must_use = "a page is not read until `all`"]
pub struct After<T, R, Executor> {
    select: Select<T, R, Executor>,
    ranges: Option<Vec<Condition<Operand>>>,
}

impl<T: Table, R, Executor> Select<T, R, Executor> {
    /// Reads the page after `row`, the last one of the page before, or the first page after `None`. Rows that are inserted
    /// or deleted before it do not shift the page, and a late page costs as much as an early one.
    pub fn after(mut self, row: Option<&T>) -> After<T, R, Executor> {
        self.query.offset = None;
        self.end_order_with_key();
        let ranges = row.map(|row| ranges_after(&self.position_of(row)));
        After {
            select: self,
            ranges,
        }
    }

    fn end_order_with_key(&mut self) {
        let order = &mut self.query.order;
        let key = T::KEY.name;
        if order.iter().any(|order| order.column == key) {
            return;
        }
        let is_descending = order.last().is_some_and(|order| order.is_descending);
        order.push(crate::Order::<T>::new(key, is_descending).order);
    }

    fn position_of(&self, row: &T) -> Vec<Position<Operand>> {
        let columns = T::SCHEMA.columns;
        let position = self.query.order.iter().filter_map(|order| {
            let index = columns
                .iter()
                .position(|column| column.name == order.column)?;
            let value = match row.value_of(index) {
                Value::Null => None,
                value => Some(Operand::fixed(value)),
            };
            Some(Position {
                column: order.column,
                is_descending: order.is_descending,
                is_nullable: columns[index].is_nullable,
                value,
            })
        });
        position.collect()
    }
}

impl<T: Table, R, Executor> After<T, R, Executor> {
    fn into_statements(self) -> (Executor, Vec<Statement<Value>>, Option<usize>) {
        let Self { select, ranges } = self;
        let limit = select.query.limit.as_ref().and_then(current_limit);
        let ranges = match ranges {
            Some(ranges) => ranges.into_iter().map(Some).collect(),
            None => vec![None],
        };
        let statement = |range: Option<Condition<Operand>>| {
            let mut query = select.query.clone();
            if let Some(range) = range {
                query.filter(range);
            }
            with_current_values(query.into_statement(T::NAME, &select.columns))
        };
        let statements = ranges.into_iter().map(statement).collect();
        (select.executor, statements, limit)
    }
}

impl<T: Table, R: DeserializeOwned + Send + 'static> After<T, R, Db> {
    pub fn all(self) -> Pending<Vec<R>> {
        let (db, statements, limit) = self.into_statements();
        match <[_; 1]>::try_from(statements) {
            Ok([Statement { sql, params }]) => db.database().query_in_order(sql, params),
            Err(statements) => db.transaction(move |tx| read_until(tx, statements, limit)),
        }
    }
}

impl<T: Table, R: DeserializeOwned> After<T, R, &mut Transaction<'_, '_>> {
    pub fn all(self) -> Result<Vec<R>, Error> {
        let (tx, statements, limit) = self.into_statements();
        read_until(tx, statements, limit)
    }
}

fn current_limit(limit: &Count<Operand>) -> Option<usize> {
    let limit = match limit {
        Count::Fixed(limit) => *limit,
        Count::Param(limit) => match untrack(|| limit.get()) {
            Value::Integer(limit) => limit,
            _ => return None,
        },
    };
    usize::try_from(limit).ok()
}

fn read_until<R: DeserializeOwned>(
    tx: &mut Transaction<'_, '_>,
    ranges: Vec<Statement<Value>>,
    limit: Option<usize>,
) -> Result<Vec<R>, Error> {
    let limit = limit.unwrap_or(usize::MAX);
    let mut rows = Vec::new();
    for Statement { sql, params } in ranges {
        rows.extend(tx.query_in_order::<R>(&sql, params)?);
        if rows.len() >= limit {
            break;
        }
    }
    rows.truncate(limit);
    Ok(rows)
}
