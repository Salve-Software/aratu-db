//! The triggers that put each write of the app into the queue. They are temporary, so a file has none without its app.

use crate::quote::{quoted, text};
use crate::schema::TableSchema;
use crate::sync::queue::{ALL_COLUMNS, QUEUE, column_bit};

/// Holds whether the app writes, and not the sync. A write of the sync is not queued.
pub const CREATE_WRITER: &str = "CREATE TEMP TABLE _aratu_db_writer AS SELECT 1 AS is_app";

/// Takes 0 before the sync writes, and 1 after it.
pub const SET_WRITER: &str = "UPDATE _aratu_db_writer SET is_app = ?1";

const IS_APP: &str = "(SELECT is_app FROM _aratu_db_writer)";
const IS_NEW_AGAIN: &str = "version = version + 1, error = NULL, attempts = 0, tried_at = NULL";
// A server that has not answered may have the row, so it has to be asked once more.
const AFTER_DELETE: &str = "CASE WHEN change = 'absent' THEN 'absent' WHEN change <> 'insert' THEN 'delete' \
    WHEN sent IS NULL THEN 'absent' ELSE 'insert' END";
const AFTER_WRITE: &str =
    "CASE change WHEN 'delete' THEN 'update' WHEN 'absent' THEN 'insert' ELSE change END";

struct Names {
    table: String,
    as_text: String,
    key: String,
    date_before: String,
}

impl Names {
    fn trigger(
        &self,
        table: &TableSchema,
        event: &str,
        on: &str,
        when: &str,
        body: &str,
    ) -> String {
        let name = quoted(&format!("_aratu_db_{}_{event}", table.name));
        let table = &self.table;
        format!(
            "CREATE TEMP TRIGGER IF NOT EXISTS {name} AFTER {on} ON main.{table} \
             WHEN {IS_APP} AND {when} BEGIN {body}; END"
        )
    }

    fn insert(&self) -> String {
        let Self { as_text, key, .. } = self;
        format!(
            "INSERT INTO {QUEUE} (table_name, row_key, change, columns) \
             VALUES ({as_text}, NEW.{key}, 'insert', {ALL_COLUMNS}) \
             ON CONFLICT DO UPDATE SET change = {AFTER_WRITE}, columns = {ALL_COLUMNS}, {IS_NEW_AGAIN}"
        )
    }

    fn delete(&self) -> String {
        let Self {
            as_text,
            key,
            date_before,
            ..
        } = self;
        format!(
            "INSERT INTO {QUEUE} (table_name, row_key, change, columns, base) \
             VALUES ({as_text}, OLD.{key}, 'delete', 0, {date_before}) \
             ON CONFLICT DO UPDATE SET change = {AFTER_DELETE}, {IS_NEW_AGAIN}"
        )
    }

    fn update(&self, columns: &[&str]) -> String {
        let Self {
            as_text,
            key,
            date_before,
            ..
        } = self;
        let bits = changed_bits(columns);
        format!(
            "INSERT INTO {QUEUE} (table_name, row_key, change, columns, base) \
             SELECT {as_text}, NEW.{key}, CASE WHEN NEW.deleted_at IS NOT NULL THEN 'delete' \
             WHEN OLD.deleted_at IS NOT NULL THEN 'insert' ELSE 'update' END, \
             CASE WHEN OLD.deleted_at IS NULL THEN {bits} ELSE {ALL_COLUMNS} END, {date_before} WHERE true \
             ON CONFLICT DO UPDATE SET change = CASE excluded.change WHEN 'delete' THEN {AFTER_DELETE} \
             ELSE {AFTER_WRITE} END, columns = columns | excluded.columns, {IS_NEW_AGAIN}"
        )
    }
}

/// Returns the statements that create the triggers of a table. `columns` are those that the server knows, in the order of their
/// bits, and `clock` is the one that each write sets: a row in which only that changed is not queued.
pub fn create_triggers(table: &TableSchema, columns: &[&str], clock: Option<&str>) -> Vec<String> {
    let names = Names {
        table: quoted(table.name),
        as_text: text(table.name),
        key: quoted(table.primary_key),
        date_before: clock.map_or_else(
            || "NULL".to_owned(),
            |clock| format!("OLD.{}", quoted(clock)),
        ),
    };
    let key = &names.key;
    let watched = columns.iter().filter(|column| Some(**column) != clock);
    let mut differences: Vec<_> = watched.map(|column| difference(column)).collect();
    differences.push("OLD.deleted_at IS NOT NEW.deleted_at".to_owned());
    let has_changed = format!(
        "OLD.{key} IS NEW.{key} AND (OLD.deleted_at IS NULL OR NEW.deleted_at IS NULL) AND ({})",
        differences.join(" OR ")
    );
    let has_another_key = format!("OLD.{key} IS NOT NEW.{key}");
    let of_key = format!("UPDATE OF {key}");
    let moved = format!("{}; {}", names.delete(), names.insert());
    vec![
        names.trigger(
            table,
            "insert",
            "INSERT",
            "NEW.deleted_at IS NULL",
            &names.insert(),
        ),
        names.trigger(
            table,
            "update",
            "UPDATE",
            &has_changed,
            &names.update(columns),
        ),
        names.trigger(
            table,
            "delete",
            "DELETE",
            "OLD.deleted_at IS NULL",
            &names.delete(),
        ),
        names.trigger(table, "key", &of_key, &has_another_key, &moved),
    ]
}

fn difference(column: &str) -> String {
    let column = quoted(column);
    format!("OLD.{column} IS NOT NEW.{column}")
}

fn changed_bits(columns: &[&str]) -> String {
    let columns = columns.iter().enumerate();
    let bits = columns.map(|(index, column)| {
        let (difference, bit) = (difference(column), column_bit(index));
        format!("({difference}) * {bit}")
    });
    let bits: Vec<_> = bits.collect();
    if bits.is_empty() {
        "0".to_owned()
    } else {
        bits.join(" | ")
    }
}
