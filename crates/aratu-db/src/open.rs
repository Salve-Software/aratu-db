//! Migrates the tables when the database opens.

use aratu_db_core::{Existing, ExistingColumn, ExistingObject, Schema, plan_migration};
use aratu_db_engine::{Database, Error, Pending, Transaction};

// SQLite increases `schema_version` with every change of a table, so this also notices those made by other code.
const IS_MIGRATED: &str = "SELECT count(*) FROM _aratu_db WHERE key = 'schema' \
    AND value = ?1 || ':' || (SELECT schema_version FROM pragma_schema_version)";
const CREATE_STATE: &str = "CREATE TABLE IF NOT EXISTS _aratu_db (key TEXT PRIMARY KEY NOT NULL, value TEXT NOT NULL) \
    WITHOUT ROWID";
const SAVE_STATE: &str = "INSERT INTO _aratu_db (key, value) \
    VALUES ('schema', ?1 || ':' || (SELECT schema_version FROM pragma_schema_version)) \
    ON CONFLICT (key) DO UPDATE SET value = excluded.value";

type Column = (String, String, String, bool, Option<String>, i64);
type Object = (String, String, String);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tables {
    AsBefore,
    MayDiffer,
}

pub(crate) fn migrate(
    database: &Database,
    schema: Schema,
    prepare: impl FnOnce(&mut Transaction<'_>, Tables) -> Result<Tables, Error> + Send + 'static,
) -> Pending<()> {
    database.migrate(move |tx| {
        let fingerprint = format!("{:016x}", schema.fingerprint);
        if is_migrated(tx, &fingerprint) {
            let is_as_before = prepare(tx, Tables::AsBefore)? == Tables::AsBefore;
            return if is_as_before || is_migrated(tx, &fingerprint) {
                Ok(())
            } else {
                tx.execute(SAVE_STATE, (fingerprint,)).map(drop)
            };
        }
        let statements = plan_migration(&schema, &read_existing(tx)?);
        for statement in statements.map_err(|error| Error::Cancelled(error.to_string()))? {
            tx.execute(&statement, ())?;
        }
        tx.execute(CREATE_STATE, ())?;
        prepare(tx, Tables::MayDiffer)?;
        tx.execute(SAVE_STATE, (fingerprint,))?;
        Ok(())
    })
}

#[cfg(all(feature = "studio", debug_assertions))]
pub(crate) fn show_in_studio(name: &str, database: &Database, schema: Schema) {
    let is_a_test = aratu::from_outside(aratu::Headless::is_running);
    if !is_a_test {
        aratu_db_studio_client::start(database.clone(), name, schema.tables);
    }
}

#[cfg(not(all(feature = "studio", debug_assertions)))]
pub(crate) fn show_in_studio(_: &str, _: &Database, _: Schema) {}

// The query fails in a new database, which does not have the table yet.
fn is_migrated(tx: &mut Transaction<'_>, fingerprint: &str) -> bool {
    let count = tx.query::<i64>(IS_MIGRATED, (fingerprint,));
    count.is_ok_and(|count| count == [1])
}

fn read_existing(tx: &mut Transaction<'_>) -> Result<Existing, Error> {
    let columns = tx.query::<Column>(Existing::COLUMNS, ())?;
    let objects = tx.query::<Object>(Existing::OBJECTS, ())?;
    let column =
        |(table, name, declared_type, is_required, default, key_position)| ExistingColumn {
            table,
            name,
            declared_type,
            is_required,
            default,
            key_position,
        };
    let object = |(name, table, sql)| ExistingObject { name, table, sql };
    Ok(Existing {
        columns: columns.into_iter().map(column).collect(),
        objects: objects.into_iter().map(object).collect(),
    })
}
