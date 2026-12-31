//! A table with its rule for conflicts, and with what of it syncs.

use std::fmt;
use std::marker::PhantomData;

use aratu::Moment;
use aratu_db_sync::{Remote, Rule, SyncedTable, TablePlan};

use crate::{Clock, Column, Table};

const PAGE: u32 = 100;

#[derive(Clone, Debug)]
pub(crate) struct Settings {
    pub(crate) page: u32,
    pub(crate) only_here: Vec<&'static str>,
    pub(crate) sends_existing: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            page: PAGE,
            only_here: Vec::new(),
            sends_existing: true,
        }
    }
}

/// A table that syncs.
#[must_use = "it syncs once it is given to `Server::table`"]
pub struct Synced<T> {
    remote: Box<dyn Remote>,
    rule: Rule,
    settings: Settings,
    table: PhantomData<fn() -> T>,
}

impl<T> fmt::Debug for Synced<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut debug = f.debug_struct("Synced");
        debug.field("rule", &self.rule);
        debug.field("settings", &self.settings);
        debug.finish_non_exhaustive()
    }
}

impl<T: Table> Synced<T> {
    pub(crate) fn new(remote: Box<dyn Remote>, rule: Rule, settings: Settings) -> Self {
        Self {
            remote,
            rule,
            settings,
            table: PhantomData,
        }
    }

    /// Fetches this many rows at a time, as `Rest::page_size` does.
    pub fn page_size(mut self, rows: u32) -> Self {
        self.settings.page = rows.max(1);
        self
    }

    /// Keeps a column from the server, as `Rest::only_here` does.
    pub fn only_here<V>(mut self, column: Column<T, V>) -> Self {
        self.settings.only_here.push(column.name);
        self
    }

    /// Does not send the rows that the table has already, as `Rest::skip_existing_rows` does.
    pub fn skip_existing_rows(mut self) -> Self {
        self.settings.sends_existing = false;
        self
    }
}

/// A table that `Server::table` takes.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not say who wins if a row was changed here and on the server",
    label = "a rule for conflicts is missing",
    note = "end with `.last_write_wins(Task::updated_at)`, `.server_wins()` or `.client_wins()`"
)]
pub trait IntoSynced {
    #[doc(hidden)]
    fn into_synced(self) -> SyncedTable;
}

impl<T: Table> IntoSynced for Synced<T> {
    fn into_synced(self) -> SyncedTable {
        let Settings {
            page,
            only_here,
            sends_existing,
        } = self.settings;
        let columns = T::SCHEMA.columns.iter().enumerate();
        let syncs = |name: &str| name != T::KEY.name && !only_here.contains(&name);
        let columns = columns.filter(|(_, column)| syncs(column.name));
        let written_at = T::written_at(Moment::from_unix_millis(0));
        SyncedTable {
            plan: TablePlan {
                schema: T::SCHEMA,
                columns: columns.map(|(position, _)| position).collect(),
                clock: written_at.map(|(name, _)| position::<T>(name)),
                rule: self.rule,
                sends_existing,
            },
            remote: self.remote,
            page,
        }
    }
}

pub(crate) fn later_wins<T: Table, V: Clock>(written_at: Column<T, V>) -> Rule {
    Rule::LastWriteWins(position::<T>(written_at.name))
}

fn position<T: Table>(name: &str) -> usize {
    let mut columns = T::SCHEMA.columns.iter();
    let position = columns.position(|column| column.name == name);
    position.expect("a column of the table")
}
