//! The keys that a server has replaced. A screen that is open has the old one, and has to find its row all the same.

use std::sync::Arc;

use crate::quote::quoted;
use crate::schema::TableSchema;

/// The table with the keys that rows had before a server gave them others. It is read as a file opens, and has the last 1,000.
pub const REPLACED: &str = "_aratu_db_replaced";

pub const CREATE_REPLACED: &str = "CREATE TABLE IF NOT EXISTS _aratu_db_replaced (\
    id INTEGER PRIMARY KEY, table_name TEXT NOT NULL, old_key NOT NULL, new_key NOT NULL)";

#[derive(Debug, PartialEq, Eq)]
struct KeyColumn {
    name: &'static str,
    is_own: bool,
    value: String,
    values_of_list: String,
}

/// The columns of a table with keys that a server may replace. The engine knows them by the number of their table, and binds the key
/// that a row has now to a parameter `?@2`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReplacedKeys(Option<Arc<Vec<KeyColumn>>>);

impl ReplacedKeys {
    pub(crate) fn of(table: &TableSchema, replaced: &[(usize, &'static str)]) -> Self {
        let own = [(table.primary_key, table.name)];
        let relations = table.relations.iter();
        let relations = relations.map(|relation| (relation.column, relation.parent));
        let columns = own.into_iter().chain(relations).filter_map(|(name, of)| {
            let (number, _) = replaced.iter().find(|(_, table)| *table == of)?;
            Some(KeyColumn {
                name,
                is_own: name == table.primary_key,
                value: format!("?@{number}"),
                values_of_list: format!("(SELECT value FROM json_each(?@{number}[]))"),
            })
        });
        let columns: Vec<_> = columns.collect();
        Self((!columns.is_empty()).then(|| Arc::new(columns)))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    fn column(&self, name: &str) -> Option<&KeyColumn> {
        self.0.as_ref()?.iter().find(|column| column.name == name)
    }

    pub(crate) fn push_value(&self, sql: &mut String, column: &str) {
        push(sql, self.column(column));
    }

    // The key that a row is given is a new one, even if another row had it before.
    pub(crate) fn push_new_value(&self, sql: &mut String, column: &str) {
        push(sql, self.column(column).filter(|key| !key.is_own));
    }

    pub(crate) fn push_values_of_list(&self, sql: &mut String, column: &str) {
        let key = self.column(column);
        sql.push_str(key.map_or("(SELECT value FROM json_each(?))", |key| {
            &key.values_of_list
        }));
    }
}

fn push(sql: &mut String, key: Option<&KeyColumn>) {
    match key {
        Some(key) => sql.push_str(&key.value),
        None => sql.push('?'),
    }
}

/// Returns the query that finds whether a row has the key ?1, also a deleted one. That key is its own, whoever had it before.
pub fn has_row(table: &TableSchema) -> String {
    let (name, key) = (quoted(table.name), quoted(table.primary_key));
    format!("SELECT 1 FROM {name} WHERE {key} = ?1")
}
