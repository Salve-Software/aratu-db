//! Runs the migrations that a file does not have yet. `user_version` has their number.

use rusqlite::Connection;

use crate::Error;

// Foreign keys are off meanwhile, as SQLite recommends: a table that is created again would delete the rows that refer to
// it.
pub(crate) fn run(connection: &mut Connection, migrations: &[&str]) -> Result<bool, Error> {
    connection.pragma_update(None, "foreign_keys", false)?;
    let result = run_missing(connection, migrations);
    connection.pragma_update(None, "foreign_keys", true)?;
    result
}

fn run_missing(connection: &mut Connection, migrations: &[&str]) -> Result<bool, Error> {
    let done: i64 = connection.query_row("PRAGMA user_version", (), |row| row.get(0))?;
    let done = usize::try_from(done).unwrap_or(0);
    if done > migrations.len() {
        return Err(Error::Open(format!(
            "it has {done} migrations, and this version of the app only {}",
            migrations.len()
        )));
    }
    for (index, script) in migrations.iter().enumerate().skip(done) {
        let transaction = connection.transaction()?;
        transaction.execute_batch(script)?;
        transaction.pragma_update(None, "user_version", index as i64 + 1)?;
        transaction.commit()?;
    }
    Ok(done < migrations.len())
}
