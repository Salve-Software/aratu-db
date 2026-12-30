//! Adds the missing columns of a table.

use super::existing::ExistingTable;
use crate::ddl::{self, DELETED_AT};
use crate::schema::{ColumnSchema, TableSchema};

pub(super) fn alter(table: &TableSchema, existing: &ExistingTable<'_>) -> Vec<String> {
    let mut statements = Vec::new();
    for column in table.columns {
        if existing.column(column.name).is_none() {
            let definition = definition_with_default(table, column);
            statements.push(ddl::add_column(table, &definition));
        }
    }
    if existing.column(DELETED_AT).is_none() {
        statements.push(ddl::add_column(table, &ddl::deleted_at_definition()));
    }
    statements
}

// SQLite can only add a `NOT NULL` column that has a default.
fn definition_with_default(table: &TableSchema, column: &ColumnSchema) -> String {
    let definition = ddl::column_definition(table, column);
    match column.zero {
        Some(zero) if !column.is_nullable && column.default.is_none() => {
            format!("{definition} DEFAULT {zero}")
        }
        _ => definition,
    }
}
