//! Writes a page of rows that changed on the server.

use aratu::Moment;
use aratu_db_engine::{Error, Transaction, Value};

use crate::discarded;
use crate::meeting::{Clock, Meeting, delete};
use crate::plan::{Plan, TablePlan};
use crate::queue::{self, Entry};
use crate::row::{Fetched, Page, ServerRow, key_as_text};
use crate::rule::Rule;
use crate::setup::without_queueing;
use crate::state::{self, Kept};
use crate::table::{self, Writer};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Written {
    pub(crate) saved: usize,
    pub(crate) deleted: usize,
    pub(crate) unreadable: usize,
}

struct Inbox<'a> {
    table: &'a TablePlan,
    writer: Writer,
    has_changes: bool,
    has_unique_columns: bool,
    clock: Clock,
    written: Written,
}

pub(crate) fn write_page(
    tx: &mut Transaction<'_>,
    plan: &Plan,
    place: usize,
    page: Page,
    clock: Clock,
) -> Result<Written, Error> {
    let table = &plan.tables[place];
    let mut inbox = Inbox {
        table,
        writer: Writer::default(),
        has_changes: queue::has_any(tx, table.name())?,
        has_unique_columns: table.schema.indexes.iter().any(|index| index.is_unique),
        clock,
        written: Written::default(),
    };
    if !page.rows.is_empty() {
        without_queueing(tx, |tx| inbox.write(tx, page.rows))?;
    }
    if let Some(cursor) = page.cursor {
        state::keep(tx, &Kept::Cursor(table.name()), &cursor)?;
    }
    Ok(inbox.written)
}

impl Inbox<'_> {
    fn write(&mut self, tx: &mut Transaction<'_>, rows: Vec<Fetched>) -> Result<(), Error> {
        for row in rows {
            match row {
                Fetched::Saved(row) => self.save(tx, row)?,
                Fetched::Deleted { key, at } => self.delete(tx, &key, at)?,
                Fetched::Unreadable { row, reason } => self.keep_aside(tx, &row, &reason)?,
            }
        }
        Ok(())
    }

    fn save(&mut self, tx: &mut Transaction<'_>, row: ServerRow) -> Result<(), Error> {
        let entry = if self.has_changes {
            queue::of_row(tx, self.table.name(), &row.key)?
        } else {
            None
        };
        match entry {
            Some(entry) if entry.is_based_on(self.table.date_in(&row.values)) => Ok(()),
            Some(entry) => self.meet(tx, &entry, row),
            None => self.write_row(tx, row),
        }
    }

    fn meet(
        &mut self,
        tx: &mut Transaction<'_>,
        entry: &Entry,
        there: ServerRow,
    ) -> Result<(), Error> {
        let Some(row) = table::read(tx, self.table, &there.key)? else {
            if self.table.rule != Rule::ServerWins {
                return Ok(());
            }
            queue::remove(tx, entry.position)?;
            return self.write_row(tx, there);
        };
        self.written.saved += 1;
        let meeting = Meeting {
            table: self.table,
            key: &there.key,
            entry,
            row: &row,
            as_sent: None,
            clock: self.clock,
        };
        meeting.with_values(tx, there.values)
    }

    fn write_row(&mut self, tx: &mut Transaction<'_>, row: ServerRow) -> Result<(), Error> {
        let ServerRow { key, values } = row;
        let label = self.has_unique_columns.then(|| key_as_text(&key));
        match self.writer.write(tx, self.table, key, values) {
            Ok(is_written) => self.written.saved += usize::from(is_written),
            Err(Error::Constraint(reason)) => {
                self.keep_aside(tx, &label.unwrap_or_default(), &reason)?;
            }
            Err(error) => return Err(error),
        }
        Ok(())
    }

    fn delete(
        &mut self,
        tx: &mut Transaction<'_>,
        key: &Value,
        at: Option<Moment>,
    ) -> Result<(), Error> {
        let entry = if self.has_changes {
            queue::of_row(tx, self.table.name(), key)?
        } else {
            None
        };
        let Some(entry) = entry else {
            let is_deleted = delete(tx, self.table, key, at.unwrap_or(self.clock.now))?;
            self.written.deleted += usize::from(is_deleted);
            return Ok(());
        };
        let Some(row) = table::read(tx, self.table, key)? else {
            return queue::remove(tx, entry.position);
        };
        let meeting = Meeting {
            table: self.table,
            key,
            entry: &entry,
            row: &row,
            as_sent: None,
            clock: self.clock,
        };
        self.written.deleted += 1;
        meeting.with_deletion(tx, at)
    }

    fn keep_aside(
        &mut self,
        tx: &mut Transaction<'_>,
        row: &str,
        reason: &str,
    ) -> Result<(), Error> {
        self.written.unreadable += 1;
        let table = self.table.name();
        eprintln!("a row of the server does not fit into `{table}`: {reason}");
        discarded::add_unreadable(tx, self.table, row, reason, self.clock.now)
    }
}
