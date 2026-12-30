# Faster reads

What changed after [the first measurements](2026-12-30-first-measurements.md), on the same day and computer: Apple M4,
macOS 26.6.2, Rust 1.95.0, Aratu 0.1.2, release profile.

## Instructions

`python3 -B scripts/cost.py 7fd63f4` at `2bfaa21`. They do not depend on what else the computer does.

| Instructions of                | Before     | Now       |        |
| ------------------------------ | ---------: | --------: | -----: |
| follow a write with 1,000 rows | 10,298,035 | 8,328,086 | -19.1% |
| read 1,000 rows                |  6,515,537 | 5,411,715 | -16.9% |
| follow a write with 100 rows   |  1,491,194 | 1,298,961 | -12.9% |
| read the first page of 50      |    463,518 |   408,382 | -11.9% |
| read a late page of 50         |    498,960 |   442,536 | -11.3% |
| read 100 rows with in_array    |  1,055,424 |   942,634 | -10.7% |
| read a row by its key          |     20,448 |    19,136 |  -6.4% |
| upsert a row                   |     28,989 |    27,757 |  -4.2% |
| update a row by its key        |     32,375 |    31,490 |  -2.7% |
| insert a row                   |     33,040 |    32,149 |  -2.7% |

- **Columns by position.** The macro lists the columns in the order of the fields, so their names are not compared for each row.
- **Another hash.** `foldhash` instead of SipHash tells whether the rows changed.
- **The names of tables** are copied once for a transaction, and not for each write.

## The UI thread

The time from the arrival of new rows until the list has them, `cargo run --release -p aratu-db-bench`:

| Rows in the list |   Before |     Now |
| ---------------: | -------: | ------: |
|              100 |   9.7 µs | 10.0 µs |
|            1,000 |  43.0 µs | 10.0 µs |
|           10,000 | 186.9 µs | 10.3 µs |

Most of that time freed the rows of the old list. The thread of the database does it now.

## Against SQL by hand

SQL by hand finds the columns by their names, as before.

|                                   |  By hand | aratu-db | Difference |
| --------------------------------- | -------: | -------: | ---------: |
| Read 10,000 rows                  | 2.817 ms | 2.249 ms |     -20.2% |
| Read the 100 newest of a project  | 37.08 µs | 31.92 µs |     -13.9% |
| Read a row by its key             |  0.58 µs |  0.58 µs |       0.0% |
| Update a row by its key           |  1.04 µs |  1.17 µs |     +12.5% |
| Read 100 rows with `in_array`     | 44.29 µs | 42.79 µs |      -3.4% |
| Insert 10,000 rows                | 13.33 ms | 13.25 ms |      -0.6% |

## What did not help

- **Reading the file through a memory map** (`PRAGMA mmap_size`). Reading took as many instructions and as long as without.

Apple's SQLite calls the system for each page of its cache that a statement gives back. In a query for a single row that is about
40% of the time. We found no setting that turns it off.
