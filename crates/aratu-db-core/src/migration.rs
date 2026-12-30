//! Compares the declared tables with the existing ones, and plans what has to change.

pub(crate) mod existing;

use crate::ddl;
use crate::schema::{Schema, TableSchema};
use existing::Existing;

/// Returns the statements that create the missing tables, to run in one transaction.
pub fn plan_migration(schema: &Schema, existing: &Existing) -> Vec<String> {
    let mut statements = Vec::new();
    for table in schema.tables {
        let existing = existing.table(table.name);
        if existing.columns.is_empty() {
            statements.extend(create(table));
        }
    }
    statements
}

fn create(table: &TableSchema) -> Vec<String> {
    let mut statements = vec![ddl::create_table(table)];
    statements.extend(ddl::create_indexes(table));
    statements
}
