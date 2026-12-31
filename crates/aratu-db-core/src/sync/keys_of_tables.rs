//! The statements for a row that may have a key from before a server gave another one.

use std::sync::OnceLock;

use crate::schema::TableSchema;
use crate::sync::replaced::ReplacedKeys;

/// All tables of an app in which a key may be one that was replaced.
#[derive(Debug)]
pub struct KeysOfTables(Vec<KeysOfTable>);

/// Such a table, and its statements for a whole row.
#[derive(Debug)]
pub struct KeysOfTable {
    schema: &'static TableSchema,
    keys: ReplacedKeys,
    insert: OnceLock<String>,
    upsert: OnceLock<String>,
}

impl KeysOfTables {
    /// `replaced` are the tables whose rows get their keys from the server, each with its number.
    pub fn new(all: &[&'static TableSchema], replaced: &[(usize, &'static str)]) -> Self {
        let tables = all.iter().map(|schema| KeysOfTable {
            schema,
            keys: ReplacedKeys::of(schema, replaced),
            insert: OnceLock::new(),
            upsert: OnceLock::new(),
        });
        Self(tables.filter(|table| !table.keys.is_empty()).collect())
    }

    /// Returns what is known of a table, or `None` if its keys stay as they are.
    pub fn of(&self, table: &str) -> Option<&KeysOfTable> {
        self.0.iter().find(|known| known.schema.name == table)
    }
}

impl KeysOfTable {
    pub fn keys(&self) -> &ReplacedKeys {
        &self.keys
    }

    /// Returns this `INSERT` of a whole row with the keys that other rows have now.
    pub fn insert(&self, sql: &str) -> &str {
        let insert = || self.with_keys(sql, ReplacedKeys::push_new_value);
        self.insert.get_or_init(insert)
    }

    /// Returns this upsert of a whole row with the keys that it and other rows have now.
    pub fn upsert(&self, sql: &str) -> &str {
        let upsert = || self.with_keys(sql, ReplacedKeys::push_value);
        self.upsert.get_or_init(upsert)
    }

    fn with_keys(&self, sql: &str, push: fn(&ReplacedKeys, &mut String, &str)) -> String {
        let mut parts = sql.split('?');
        let mut written = parts.next().unwrap_or_default().to_owned();
        for (column, part) in self.schema.columns.iter().zip(parts) {
            push(&self.keys, &mut written, column.name);
            written.push_str(part);
        }
        written
    }
}
