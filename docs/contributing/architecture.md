# Architecture

A database for apps made with Aratu. Its main boundary: **the engine runs SQL and knows no tables, and the core knows tables and
runs no SQL.** The crate that apps use joins the two.

```
app → aratu-db → aratu-db-engine → aratu, SQLite
               → aratu-db-core
               → aratu-db-macros
```

| Crate             | Contents                                                        | Depends on           |
| ----------------- | --------------------------------------------------------------- | -------------------- |
| `aratu-db-engine` | SQLite on its own thread, live queries, pages, SQL by hand      | aratu, rusqlite      |
| `aratu-db-core`   | the declaration of tables, migrations, and queries as SQL       | nothing              |
| `aratu-db-macros` | `#[derive(Table)]`, `#[derive(Row)]` and `#[derive(ColumnEnum)]` | syn, quote           |
| `aratu-db`        | the typed API, which is all that an app depends on              | all of these         |
| `bench/`          | the measurements                                                | aratu-db             |
| `examples/`       | apps that show how the parts fit together, and are used in tests | aratu, aratu-db      |

## Where code goes

- What needs a connection to SQLite → `aratu-db-engine`
- What decides which SQL to run → `aratu-db-core`. It needs neither an app nor a database, so its tests are quick
- A mistake that can be found while the app compiles → `aratu-db-macros`, or a type in `aratu-db`
- A measurement → `bench/`, and its numbers in `docs/benchmarks/`

## Invariants

**Threads**

- Nothing waits for SQLite on the UI thread, except for the first rows of a live query, and then for a frame at most (ADR-0001).
- Each file has one thread, which runs the jobs in the order in which they were requested (ADR-0001).
- Rows are read into the structs of the app on the thread of the database. The UI thread only gets them.
- What a list has loaded stays: a write neither takes it back to its first page, nor takes away what the user looks at (ADR-0006).

**Data**

- Values are parameters. No value of an app or of its user becomes part of the SQL.
- A deleted row stays, with a `deleted_at`. No typed query finds it (ADR-0003), and each index tells which they are (ADR-0007).
- A migration changes everything or nothing, and never deletes a column (ADR-0003).
- A file of `aratu::database` opens with the same rows (ADR-0001).

**API**

- An app depends on `aratu-db` alone. Names of other crates do not appear in its code.
- What can be checked by the compiler is checked by the compiler, with a message that says what to write instead.
- An app does not pay for a feature that it does not use.
