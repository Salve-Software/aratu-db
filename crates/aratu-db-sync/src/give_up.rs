//! Takes back a change that the server does not have yet.

use aratu::Moment;
use aratu_db_core::{QueuedChange, delete_row};
use aratu_db_engine::{Error, Transaction, Value};

use crate::SyncError;
use crate::engine::Engine;
use crate::meeting::{delete, write};
use crate::plan::TablePlan;
use crate::queue::{self, Entry};
use crate::remote::Current;
use crate::setup::without_queueing;
use crate::state::{self, Kept};

pub(crate) async fn give_up(engine: &Engine, place: usize, key: Value) -> Result<(), SyncError> {
    let name = engine.plan.tables[place].name();
    let entry = engine.database.transaction(move |tx| {
        let current = tx.current(place, key)?;
        queue::of_row(tx, name, &current)
    });
    let Some(entry) = entry.await? else {
        return Ok(());
    };
    let current = if entry.change() == QueuedChange::Insert {
        Current::Gone
    } else {
        let key = entry.key.clone();
        engine.source(place).current(&engine.client, key).await?
    };
    let is_unknown = current == Current::Unknown;
    let (plan, now) = (engine.plan.clone(), Moment::now());
    let taken = engine.database.transaction(move |tx| {
        without_queueing(tx, |tx| take(tx, &plan.tables[place], &entry, current, now))
    });
    taken.await?;
    if is_unknown {
        let fetched = engine.ask(engine.order_for_all(true)).await;
        return fetched.unwrap_or(Err(Error::Closed.into())).map(drop);
    }
    Ok(())
}

// Without a request for a single row the whole table is fetched again.
fn take(
    tx: &mut Transaction<'_>,
    table: &TablePlan,
    entry: &Entry,
    current: Current,
    now: Moment,
) -> Result<(), Error> {
    queue::remove(tx, entry.position)?;
    match current {
        Current::Row(row) => write(tx, table, &row.key, row.values),
        Current::Gone if entry.change() == QueuedChange::Insert => tx
            .execute(&delete_row(table.schema), (entry.key.clone(),))
            .map(drop),
        Current::Gone => delete(tx, table, &entry.key, now).map(drop),
        Current::Unknown => state::forget(tx, &Kept::Cursor(table.name())),
    }
}
