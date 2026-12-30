//! Table declarations, migrations and SQL for `aratu-db`. This crate does not depend on Aratu.

mod fingerprint;
mod schema;

pub use schema::{
    ColumnKind, ColumnSchema, DefaultValue, IndexSchema, RelationSchema, Schema, TableSchema,
};
