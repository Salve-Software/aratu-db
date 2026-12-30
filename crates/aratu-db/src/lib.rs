//! Typed SQLite tables and live queries for apps made with Aratu.

mod assigned;
mod column;
mod field;
#[doc(hidden)]
pub mod macros;
mod marker;
mod table;

pub use aratu::Moment;
pub use aratu_db_engine::Value;
pub use aratu_db_macros::{ColumnEnum, Row, Table};
pub use assigned::IntoValue;
pub use column::Column;
pub use field::{Clock, Field, Key, Listed};
pub use table::{Row, Table};

/// What most files of an app import.
pub mod prelude {
    pub use crate::{ColumnEnum, Row, Table};
}
