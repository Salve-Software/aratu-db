//! What a sync asks of a server, whatever that speaks.

use std::future::Future;
use std::pin::Pin;

use aratu_db_engine::Value;

use crate::SyncError;
use crate::client::Client;
use crate::row::{Outgoing, Page, ServerRow};

/// The answer of a server that is still to come.
pub type Answer<'a, T> = Pin<Box<dyn Future<Output = Result<T, SyncError>> + 'a>>;

/// What a server has of a row now.
#[derive(Clone, Debug, PartialEq)]
pub enum Current {
    Row(ServerRow),
    Gone,
    /// There is no request for a single row.
    Unknown,
}

/// One table on a server.
pub trait Remote: 'static {
    /// Takes the positions of the columns that sync, before anything else is called.
    fn set_columns(&mut self, columns: &[usize]);

    /// Returns the rows that changed after the cursor of the page before. The first page has none.
    fn pull<'a>(
        &'a self,
        client: &'a Client,
        cursor: Option<String>,
        limit: u32,
    ) -> Answer<'a, Page>;

    /// Tells the server of a change. Returns the row as the server has it now, if it says so. For a new row it has to, unless
    /// the server takes the key of the app.
    fn push<'a>(
        &'a self,
        client: &'a Client,
        change: &'a Outgoing,
    ) -> Answer<'a, Option<ServerRow>>;

    /// Returns whether the server gives new rows other keys than the app did.
    fn replaces_keys(&self) -> bool {
        true
    }

    /// Returns one row as the server has it, for a change that the user gives up.
    fn current<'a>(&'a self, client: &'a Client, key: Value) -> Answer<'a, Current> {
        let _ = (client, key);
        Box::pin(async { Ok(Current::Unknown) })
    }
}
