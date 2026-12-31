# ADR-0007: What an index holds besides its columns

**Status:** Accepted
**Date:** 2026-12-30
**Version:** 1.0

---

## Context

A deleted row stays in its table with a `deleted_at` (ADR-0003), and each typed query asks for `deleted_at IS NULL`. No index had
this column, so for every entry that SQLite found in an index it looked at the row in the table.

In a table of 100,000 rows, to count those that are not done took 53 ms with an index of `[is_done, updated_at]`, and 4 ms when
SQLite read the whole table instead. An index that somebody declares for a query to be fast made it twelve times slower, and an
app counts again after each write.

## Decision

**`deleted_at` is the last column of every index.** SQLite skips the deleted rows and counts the others without the table.

**If the key is a number, it comes before `deleted_at`.** A page is sorted by its columns and then by the key. SQLite ends each
entry with such a key anyway, but then it would come after `deleted_at`, and each page would have to be sorted.

**If the key is a text, it is not there.** It would be one more copy of what is often 36 letters, in each index. An app that sorts
by a column with few values, as a priority, declares it: `index = [priority, id]`.

**A unique index stays as it is**, with only the rows that are not deleted. A value is free again once its row is deleted.

## Alternatives Considered

100,000 rows with four indexes, the middle one of three runs. Apple M4, macOS 26.6.2, SQLite 3.51.0, Rust 1.95.0, built like the
release of an app, 2026-12-30: `cargo run --release -p aratu-db-bench indexes`.

| Key    | What an index holds                | 50 newest | 50 by priority |   Count |     All | Delete |   Insert |    File |
| ------ | ---------------------------------- | --------: | -------------: | ------: | ------: | -----: | -------: | ------: |
| number | its columns                        |    8.9 µs |           8 µs | 5.28 ms |  6.0 ms | 0.5 µs |   209 ms | 13.3 MB |
| number | and `deleted_at`                   |   21.2 µs |       3,038 µs | 0.76 ms |  6.0 ms | 3.8 µs |   205 ms | 13.9 MB |
| number | **and the key, and `deleted_at`**  |    9.1 µs |           8 µs | 1.19 ms |  5.9 ms | 3.8 µs |   213 ms | 15.5 MB |
| number | only rows that are not deleted     |    8.8 µs |           8 µs | 1.01 ms | 13.2 ms | 2.5 µs |   202 ms | 13.3 MB |
| text   | its columns                        |   22.1 µs |       3,635 µs | 5.29 ms |  6.2 ms | 1.3 µs |   294 ms | 21.1 MB |
| text   | **and `deleted_at`**               |   22.4 µs |       3,753 µs | 0.78 ms |  6.6 ms | 4.8 µs |   336 ms | 21.6 MB |
| text   | and the key, and `deleted_at`      |    9.3 µs |           9 µs | 1.36 ms |  6.7 ms | 5.9 µs |   553 ms | 36.4 MB |
| text   | only rows that are not deleted     |   21.6 µs |       3,410 µs | 1.00 ms | 13.1 ms | 3.0 µs |   280 ms | 21.1 MB |

- **An index of the rows that are not deleted**, with `WHERE deleted_at IS NULL`. It is the smallest and the fastest to write. But
  SQLite takes it for a query that wants all rows, and then looks at them in the table one by one, which takes twice as long. And
  SQL by hand that leaves out `deleted_at IS NULL` finds no index at all.
- **A text as the key in each index too.** The file grows by 70% and an insert takes almost twice as long, for 13 µs less on a
  page.
- **`deleted_at` as the first column.** SQL by hand that leaves it out finds no index.
- **`ANALYZE`**, for SQLite to know how many rows have each value. It took the same index afterwards.

## Consequences

- To count those rows takes 1.2 ms, and to count the 5,000 rows of a project 0.09 ms where it took 4.6. See
  [the measurements](../benchmarks/2026-12-30-large-tables.md).
- In a table with two indexes and a number as its key, an insert takes 3.5% more instructions and an update 5%.
- To delete a row changes each of its indexes, which takes 3 µs more.
- A file from before gets the new indexes when it is opened. `ENGINE_REVISION` was increased for it.
- A list that is sorted by a column with few values is slow if the key is a text and the index does not have it. A development
  build does not say so yet.

## Prior Art

- [Covering indexes](https://www.sqlite.org/queryplanner.html#covidx) in the documentation of SQLite: columns at the end of an
  index that are only there to be read.
- [Partial indexes](https://www.sqlite.org/partialindex.html), and when a query may use one.

## References

- `crates/aratu-db-core/src/ddl.rs`, `crates/aratu-db-core/tests/migration/indexes.rs`
- `bench/src/indexes.rs`, `bench/src/sizes.rs`
