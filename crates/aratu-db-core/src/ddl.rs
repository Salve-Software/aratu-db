//! The statements that create tables, columns and indexes.

use crate::quote::{quoted, quoted_list};
use crate::schema::{ColumnKind, ColumnSchema, IndexSchema, TableSchema};

/// The column of every table that stores when a row was deleted. It is `NULL` until then.
pub const DELETED_AT: &str = "deleted_at";

const INDEX_SUFFIX: &str = "__index";
const UNIQUE_SUFFIX: &str = "__unique";

pub(crate) fn create_table(table: &TableSchema, extra_columns: &[String]) -> String {
    let columns = table.columns.iter();
    let mut definitions: Vec<_> = columns
        .map(|column| column_definition(table, column))
        .collect();
    definitions.push(deleted_at_definition());
    definitions.extend_from_slice(extra_columns);
    let name = quoted(table.name);
    format!("CREATE TABLE {name} ({})", definitions.join(", "))
}

pub(crate) fn add_column(table: &TableSchema, definition: &str) -> String {
    let name = quoted(table.name);
    format!("ALTER TABLE {name} ADD COLUMN {definition}")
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

// A relation gets an index of its own, unless a declared one already starts with its column.
pub(crate) fn create_indexes(table: &TableSchema) -> Vec<String> {
    let has_index = |column: &str| {
        let mut plain = table.indexes.iter().filter(|index| !index.is_unique);
        plain.any(|index| index.columns.first() == Some(&column))
    };
    let declared = table.indexes.iter().copied();
    let relations = table.relations.iter();
    let relations = relations.filter(|relation| !has_index(relation.column));
    let of_relations = relations.map(|relation| IndexSchema {
        columns: std::slice::from_ref(&relation.column),
        is_unique: false,
    });
    let all = declared.chain(of_relations);
    all.map(|index| create_index(table, &index)).collect()
}

// Deleted rows stay in the table. A unique index ignores them, and any other says which they are, so that a query skips
// them without the table. A number as the key keeps rows with the same values in its order (ADR-0007).
fn create_index(table: &TableSchema, index: &IndexSchema) -> String {
    let prefix = index_prefix(table.name);
    let declared = index.columns.iter().copied();
    let name = index.columns.join("__");
    let table_name = quoted(table.name);
    if index.is_unique {
        let name = quoted(&format!("{prefix}{name}{UNIQUE_SUFFIX}"));
        let columns = quoted_list(declared);
        let deleted_at = quoted(DELETED_AT);
        return format!(
            "CREATE UNIQUE INDEX {name} ON {table_name} ({columns}) WHERE {deleted_at} IS NULL"
        );
    }
    let name = quoted(&format!("{prefix}{name}{INDEX_SUFFIX}"));
    let key = numeric_key(table).filter(|key| !index.columns.contains(key));
    let columns = quoted_list(declared.chain(key).chain([DELETED_AT]));
    format!("CREATE INDEX {name} ON {table_name} ({columns})")
}

fn numeric_key(table: &TableSchema) -> Option<&'static str> {
    let mut columns = table.columns.iter();
    let key = columns.find(|column| column.name == table.primary_key)?;
    (key.kind == ColumnKind::Integer).then_some(key.name)
}

pub(crate) fn is_managed_index(table: &str, index: &str) -> bool {
    let has_suffix = index.ends_with(INDEX_SUFFIX) || index.ends_with(UNIQUE_SUFFIX);
    has_suffix && index.starts_with(&index_prefix(table))
}

fn index_prefix(table: &str) -> String {
    format!("{table}__")
}
