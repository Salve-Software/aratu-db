//! The statements that create tables.

use crate::quote::quoted;
use crate::schema::{ColumnSchema, TableSchema};

/// The column of every table that stores when a row was deleted. It is `NULL` until then.
pub const DELETED_AT: &str = "deleted_at";

pub(crate) fn create_table(table: &TableSchema) -> String {
    let columns = table.columns.iter();
    let mut definitions: Vec<_> = columns
        .map(|column| column_definition(table, column))
        .collect();
    definitions.push(deleted_at_definition());
    let name = quoted(table.name);
    format!("CREATE TABLE {name} ({})", definitions.join(", "))
}

pub(crate) fn column_definition(table: &TableSchema, column: &ColumnSchema) -> String {
    let mut sql = format!("{} {}", quoted(column.name), column.kind.sql_type());
    if column.name == table.primary_key {
        sql.push_str(" PRIMARY KEY");
    }
    if !column.is_nullable {
        sql.push_str(" NOT NULL");
    }
    if let Some(default) = column.default {
        sql.push_str(" DEFAULT ");
        sql.push_str(&(default.literal)());
    }
    sql
}

pub(crate) fn deleted_at_definition() -> String {
    format!("{} TEXT", quoted(DELETED_AT))
}
