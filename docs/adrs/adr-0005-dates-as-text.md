# ADR-0005: Dates as text

**Status:** Accepted
**Date:** 2026-12-30
**Version:** 1.0

---

## Context

Aratu stores a `Moment` as text, such as `2026-03-09T18:04:00.000Z`, and can only read it from text.
`react-native-salve-db` stores milliseconds since 1970 in an `INTEGER`.

## Decision

**A `Moment` column is text**, exactly as Aratu writes it. Text in this format sorts by time. An `i64` is still possible for an
app that prefers a number, also with `#[column(updated_at)]`.

## Alternatives Considered

- **A type of our own that stores an `INTEGER`.** SQL by hand would then compare a number with the text that Aratu writes for a
  `Moment`. SQLite accepts that without an error, and sorts every number before every text.

## Consequences

Text is slower and larger than a number. On an M4 with macOS 26.6.2, `--release`, rows with an id, a title and an indexed date:

|                       |     Text |   Number |
| --------------------- | -------: | -------: |
| Read 100 rows by date | 0.031 ms | 0.022 ms |
| Read 10,000 rows      |  1.77 ms |  0.95 ms |
| Insert 10,000 rows    |   8.8 ms |   6.1 ms |

All of it happens on the thread of the database.

## References

- [ADR-0002](adr-0002-a-query-builder-of-our-own.md), `crates/aratu-db/src/field.rs`
