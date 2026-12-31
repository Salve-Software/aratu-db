//! What waits for the server, and how far the sync is.

use aratu::{Memo, Moment, memo};
use aratu_db_sync::SyncError;
use serde::Deserialize;

use crate::sync::on_database::Session;
use crate::{Db, Error, Field, Live, Table};

const OF_TABLE: &str = "SELECT row_key, change, error, attempts FROM _aratu_db_queue \
    WHERE table_name = ?1 AND change <> 'absent' ORDER BY position";
const COUNT: &str = "SELECT count(*) FROM _aratu_db_queue WHERE change <> 'absent'";

/// What the server has to be told of a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    Insert,
    Update,
    Delete,
}

/// A row whose change the server does not have yet.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(bound = "")]
pub struct Unsent<T: Table> {
    pub key: T::Key,
    pub change: ChangeKind,
    /// Why the server refused it, if it did. It is tried again by itself, after a minute at first and then less often.
    pub reason: Option<String>,
    pub attempts: u32,
}

impl Db {
    /// Returns the changes of a table that wait for the server, in the order in which they were made, as a live query.
    pub fn unsent<T: Table>(self) -> Live<Unsent<T>> {
        self.database().live_in_order(|| (OF_TABLE, (T::NAME,)))
    }

    /// Counts the changes of all tables that wait for the server, as `live_count` does.
    pub fn unsent_count(self) -> Memo<Option<i64>> {
        let counts = self.live::<i64, _>(COUNT, ());
        memo(move || counts.with(|counts| counts.first().copied()))
    }

    /// Returns whether a session runs. Reactive.
    pub fn is_syncing(self) -> bool {
        self.syncing().is_some_and(|syncing| syncing.is_running())
    }

    /// Returns when everything was synced for the last time since the app opened. Reactive.
    pub fn synced_at(self) -> Option<Moment> {
        self.syncing()?.synced_at()
    }

    /// Returns why the last session failed, if it did. Reactive.
    pub fn sync_error(self) -> Option<SyncError> {
        self.syncing()?.last()?.result.err()
    }

    /// Sends what the server refused once more, and not only after a while.
    pub fn retry_refused(self) -> Session {
        Session::new(self.syncing().map(|syncing| syncing.retry()))
    }

    /// Forgets the change of a row that waits, and takes the row as the server has it. A row that was never sent is deleted.
    pub async fn give_up<T: Table>(self, key: T::Key) -> Result<(), SyncError> {
        let Some(syncing) = self.syncing() else {
            return Err(SyncError::Database(Error::Closed));
        };
        syncing.give_up(T::NAME, key.into_value()).await
    }
}
