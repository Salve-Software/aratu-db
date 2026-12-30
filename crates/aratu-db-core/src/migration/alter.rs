//! Adds the missing columns of a table, creates its new indexes and drops the old ones.

use super::existing::ExistingTable;
use super::rebuild;
use crate::ddl::{self, DELETED_AT};
use crate::quote::quoted;
use crate::schema::{ColumnSchema, TableSchema};

pub(super) fn alter(table: &TableSchema, existing: &ExistingTable<'_>) -> Vec<String> {
    if rebuild::is_needed(table, existing) {
        return rebuild::rebuild(table, existing);
    }
    let mut statements = add_columns(table, existing);
    statements.extend(alter_indexes(table, existing));
    statements
}

fn add_columns(table: &TableSchema, existing: &ExistingTable<'_>) -> Vec<String> {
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

fn alter_indexes(table: &TableSchema, existing: &ExistingTable<'_>) -> Vec<String> {
    let mut missing = ddl::create_indexes(table);
    let mut statements = Vec::new();
    for object in &existing.objects {
        if let Some(known) = missing.iter().position(|sql| *sql == object.sql) {
            missing.swap_remove(known);
        } else if ddl::is_managed_index(table.name, &object.name) {
            statements.push(format!("DROP INDEX {}", quoted(&object.name)));
        }
    }
    statements.extend(missing);
    statements
}
