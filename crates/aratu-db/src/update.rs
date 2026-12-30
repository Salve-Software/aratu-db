use std::marker::PhantomData;

use crate::filtered::{Change, Filtered};
use crate::{Column, Condition, Field, IntoValue, Table};

/// An update of the table `T` that changes nothing yet. Call `set`.
#[must_use = "an update does nothing until `run`"]
pub struct Update<T, Executor> {
    executor: Executor,
    marker: PhantomData<fn() -> T>,
}

impl<T: Table, Executor> Update<T, Executor> {
    pub(crate) fn new(executor: Executor) -> Self {
        Self {
            executor,
            marker: PhantomData,
        }
    }

    pub fn set<V: Field, Marker>(
        self,
        column: Column<T, V>,
        value: impl IntoValue<V, Marker>,
    ) -> UnfilteredUpdate<T, Executor> {
        let update = UnfilteredUpdate {
            executor: self.executor,
            changes: Vec::new(),
            marker: PhantomData,
        };
        update.set(column, value)
    }
}

/// An update that does not say which rows it changes. Call `filter` or `every_row`.
#[must_use = "an update does nothing until `run`"]
pub struct UnfilteredUpdate<T, Executor> {
    executor: Executor,
    changes: Vec<Change>,
    marker: PhantomData<fn() -> T>,
}

impl<T: Table, Executor> UnfilteredUpdate<T, Executor> {
    pub fn set<V: Field, Marker>(
        mut self,
        column: Column<T, V>,
        value: impl IntoValue<V, Marker>,
    ) -> Self {
        self.changes.retain(|(name, _)| *name != column.name);
        self.changes.push((column.name, value.into_value()));
        self
    }

    pub fn filter(self, condition: Condition<T>) -> Filtered<T, Executor> {
        Filtered::update(self.executor, self.changes, Some(condition))
    }

    /// Changes every row that is not deleted.
    pub fn every_row(self) -> Filtered<T, Executor> {
        Filtered::update(self.executor, self.changes, None)
    }
}
