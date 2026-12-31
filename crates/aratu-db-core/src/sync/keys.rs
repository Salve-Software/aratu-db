//! Gives a row the key of the server, and the rows that refer to it too.

use crate::quote::{quoted, text};
use crate::schema::{RelationSchema, TableSchema};
use crate::sync::queue::QUEUE;
use crate::sync::replaced::REPLACED;

/// Returns the statements that replace the key ?2 of a row by ?1: in its table, in those that refer to it, and in the queue. A
/// row that has the new key already is the same one, fetched before the server had answered. The old key is kept.
pub fn replace_key(tables: &[&TableSchema], table: &TableSchema) -> Vec<String> {
    let (name, key, as_text) = (
        quoted(table.name),
        quoted(table.primary_key),
        text(table.name),
    );
    let children = children_of(tables, table);
    let children = children.map(|(child, relation)| replace_in(child.name, relation.column));
    let mut statements = vec![
        format!("DELETE FROM {name} WHERE {key} = ?1 AND ?1 <> ?2"),
        format!("DELETE FROM {QUEUE} WHERE table_name = {as_text} AND row_key = ?1 AND ?1 <> ?2"),
        replace_in(table.name, table.primary_key),
        format!("UPDATE {QUEUE} SET row_key = ?1 WHERE table_name = {as_text} AND row_key = ?2"),
        format!("INSERT INTO {REPLACED} (table_name, old_key, new_key) VALUES ({as_text}, ?2, ?1)"),
    ];
    statements.extend(children);
    statements
}

/// Returns every table that refers to this one, with the relation.
pub fn children_of<'a>(
    tables: &'a [&'a TableSchema],
    parent: &'a TableSchema,
) -> impl Iterator<Item = (&'a TableSchema, &'a RelationSchema)> {
    tables.iter().flat_map(move |child| {
        let relations = child.relations.iter();
        let to_parent = relations.filter(|relation| relation.parent == parent.name);
        to_parent.map(|relation| (*child, relation))
    })
}

/// Returns the statement that queues the rows whose column has the value ?1, with ?2 as the bits of what changed. A server that
/// has such a row already gets to know the new key by it.
pub fn queue_children(child: &TableSchema, column: &str) -> String {
    let (name, key, column) = (
        quoted(child.name),
        quoted(child.primary_key),
        quoted(column),
    );
    let as_text = text(child.name);
    format!(
        "INSERT INTO {QUEUE} (table_name, row_key, change, columns) \
         SELECT {as_text}, {key}, 'update', ?2 FROM {name} WHERE {column} = ?1 AND deleted_at IS NULL \
         ON CONFLICT DO UPDATE SET columns = columns | excluded.columns, version = version + 1"
    )
}

fn replace_in(table: &str, column: &str) -> String {
    let (table, column) = (quoted(table), quoted(column));
    format!("UPDATE {table} SET {column} = ?1 WHERE {column} = ?2")
}
