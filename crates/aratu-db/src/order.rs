use std::fmt;
use std::marker::PhantomData;

use aratu_db_core::Order as ColumnOrder;

/// An order for the rows of the table `T`, such as `Task::updated_at.desc()`.
pub struct Order<T> {
    pub(crate) order: ColumnOrder,
    marker: PhantomData<fn() -> T>,
}

impl<T> Order<T> {
    pub(crate) fn new(column: &'static str, is_descending: bool) -> Self {
        Self {
            order: ColumnOrder {
                column,
                is_descending,
            },
            marker: PhantomData,
        }
    }
}

impl<T> Clone for Order<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Order<T> {}

impl<T> fmt::Debug for Order<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.order.fmt(f)
    }
}
