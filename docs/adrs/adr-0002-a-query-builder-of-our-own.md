# ADR-0002: A query builder of our own

**Status:** Accepted
**Date:** 2026-12-30
**Version:** 1.0

---

## Context

A column that does not exist, or a value of the wrong type, should fail when the app compiles. Every query has to become
SQL with parameters for the engine ([ADR-0001](adr-0001-sqlite-on-its-own-thread.md)), which runs it on its own thread and can
return a `Live<T>` that follows the tables.

## Decision

**A small builder over constants.** `#[derive(Table)]` adds a constant for each column, so `Task::title` is a
`Column<Task, String>`. Its methods build a condition that the compiler checks.

**One table for each query**, like `react-native-salve-db`. Joins and aggregates are SQL by hand, with `db.query` and `db.live`.

**A parameter can follow the app.** A column is compared with a value, or with a signal, a memo or a closure. The SQL stays the
same while the parameter changes, which is what a live query needs.

**A list is one parameter.** `in_array` sends a JSON array that SQLite reads with `json_each`. Lists of any length share one
prepared statement, and a list can come from a signal.

**A fixed limit is part of the SQL.** SQLite 3.51 prepares a statement again at every run if its `LIMIT` is a parameter.

## Alternatives Considered

- **Diesel 2.4.1.** It has the strictest checks. It needs `libsqlite3-sys` below 0.41 and the engine links 0.41.0, and an app
  can only link one. It also runs queries on its own connection, whose writes a `Live` would not notice.
- **SeaQuery 1.0.2.** It only builds SQL, which would fit. It does not check the types of columns:
  `Expr::col(Task::Title).eq(3)` compiles. The typed layer would still have been ours.
- **One `?` for each value of a list.** It is 8% to 12% faster for 10 to 500 values. Each length is another statement to
  prepare, and a signal could not change the length.
- **Inserting many rows with one statement.** Statements of 10, 50 and 160 rows took 5.9, 3.7 and 2.2 times as long as one
  statement for each row, because of the time to prepare them.

## Consequences

- Building a query with two conditions takes 0.25 µs on the UI thread. See
  [the measurements](../benchmarks/2026-12-30-first-measurements.md).
- Reading 10,000 rows is 20% faster than by hand, because the columns are read by position and not by name. Inserting them costs
  the same, and changing a single row 0.1 µs more, which is the time to write its SQL.
  See [the measurements](../benchmarks/2026-12-30-faster-reads.md).
- What the builder lacks has to be written by hand, without checks.

## Prior Art

- [Drizzle](https://orm.drizzle.team/docs/select): the names `select`, `eq`, `in_array` and `is_null`, which users of
  `react-native-salve-db` know.
- [Diesel](https://diesel.rs): columns whose types the compiler checks. Here they are constants instead of types, which
  keeps the error messages short.
- [`json_each`](https://www.sqlite.org/json1.html) of SQLite: a list as a table.

## References

- `crates/aratu-db-core/src/{condition,query}.rs`, `crates/aratu-db/src/{column,operand,select}.rs`
