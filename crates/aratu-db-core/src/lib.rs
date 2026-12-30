//! Table declarations, migrations and SQL for `aratu-db`. This crate does not depend on Aratu.

mod ddl;
mod fingerprint;
mod migration;
mod quote;
mod schema;

pub use ddl::DELETED_AT;
pub use migration::existing::{Existing, ExistingColumn, ExistingObject};
pub use migration::{MigrationError, plan_migration};
pub use schema::{
    ColumnKind, ColumnSchema, DefaultValue, IndexSchema, RelationSchema, Schema, TableSchema,
};
