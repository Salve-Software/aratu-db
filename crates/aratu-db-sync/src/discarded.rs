//! What a rule discarded, so that an app can show it or bring it back.

use aratu::Moment;
use aratu_db_core::{ColumnKind, TableSchema};
use aratu_db_engine::{Error, Transaction, Value};
use serde_json::{Map, Value as Json};

use crate::plan::TablePlan;
use crate::rule::Side;

/// The table with the rows that lost. Its last 1,000 are kept.
pub const DISCARDED: &str = "_aratu_db_discarded";

pub(crate) const CREATE_DISCARDED: &str = "CREATE TABLE IF NOT EXISTS _aratu_db_discarded (\
    id INTEGER PRIMARY KEY, table_name TEXT NOT NULL, row_key, winner TEXT NOT NULL, lost TEXT NOT NULL, \
    kept TEXT, reason TEXT, discarded_at TEXT NOT NULL)";

const ADD: &str = "INSERT INTO _aratu_db_discarded (table_name, row_key, winner, lost, kept, reason, discarded_at) \
    SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7 WHERE NOT EXISTS (SELECT 1 FROM _aratu_db_discarded \
    WHERE table_name = ?1 AND row_key IS ?2 AND lost = ?4 AND kept IS ?5)";
const FORGET_OLD: &str = "DELETE FROM _aratu_db_discarded WHERE id <= ?1 - 1000";

pub(crate) struct Discarded<'a> {
    pub(crate) key: &'a Value,
    pub(crate) winner: Side,
    pub(crate) lost: &'a [Value],
    pub(crate) kept: &'a [Value],
}

pub(crate) fn add(
    tx: &mut Transaction<'_>,
    table: &TablePlan,
    discarded: &Discarded<'_>,
    now: Moment,
) -> Result<(), Error> {
    let lost = as_json(table.schema, discarded.lost);
    let kept = (!discarded.kept.is_empty()).then(|| as_json(table.schema, discarded.kept));
    let (key, winner) = (discarded.key.clone(), discarded.winner.name());
    let row = (table.name(), key, winner, lost, kept, None::<String>, now);
    let added = tx.execute(ADD, row)?;
    tx.execute(FORGET_OLD, (added.last_inserted_id,)).map(drop)
}

pub(crate) fn add_unreadable(
    tx: &mut Transaction<'_>,
    table: &TablePlan,
    row: &str,
    reason: &str,
    now: Moment,
) -> Result<(), Error> {
    let nothing = None::<String>;
    let app = Side::App.name();
    let row = (table.name(), Value::Null, app, row, nothing, reason, now);
    let added = tx.execute(ADD, row)?;
    tx.execute(FORGET_OLD, (added.last_inserted_id,)).map(drop)
}

/// Writes a row as the JSON that its struct is read from.
pub fn as_json(schema: &TableSchema, values: &[Value]) -> String {
    let columns = schema.columns.iter().zip(values);
    let fields = columns.map(|(column, value)| {
        let value = match value {
            Value::Null => Json::Null,
            Value::Integer(number) if column.kind == ColumnKind::Boolean => (*number != 0).into(),
            Value::Integer(number) => (*number).into(),
            Value::Real(number) => (*number).into(),
            Value::Text(text) => text.as_str().into(),
            Value::Blob(bytes) => bytes.as_slice().into(),
        };
        (column.name.to_owned(), value)
    });
    Json::Object(fields.collect::<Map<_, _>>()).to_string()
}
