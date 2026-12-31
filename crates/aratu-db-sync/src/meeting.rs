//! A row that the app changed meets the version of the server.

use aratu::Moment;
use aratu_db_core::{QueuedChange, delete_as_server};
use aratu_db_engine::{Error, Transaction, Value};

use crate::discarded::{self, Discarded};
use crate::merge::{Here, merge};
use crate::plan::TablePlan;
use crate::queue::{self, Entry};
use crate::rule::Side;
use crate::table::{Row, Writer};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Clock {
    pub(crate) now: Moment,
    pub(crate) millis_ahead: i64,
}

pub(crate) struct Meeting<'a> {
    pub(crate) table: &'a TablePlan,
    pub(crate) key: &'a Value,
    pub(crate) entry: &'a Entry,
    pub(crate) row: &'a Row,
    pub(crate) as_sent: Option<&'a [Value]>,
    pub(crate) clock: Clock,
}

impl Meeting<'_> {
    pub(crate) fn with_values(
        &self,
        tx: &mut Transaction<'_>,
        theirs: Vec<(usize, Value)>,
    ) -> Result<(), Error> {
        if self.row.deleted_at != Value::Null {
            return self.of_a_deleted_row(tx, theirs);
        }
        let rule = self.table.rule;
        let (here, there) = (rule.date_of(&self.row.values), rule.date_of_server(&theirs));
        let winner = rule.winner(here, there, self.clock.millis_ahead);
        let here = Here {
            values: &self.row.values,
            as_sent: self.as_sent,
            waiting_columns: &self.table.columns_of(self.entry.columns),
            clock_column: self.table.clock,
        };
        let merged = merge(&here, &theirs, winner);
        if merged.is_conflict {
            self.keep_the_loser(tx, winner, &self.with(&theirs))?;
        }
        let base = self.table.date_in(&theirs);
        write(tx, self.table, self.key, merged.of_server)?;
        if merged.is_waiting {
            queue::turn_into(tx, self.entry.position, QueuedChange::Update, base)
        } else {
            queue::remove(tx, self.entry.position)
        }
    }

    // The user deleted what somebody else changed.
    fn of_a_deleted_row(
        &self,
        tx: &mut Transaction<'_>,
        theirs: Vec<(usize, Value)>,
    ) -> Result<(), Error> {
        let there = self.table.rule.date_of_server(&theirs);
        match self.winner_of_a_deletion(there) {
            Side::App => {
                let base = self.table.date_in(&theirs);
                queue::turn_into(tx, self.entry.position, QueuedChange::Delete, base)
            }
            Side::Server => {
                self.keep_the_loser(tx, Side::Server, &self.with(&theirs))?;
                write(tx, self.table, self.key, theirs)?;
                queue::remove(tx, self.entry.position)
            }
        }
    }

    fn winner_of_a_deletion(&self, there: Option<i64>) -> Side {
        let here = crate::rule::millis(&self.row.deleted_at);
        self.table.rule.winner(here, there, self.clock.millis_ahead)
    }

    pub(crate) fn with_deletion(
        &self,
        tx: &mut Transaction<'_>,
        at: Option<Moment>,
    ) -> Result<(), Error> {
        if self.row.deleted_at != Value::Null {
            return queue::remove(tx, self.entry.position);
        }
        let rule = self.table.rule;
        let (here, there) = (rule.date_of(&self.row.values), at.map(Moment::unix_millis));
        match rule.winner(here, there, self.clock.millis_ahead) {
            Side::App => queue::turn_into(tx, self.entry.position, QueuedChange::Insert, None),
            Side::Server => {
                self.keep_the_loser(tx, Side::Server, &[])?;
                delete(tx, self.table, self.key, at.unwrap_or(self.clock.now))?;
                queue::remove(tx, self.entry.position)
            }
        }
    }

    fn with(&self, theirs: &[(usize, Value)]) -> Vec<Value> {
        let mut values = self.row.values.clone();
        for (column, value) in theirs {
            values[*column] = value.clone();
        }
        values
    }

    fn keep_the_loser(
        &self,
        tx: &mut Transaction<'_>,
        winner: Side,
        theirs: &[Value],
    ) -> Result<(), Error> {
        let mine = self.row.values.as_slice();
        let (lost, kept) = match winner {
            Side::Server => (mine, theirs),
            Side::App => (theirs, mine),
        };
        let discarded = Discarded {
            key: self.key,
            winner,
            lost,
            kept,
        };
        discarded::add(tx, self.table, &discarded, self.clock.now)
    }
}

pub(crate) fn write(
    tx: &mut Transaction<'_>,
    table: &TablePlan,
    key: &Value,
    values: Vec<(usize, Value)>,
) -> Result<(), Error> {
    if values.is_empty() {
        return Ok(());
    }
    let mut writer = Writer::default();
    writer.write(tx, table, key.clone(), values).map(drop)
}

pub(crate) fn delete(
    tx: &mut Transaction<'_>,
    table: &TablePlan,
    key: &Value,
    at: Moment,
) -> Result<bool, Error> {
    let changes = tx.execute(&delete_as_server(table.schema), (at, key.clone()))?;
    Ok(changes.rows > 0)
}
