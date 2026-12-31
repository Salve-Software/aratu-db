//! The columns of a table with what SQLite does not know of them: what the app declares, and which ones it fills in itself.

use aratu_db_core::{ColumnKind, DELETED_AT, TableSchema};
use serde_json::Value as Json;

use crate::shown::ShownRow;

pub(crate) struct Declared {
    pub(crate) kind: ColumnKind,
    pub(crate) is_nullable: bool,
}

pub(crate) fn told_of(columns: Vec<ShownRow>, table: Option<&TableSchema>) -> Vec<ShownRow> {
    let keys = columns.iter().filter(|column| is_key(column)).count();
    let told = columns.into_iter().map(|mut column| {
        let name = column.text("name").to_owned();
        let is_made = match table {
            Some(table) => name == table.primary_key || Some(&*name) == table.clock,
            None => keys == 1 && is_key(&column) && column.text("type") == "INTEGER",
        };
        let declared = table.and_then(|table| Declared::of(table, &name));
        if let Some(Declared { kind, .. }) = declared {
            column.0.push(("kind".to_owned(), name_of(kind).into()));
        }
        column.0.push(("isMade".to_owned(), is_made.into()));
        column
    });
    told.collect()
}

impl Declared {
    pub(crate) fn of(table: &TableSchema, name: &str) -> Option<Self> {
        let mut columns = table.columns.iter();
        let known = columns
            .find(|column| column.name == name)
            .map(|column| Self {
                kind: column.kind,
                is_nullable: column.is_nullable,
            });
        let deleted_at = (name == DELETED_AT).then_some(Self {
            kind: ColumnKind::DateTime,
            is_nullable: true,
        });
        known.or(deleted_at)
    }
}

fn is_key(column: &ShownRow) -> bool {
    column.get("pk").and_then(Json::as_i64) != Some(0)
}

fn name_of(kind: ColumnKind) -> &'static str {
    match kind {
        ColumnKind::Text => "text",
        ColumnKind::Integer => "integer",
        ColumnKind::Real => "real",
        ColumnKind::Boolean => "boolean",
        ColumnKind::DateTime => "date",
        ColumnKind::Blob => "blob",
    }
}
