//! What the Studio asks for, and the answers.

use aratu::Moment;
use aratu_db_core::{ColumnKind, TableSchema, new_number_key, new_text_key};
use aratu_db_engine::{Error, Transaction, Value};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json, json};

use crate::shown::ShownRow;
use crate::typed::{as_it_is, value_for};

const ROWS_OF_A_PAGE: i64 = 200;
const MOST_ROWS: usize = 1_000;
const TABLES: &str = "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' \
    ORDER BY name";
const SYNCS: &str =
    "SELECT EXISTS (SELECT 1 FROM sqlite_temp_master WHERE name = '_aratu_db_writer')";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Command {
    pub(crate) id: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    table: String,
    #[serde(default)]
    sql: String,
    #[serde(default)]
    params: Vec<Json>,
    #[serde(default)]
    values: Map<String, Json>,
    #[serde(default)]
    primary_key: String,
    #[serde(default)]
    primary_key_value: Json,
    limit: Option<i64>,
    offset: Option<i64>,
}

#[derive(Serialize)]
struct Answer<'a, T> {
    id: &'a str,
    ok: bool,
    result: T,
}

pub(crate) fn failure(id: &str, error: &Error) -> String {
    json!({ "id": id, "ok": false, "error": error.to_string() }).to_string()
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

fn refusal(message: impl Into<String>) -> Error {
    Error::Cancelled(message.into())
}

impl Command {
    pub(crate) fn read(text: &str) -> Option<Self> {
        serde_json::from_str(text).ok()
    }

    pub(crate) fn run(
        self,
        tx: &mut Transaction<'_>,
        tables: &[&'static TableSchema],
        random: [u64; 2],
    ) -> Result<String, Error> {
        let known = tables.iter().find(|table| table.name == self.table);
        let known = known.copied();
        match self.kind.as_str() {
            "listTables" => self.rows(tx, TABLES, Vec::new()),
            "tableInfo" => {
                let sql = format!("PRAGMA table_info({})", quoted(&self.table));
                self.rows(tx, &sql, Vec::new())
            }
            "queryRows" => {
                let sql = format!("SELECT * FROM {} LIMIT ?1 OFFSET ?2", quoted(&self.table));
                let limit = self.limit.unwrap_or(ROWS_OF_A_PAGE);
                let page = vec![limit.into(), self.offset.unwrap_or_default().into()];
                self.rows(tx, &sql, page)
            }
            "insertRow" => self.insert(tx, known, random),
            "updateRow" => self.update(tx, known),
            "deleteRow" => {
                let (table, key) = (quoted(&self.table), quoted(&self.primary_key));
                let key_value = as_it_is(self.primary_key_value.clone());
                let sql = format!("DELETE FROM {table} WHERE {key} = ?1");
                tx.execute(&sql, [key_value])?;
                self.done("deleted")
            }
            "truncateTable" => {
                tx.execute(&format!("DELETE FROM {}", quoted(&self.table)), ())?;
                self.done("truncated")
            }
            "dropTable" if self.table.starts_with('_') => Err(refusal(
                "Studio: internal tables can only be truncated, not dropped",
            )),
            "dropTable" => {
                tx.execute(&format!("DROP TABLE {}", quoted(&self.table)), ())?;
                self.done("dropped")
            }
            "execute" => {
                let params = self.params.iter().cloned().map(as_it_is).collect();
                self.rows(tx, &self.sql, params)
            }
            kind => Err(refusal(format!("Studio: unknown command type \"{kind}\""))),
        }
    }

    fn answer(&self, result: impl Serialize) -> Result<String, Error> {
        let answer = Answer {
            id: &self.id,
            ok: true,
            result,
        };
        serde_json::to_string(&answer).map_err(|error| refusal(error.to_string()))
    }

    fn done(&self, what: &str) -> Result<String, Error> {
        self.answer(json!({ what: true }))
    }

    fn rows(
        &self,
        tx: &mut Transaction<'_>,
        sql: &str,
        params: Vec<Value>,
    ) -> Result<String, Error> {
        let mut rows = tx.query_some::<ShownRow>(sql, params, MOST_ROWS + 1)?;
        if rows.len() > MOST_ROWS {
            let told = format!("only the first {MOST_ROWS} rows are shown");
            rows[MOST_ROWS] = ShownRow(vec![("…".to_owned(), told.into())]);
        }
        self.answer(rows)
    }

    // The page has no field for the key, and a new row should have the date of a new row.
    fn insert(
        &self,
        tx: &mut Transaction<'_>,
        table: Option<&TableSchema>,
        random: [u64; 2],
    ) -> Result<String, Error> {
        let mut row = self.typed_values(table)?;
        let mut add = |name: &str, value: Value| {
            if !self.values.contains_key(name) {
                row.push((name.to_owned(), value));
            }
        };
        if let Some(table) = table {
            if let Some(key) = new_key(tx, table, random)? {
                add(table.primary_key, key);
            }
            if let Some((clock, now)) = clock_of(table) {
                add(clock, now);
            }
        }
        let (names, values): (Vec<_>, Vec<_>) = row.into_iter().unzip();
        let names: Vec<_> = names.iter().map(|name| quoted(name)).collect();
        let places = vec!["?"; names.len()].join(", ");
        let (table, names) = (quoted(&self.table), names.join(", "));
        let sql = if names.is_empty() {
            format!("INSERT INTO {table} DEFAULT VALUES")
        } else {
            format!("INSERT INTO {table} ({names}) VALUES ({places})")
        };
        tx.execute(&sql, values)?;
        self.done("inserted")
    }

    fn update(
        &self,
        tx: &mut Transaction<'_>,
        table: Option<&TableSchema>,
    ) -> Result<String, Error> {
        let mut changes = self.typed_values(table)?;
        let clock = table.and_then(clock_of);
        let clock = clock.filter(|(name, _)| !self.values.contains_key(*name));
        changes.extend(clock.map(|(name, now)| (name.to_owned(), now)));
        let (names, mut values): (Vec<_>, Vec<_>) = changes.into_iter().unzip();
        let changes: Vec<_> = names
            .iter()
            .map(|name| format!("{} = ?", quoted(name)))
            .collect();
        let sql = format!(
            "UPDATE {} SET {} WHERE {} = ?",
            quoted(&self.table),
            changes.join(", "),
            quoted(&self.primary_key)
        );
        values.push(as_it_is(self.primary_key_value.clone()));
        if tx.execute(&sql, values)?.rows == 0 {
            return Err(refusal("Studio: the row is not there any more"));
        }
        self.done("updated")
    }

    fn typed_values(&self, table: Option<&TableSchema>) -> Result<Vec<(String, Value)>, Error> {
        let values = self.values.iter();
        let typed = values.map(|(name, typed)| {
            let value = value_for(table, name, typed.clone())?;
            Ok((name.clone(), value))
        });
        typed.collect()
    }
}

fn kind_of(table: &TableSchema, column: &str) -> Option<ColumnKind> {
    let mut columns = table.columns.iter();
    let column = columns.find(|known| known.name == column);
    column.map(|column| column.kind)
}

// SQLite gives a number itself. In a table that syncs that could be one that the server gives to another row.
fn new_key(
    tx: &mut Transaction<'_>,
    table: &TableSchema,
    random: [u64; 2],
) -> Result<Option<Value>, Error> {
    Ok(match kind_of(table, table.primary_key) {
        Some(ColumnKind::Text) => Some(new_text_key(Moment::now().unix_millis(), random).into()),
        _ if tx.query::<bool>(SYNCS, ())? == [true] => Some(new_number_key(random).into()),
        _ => None,
    })
}

fn clock_of(table: &TableSchema) -> Option<(&'static str, Value)> {
    let (clock, now) = (table.clock?, Moment::now());
    let is_number = kind_of(table, clock) == Some(ColumnKind::Integer);
    let now = if is_number {
        now.unix_millis().into()
    } else {
        now.into()
    };
    Some((clock, now))
}
