//! A database in memory, and the declarations that the tests start from.

use aratu_db_core::{
    ColumnKind, ColumnSchema, Existing, ExistingColumn, ExistingObject, Schema, TableSchema,
    plan_migration,
};
use rusqlite::{Connection, Row};

pub(crate) const ID: ColumnSchema = ColumnSchema {
    name: "id",
    kind: ColumnKind::Text,
    is_nullable: false,
    default: None,
    zero: Some("''"),
};
pub(crate) const TITLE: ColumnSchema = ColumnSchema {
    name: "title",
    ..ID
};
pub(crate) const NOTE: ColumnSchema = ColumnSchema {
    name: "note",
    is_nullable: true,
    zero: None,
    ..ID
};
pub(crate) const SIZE: ColumnSchema = ColumnSchema {
    name: "size",
    kind: ColumnKind::Integer,
    zero: Some("0"),
    ..ID
};
pub(crate) const ITEMS: TableSchema = TableSchema {
    name: "items",
    primary_key: "id",
    columns: &[ID, TITLE],
    indexes: &[],
    relations: &[],
    clock: None,
    can_recreate: false,
};

pub(crate) struct Database(Connection);

impl Database {
    pub(crate) fn new() -> Self {
        Self(Connection::open_in_memory().expect("a database"))
    }

    pub(crate) fn with(table: TableSchema) -> Self {
        let database = Self::new();
        database.migrate(table);
        database
    }

    pub(crate) fn run(&self, sql: &str) {
        self.0.execute_batch(sql).expect(sql);
    }

    fn all<T>(&self, sql: &str, read: impl Fn(&Row<'_>) -> rusqlite::Result<T>) -> Vec<T> {
        let mut statement = self.0.prepare(sql).expect(sql);
        let rows = statement.query_map((), |row| read(row)).expect(sql);
        rows.collect::<Result<_, _>>().expect(sql)
    }

    pub(crate) fn texts(&self, sql: &str) -> Vec<String> {
        self.all(sql, |row| row.get(0))
    }

    pub(crate) fn columns(&self) -> Vec<String> {
        self.texts("SELECT name FROM pragma_table_info('items')")
    }

    pub(crate) fn indexes(&self) -> Vec<String> {
        let sql =
            "SELECT name FROM sqlite_master WHERE type = 'index' AND sql IS NOT NULL ORDER BY name";
        self.texts(sql)
    }

    pub(crate) fn plan(&self, query: &str) -> String {
        let sql = format!("EXPLAIN QUERY PLAN {query}");
        let steps = self.all(&sql, |row| row.get::<_, String>(3));
        steps.join("\n")
    }

    pub(crate) fn try_migrate(&self, table: TableSchema) -> Result<Vec<String>, String> {
        let table: &'static TableSchema = Box::leak(Box::new(table));
        let schema = Schema::new(Box::leak(Box::new([table])));
        let statements =
            plan_migration(&schema, &self.existing()).map_err(|error| error.to_string())?;
        let script = format!("BEGIN; {}; COMMIT", statements.join("; "));
        if let Err(error) = self.0.execute_batch(&script) {
            self.run("ROLLBACK");
            return Err(error.to_string());
        }
        Ok(statements)
    }

    pub(crate) fn migrate(&self, table: TableSchema) {
        self.try_migrate(table).expect("a migration");
        let again = self.try_migrate(table);
        assert_eq!(again, Ok(Vec::new()), "a second migration has work to do");
    }

    fn existing(&self) -> Existing {
        let column = |row: &Row<'_>| {
            Ok(ExistingColumn {
                table: row.get(0)?,
                name: row.get(1)?,
                declared_type: row.get(2)?,
                is_required: row.get(3)?,
                default: row.get(4)?,
                key_position: row.get(5)?,
            })
        };
        let object = |row: &Row<'_>| {
            Ok(ExistingObject {
                name: row.get(0)?,
                table: row.get(1)?,
                sql: row.get(2)?,
            })
        };
        Existing {
            columns: self.all(Existing::COLUMNS, column),
            objects: self.all(Existing::OBJECTS, object),
        }
    }
}
