//! What a server says to a change that it got.

use aratu_db_core::QueuedChange;
use aratu_db_engine::{Error, Transaction, Value};

use crate::meeting::{Clock, Meeting, write};
use crate::plan::{Plan, TablePlan};
use crate::queue::{self, Entry};
use crate::row::{Change, Outgoing, ServerRow};
use crate::rule::Rule;
use crate::setup::without_queueing;
use crate::table;

pub(crate) fn accept(
    tx: &mut Transaction<'_>,
    plan: &Plan,
    sent: &Outgoing,
    answer: Option<ServerRow>,
    clock: Clock,
) -> Result<(), Error> {
    let answer = answer.unwrap_or_else(|| ServerRow {
        key: sent.key.clone(),
        values: Vec::new(),
    });
    without_queueing(tx, |tx| match sent.change {
        Change::Delete => accept_deletion(tx, plan, sent),
        Change::Insert | Change::Update => accept_row(tx, plan, sent, answer, clock),
    })
}

pub(crate) fn is_gone(
    tx: &mut Transaction<'_>,
    plan: &Plan,
    sent: &Outgoing,
    reason: &str,
    clock: Clock,
) -> Result<(), Error> {
    let table = &plan.tables[sent.table];
    let Some(entry) = entry_of(tx, plan, sent, &sent.key)? else {
        return Ok(());
    };
    let Some(row) = table::read(tx, table, &sent.key)? else {
        return queue::remove(tx, entry.position);
    };
    let has_dates = matches!(table.rule, Rule::LastWriteWins(_));
    if has_dates && entry.attempts == 0 {
        return queue::refuse(tx, entry.position, reason, clock.now.unix_millis());
    }
    let meeting = Meeting {
        table,
        key: &sent.key,
        entry: &entry,
        row: &row,
        as_sent: None,
        clock,
    };
    without_queueing(tx, |tx| meeting.with_deletion(tx, None))
}

fn accept_deletion(tx: &mut Transaction<'_>, plan: &Plan, sent: &Outgoing) -> Result<(), Error> {
    match entry_of(tx, plan, sent, &sent.key)? {
        Some(entry) if entry.version != sent.version => {
            queue::turn_into(tx, entry.position, QueuedChange::Insert, None)
        }
        Some(entry) => queue::remove(tx, entry.position),
        None => Ok(()),
    }
}

fn accept_row(
    tx: &mut Transaction<'_>,
    plan: &Plan,
    sent: &Outgoing,
    answer: ServerRow,
    clock: Clock,
) -> Result<(), Error> {
    let ServerRow { key, values } = answer;
    if key != sent.key {
        give_key(tx, plan, sent, &key)?;
    }
    let Some(entry) = entry_of(tx, plan, sent, &key)? else {
        return Ok(());
    };
    let table = &plan.tables[sent.table];
    let Some(row) = table::read(tx, table, &key)? else {
        return queue::turn_into(tx, entry.position, QueuedChange::Delete, None);
    };
    let has_first_version = sent.first_version == sent.version;
    if entry.version == sent.version && has_first_version {
        settle_entry(tx, table, &entry, &sent.held_back_columns)?;
        let is_known = |column: &usize| !sent.held_back_columns.contains(column);
        let values = values.into_iter().filter(|(column, _)| is_known(column));
        return write(tx, table, &key, values.collect());
    }
    let base = table.date_in(&values);
    if row.deleted_at != Value::Null {
        return queue::turn_into(tx, entry.position, QueuedChange::Delete, base);
    }
    if !has_first_version {
        return queue::turn_into(tx, entry.position, QueuedChange::Update, base);
    }
    let meeting = Meeting {
        table,
        key: &key,
        entry: &entry,
        row: &row,
        as_sent: Some(&sent.values),
        clock,
    };
    meeting.with_values(tx, values)
}

fn settle_entry(
    tx: &mut Transaction<'_>,
    table: &TablePlan,
    entry: &Entry,
    held_back_columns: &[usize],
) -> Result<(), Error> {
    if held_back_columns.is_empty() {
        queue::remove(tx, entry.position)
    } else {
        queue::keep_only_columns(tx, entry.position, table.bits_of(held_back_columns))
    }
}

fn give_key(
    tx: &mut Transaction<'_>,
    plan: &Plan,
    sent: &Outgoing,
    key: &Value,
) -> Result<(), Error> {
    for sql in plan.replace_key(sent.table) {
        tx.execute(sql, (key.clone(), sent.key.clone()))?;
    }
    tx.replace(sent.table, sent.key.clone(), key.clone());
    for (sql, columns) in plan.queue_children(sent.table) {
        tx.execute(sql, (key.clone(), *columns))?;
    }
    Ok(())
}

// Another entry may have the position by now, as after a `reset`.
fn entry_of(
    tx: &mut Transaction<'_>,
    plan: &Plan,
    sent: &Outgoing,
    key: &Value,
) -> Result<Option<Entry>, Error> {
    let entry = queue::at(tx, sent.position)?;
    let name = plan.tables[sent.table].name();
    Ok(entry.filter(|entry| entry.table == name && entry.key == *key))
}
