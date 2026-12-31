//! A server that `Rest` does not fit, with the code of the app in between.

use std::fmt;
use std::future::Future;

use aratu::{Moment, background};
use aratu_db_sync::{Answer, Client, Fetched, Outgoing, Page, Remote, Rule, ServerRow, SyncError};

use crate::sync::synced::{Settings, Synced, later_wins};
use crate::{Clock, Column, Field, Table, Value};

/// Rows that changed on a server.
#[derive(Clone, Debug)]
pub struct Pulled<T: Table> {
    pub saved: Vec<T>,
    pub deleted: Vec<T::Key>,
    /// Where the next page begins. It is kept, and is what `pull` gets the next time, maybe in days.
    pub cursor: Option<String>,
    pub has_more: bool,
}

/// A change for a server.
#[derive(Clone, PartialEq)]
pub enum Pushed<T: Table> {
    Insert(T),
    Update(T),
    Delete(T::Key),
}

impl<T: Table> fmt::Debug for Pushed<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Insert(_) => "Insert",
            Self::Update(_) => "Update",
            Self::Delete(_) => "Delete",
        })
    }
}

/// Talks to a server for a table, if `Rest` does not fit. The queue, the retries and the conflicts are done around it.
///
/// ```
/// # use aratu_db::{Client, Moment, Pulled, Pushed, SyncError, prelude::*};
/// # use serde::Deserialize;
/// # #[derive(Clone, PartialEq, Deserialize, Table)]
/// # #[table(name = "tasks")]
/// # struct Task { #[column(primary_key)] id: String, title: String, #[column(updated_at)] updated_at: Moment }
/// struct Tasks;
///
/// #[derive(Deserialize)]
/// struct Changes {
///     tasks: Vec<Task>,
///     removed: Vec<String>,
///     next: String,
///     is_last: bool,
/// }
///
/// impl Adapter for Tasks {
///     type Table = Task;
///
///     async fn pull(&self, client: &Client, cursor: Option<String>, limit: u32) -> Result<Pulled<Task>, SyncError> {
///         let after = cursor.unwrap_or_default();
///         let request = client.get("/changes").query([("after", &after), ("top", &limit.to_string())]);
///         let read = |changes: Changes| Pulled {
///             saved: changes.tasks,
///             deleted: changes.removed,
///             cursor: Some(changes.next),
///             has_more: !changes.is_last,
///         };
///         request.read(read).await
///     }
///
///     async fn push(&self, client: &Client, change: Pushed<Task>) -> Result<Option<Task>, SyncError> {
///         match change {
///             Pushed::Insert(task) | Pushed::Update(task) => {
///                 let body = [("id", task.id), ("title", task.title)];
///                 let body: std::collections::BTreeMap<_, _> = body.into();
///                 client.put("/tasks").json(&body)?.read(Some).await
///             }
///             Pushed::Delete(id) => client.delete(&format!("/tasks/{id}")).send().await.map(|()| None),
///         }
///     }
/// }
///
/// fn server() -> Server {
///     Server::at("https://api.example.com").table(Tasks.last_write_wins(Task::updated_at))
/// }
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not say how to talk to a server",
    note = "it needs `impl Adapter for …`, with `pull` and `push`"
)]
pub trait Adapter: Sized + 'static {
    type Table: Table;
    /// Whether the server takes the keys of the app, so that no row gets another one later.
    const KEEPS_KEYS: bool = false;

    /// Returns the rows that changed after the cursor of the page before. The first page has none.
    fn pull(
        &self,
        client: &Client,
        cursor: Option<String>,
        limit: u32,
    ) -> impl Future<Output = Result<Pulled<Self::Table>, SyncError>>;

    /// Tells the server of a change. Returns the row as the server has it now, if it says so.
    fn push(
        &self,
        client: &Client,
        change: Pushed<Self::Table>,
    ) -> impl Future<Output = Result<Option<Self::Table>, SyncError>>;

    /// If a row was changed here and on the server, the later change wins, by this column.
    fn last_write_wins<V: Clock>(self, written_at: Column<Self::Table, V>) -> Synced<Self::Table> {
        ByAdapter::with_rule(self, later_wins(written_at))
    }

    /// If a row was changed here and on the server, the server wins.
    fn server_wins(self) -> Synced<Self::Table> {
        ByAdapter::with_rule(self, Rule::ServerWins)
    }

    /// If a row was changed here and on the server, the change of the app stays, and is sent.
    fn client_wins(self) -> Synced<Self::Table> {
        ByAdapter::with_rule(self, Rule::ClientWins)
    }
}

