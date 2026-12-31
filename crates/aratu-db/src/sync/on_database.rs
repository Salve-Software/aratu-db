//! What an app asks of the sync.

use std::fmt;
use std::future::Future;
use std::hash::{BuildHasher, RandomState};
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use aratu::system::data_directory;
use aratu::{MayBeIgnored, Reply, from_outside};
use aratu_db_core::Schema;
use aratu_db_engine::Database;
use aratu_db_sync::{BEFORE, Report, SyncError, Syncing};

use crate::keys::Keys;
use crate::open::Tables;
use crate::{Db, Error, Server, Table};

/// A session that was asked for. It runs even if it is not awaited.
pub struct Session(Option<Reply<Result<Report, SyncError>>>);

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Session").finish_non_exhaustive()
    }
}

impl MayBeIgnored for Session {}

impl Session {
    pub(crate) fn new(reply: Option<Reply<Result<Report, SyncError>>>) -> Self {
        Self(reply)
    }
}

impl Future for Session {
    type Output = Result<Report, SyncError>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let Some(reply) = &mut self.0 else {
            return Poll::Ready(Err(SyncError::Database(no_server())));
        };
        let result = Pin::new(reply).poll(context);
        let closed = || Err(SyncError::Database(Error::Closed));
        result.map(|result| result.unwrap_or_else(closed))
    }
}

impl Db {
    /// Opens a database like `open`, and syncs the tables of `server`. What the app writes to them, also by SQL, waits in the
    /// file until there is a network. It is sent in that order, and what changed on the server is fetched after it.
    pub fn open_synced(name: &str, schema: Schema, server: Server) -> Self {
        let database = Database::open_unversioned(name);
        drop(database.execute(BEFORE, ()));
        let file = data_directory().join(name);
        let phone = from_outside(|| format!("{:016x}", RandomState::new().hash_one(name)));
        let Server { server } = server;
        let started = server.start(database.clone(), schema.tables, name, file, phone);
        let (syncing, preparation) = started;
        let keys = Some(Keys::new(syncing.keys()));
        let db = Self::open_with(name, database, schema, keys, move |tx, tables| {
            preparation.run(tx, tables == Tables::MayDiffer)?;
            Ok(Tables::MayDiffer)
        });
        syncing.follow();
        db.syncing.set(Some(syncing));
        #[cfg(feature = "background")]
        crate::sync::background::begin();
        db
    }

    pub(crate) fn syncing(self) -> Option<Syncing> {
        self.syncing.get_untracked()
    }

    pub(crate) fn note_read<T: Table>(self) {
        if let Some(syncing) = self.syncing() {
            syncing.note_read(T::NAME);
        }
    }

    /// Sends what waits and fetches what is new, of all tables that sync. The result comes with the end of the session, and is
    /// `Ok` if the server could be reached: a row that it refused is counted there, and stays in the queue.
    pub fn sync_all(self) -> Session {
        Session(self.syncing().map(|syncing| syncing.sync_all()))
    }

    /// Syncs like `sync_all`, but ends after this time, as an app has to that was woken in the background. The next session goes
    /// on from there. Without a network, or with nobody signed in, it ends at once.
    pub fn sync_for(self, longest: Duration) -> Session {
        Session(self.syncing().map(|syncing| syncing.sync_for(longest)))
    }

    /// Syncs one table like `sync_all`.
    pub fn sync<T: Table>(self) -> Session {
        Session(self.syncing().and_then(|syncing| syncing.sync(T::NAME)))
    }
}

pub(crate) fn no_server() -> Error {
    Error::Cancelled("the database has no server, which `Db::open_synced` takes".to_owned())
}
