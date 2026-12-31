//! What is sent next. A new row goes after the new rows that it refers to, as a server has to know their keys.

use aratu_db_core::QueuedChange;
use aratu_db_engine::{Error, Transaction, Value};

use crate::plan::Plan;
use crate::queue::{self, Entry, Turn};
use crate::row::{Change, Outgoing, key_as_text};
use crate::state::{self, Kept};
use crate::table::{self, Row};

#[derive(Debug)]
pub(crate) struct Next {
    pub(crate) outgoing: Outgoing,
    pub(crate) after: i64,
}

enum Parents {
    AreKnown,
    AreInACircle(Vec<usize>),
    AreSentBefore(Entry),
    CannotBeSent,
}

pub(crate) fn next(
    tx: &mut Transaction<'_>,
    plan: &Plan,
    turn: &Turn,
    mut after: i64,
    now: i64,
) -> Result<Option<Next>, Error> {
    while let Some(entry) = queue::next(tx, turn, after)? {
        match read_with_parents(tx, plan, turn, &entry, now)? {
            Some(outgoing) => {
                let is_done =
                    outgoing.position == entry.position && outgoing.held_back_columns.is_empty();
                after = entry.position - i64::from(!is_done);
                return Ok(Some(Next { outgoing, after }));
            }
            None => after = entry.position,
        }
    }
    Ok(None)
}

// Goes from a row to the one that it refers to, until there is one whose parents the server knows.
fn read_with_parents(
    tx: &mut Transaction<'_>,
    plan: &Plan,
    turn: &Turn,
    first: &Entry,
    now: i64,
) -> Result<Option<Outgoing>, Error> {
    let (mut entry, mut path) = (first.clone(), Vec::new());
    loop {
        let Some(place) = plan.position(&entry.table) else {
            return Ok(None);
        };
        let Some(row) = table::read(tx, &plan.tables[place], &entry.key)? else {
            return without_row(tx, place, &entry);
        };
        path.push(entry.position);
        match parents(tx, plan, turn, place, &entry, &row, &path)? {
            Parents::AreKnown => return outgoing(tx, place, &entry, row, now).map(Some),
            Parents::AreInACircle(columns) => {
                let mut row = row;
                for column in &columns {
                    row.values[*column] = Value::Null;
                }
                let outgoing = outgoing(tx, place, &entry, row, now)?;
                return Ok(Some(Outgoing {
                    held_back_columns: columns,
                    ..outgoing
                }));
            }
            Parents::AreSentBefore(parent) => entry = parent,
            Parents::CannotBeSent => return Ok(None),
        }
    }
}

// A row that was removed by hand. What the server never got needs no request.
fn without_row(
    tx: &mut Transaction<'_>,
    place: usize,
    entry: &Entry,
) -> Result<Option<Outgoing>, Error> {
    if entry.change() == QueuedChange::Delete {
        return Ok(Some(deletion(place, entry)));
    }
    queue::remove(tx, entry.position)?;
    Ok(None)
}

fn parents(
    tx: &mut Transaction<'_>,
    plan: &Plan,
    turn: &Turn,
    place: usize,
    entry: &Entry,
    row: &Row,
    path: &[i64],
) -> Result<Parents, Error> {
    if entry.change() == QueuedChange::Delete {
        return Ok(Parents::AreKnown);
    }
    let mut circle = Vec::new();
    for parent in plan.parents(place) {
        let (key, table) = (&row.values[parent.column], &plan.tables[parent.table]);
        let found = queue::of_row(tx, table.name(), key)?;
        let Some(unsent) = found.filter(|entry| entry.change() == QueuedChange::Insert) else {
            continue;
        };
        if path.contains(&unsent.position) {
            circle.push(parent.column);
        } else if queue::is_due(tx, turn, &unsent)? {
            return Ok(Parents::AreSentBefore(unsent));
        } else {
            return Ok(Parents::CannotBeSent);
        }
    }
    let columns = plan.tables[place].schema.columns;
    if circle.is_empty() {
        Ok(Parents::AreKnown)
    } else if circle.iter().all(|column| columns[*column].is_nullable) {
        Ok(Parents::AreInACircle(circle))
    } else {
        Ok(Parents::CannotBeSent)
    }
}

fn outgoing(
    tx: &mut Transaction<'_>,
    table: usize,
    entry: &Entry,
    row: Row,
    now: i64,
) -> Result<Outgoing, Error> {
    let change = match entry.change() {
        QueuedChange::Insert => Change::Insert,
        QueuedChange::Update => Change::Update,
        QueuedChange::Delete | QueuedChange::Absent => return Ok(deletion(table, entry)),
    };
    let mut id = String::new();
    if change == Change::Insert {
        queue::note_sent(tx, entry, now)?;
        let phone = state::read(tx, &Kept::Phone)?.unwrap_or_default();
        let (table, key) = (&entry.table, key_as_text(&entry.key));
        id = format!("{phone}-{table}-{key}-{}", entry.sent_at.unwrap_or(now));
    }
    Ok(Outgoing {
        change,
        values: row.values,
        id,
        first_version: entry.sent.unwrap_or(entry.version),
        was_sent: entry.sent.is_some(),
        ..deletion(table, entry)
    })
}

fn deletion(table: usize, entry: &Entry) -> Outgoing {
    Outgoing {
        change: Change::Delete,
        key: entry.key.clone(),
        values: Vec::new(),
        id: String::new(),
        table,
        position: entry.position,
        version: entry.version,
        first_version: entry.version,
        columns: entry.columns,
        was_sent: false,
        held_back_columns: Vec::new(),
    }
}