struct ByAdapter<A> {
    adapter: A,
    columns: Vec<usize>,
}

impl<A: Adapter> ByAdapter<A> {
    fn with_rule(adapter: A, rule: Rule) -> Synced<A::Table> {
        let remote = Self {
            adapter,
            columns: Vec::new(),
        };
        Synced::new(Box::new(remote), rule, Settings::default())
    }
}

impl<A: Adapter> Remote for ByAdapter<A> {
    fn set_columns(&mut self, columns: &[usize]) {
        self.columns = columns.to_vec();
    }

    fn replaces_keys(&self) -> bool {
        !A::KEEPS_KEYS
    }

    fn pull<'a>(
        &'a self,
        client: &'a Client,
        cursor: Option<String>,
        limit: u32,
    ) -> Answer<'a, Page> {
        Box::pin(async move {
            let pulled = self.adapter.pull(client, cursor, limit).await?;
            let columns = self.columns.clone();
            Ok(background(move || page_of(pulled, &columns)).await)
        })
    }

    fn push<'a>(
        &'a self,
        client: &'a Client,
        change: &'a Outgoing,
    ) -> Answer<'a, Option<ServerRow>> {
        Box::pin(async move {
            let row = self.adapter.push(client, pushed(change)?).await?;
            Ok(row.map(|row| row_of(row, &self.columns)))
        })
    }
}

fn page_of<T: Table>(pulled: Pulled<T>, columns: &[usize]) -> Page {
    let saved = pulled.saved.into_iter();
    let saved = saved.map(|row| Fetched::Saved(row_of(row, columns)));
    let deleted = pulled.deleted.into_iter().map(|key| Fetched::Deleted {
        key: key.into_value(),
        at: None::<Moment>,
    });
    Page {
        rows: saved.chain(deleted).collect(),
        cursor: pulled.cursor,
        has_more: pulled.has_more,
    }
}

fn row_of<T: Table>(row: T, columns: &[usize]) -> ServerRow {
    let mut values = row.into_values();
    let mut take = |column: usize| std::mem::take(&mut values[column]);
    let columns = columns.iter().map(|column| (*column, take(*column)));
    let columns: Vec<(usize, Value)> = columns.collect();
    let names = T::SCHEMA.columns.iter();
    let mut names = names.map(|column| column.name);
    let key = names.position(|name| name == T::KEY.name);
    ServerRow {
        key: key.map(take).unwrap_or_default(),
        values: columns,
    }
}

fn pushed<T: Table>(change: &Outgoing) -> Result<Pushed<T>, SyncError> {
    let unreadable = |error: serde_json::Error| SyncError::Request(error.to_string());
    let row = || {
        let json = aratu_db_sync::as_json(T::SCHEMA, &change.values);
        serde_json::from_str::<T>(&json).map_err(unreadable)
    };
    match change.change {
        aratu_db_sync::Change::Insert => row().map(Pushed::Insert),
        aratu_db_sync::Change::Update => row().map(Pushed::Update),
        aratu_db_sync::Change::Delete => {
            let key = match &change.key {
                Value::Integer(number) => (*number).into(),
                other => serde_json::Value::from(as_text(other)),
            };
            serde_json::from_value(key)
                .map(Pushed::Delete)
                .map_err(unreadable)
        }
    }
}

fn as_text(key: &Value) -> String {
    match key {
        Value::Text(text) => text.clone(),
        other => format!("{other:?}"),
    }
}
