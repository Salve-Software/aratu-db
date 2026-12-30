use std::marker::PhantomData;

use crate::filtered::Filtered;
use crate::{Condition, Table};

/// A deletion that does not say which rows it deletes. Call `filter` or `every_row`.
#[must_use = "a deletion does nothing until `run`"]
pub struct UnfilteredDelete<T, Executor> {
    executor: Executor,
    marker: PhantomData<fn() -> T>,
}

impl<T: Table, Executor> UnfilteredDelete<T, Executor> {
    pub(crate) fn new(executor: Executor) -> Self {
        Self {
            executor,
            marker: PhantomData,
        }
    }

    pub fn filter(self, condition: Condition<T>) -> Filtered<T, Executor> {
        Filtered::delete(self.executor, Some(condition))
    }

    /// Deletes every row of the table.
    pub fn every_row(self) -> Filtered<T, Executor> {
        Filtered::delete(self.executor, None)
    }
}
