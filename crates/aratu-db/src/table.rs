use aratu::Moment;
use aratu_db_core::TableSchema;
use aratu_db_engine::Value;
use serde::de::DeserializeOwned;

use crate::{Column, Key};

/// A struct that rows are read into: the table itself, or a struct with some of its columns.
///
/// ```
/// # use aratu_db::prelude::*;
/// # use serde::Deserialize;
/// # #[derive(Deserialize, Table)]
/// # #[table(name = "tasks")]
/// # struct Task { #[column(primary_key)] id: String, title: String, notes: String }
/// #[derive(Clone, PartialEq, Deserialize, Row)]
/// #[row(of = Task)]
/// struct TaskTitle {
///     id: String,
///     title: String,
/// }
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a table, nor a row of one",
    note = "a table needs `#[derive(Deserialize, Table)]`, and a struct with some of its columns `#[derive(Deserialize, Row)]`"
)]
pub trait Row: DeserializeOwned + Send + 'static {
    type Table: Table;
    #[doc(hidden)]
    const COLUMNS: &'static str;
}

/// A table. The struct gets a constant for each column, such as `Task::title`.
///
/// ```
/// use aratu_db::{Moment, prelude::*};
/// use serde::Deserialize;
///
/// #[derive(Clone, PartialEq, Deserialize, Table)]
/// #[table(name = "projects")]
/// struct Project {
///     #[column(primary_key)]
///     id: String,
///     #[column(unique)]
///     name: String,
/// }
///
/// #[derive(Clone, PartialEq, Deserialize, Table)]
/// #[table(name = "tasks", index = [project_id, updated_at])]
/// struct Task {
///     #[column(primary_key)]
///     id: String,
///     #[column(references = Project)]
///     project_id: String,
///     title: String,
///     #[column(default = false)]
///     is_done: bool,
///     notes: Option<String>,
///     #[column(updated_at)]
///     updated_at: Moment,
/// }
/// ```
///
/// Each `update` and `delete` sets the `updated_at` column. With `#[table(recreate)]`, a change that cannot be migrated
/// deletes the rows instead of failing: use it only for data that can be fetched again.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a table",
    note = "a table needs `#[derive(Deserialize, Table)]`"
)]
pub trait Table: Row<Table = Self> {
    type Key: Key;
    const NAME: &'static str;
    const KEY: Column<Self, Self::Key>;
    #[doc(hidden)]
    const SCHEMA: &'static TableSchema;
    #[doc(hidden)]
    const INSERT: &'static str;
    #[doc(hidden)]
    const UPSERT: &'static str;

    #[doc(hidden)]
    fn into_values(self) -> Vec<Value>;
    #[doc(hidden)]
    fn value_of(&self, column: usize) -> Value;
    #[doc(hidden)]
    fn written_at(now: Moment) -> Option<(&'static str, Value)>;
}
