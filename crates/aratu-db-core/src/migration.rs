//! Compares the declared tables with the existing ones, and plans what has to change.

mod affinity;
mod alter;
pub(crate) mod existing;
mod problems;
mod rebuild;

use std::fmt;

use crate::ddl;
use crate::quote::quoted;
use crate::schema::{ColumnSchema, Schema, TableSchema};
use existing::Existing;

/// The changes that cannot be migrated, each with a way to solve it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MigrationError {
    problems: Vec<String>,
}

impl fmt::Display for MigrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the tables cannot be migrated, and none was changed")?;
        for problem in &self.problems {
            write!(f, "\n- {problem}")?;
        }
        Ok(())
    }
}

impl std::error::Error for MigrationError {}

/// Returns the statements that turn the existing tables into the declared ones, to run in one transaction. Columns that
/// are no longer declared are kept.
pub fn plan_migration(schema: &Schema, existing: &Existing) -> Result<Vec<String>, MigrationError> {
    let mut statements = Vec::new();
    let mut problems = Vec::new();
    for table in schema.tables {
        let existing = existing.table(table.name);
        if existing.columns.is_empty() {
            statements.extend(create(table));
            continue;
        }
        let found = problems::find(table, &existing);
        if found.is_empty() {
            statements.extend(alter::alter(table, &existing));
        } else if table.can_recreate {
            statements.push(format!("DROP TABLE {}", quoted(table.name)));
            statements.extend(create(table));
        } else {
            problems.extend(found);
        }
    }
    if problems.is_empty() {
        Ok(statements)
    } else {
        Err(MigrationError { problems })
    }
}

fn create(table: &TableSchema) -> Vec<String> {
    let mut statements = vec![ddl::create_table(table, &[])];
    statements.extend(ddl::create_indexes(table));
    statements
}

pub(crate) fn value_for_existing_rows(column: &ColumnSchema) -> Option<String> {
    let default = column.default.map(|default| (default.literal)());
    default.or_else(|| column.zero.map(str::to_owned))
}
