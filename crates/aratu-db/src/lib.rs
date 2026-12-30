//! Typed SQLite tables and live queries for apps made with Aratu.

mod assigned;
mod column;
mod db;
mod field;
#[doc(hidden)]
pub mod macros;
mod marker;
mod open;
mod table;

pub use aratu::Moment;
pub use aratu_db_core::Schema;
/// SQL by hand, with migrations: what `aratu::database` was, with the same names.
pub use aratu_db_engine as database;
pub use aratu_db_engine::{
    Changes, Database, Error, Live, LiveParams, Params, Pending, Value, delay_first_rows,
};
pub use aratu_db_macros::{ColumnEnum, Row, Table};
pub use assigned::IntoValue;
pub use column::Column;
pub use db::Db;
pub use field::{Clock, Field, Key, Listed};
pub use table::{Row, Table};

/// What most files of an app import.
pub mod prelude {
    pub use crate::{ColumnEnum, Db, Row, Table, tables};
}

/// Lists the tables of an app, for `Db::open`: `tables![Project, Task]`.
#[macro_export]
macro_rules! tables {
    ($($table:ty),+ $(,)?) => {
        const { $crate::Schema::new(&[$(<$table as $crate::Table>::SCHEMA),+]) }
    };
}
