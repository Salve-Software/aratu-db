# A table of 100,000 rows

What an app does in a table of 10,000 notes, and in one that is ten times larger. Their keys are texts of 32 letters, as in an
app that syncs, and there are three indexes. Apple M4, macOS 26.6.2, SQLite 3.55.0, Rust 1.95.0, Aratu 0.2.0, built like the
release of an app, 2026-12-31.

`cargo run --release -p aratu-db-bench sizes`, the middle one of three runs:

|                                                |    10,000 |   100,000 |
| ---------------------------------------------- | --------: | --------: |
| Open the file and show the first page          |    350 µs |    300 µs |
| Load the next page of 50                       |     45 µs |     82 µs |
| Change a row, until a list shows it            |     56 µs |     58 µs |
| Insert a row                                   |     24 µs |     28 µs |
| Delete a row                                   |     21 µs |     21 µs |
| Read a row by its key                          |    0.7 µs |    0.8 µs |
| Read the 50 newest rows of a project           |     19 µs |     21 µs |
| Count the rows of a project                    |     10 µs |     89 µs |
| Count the rows that are not done               |   0.13 ms |   1.48 ms |
| Count all rows                                 |   0.15 ms |   1.74 ms |
| Look for a word in a text of the index         |   0.38 ms |   5.27 ms |
| Look for a word in another text                |   1.87 ms |  75.59 ms |

- **What a list does costs the same.** To open a file took between 290 and 460 µs with either size. The next page takes longer
  because its rows are farther apart in a larger file, and fewer of them are in the cache of SQLite.
- **A count grows with the rows that it counts**, and is made again after each write. It reads the index alone.
- **A search grows with the table.** The word of these two is in no row, so all of them are looked at, from the newest to the
  oldest. An index of the order and the text, `index = [updated_at, title]`, makes this fourteen times faster.

All of it runs on the thread of the database. The UI thread waits for none of it, except for the first rows of a list.

## Before the indexes had `deleted_at`

Two programs in turns, a day earlier and with the SQLite of macOS, 3.51.0. [ADR-0007](../adrs/adr-0007-what-an-index-holds.md)
says why they have it now.

| In 100,000 rows                                |   Before |    After |
| ---------------------------------------------- | -------: | -------: |
| Count the rows that are not done               | 52.54 ms |  1.25 ms |
| Count the rows of a project                    |  4.59 ms |  0.09 ms |
| Count all rows                                 |  3.83 ms |  1.42 ms |
| Read the 50 newest rows of a project           |    31 µs |    24 µs |
| Look for a word in a text of the index         |  4.24 ms |  4.57 ms |
| Insert a row                                   |    29 µs |    30 µs |
| Delete a row                                   |    22 µs |    21 µs |

In instructions, which are more exact, an insert into a table with two indexes and a number as its key costs 3.5% more, and an
update 5%.

## What was not measured

A phone. Its processor and its disk are slower than those of a Mac, by a factor that we do not know yet.
