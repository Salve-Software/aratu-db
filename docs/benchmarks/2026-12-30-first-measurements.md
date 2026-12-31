# First measurements

Apple M4, macOS 26.6.2, Rust 1.95.0, Aratu 0.1.2, 2026-12-30, release profile:

```sh
cargo run --release -p aratu-db-bench
```

Each number is the median of a run, and of three runs. This is a Mac: nothing was timed on a phone yet.

## The engine

SQL by hand on a table with an id, a title and a flag.

| Step                                                      |     Time |
| --------------------------------------------------------- | -------: |
| Insert a row                                              |   8.6 µs |
| From a write until a live list of 100 rows shows it       |  29.3 µs |
| Open a file and read 100 rows                             |   219 µs |
| Open a file and read 1,000 rows                           |   318 µs |
| Open a file and read 10,000 rows                          | 1,319 µs |

## Typed queries against SQL by hand

Both columns use the engine and read the same rows into the same struct. "By hand" has a constant SQL text. The two take turns, so
that other work of the computer slows both. The table has 10,000 rows of six columns, with two indexes.

| On the thread of the database         |   By hand |  aratu-db | Difference |
| ------------------------------------- | --------: | --------: | ---------: |
| Insert 10,000 rows                    | 14.086 ms | 14.022 ms |      -0.5% |
| Read 10,000 rows                      |  2.872 ms |  2.873 ms |       0.0% |
| Read the 100 newest rows of a project |  38.25 µs |  38.29 µs |      +0.1% |
| Read a row by its key                 |   0.62 µs |   0.71 µs |     +14.5% |
| Update a row by its key               |   1.12 µs |   1.25 µs |     +11.6% |
| Read 10 rows with `in_array`          |   7.88 µs |   8.83 µs |     +12.1% |
| Read 100 rows with `in_array`         |  45.96 µs |  50.17 µs |      +9.2% |
| Read 500 rows with `in_array`         | 216.21 µs | 234.50 µs |      +8.5% |

Writing the SQL of a query takes about 0.1 µs, however many rows it finds, so it only shows in queries for a single row. For
`in_array`, "by hand" has a `?` for each value ([ADR-0002](../adrs/adr-0002-a-query-builder-of-our-own.md)).

| Read 50 rows, sorted by an indexed date | `OFFSET` by hand |  `after` |
| --------------------------------------- | ---------------: | -------: |
| The first page                          |         19.71 µs | 19.92 µs |
| After 5,000 rows                        |        741.38 µs | 21.75 µs |
| After 9,900 rows                        |      1,483.71 µs | 22.21 µs |

Building a query with two conditions, an order and a limit takes 0.25 µs. This is the only part on the UI thread.

## Opening

| Open a file and run a query | `Database::open` | `Db::open` |
| --------------------------- | ---------------: | ---------: |
| 1 table                     |           195 µs |     208 µs |
| 25 tables                   |           264 µs |     278 µs |
| 125 tables                  |           585 µs |     600 µs |

The first launch, which creates the tables, took 7, 5 and 10 ms.
