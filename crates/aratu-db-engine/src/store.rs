//! The connection to SQLite. It finds out which tables each statement reads and writes.

use std::collections::{BTreeSet, HashMap};
use std::hash::{BuildHasher, Hash, Hasher};
use std::ops::ControlFlow;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use foldhash::quality::{FixedState, FoldHasher};
use rusqlite::hooks::{AuthAction, AuthContext, Authorization, TransactionOperation};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, Row, params_from_iter};
use serde::de::DeserializeOwned;

use crate::replaced::Replaced;
use crate::replaced::asks::Asks;
use crate::row::{self, Columns};
use crate::run_mode::RunMode;
use crate::{Error, Params, Value, migrations};

const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_STATEMENTS: usize = 256;
pub(crate) const SCHEMA_TABLE: &str = "sqlite_master";

/// The changes of a statement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    pub rows: usize,
    pub last_inserted_id: i64,
}

#[derive(Default)]
struct Tables {
    read: BTreeSet<String>,
    written: BTreeSet<String>,
    undoes: bool,
}

impl Tables {
    fn add(&mut self, action: AuthAction<'_>) {
        match action {
            AuthAction::Read { table_name, .. } => self.read.insert(table_name.to_owned()),
            AuthAction::Insert { table_name }
            | AuthAction::Update { table_name, .. }
            | AuthAction::Delete { table_name } => self.written.insert(table_name.to_owned()),
            AuthAction::Transaction { operation } | AuthAction::Savepoint { operation, .. } => {
                self.undoes |= operation == TransactionOperation::Rollback;
                false
            }
            _ => false,
        };
    }
}

struct Known {
    tables: Tables,
    asks: Option<Asks>,
}

#[derive(Default)]
pub(crate) struct TablesRead(Vec<Rc<Known>>);

