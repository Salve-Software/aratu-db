//! A table on a server that has an address for it, as REST has it.

use std::fmt;
use std::marker::PhantomData;

use aratu_db_sync::{Dates, Rule};

use crate::sync::synced::{Settings, Synced, later_wins};
use crate::{Clock, Column, Table};

/// A table at an address, with the requests below. Each part of them can be another, as in the example, and a server that differs
/// more gets an `Adapter`. A list is ordered by `updatedAt`, or by `deletedAt` for a deleted row, and then by the key.
///
/// ```text
/// GET /tasks?updatedAfter=1798711200000&limit=100   [{"id": 7, "title": "Milk", "updatedAt": 1798711200500},
///                                                    {"id": 5, "deletedAt": 1798711200900}]
/// POST /tasks           {"title": "Milk", …}        {"id": 8, "title": "Milk", …}
/// PATCH /tasks/8        {"title": "Bread"}          {"id": 8, "title": "Bread", …}
/// DELETE /tasks/8
/// ```
///
/// ```
/// # use aratu_db::{Moment, prelude::*};
/// # use serde::Deserialize;
/// # #[derive(Clone, PartialEq, Deserialize, Table)]
/// # #[table(name = "tasks")]
/// # struct Task { #[column(primary_key)] id: String, title: String, #[column(updated_at)] updated_at: Moment }
/// # fn example() -> Server {
/// let tasks = Rest::<Task>::at("/v2/tasks")
///     .list_query("$filter=changed gt {since}&$top={limit}")
///     .item_path("{basePath}({id})")
///     .dates_as_text()
///     .field(Task::title, "TITLE")
///     .last_write_wins(Task::updated_at);
/// # Server::at("https://api.example.com").table(tasks)
/// # }
/// ```
#[must_use = "a table syncs once it has a rule for conflicts and is given to `Server::table`"]
pub struct Rest<T> {
    remote: aratu_db_sync::Rest,
    settings: Settings,
    table: PhantomData<fn() -> T>,
}

impl<T> fmt::Debug for Rest<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.remote.fmt(f)
    }
}

impl<T: Table> Rest<T> {
    /// Takes the path of the list, to which a new row is sent too.
    pub fn at(path: &str) -> Self {
        Self {
            remote: aratu_db_sync::Rest::new(T::SCHEMA, path),
            settings: Settings::default(),
            table: PhantomData,
        }
    }

    /// Asks for a page with this query, in which `{since}` is the date, `{limit}` the number of rows and `{cursorField}` the
    /// name of the date.
    #[track_caller]
    pub fn list_query(mut self, template: &str) -> Self {
        let result = self.remote.set_list_query(template);
        result.unwrap_or_else(|mistake| panic!("{mistake}"));
        self
    }

    /// Finds a row at this path, in which `{basePath}` is that of the list and `{id}` the key.
    #[track_caller]
    pub fn item_path(mut self, template: &str) -> Self {
        let result = self.remote.set_item_path(template);
        result.unwrap_or_else(|mistake| panic!("{mistake}"));
        self
    }

    /// Sends this header with each request for this table.
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.remote.add_header(name, value);
        self
    }

    /// Takes the names of the columns as they are: `updated_at`, and not `updatedAt`.
    pub fn snake_case(mut self) -> Self {
        self.remote.use_snake_case();
        self
    }

    /// Takes another name for a column.
    pub fn field<V>(mut self, column: Column<T, V>, name: &str) -> Self {
        self.remote.rename(column.name, name);
        self
    }

    /// Takes other names for the date by which the list is ordered, and for the one of a deletion.
    pub fn date_fields(mut self, changed_at: &str, deleted_at: &str) -> Self {
        self.remote.set_dates(changed_at, deleted_at);
        self
    }

    /// Writes dates as `2026-12-31T10:00:00.000Z`. Both ways are read anyhow.
    pub fn dates_as_text(mut self) -> Self {
        self.remote.write_dates_as(Dates::Text);
        self
    }

    /// Finds the list, and a single row, inside of an answer: `rows_in("data.items", "data")` for `{"data": {"items": […]}}` and
    /// `{"data": {…}}`.
    pub fn rows_in(mut self, list: &str, row: &str) -> Self {
        self.remote.look_in(list, row);
        self
    }

    /// Sends the key of a new row too, for a server that keeps it. The row has the same key everywhere then, and is not made
    /// twice if an answer gets lost.
    pub fn with_keys(mut self) -> Self {
        self.remote.send_keys();
        self
    }

    /// Sends all columns with each update, and not only those that changed.
    pub fn whole_rows(mut self) -> Self {
        self.remote.send_whole_rows();
        self
    }

    /// Fetches this many rows at a time, which is 100 at first. The server has to allow that many.
    pub fn page_size(mut self, rows: u32) -> Self {
        self.settings.page = rows.max(1);
        self
    }

    /// Keeps a column from the server: it is neither sent nor fetched, and a change of it alone is not a change of the row.
    pub fn only_here<V>(mut self, column: Column<T, V>) -> Self {
        self.settings.only_here.push(column.name);
        self
    }

    /// Does not send the rows that were there before the table began to sync, as if the server had them already.
    pub fn skip_existing_rows(mut self) -> Self {
        self.settings.sends_existing = false;
        self
    }

    /// If a row was changed here and on the server, the later change wins, by this column.
    pub fn last_write_wins<V: Clock>(self, written_at: Column<T, V>) -> Synced<T> {
        self.with_rule(later_wins(written_at))
    }

    /// If a row was changed here and on the server, the server wins.
    pub fn server_wins(self) -> Synced<T> {
        self.with_rule(Rule::ServerWins)
    }

    /// If a row was changed here and on the server, the change of the app stays, and is sent.
    pub fn client_wins(self) -> Synced<T> {
        self.with_rule(Rule::ClientWins)
    }

    fn with_rule(self, rule: Rule) -> Synced<T> {
        Synced::new(Box::new(self.remote), rule, self.settings)
    }
}
