//! Table declarations, migrations and SQL for `aratu-db`. This crate does not depend on Aratu.

#![forbid(unsafe_code)]

mod condition;
mod ddl;
mod fingerprint;
mod migration;
mod query;
mod quote;
mod schema;
mod seek;
mod statement;

pub use condition::{Comparison, Condition};
pub use ddl::DELETED_AT;
pub use migration::existing::{Existing, ExistingColumn, ExistingObject};
pub use migration::{MigrationError, plan_migration};
pub use query::{Count, Order, Query};
pub use schema::{
    ColumnKind, ColumnSchema, DefaultValue, IndexSchema, RelationSchema, Schema, TableSchema,
};
pub use seek::{Position, ranges_after};
pub use statement::{Statement, update};
