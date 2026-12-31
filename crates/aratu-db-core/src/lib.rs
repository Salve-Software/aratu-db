//! Table declarations, migrations and SQL for `aratu-db`. This crate does not depend on Aratu.

#![forbid(unsafe_code)]

mod condition;
mod ddl;
mod fingerprint;
mod migration;
mod new_key;
mod query;
mod quote;
mod schema;
mod seek;
mod statement;
mod sync;

pub use condition::{Comparison, Condition};
pub use ddl::DELETED_AT;
pub use migration::existing::{Existing, ExistingColumn, ExistingObject};
pub use migration::{MigrationError, plan_migration};
pub use new_key::{new_number_key, new_text_key};
pub use query::{Count, Order, Query};
pub use schema::{
    ColumnKind, ColumnSchema, DefaultValue, IndexSchema, RelationSchema, Schema, TableSchema,
};
pub use seek::{Position, ranges_after};
pub use statement::{Statement, update};
pub use sync::keys::{children_of, queue_children, replace_key};
pub use sync::keys_of_tables::{KeysOfTable, KeysOfTables};
pub use sync::queue::{ALL_COLUMNS, CREATE_QUEUE, QUEUE, QueuedChange, column_bit, queue_all_rows};
pub use sync::replaced::{CREATE_REPLACED, REPLACED, ReplacedKeys, has_row};
pub use sync::triggers::{CREATE_WRITER, SET_WRITER, create_triggers};
pub use sync::upsert::{delete_as_server, delete_row, upsert_columns};
