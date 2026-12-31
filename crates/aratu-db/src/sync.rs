//! The server that an app syncs with, declared in the same way as its tables.

pub(crate) mod account;
pub(crate) mod adapter;
#[cfg(feature = "background")]
pub(crate) mod background;
pub(crate) mod discarded;
pub(crate) mod on_database;
#[cfg(doctest)]
mod refused;
pub(crate) mod rest;
pub(crate) mod synced;
pub(crate) mod unsent;

use std::time::Duration;

use aratu_db_sync::{OAuth2, When};

use crate::sync::synced::IntoSynced;

/// The server that the tables of an app sync with, for `Db::open_synced`.
///
/// ```
/// # use aratu_db::{Moment, prelude::*};
/// # use serde::Deserialize;
/// # #[derive(Clone, PartialEq, Deserialize, Table)]
/// # #[table(name = "projects")]
/// # struct Project { #[column(primary_key)] id: String, name: String }
/// # #[derive(Clone, PartialEq, Deserialize, Table)]
/// # #[table(name = "tasks")]
/// # struct Task { #[column(primary_key)] id: String, title: String, #[column(updated_at)] updated_at: Moment }
/// fn server() -> Server {
///     Server::at("https://api.example.com")
///         .credentials(OAuth2::new("/auth/refresh"))
///         .table(Rest::<Project>::at("/projects").server_wins())
///         .table(Rest::<Task>::at("/tasks").last_write_wins(Task::updated_at))
/// }
/// ```
pub struct Server {
    pub(crate) server: aratu_db_sync::Server,
}

impl std::fmt::Debug for Server {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server").finish_non_exhaustive()
    }
}

impl Server {
    /// Takes the address that all paths begin with.
    pub fn at(address: &str) -> Self {
        Self {
            server: aratu_db_sync::Server::new(address),
        }
    }

    /// Sends this header with each request.
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.server.add_header(name, value);
        self
    }

    /// Fails a request for which nothing arrives in this time, which is 30 seconds at first. It is tried again as if there was no
    /// network.
    pub fn timeout(mut self, longest: Duration) -> Self {
        self.server.set_timeout(longest);
        self
    }

    /// Sends the token of the user with each request, and renews it when the server no longer takes it.
    pub fn credentials(mut self, oauth: OAuth2) -> Self {
        self.server.set_credentials(oauth);
        self
    }

    /// Says when the database syncs by itself. Without it, that is as the app opens or comes back, as the network does, after
    /// a write, and as a screen reads rows that are old.
    pub fn when(mut self, when: When) -> Self {
        self.server.set_when(when);
        self
    }

    /// Syncs a table. The rows that it has already are sent when it begins.
    pub fn table(mut self, table: impl IntoSynced) -> Self {
        self.server.add_table(table.into_synced());
        self
    }
}
