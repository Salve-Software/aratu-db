//! Prepares a file for the sync, each time that it opens.

use aratu_db_core::{
    CREATE_QUEUE, CREATE_REPLACED, CREATE_WRITER, QUEUE, REPLACED, SET_WRITER, create_triggers,
    has_row, queue_all_rows,
};
use aratu_db_engine::{Error, Transaction, Value};

use crate::discarded::{CREATE_DISCARDED, DISCARDED};
use crate::plan::Plan;
use crate::state::{self, Kept};

/// Runs before the transaction that prepares a file. SQLite copies pages for each write with a trigger, and into memory that
/// is three times as fast.
pub const BEFORE: &str = "PRAGMA temp_store = MEMORY";

const HAS_TRIGGERS: &str =
    "SELECT count(*) FROM sqlite_temp_master WHERE name = '_aratu_db_writer'";

// The bits of an entry are those of the columns that a table had, so they mean nothing after a migration.
pub(crate) fn prepare(
    tx: &mut Transaction<'_>,
    plan: &Plan,
    phone: &str,
    has_migrated: bool,
) -> Result<(), Error> {
    if tx.query::<i64>(HAS_TRIGGERS, ())? != [0] {
        return Ok(());
    }
    tx.execute(CREATE_QUEUE, ())?;
    tx.execute(CREATE_DISCARDED, ())?;
    tx.execute(CREATE_WRITER, ())?;
    prepare_replaced(tx, plan)?;
    if has_migrated {
        tx.execute(&format!("UPDATE {QUEUE} SET columns = -1"), ())?;
    }
    state::keep_first(tx, &Kept::Phone, phone)?;
    let known = state::tables_that_began(tx)?;
    for table in &plan.tables {
        let triggers = create_triggers(table.schema, &table.column_names(), table.schema.clock);
        tx.before_first_write(table.name(), triggers);
        if known.iter().any(|known| known == table.name()) {
            continue;
        }
        state::keep(tx, &Kept::HasBegun(table.name()), "yes")?;
        if table.sends_existing {
            tx.execute(&queue_all_rows(table.schema), ())?;
        }
    }
    Ok(())
}

fn prepare_replaced(tx: &mut Transaction<'_>, plan: &Plan) -> Result<(), Error> {
    tx.execute(CREATE_REPLACED, ())?;
    let tables = plan.tables.iter();
    tx.follow_replaced(tables.map(|table| has_row(table.schema)).collect());
    let sql = format!("SELECT table_name, old_key, new_key FROM {REPLACED} ORDER BY id");
    for (table, old, new) in tx.query::<(String, Value, Value)>(&sql, ())? {
        if let Some(place) = plan.position(&table) {
            tx.replace(place, old, new);
        }
    }
    let sql = format!("DELETE FROM {REPLACED} WHERE id <= (SELECT max(id) - 1000 FROM {REPLACED})");
    tx.execute(&sql, ()).map(drop)
}

pub(crate) fn reset(tx: &mut Transaction<'_>, plan: &Plan) -> Result<(), Error> {
    tx.forget_replaced();
    without_queueing(tx, |tx| {
        for name in plan
            .names_of_all
            .iter()
            .chain(&[QUEUE, DISCARDED, REPLACED])
        {
            tx.execute(&format!("DELETE FROM \"{name}\""), ())?;
        }
        let mut tables = plan.tables.iter();
        tables.try_for_each(|table| state::forget(tx, &Kept::Cursor(table.name())))
    })
}

pub(crate) fn without_queueing<R>(
    tx: &mut Transaction<'_>,
    run: impl FnOnce(&mut Transaction<'_>) -> Result<R, Error>,
) -> Result<R, Error> {
    tx.without_preparation(|tx| {
        tx.execute(SET_WRITER, (0,))?;
        let result = run(tx)?;
        tx.execute(SET_WRITER, (1,))?;
        Ok(result)
    })
}
