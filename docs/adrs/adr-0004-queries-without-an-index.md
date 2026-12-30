# ADR-0004: Queries without an index are allowed

**Status:** Accepted
**Date:** 2026-12-30
**Version:** 1.0

---

## Context

`react-native-salve-db` refuses a query whose columns have no index, and a query without a limit of at most 500 rows, because it
runs on the JavaScript thread. Here queries run on the thread of the database, and the UI never waits for them.

## Decision

**Every query runs.** A development build prints a warning, once for each query, if it scans or sorts a table of 1,000 rows or
more. The warning has the SQL and says which index to add.

**SQLite decides what is slow.** The warning comes from `EXPLAIN QUERY PLAN`, so it knows every index and what each can do. A
release build has none of this code.

## Alternatives Considered

- **Refusing these queries.** A table of 50 rows does not need an index, and each index makes writes slower.
- **Comparing the columns of the query with the declared indexes.** The result would be wrong for `LIKE`, for ranges and for
  indexes of several columns.

## Consequences

- A slow query delays the queries after it, as a database has one thread.
- A live query without a limit sends all of its rows to the UI again after each change. Long lists need pages.
- In a development build the first run of each query costs one more statement.

## Prior Art

- [`EXPLAIN QUERY PLAN`](https://www.sqlite.org/eqp.html): `SCAN` and `USE TEMP B-TREE FOR ORDER BY` name the two problems.

## References

- `crates/aratu-db/src/advice.rs`
