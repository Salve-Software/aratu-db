//! What a sync keeps between two sessions, in the table that `aratu-db` has for itself.

use aratu_db_engine::{Error, Transaction};

#[derive(Clone, Copy, Debug)]
pub(crate) enum Kept<'a> {
    Phone,
    HasBegun(&'a str),
    Cursor(&'a str),
}

impl Kept<'_> {
    fn key(&self) -> String {
        match self {
            Self::Phone => "sync:phone".to_owned(),
            Self::HasBegun(table) => format!("sync:began:{table}"),
            Self::Cursor(table) => format!("sync:cursor:{table}"),
        }
    }
}

const READ: &str = "SELECT value FROM _aratu_db WHERE key = ?1";
const KEEP_FIRST: &str =
    "INSERT INTO _aratu_db (key, value) VALUES (?1, ?2) ON CONFLICT DO NOTHING";
const KEEP: &str = "INSERT INTO _aratu_db (key, value) VALUES (?1, ?2) \
    ON CONFLICT DO UPDATE SET value = excluded.value WHERE value <> excluded.value";

pub(crate) fn read(tx: &mut Transaction<'_>, kept: &Kept<'_>) -> Result<Option<String>, Error> {
    let values = tx.query::<String>(READ, (kept.key(),))?;
    Ok(values.into_iter().next())
}

pub(crate) fn keep(tx: &mut Transaction<'_>, kept: &Kept<'_>, value: &str) -> Result<(), Error> {
    tx.execute(KEEP, (kept.key(), value)).map(drop)
}

pub(crate) fn keep_first(
    tx: &mut Transaction<'_>,
    kept: &Kept<'_>,
    value: &str,
) -> Result<(), Error> {
    tx.execute(KEEP_FIRST, (kept.key(), value)).map(drop)
}

pub(crate) fn tables_that_began(tx: &mut Transaction<'_>) -> Result<Vec<String>, Error> {
    let prefix = Kept::HasBegun("").key();
    let sql = "SELECT substr(key, ?2) FROM _aratu_db WHERE key >= ?1 AND key < ?1 || '~'";
    tx.query(sql, (prefix.clone(), prefix.len() as i64 + 1))
}

pub(crate) fn forget(tx: &mut Transaction<'_>, kept: &Kept<'_>) -> Result<(), Error> {
    let sql = "DELETE FROM _aratu_db WHERE key = ?1";
    tx.execute(sql, (kept.key(),)).map(drop)
}
