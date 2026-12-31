//! Creates a table again with its rows, as SQLite cannot add or remove `NOT NULL` in place.

use super::existing::{ExistingColumn, ExistingTable};
use super::value_for_existing_rows;
use crate::ddl::{self, DELETED_AT};
use crate::quote::{quoted, quoted_list};
use crate::schema::{ColumnSchema, TableSchema};

// An undeclared column that is required would make every insert fail.
pub(super) fn is_needed(table: &TableSchema, existing: &ExistingTable<'_>) -> bool {
    let mut columns = existing
        .columns
        .iter()
        .filter(|column| column.key_position == 0);
    columns.any(|column| match declared(table, column) {
        Some(declared) => declared.is_nullable == column.is_required,
        None => column.is_required && column.default.is_none(),
    })
}

// The rows are copied twice, because a view or a trigger makes `RENAME` fail in every SQLite but Apple's (ADR-0003).
pub(super) fn rebuild(table: &TableSchema, existing: &ExistingTable<'_>) -> Vec<String> {
    let name = quoted(table.name);
    let copy = quoted(&format!("{}__copy", table.name));
    let mut kept = existing.columns.clone();
    kept.retain(|column| is_undeclared(table, column));
    let extra_columns: Vec<_> = kept
        .iter()
        .map(|column| definition_of_kept(column))
        .collect();
    let (columns, values): (Vec<_>, Vec<_>) =
        values_by_column(table, existing, &kept).into_iter().unzip();
    let columns = quoted_list(columns);
    let values = values.join(", ");

    let mut statements = vec![
        format!("CREATE TABLE {copy} AS SELECT * FROM {name}"),
        format!("DROP TABLE {name}"),
        ddl::create_table(table, &extra_columns),
        format!("INSERT INTO {name} ({columns}) SELECT {values} FROM {copy}"),
        format!("DROP TABLE {copy}"),
    ];
    statements.extend(unmanaged_objects(table, existing));
    statements.extend(ddl::create_indexes(table));
    statements
}

fn declared(table: &TableSchema, column: &ExistingColumn) -> Option<&'static ColumnSchema> {
    let mut columns = table.columns.iter();
    columns.find(|declared| declared.name.eq_ignore_ascii_case(&column.name))
}

fn is_undeclared(table: &TableSchema, column: &ExistingColumn) -> bool {
    declared(table, column).is_none() && !column.name.eq_ignore_ascii_case(DELETED_AT)
}

fn definition_of_kept(column: &ExistingColumn) -> String {
    let definition = format!("{} {}", quoted(&column.name), column.declared_type);
    match &column.default {
        Some(default) => format!("{definition} DEFAULT ({default})"),
        None => definition,
    }
}

fn values_by_column<'a>(
    table: &TableSchema,
    existing: &ExistingTable<'_>,
    kept: &[&'a ExistingColumn],
) -> Vec<(&'a str, String)> {
    let mut values = Vec::new();
    for column in table.columns {
        let value = value_of(column, existing.column(column.name));
        values.extend(value.map(|value| (column.name, value)));
    }
    if existing.column(DELETED_AT).is_some() {
        values.push((DELETED_AT, quoted(DELETED_AT)));
    }
    for column in kept {
        values.push((column.name.as_str(), quoted(&column.name)));
    }
    values
}

fn value_of(declared: &ColumnSchema, column: Option<&ExistingColumn>) -> Option<String> {
    let default = value_for_existing_rows(declared).filter(|_| !declared.is_nullable);
    let Some(column) = column else {
        return default;
    };
    let name = quoted(&column.name);
    Some(match default {
        Some(default) if !column.is_required => format!("coalesce({name}, {default})"),
        _ => name,
    })
}

fn unmanaged_objects(table: &TableSchema, existing: &ExistingTable<'_>) -> Vec<String> {
    let mut objects = existing.objects.clone();
    objects.retain(|object| !ddl::is_managed_index(table.name, &object.name));
    objects.iter().map(|object| object.sql.clone()).collect()
}
