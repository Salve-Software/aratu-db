# ADR-0009: A queue that triggers fill

**Status:** Accepted
**Date:** 2026-12-31
**Version:** 1.0

---

## Context

What an app writes without a network has to reach the server later: all of it, in order, and also if the app is closed in
between. Some of it is written by typed queries, some by SQL by hand. Each write pays for this, also while nothing is wrong with
the network, so what it costs matters as much as that it works.

## Decision

**Triggers put each write into `_aratu_db_queue`, in the same file and the same transaction.** So SQL by hand is queued too, and
what is undone is not. Only a table that syncs has them.

**The triggers are temporary.** They are made before the first write of a table and are gone with the connection. A file has none
that an older or a newer version of the app would have to know, and an app that only reads does not make them. Without a sync
nothing of it exists.

**A row has one entry, whatever happens to it.** An insert and an update are an insert, and an insert and a deletion are nothing.
The entry keeps its place, so the order is that of the first change.

**An entry says what changed, and not the values.** It has a bit for each column. The values are read from the row when it is
sent, so a text that was typed letter by letter is sent once.

**An entry knows which version of the server was changed**, by its `updated_at`. A session fetches again what it has just sent.
Without this the answer would look like a change of somebody else (ADR-0011).

**What the sync writes is not queued.** A temporary table with one row says who is writing, and each trigger asks it.

**The entries keep their size.** A page of SQLite that is full is split when an entry in it grows. So the names of the changes are
equally long, and a version begins with 2, as SQLite stores a 1 in fewer bytes.

**`temp_store` is `MEMORY`** if a database syncs. Before each statement with a trigger SQLite notes how to undo it, and in a file
that makes the statement three times as long. Its documentation says that the setting does not concern this journal. The code and
the measurement say that it does: 18.7 µs for an insert without it, and 5.4 with it.

## Alternatives Considered

In a program with SQLite alone, in µs for each row, 10,000 rows in a transaction and with `temp_store` in memory. Apple M4, macOS
26.6.2, SQLite 3.55.0, 2026-12-31, the middle one of three runs:

| The queue is filled by                                   | Insert | Update | Delete | Insert alone |
| -------------------------------------------------------- | -----: | -----: | -----: | -----------: |
| nothing                                                  |    2.2 |    3.6 |    2.7 |           34 |
| **triggers in SQL**                                      |    5.4 |    7.7 |    7.9 |           51 |
| triggers that call functions in Rust                     |    5.1 |    7.5 |    8.2 |           52 |
| triggers with a counter for the versions                 |    5.6 |    8.0 |    8.4 |           55 |
| triggers like those of `react-native-salve-db`           |   12.3 |    9.3 |    8.9 |           97 |

- **The typed queries write into the queue.** They do not see what is written by hand, by another trigger or by a cascade.
- **Functions in Rust.** As fast, but a file whose triggers call them cannot be opened with any other program while it syncs.
- **A line for each change**, as a log. It grows with each letter that is typed, and somebody has to put it together again.
- **The [session extension](https://www.sqlite.org/sessionintro.html) of SQLite.** An object of the connection notes the changes,
  and a changeset has to be taken from it. What was not taken is gone if the app ends.
- **Triggers that stay in the file.** Each version of the app would have to replace those of the version before, and a program
  that opens the file without knowing them would fill a queue that nobody sends.

## Consequences

- A write into a table that syncs takes about half as long again: 6.0 µs instead of 3.8 for an insert among 10,000, and 28
  instead of 19 alone ([measurements](../benchmarks/2026-12-31-sync.md)). It is done by the thread of the database.
- A program other than the app writes into the file without the queue knowing.
- A table has 63 bits. From the 63rd column on they share the last one, and are sent together.
- The queue is a table of the app's file, so an app can ask it by SQL. `db.unsent::<Task>()` does.

## Prior Art

- [Triggers](https://www.sqlite.org/lang_createtrigger.html) and
  [statement journals](https://www.sqlite.org/tempfiles.html#statement_journal_files) in the documentation of SQLite.
- [`react-native-salve-db`](https://github.com/Salve-Software/react-native-salve-db), whose queue is filled by triggers with the
  whole row as JSON.
- [PowerSync](https://docs.powersync.com/architecture/client-architecture), which also puts each write of an app into a queue in
  the same database.

## References

- `crates/aratu-db-core/src/sync/queue.rs`, `crates/aratu-db-core/src/sync/triggers.rs`
- `crates/aratu-db-engine/src/store.rs`: `before_first_write`
