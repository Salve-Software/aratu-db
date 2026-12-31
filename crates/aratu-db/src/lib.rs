//! Typed SQLite tables and live queries for apps made with Aratu.

#![forbid(unsafe_code)]

mod advice;
mod assigned;
mod column;
mod columns;
mod condition;
mod db;
mod delete;
mod field;
mod filtered;
mod infinite_list;
#[doc(hidden)]
pub mod macros;
mod marker;
mod open;
mod operand;
mod order;
mod select;
mod table;
mod transaction;
mod update;

#[cfg(doctest)]
#[doc = include_str!("../../../README.md")]
mod readme {}
#[cfg(doctest)]
mod refused;

pub use aratu::Moment;
pub use aratu_db_core::{Schema, Statement};
/// SQL by hand, with migrations: what `aratu::database` was, with the same names.
pub use aratu_db_engine as database;
pub use aratu_db_engine::{
    Changes, Database, Error, Live, LiveParams, Pages, Params, Pending, Value,
};
pub use aratu_db_macros::{ColumnEnum, Row, Table};
pub use assigned::IntoValue;
pub use column::Column;
pub use columns::Columns;
pub use condition::{Condition, and, or};
pub use db::Db;
pub use delete::UnfilteredDelete;
pub use field::{Clock, Field, Key, Listed};
pub use filtered::Filtered;
pub use infinite_list::infinite_list;
pub use marker::{Limited, Unlimited, WithoutLimit};
pub use operand::list::IntoList;
pub use operand::{IntoOperand, Operand};
pub use order::Order;
pub use select::Select;
pub use select::after::After;
pub use select::answer::Answer;
pub use table::{Row, Table};
pub use transaction::Transaction;
pub use update::{UnfilteredUpdate, Update};

/// What most files of an app import.
pub mod prelude {
    pub use crate::{ColumnEnum, Db, Row, Table, infinite_list, tables};
}

/// Lists the tables of an app, for `Db::open`: `tables![Project, Task]`.
#[macro_export]
macro_rules! tables {
    ($($table:ty),+ $(,)?) => {
        const { $crate::Schema::new(&[$(<$table as $crate::Table>::SCHEMA),+]) }
    };
}
