//! Writes the rows of a server.

use crate::ddl::DELETED_AT;
use crate::migration::value_for_existing_rows;
use crate::quote::quoted;
use crate::schema::TableSchema;

/// Returns the statement that writes a row of the server, which has the key and maybe not all other columns. `columns` are the
/// positions of those that it has, in the order of the parameters. The others stay, and get their default in a new row.
pub fn upsert_columns(table: &TableSchema, columns: &[usize]) -> String {
    let (table_name, key) = (quoted(table.name), quoted(table.primary_key));
    let (mut names, mut values) = (Vec::new(), Vec::new());
    let (mut changes, mut differences) = (Vec::new(), Vec::new());
    for (position, column) in columns.iter().enumerate() {
        let name = quoted(table.columns[*column].name);
        if name != key {
            changes.push(format!("{name} = excluded.{name}"));
            differences.push(format!("{name} IS NOT excluded.{name}"));
        }
        names.push(name);
        values.push(format!("?{}", position + 1));
    }
    let all = table.columns.iter().enumerate();
    let missing = all.filter(|(index, column)| !column.is_nullable && !columns.contains(index));
    for (_, column) in missing {
        if let Some(value) = value_for_existing_rows(column) {
            names.push(quoted(column.name));
            values.push(value);
        }
    }
    let deleted_at = quoted(DELETED_AT);
    changes.push(format!("{deleted_at} = NULL"));
    differences.push(format!("{deleted_at} IS NOT NULL"));
    format!(
        "INSERT INTO {table_name} ({}) VALUES ({}) ON CONFLICT ({key}) DO UPDATE SET {} WHERE {}",
        names.join(", "),
        values.join(", "),
        changes.join(", "),
        differences.join(" OR ")
    )
}

/// Returns the statement that removes the row with the key ?1, as if it had never been there.
pub fn delete_row(table: &TableSchema) -> String {
    let (table_name, key) = (quoted(table.name), quoted(table.primary_key));
    format!("DELETE FROM {table_name} WHERE {key} = ?1")
}

/// Returns the statement that deletes a row as the server did, ?1, with the key ?2.
pub fn delete_as_server(table: &TableSchema) -> String {
    let (table_name, key) = (quoted(table.name), quoted(table.primary_key));
    format!("UPDATE {table_name} SET deleted_at = ?1 WHERE {key} = ?2 AND deleted_at IS NULL")
}