impl TablesRead {
    fn add(&mut self, statement: &Rc<Known>) {
        if !self.0.iter().any(|known| Rc::ptr_eq(known, statement)) {
            self.0.push(Rc::clone(statement));
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn have_any_of(&self, changed: &BTreeSet<String>) -> bool {
        let mut read = self.0.iter().map(|known| &known.tables.read);
        !changed.is_empty() && read.any(|read| !read.is_disjoint(changed))
    }
}

#[derive(Clone, Default)]
pub(crate) struct Changed {
    pub(crate) tables: BTreeSet<String>,
    pub(crate) untold: BTreeSet<String>,
}

impl Changed {
    fn note(&mut self, table: &str, is_told: bool) {
        if is_told && !self.untold.is_empty() {
            self.untold.remove(table);
        }
        if !self.tables.contains(table) {
            self.tables.insert(table.to_owned());
            if !is_told {
                self.untold.insert(table.to_owned());
            }
        }
    }
}

pub(crate) struct Store {
    connection: Connection,
    preparing: Arc<Mutex<Tables>>,
    statements: HashMap<String, Rc<Known>, FixedState>,
    changed: Changed,
    untold: Option<&'static str>,
    noted: Option<TablesRead>,
    needed: Needed,
    replaced: Replaced,
}

#[derive(Default)]
struct Needed {
    statements: HashMap<String, Vec<String>, FixedState>,
    done: Vec<(String, Vec<String>)>,
    is_on_hold: bool,
}

impl Needed {
    fn is_for_any(&self, tables: &Tables) -> bool {
        let mut written = tables.written.iter();
        !self.statements.is_empty()
            && !self.is_on_hold
            && written.any(|table| self.statements.contains_key(table))
    }

    fn begin_again(&mut self) {
        self.statements.extend(self.done.drain(..));
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Store {
    pub(crate) fn open(path: &Path, mode: RunMode) -> Result<Self, Error> {
        let mut connection = Connection::open(path)?;
        connection.busy_timeout(BUSY_TIMEOUT)?;
        connection.set_prepared_statement_cache_capacity(MAX_STATEMENTS);
        connection.pragma_update_and_check(None, "journal_mode", mode.journal(), |_| Ok(()))?;
        connection.pragma_update(None, "synchronous", mode.synchronous())?;
        connection.pragma_update(None, "checkpoint_fullfsync", true)?;
        connection.pragma_update(None, "foreign_keys", true)?;

        let preparing = Arc::new(Mutex::new(Tables::default()));
        let tables = Arc::clone(&preparing);
        connection.authorizer(Some(move |context: AuthContext<'_>| {
            lock(&tables).add(context.action);
            Authorization::Allow
        }))?;
        Ok(Self {
            connection,
            preparing,
            statements: HashMap::default(),
            changed: Changed::default(),
            untold: None,
            noted: None,
            needed: Needed::default(),
            replaced: Replaced::default(),
        })
    }

    pub(crate) fn migrate(&mut self, migrations: &[&str]) -> Result<(), Error> {
        self.without_foreign_keys(|store| {
            if migrations::run(&mut store.connection, migrations)? {
                store.statements.clear();
                store.changed.note(SCHEMA_TABLE, true);
            }
            Ok(())
        })
    }

    // SQLite recommends this to change tables: `DROP TABLE` deletes the rows first, and with them those that refer to them.
    pub(crate) fn without_foreign_keys<R>(
        &mut self,
        run: impl FnOnce(&mut Self) -> Result<R, Error>,
    ) -> Result<R, Error> {
        self.connection.pragma_update(None, "foreign_keys", false)?;
        let result = run(self);
        self.connection.pragma_update(None, "foreign_keys", true)?;
        result
    }

    fn known(&mut self, sql: &str) -> Result<Rc<Known>, Error> {
        if let Some(known) = self.statements.get(sql) {
            return Ok(Rc::clone(known));
        }
        let asks = Asks::of(sql);
        *lock(&self.preparing) = Tables::default();
        let as_sqlite_knows_it = asks.as_ref().map_or(sql, |asks| &asks.sql);
        drop(self.connection.prepare(as_sqlite_knows_it)?);
        let tables = std::mem::take(&mut *lock(&self.preparing));
        let known = Rc::new(Known { tables, asks });
        if self.statements.len() == MAX_STATEMENTS {
            self.statements.clear();
        }
        self.statements.insert(sql.to_owned(), Rc::clone(&known));
        Ok(known)
    }

    fn prepare_for_write(&mut self, tables: &Tables) -> Result<(), Error> {
        for table in &tables.written {
            let Some(statements) = self.needed.statements.remove(table) else {
                continue;
            };
            for sql in &statements {
                self.connection.execute_batch(sql)?;
            }
            self.needed.done.push((table.clone(), statements));
        }
        self.statements.clear();
        Ok(())
    }

    pub(crate) fn note_tables_read(&mut self, by: impl FnOnce(&mut Self)) -> TablesRead {
        self.noted = Some(TablesRead::default());
        by(self);
        self.noted.take().unwrap_or_default()
    }

    fn track<R>(
        &mut self,
        sql: &str,
        params: &Params,
        run: impl FnOnce(&Connection, &str, &Params) -> Result<R, Error>,
    ) -> Result<(R, bool), Error> {
        let mut known = self.known(sql)?;
        if self.needed.is_for_any(&known.tables) {
            self.prepare_for_write(&known.tables)?;
            known = self.known(sql)?;
        }
        if let Some(noted) = &mut self.noted {
            noted.add(&known);
        }
        let current;
        let (sql, params) = match &known.asks {
            None => (sql, params),
            Some(asks) => {
                current = self.replaced.in_params(&self.connection, asks, params)?;
                (asks.sql.as_str(), &*current)
            }
        };
        let before = self.connection.total_changes();
        let result = run(&self.connection, sql, params)?;
        let tables = &known.tables;
        if tables.undoes {
            self.needed.begin_again();
        }
        let has_changed = self.connection.total_changes() != before;
        let is_new_schema = tables.written.contains(SCHEMA_TABLE);
        if has_changed || is_new_schema {
            self.note_changed(&tables.written);
        }
        if is_new_schema {
            self.statements.clear();
        }
        Ok((result, has_changed))
    }

    fn note_changed(&mut self, tables: &BTreeSet<String>) {
        for table in tables {
            self.changed
                .note(table, self.untold != Some(table.as_str()));
        }
    }

    pub(crate) fn execute(&mut self, sql: &str, params: &Params) -> Result<Changes, Error> {
        let (rows, has_changed) = self.track(sql, params, |connection, sql, params| {
            let mut statement = connection.prepare_cached(sql)?;
            Ok(statement.execute(params_from_iter(&params.0))?)
        })?;
        Ok(Changes {
            rows: if has_changed { rows } else { 0 },
            last_inserted_id: self.connection.last_insert_rowid(),
        })
    }

    pub(crate) fn query<T: DeserializeOwned>(
        &mut self,
        sql: &str,
        params: &Params,
        columns: Columns,
        mut on_row: impl FnMut(&Row<'_>) -> Result<(), Error>,
    ) -> Result<Vec<T>, Error> {
        let mut values = Vec::new();
        self.each_row(sql, params, |row| {
            on_row(row)?;
            values.push(row::read(row, columns)?);
            Ok(ControlFlow::Continue(()))
        })?;
        Ok(values)
    }

    pub(crate) fn each_row(
        &mut self,
        sql: &str,
        params: &Params,
        mut on_row: impl FnMut(&Row<'_>) -> Result<ControlFlow<()>, Error>,
    ) -> Result<(), Error> {
        self.track(sql, params, |connection, sql, params| {
            let mut statement = connection.prepare_cached(sql)?;
            let mut rows = statement.query(params_from_iter(&params.0))?;
            while let Some(row) = rows.next()?
                && on_row(row)?.is_continue()
            {}
            Ok(())
        })?;
        Ok(())
    }

    pub(crate) fn transaction<R>(
        &mut self,
        run: impl FnOnce(&mut Transaction<'_>) -> Result<R, Error>,
    ) -> Result<R, Error> {
        let changed_before = self.changed.clone();
        self.connection.execute_batch("BEGIN IMMEDIATE")?;
        let result = catch_unwind(AssertUnwindSafe(|| run(&mut Transaction(self))));
        let result = result.unwrap_or(Err(Error::Panicked)).and_then(|result| {
            self.connection.execute_batch("COMMIT")?;
            self.needed.done.clear();
            self.replaced.keep();
            Ok(result)
        });
        self.untold = None;
        self.needed.is_on_hold = false;
        if result.is_err() {
            self.needed.begin_again();
            self.replaced.undo();
            self.changed = changed_before;
            if !self.connection.is_autocommit() {
                self.connection.execute_batch("ROLLBACK")?;
            }
        }
        result
    }

    pub(crate) fn take_changed(&mut self) -> Changed {
        std::mem::take(&mut self.changed)
    }
}

/// Statements that are applied together or not at all.
pub struct Transaction<'a>(&'a mut Store);

impl Transaction<'_> {
    /// Runs a statement that returns no rows.
    pub fn execute(&mut self, sql: &str, params: impl Into<Params>) -> Result<Changes, Error> {
        self.0.execute(sql, &params.into())
    }

    /// Keeps statements that run before the first write of a table, such as those that create its triggers. A table that is
    /// only read does not pay for them.
    pub fn before_first_write(&mut self, table: &str, statements: Vec<String>) {
        let needed = &mut self.0.needed.statements;
        needed.insert(table.to_owned(), statements);
    }

    /// Runs statements that write to a table without a word to `on_change`. Live queries follow them all the same.
    pub fn without_telling<R>(
        &mut self,
        table: &'static str,
        run: impl FnOnce(&mut Self) -> Result<R, Error>,
    ) -> Result<R, Error> {
        let before = self.0.untold.replace(table);
        let result = run(self);
        self.0.untold = before;
        result
    }

    /// Runs statements whose writes do not count as the first of a table.
    pub fn without_preparation<R>(
        &mut self,
        run: impl FnOnce(&mut Self) -> Result<R, Error>,
    ) -> Result<R, Error> {
        let was_on_hold = std::mem::replace(&mut self.0.needed.is_on_hold, true);
        let result = run(self);
        self.0.needed.is_on_hold = was_on_hold;
        result
    }

    /// Begins to know which values were replaced by others, in a group for each of these queries. A parameter `?@2` is the value
    /// that counts now in the third group. A value for which the query of its group has a row is itself again.
    pub fn follow_replaced(&mut self, is_itself: Vec<String>) {
        self.0.replaced.follow(is_itself);
    }

    /// Keeps that a value of a group was replaced, as the key of a row by that of a server. An undone transaction takes it back.
    pub fn replace(&mut self, group: usize, old: Value, new: Value) {
        self.0.replaced.set(group, old, new);
    }

    /// Returns the value that counts now in a group, which is the same one if nothing took its place.
    pub fn current(&self, group: usize, value: Value) -> Result<Value, Error> {
        self.0.replaced.current(&self.0.connection, group, value)
    }

    /// Lets all values be themselves again.
    pub fn forget_replaced(&mut self) {
        self.0.replaced.forget();
    }

    /// Runs a query and returns its rows.
    pub fn query<T: DeserializeOwned>(
        &mut self,
        sql: &str,
        params: impl Into<Params>,
    ) -> Result<Vec<T>, Error> {
        let params = params.into();
        self.0.query(sql, &params, Columns::ByName, |_| Ok(()))
    }

    /// Runs a query like `query`, and reads no more rows than this.
    pub fn query_some<T: DeserializeOwned>(
        &mut self,
        sql: &str,
        params: impl Into<Params>,
        most: usize,
    ) -> Result<Vec<T>, Error> {
        let (params, mut rows) = (params.into(), Vec::new());
        self.0.each_row(sql, &params, |row| {
            rows.push(row::read(row, Columns::ByName)?);
            Ok(if rows.len() < most {
                ControlFlow::Continue(())
            } else {
                ControlFlow::Break(())
            })
        })?;
        Ok(rows)
    }

    /// Runs a query whose columns have the order of the fields of the struct, which is quicker than to find each by its name.
    pub fn query_in_order<T: DeserializeOwned>(
        &mut self,
        sql: &str,
        params: impl Into<Params>,
    ) -> Result<Vec<T>, Error> {
        let params = params.into();
        self.0.query(sql, &params, Columns::InOrder, |_| Ok(()))
    }
}

#[derive(Clone)]
pub(crate) struct RowsHasher(FoldHasher<'static>);

impl Default for RowsHasher {
    fn default() -> Self {
        Self(FixedState::default().build_hasher())
    }
}

impl RowsHasher {
    pub(crate) fn add(&mut self, row: &Row<'_>) -> Result<(), Error> {
        let hasher = &mut self.0;
        for index in 0..row.as_ref().column_count() {
            let value = row.get_ref(index)?;
            std::mem::discriminant(&value).hash(hasher);
            match value {
                ValueRef::Null => {}
                ValueRef::Integer(number) => number.hash(hasher),
                ValueRef::Real(number) => number.to_bits().hash(hasher),
                ValueRef::Text(bytes) | ValueRef::Blob(bytes) => bytes.hash(hasher),
            }
        }
        Ok(())
    }

    pub(crate) fn finish(&self) -> u64 {
        self.0.finish()
    }
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process};

    use rusqlite::types::Value;

    use super::*;

    fn setting(name: &str, mode: RunMode) -> Value {
        let file = format!("aratu-db-{name}-{mode:?}-{}.db", process::id());
        let path = env::temp_dir().join(file);
        let store = Store::open(&path, mode).expect("a new file");
        let connection = &store.connection;
        let value = connection.pragma_query_value(None, name, |row| row.get(0));
        drop(store);
        fs::remove_file(path).expect("the file");
        value.expect("a setting")
    }

    #[test]
    fn only_an_app_in_development_does_without_a_wal() {
        let journal = |mode| setting("journal_mode", mode);
        let named = |name: &str| Value::Text(name.to_owned());
        assert_eq!(journal(RunMode::Development), named("delete"));
        assert_eq!(journal(RunMode::Shipped), named("wal"));
        assert_eq!(journal(RunMode::Test), named("wal"));
    }

    #[test]
    fn only_a_shipped_app_waits_for_the_disk() {
        let synchronous = |mode| setting("synchronous", mode);
        assert_eq!(synchronous(RunMode::Development), Value::Integer(0));
        assert_eq!(synchronous(RunMode::Shipped), Value::Integer(1));
        assert_eq!(synchronous(RunMode::Test), Value::Integer(0));
    }
}
