//! The versions of rows that lost against another one.

use aratu::Moment;
use serde::Deserialize;

use crate::{Db, Live, Pending, Table};

const OF_TABLE: &str = "SELECT id, winner, lost, kept, discarded_at FROM _aratu_db_discarded \
    WHERE table_name = ?1 AND reason IS NULL ORDER BY id DESC";
const UNREADABLE: &str = "SELECT table_name, lost, reason, discarded_at FROM _aratu_db_discarded \
    WHERE reason IS NOT NULL ORDER BY id DESC";
const FORGET: &str = "DELETE FROM _aratu_db_discarded WHERE id = ?1";

/// Whose version of a row was kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Winner {
    App,
    Server,
}

/// A row that was changed here and on the server. The rule of its table kept one version, and this is the other.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(bound = "")]
pub struct Discarded<T: Table> {
    pub id: i64,
    pub winner: Winner,
    pub lost: T,
    /// The version that won, or `None` if the server had deleted the row.
    pub kept: Option<T>,
    pub at: Moment,
}

/// A row of the server that does not fit into its table, as if a required column is `null`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Unreadable {
    pub table: String,
    /// The row as the server sent it.
    pub row: String,
    pub reason: String,
    pub at: Moment,
}

impl Db {
    /// Returns what the rule for conflicts discarded in a table, the last one first, as a live query. The last 1,000 are kept.
    pub fn discarded<T: Table>(self) -> Live<Discarded<T>> {
        self.database().live_in_order(|| (OF_TABLE, (T::NAME,)))
    }

    /// Returns the rows of the server that do not fit into their tables, the last one first, as a live query.
    pub fn unreadable(self) -> Live<Unreadable> {
        self.database().live_in_order(|| (UNREADABLE, ()))
    }

    /// Writes a version that lost over the row, as a new change of the app.
    pub fn bring_back<T: Table>(self, discarded: Discarded<T>) -> Pending<()> {
        self.transaction(move |tx| {
            let (now, key) = (tx.now(), key_of(&discarded.lost));
            tx.upsert(discarded.lost)?;
            if let Some((column, value)) = T::written_at(now) {
                let (table, key_name) = (T::NAME, T::KEY.name);
                let sql =
                    format!("UPDATE \"{table}\" SET \"{column}\" = ?1 WHERE \"{key_name}\" = ?2");
                tx.execute(&sql, (value, key))?;
            }
            tx.execute(FORGET, (discarded.id,)).map(drop)
        })
    }

    /// Forgets a version that lost.
    pub fn forget_discarded(self, id: i64) -> Pending<()> {
        self.transaction(move |tx| tx.execute(FORGET, (id,)).map(drop))
    }
}

fn key_of<T: Table>(row: &T) -> crate::Value {
    let mut columns = T::SCHEMA.columns.iter();
    let key = columns.position(|column| column.name == T::KEY.name);
    key.map(|key| row.value_of(key)).unwrap_or_default()
}
