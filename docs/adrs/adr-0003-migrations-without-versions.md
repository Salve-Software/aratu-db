# ADR-0003: Migrations without version numbers

**Status:** Accepted
**Date:** 2026-12-30
**Version:** 1.0

---

## Context

An app declares its tables, and the database has to follow them. In `react-native-salve-db` each table has a `version` that
the developer increases, which caused three problems: a new index never reached an existing table (its issue #135), another
primary key was ignored until a write failed (#136), and each launch had work to do for every table (#141).

## Decision

**A hash instead of a version.** The compiler hashes the declaration of all tables. The database stores this hash with
SQLite's `schema_version`, which changes with every change of a table. If both are the same as before, the migration is one
query, however many tables there are. If not, one transaction compares every table with the existing one.

**What is migrated:** new tables, columns and indexes, indexes that are no longer declared, and whether a column accepts
`NULL`. SQLite cannot change the last one in place, so the table is created again with its rows.

**What is refused:** another primary key, another type, and a new required column without a value for the existing rows. The
error lists every problem with its solution, and nothing is changed. A table with `#[table(recreate)]` is emptied instead,
which is for data that a server has too.

**A column that is no longer declared stays**, with its data. If it was required it starts to accept `NULL`, as every insert
would fail otherwise.

## Alternatives Considered

- **`PRAGMA user_version`.** It counts the migrations of an app that writes its SQL by hand. Such an app can use typed tables on
  the same file.
- **A hash for each table.** It would only save work in a launch in which a table changed.
- **Dropping undeclared columns.** A mistake in a struct, or an app that goes back one version, would delete data.
- **`NOT NULL` only in the Rust types.** SQL by hand could then write rows that the app cannot read.
- **Creating the new table under another name and renaming it**, as SQLite recommends. If a view or a trigger of the app uses
  the table, this fails on Android and works on Apple platforms, whose SQLite has `legacy_alter_table` on. The rows are
  copied to a temporary table and back instead.

## Consequences

- Opening an unchanged database takes 12 to 16 µs more than without typed tables, for 1 to 125 tables. See
  [the measurements](../benchmarks/2026-12-30-first-measurements.md).
- The first launch creates 125 tables in 10 to 33 ms.
- Creating a table again copies its rows twice. That happens once, after such a change.
- A renamed column is a new column. Its data has to be copied by hand.
- `ENGINE_REVISION` in `fingerprint.rs` has to be increased when the same declaration has to produce other SQL.

## Prior Art

- [`PRAGMA schema_version`](https://www.sqlite.org/pragma.html#pragma_schema_version): SQLite increments it whenever the schema
  changes.
- [`fallbackToDestructiveMigration`](https://developer.android.com/reference/androidx/room/RoomDatabase.Builder) of Room lets a
  database be created again when it cannot be migrated. Here each table decides.
- [The steps of SQLite](https://www.sqlite.org/lang_altertable.html#otheralter) for changes that `ALTER TABLE` does not support.
  The last one, renaming the new table, is different here.

## References

- `crates/aratu-db-core/src/{fingerprint,migration}.rs`, `crates/aratu-db/src/open.rs`
