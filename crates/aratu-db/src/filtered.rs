use std::marker::PhantomData;

use aratu::Moment;
use aratu_db_core::{Condition as Node, DELETED_AT, ReplacedKeys, Statement, update};
use aratu_db_engine::{Changes, Error, Pending, Value};

use crate::operand::with_current_values;
use crate::{Condition, Db, Operand, Table, Transaction};

pub(crate) type Change = (&'static str, Value);

/// An update or a deletion that says which rows it changes.
#[must_use = "nothing changes until `run`"]
pub struct Filtered<T, Executor> {
    executor: Executor,
    changes: Vec<Change>,
    is_deletion: bool,
    condition: Option<Node<Operand>>,
    marker: PhantomData<fn() -> T>,
}

impl<T: Table, Executor> Filtered<T, Executor> {
    pub(crate) fn update(
        executor: Executor,
        changes: Vec<Change>,
        condition: Option<Condition<T>>,
    ) -> Self {
        Self {
            executor,
            changes,
            is_deletion: false,
            condition: condition.map(|condition| condition.node),
            marker: PhantomData,
        }
    }

    pub(crate) fn delete(executor: Executor, condition: Option<Condition<T>>) -> Self {
        Self {
            is_deletion: true,
            ..Self::update(executor, Vec::new(), condition)
        }
    }

    /// Changes only the rows that meet this condition too.
    pub fn filter(mut self, condition: Condition<T>) -> Self {
        self.condition = Some(match self.condition {
            Some(before) => before.and(condition.node),
            None => condition.node,
        });
        self
    }

    fn into_statement(self, now: Moment, keys: &ReplacedKeys) -> (Executor, Statement<Value>) {
        let mut changes = self.changes;
        if self.is_deletion {
            changes.push((DELETED_AT, now.into()));
        }
        if let Some(written_at) = T::written_at(now)
            && changes.iter().all(|(name, _)| *name != written_at.0)
        {
            changes.push(written_at);
        }
        let changes = changes.into_iter();
        let changes = changes.map(|(name, value)| (name, Operand::fixed(value)));
        let statement = update(T::NAME, changes.collect(), self.condition, keys);
        (self.executor, with_current_values(statement))
    }
}

impl<T: Table> Filtered<T, Db> {
    /// Writes the change, even if the result is not awaited. The result has the number of changed rows.
    pub fn run(self) -> Pending<Changes> {
        let keys = self.executor.keys().of::<T>();
        let (db, Statement { sql, params }) = self.into_statement(Moment::now(), &keys);
        db.execute(sql, params)
    }
}

impl<T: Table> Filtered<T, &mut Transaction<'_, '_>> {
    /// Writes the change, and returns the number of changed rows.
    pub fn run(self) -> Result<Changes, Error> {
        let (now, keys) = (self.executor.now(), self.executor.keys.of::<T>());
        let (tx, Statement { sql, params }) = self.into_statement(now, &keys);
        tx.execute(&sql, params)
    }
}
