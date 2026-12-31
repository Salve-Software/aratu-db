//! The entries of the queue: those that are next, and what happens to them once the server answered.

use aratu_db_core::{ALL_COLUMNS, QueuedChange};
use aratu_db_engine::{Error, Transaction, Value};
use serde::Deserialize;

const COLUMNS: &str =
    "position, table_name, row_key, change, columns, version, sent, sent_at, attempts, base";
// 1, 4, 16 minutes and so on, and a day at most.
const GOES_LAST: &str = "(tried_at IS NULL AND attempts > 2)";
const DUE_AT: &str = "tried_at + min(60000 << (2 * min(attempts, 8) - 2), 86400000)";

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub(crate) struct Entry {
    pub(crate) position: i64,
    pub(crate) table: String,
    pub(crate) key: Value,
    change: String,
    pub(crate) columns: i64,
    pub(crate) version: i64,
    pub(crate) sent: Option<i64>,
    pub(crate) sent_at: Option<i64>,
    pub(crate) attempts: i64,
    base: Value,
}

impl Entry {
    // A session fetches again what it has just sent, or what the server has not changed since.
    pub(crate) fn is_based_on(&self, date: Option<&Value>) -> bool {
        self.base != Value::Null && date == Some(&self.base)
    }

    pub(crate) fn change(&self) -> QueuedChange {
        QueuedChange::from_name(&self.change).unwrap_or(QueuedChange::Absent)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Turn {
    pub(crate) names_in_sql: String,
    pub(crate) began: i64,
    pub(crate) is_by_hand: bool,
    pub(crate) is_last_round: bool,
}

impl Turn {
    fn is_due(&self) -> String {
        let due_at = if self.is_by_hand {
            "tried_at + 1"
        } else {
            DUE_AT
        };
        let is_last = if self.is_last_round { "" } else { "NOT " };
        format!("(tried_at IS NULL OR {due_at} <= ?2) AND {is_last}{GOES_LAST}")
    }
}

fn first(entries: Vec<Entry>) -> Option<Entry> {
    entries.into_iter().next()
}

pub(crate) fn next(
    tx: &mut Transaction<'_>,
    turn: &Turn,
    after: i64,
) -> Result<Option<Entry>, Error> {
    let sql = format!(
        "SELECT {COLUMNS} FROM _aratu_db_queue WHERE position > ?1 AND change <> 'absent' AND {} \
         AND table_name IN ({}) ORDER BY position LIMIT 1",
        turn.is_due(),
        turn.names_in_sql
    );
    tx.query_in_order(&sql, (after, turn.began)).map(first)
}

pub(crate) fn of_row(
    tx: &mut Transaction<'_>,
    table: &str,
    key: &Value,
) -> Result<Option<Entry>, Error> {
    let sql = format!(
        "SELECT {COLUMNS} FROM _aratu_db_queue WHERE table_name = ?1 AND row_key = ?2 AND change <> 'absent'"
    );
    tx.query_in_order(&sql, (table, key.clone())).map(first)
}

pub(crate) fn at(tx: &mut Transaction<'_>, position: i64) -> Result<Option<Entry>, Error> {
    let sql = format!("SELECT {COLUMNS} FROM _aratu_db_queue WHERE position = ?1");
    tx.query_in_order(&sql, (position,)).map(first)
}

pub(crate) fn has_any(tx: &mut Transaction<'_>, table: &str) -> Result<bool, Error> {
    let sql = "SELECT EXISTS (SELECT 1 FROM _aratu_db_queue WHERE table_name = ?1)";
    Ok(tx.query::<bool>(sql, (table,))? == [true])
}

pub(crate) fn is_due(tx: &mut Transaction<'_>, turn: &Turn, entry: &Entry) -> Result<bool, Error> {
    let sql = format!(
        "SELECT EXISTS (SELECT 1 FROM _aratu_db_queue WHERE position = ?1 AND {})",
        turn.is_due()
    );
    Ok(tx.query::<bool>(&sql, (entry.position, turn.began))? == [true])
}

pub(crate) fn note_sent(tx: &mut Transaction<'_>, entry: &Entry, now: i64) -> Result<(), Error> {
    let sql = "UPDATE _aratu_db_queue SET sent = version, sent_at = ?2 WHERE position = ?1 AND sent IS NULL";
    tx.execute(sql, (entry.position, now)).map(drop)
}

pub(crate) fn remove(tx: &mut Transaction<'_>, position: i64) -> Result<(), Error> {
    let sql = "DELETE FROM _aratu_db_queue WHERE position = ?1";
    tx.execute(sql, (position,)).map(drop)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub(crate) struct Rest {
    pub(crate) untried: i64,
    pub(crate) versions_of_untried: i64,
    pub(crate) next_try_at: Option<i64>,
}

pub(crate) fn rest(tx: &mut Transaction<'_>) -> Result<Rest, Error> {
    let sql = format!(
        "SELECT count(*) FILTER (WHERE tried_at IS NULL), ifnull(sum(version) FILTER (WHERE tried_at IS NULL), 0), \
         min({DUE_AT}) FROM _aratu_db_queue WHERE change <> 'absent'"
    );
    let rest = tx.query_in_order::<Rest>(&sql, ())?;
    Ok(rest.first().copied().unwrap_or_default())
}

pub(crate) fn forget_refusals(tx: &mut Transaction<'_>) -> Result<(), Error> {
    let sql = "UPDATE _aratu_db_queue SET attempts = 0, tried_at = NULL WHERE tried_at IS NOT NULL";
    tx.execute(sql, ()).map(drop)
}

pub(crate) fn remove_absent(tx: &mut Transaction<'_>) -> Result<(), Error> {
    let sql = "DELETE FROM _aratu_db_queue WHERE change = 'absent'";
    tx.execute(sql, ()).map(drop)
}

pub(crate) fn turn_into(
    tx: &mut Transaction<'_>,
    position: i64,
    change: QueuedChange,
    base: Option<&Value>,
) -> Result<(), Error> {
    let columns = match change {
        QueuedChange::Insert => ALL_COLUMNS,
        QueuedChange::Update | QueuedChange::Delete | QueuedChange::Absent => 0,
    };
    let sql = "UPDATE _aratu_db_queue SET change = ?2, columns = columns | ?3, sent = NULL, sent_at = NULL, \
        error = NULL, attempts = 0, tried_at = NULL, base = ?4 WHERE position = ?1";
    let base = base.cloned().unwrap_or_default();
    tx.execute(sql, (position, change.name(), columns, base))
        .map(drop)
}

pub(crate) fn keep_only_columns(
    tx: &mut Transaction<'_>,
    position: i64,
    bits: i64,
) -> Result<(), Error> {
    turn_into(tx, position, QueuedChange::Update, None)?;
    let sql = "UPDATE _aratu_db_queue SET columns = ?2 WHERE position = ?1";
    tx.execute(sql, (position, bits)).map(drop)
}

pub(crate) fn note_problem(
    tx: &mut Transaction<'_>,
    position: i64,
    reason: &str,
) -> Result<(), Error> {
    let sql = "UPDATE _aratu_db_queue SET error = iif(attempts > 1, ?2, NULL), attempts = attempts + 1 WHERE position = ?1";
    tx.execute(sql, (position, reason)).map(drop)
}

pub(crate) fn refuse(
    tx: &mut Transaction<'_>,
    position: i64,
    reason: &str,
    now: i64,
) -> Result<(), Error> {
    let sql = "UPDATE _aratu_db_queue SET error = ?2, attempts = attempts + 1, tried_at = ?3, sent = NULL, \
        sent_at = NULL WHERE position = ?1";
    tx.execute(sql, (position, reason, now)).map(drop)
}
