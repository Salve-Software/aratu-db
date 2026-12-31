# ADR-0001: SQLite on its own thread, with live queries

**Status:** Accepted
**Date:** 2026-12-30
**Version:** 1.0

---

## Context

An app that works offline keeps its data on the phone and shows lists of it. Reading and writing on the UI thread drops frames,
and after each write somebody has to remember which lists to read again.

Aratu had a module for this, `aratu::database`. With `aratu-db` an app would have two, so Aratu 0.2.0 removes its own. This
crate took over the code from Aratu at `d87c141`, and the decisions of its ADR-0071 that are repeated here.

## Decision

**A crate of its own, `aratu-db-engine`.** It runs SQL and knows nothing of typed tables, which `aratu-db` builds on top. Its
API is that of `aratu::database`, and an app moves over by writing `aratu_db::database` instead.

**One thread for each file.** `Database` puts jobs in a queue, which run in the order in which they were requested. `execute`,
`query` and `transaction` return futures, and run even if nobody awaits them. The journal is WAL with `synchronous=NORMAL`, so
a write does not wait for the disk.

**A query can be a signal.** `live` returns the rows as a `Live<T>`, which follows the tables and the signals of its parameters.
The statement can follow signals too, with `live_with`.

**SQLite tells which tables a statement uses.** It calls its authorizer for each of them while it prepares the statement, also
for triggers, views and cascades. After a burst of writes of up to 8 ms, the live queries that read a changed table run again,
once. `on_change` passes the names of those tables on.

**Equal rows are not sent.** The rows are hashed while they are read, and the signal only changes when the hash does.

**The first rows are in the first frame.** `live` waits up to 12 ms for them, about a frame, and up to 100 ms while the app
opens, as the user still sees the launch screen then.

**A file that is open is shared.** Opening it again returns the same database, so every live query follows every write. In Aratu
this needed the feature `hosted`.

**Migrations run without foreign keys**, as SQLite recommends. `DROP TABLE` deletes the rows first, and with them those that
refer to them. The bundled SQLite has foreign keys on by default and Apple's has not, so a migration that creates a parent
table again used to delete its children on Android only.

**A reloaded app keeps its data.** `aratu run` loads the new version of an app beside the old one, and each has its own copy of
SQLite. The locks of SQLite do not work between two copies in one process. So in a debug build the copies take turns with a file
lock, once for each burst, and the journal is `DELETE` instead of WAL: the copy that closes first would delete the `-wal` that
the other one still writes to. This was only needed on Android as long as apps for Apple's platforms had the SQLite of the
system, until ADR-0008. A test with `Headless` has the WAL of a shipped app, as nothing takes its place while it runs.

**Only a shipped app waits for the disk.** In a debug build `synchronous` is `OFF`. Its file can be damaged if the power fails,
but not if the app ends.

| With the settings of a debug build                     | It waits | It does not |
| ------------------------------------------------------ | -------: | ----------: |
| A write with `DELETE`, in an emulator with Android 17  |  6.72 ms |     0.03 ms |
| The tests of an app, which open 151 files, macOS 26.6  |    2.5 s |       0.8 s |

On an Apple M4 with SQLite 3.55.0, 2026-12-31, the middle one of three runs or more. In a shipped app that write takes 0.005 ms:
with a WAL only a checkpoint waits for the disk.

## Alternatives Considered

- **To keep it in the main crate.** The typed tables and the sync only need its public API, and the boundary keeps it so.
- **`sqlite3_update_hook`.** It reports neither a `DELETE` without `WHERE` nor which tables a query reads.
- **Comparing rows as values.** Every struct would need `PartialEq`, and the last rows a copy.
- **Several connections.** WAL allows reads during a write. Nothing measured needs it yet.
- **`DELETE` without taking turns.** It is enough if one version writes after the other. On an emulator with Android 17, five
  reloads of an app that never stops writing damaged its file. With both measures no confirmed write was lost.
- **WAL, taking turns, and never closing the old connection.** No write was lost either. Each reload left a connection open, and
  the engine needed a function that Aratu hides from its documentation.
- **Tests with `DELETE`.** They are 1 ms quicker for each file that they open. But an app that copies its file without the `-wal`
  would pass them, and lose rows once it is shipped.

## Consequences

- A write reaches a live list of 100 rows in 25 µs. The UI thread takes 10 µs of it, for a list of any length, as the thread of
  the database also frees the old rows. See [the measurements](../benchmarks/2026-12-30-faster-reads.md).
- SQLite adds about 1 MB to an app, by the measurements of ADR-0071.
- A live query runs as a whole after every write to its tables. Long lists need pages.
- A slow statement delays those after it.
- During development there is one more file beside each database, and a phone whose power fails can damage them.
- The engine only calls what Aratu promises to keep. The wait for the first rows is its `FirstAnswer`, and `is_taped` tells
  that a session is recorded, for which each job runs alone.

## Prior Art

- ADR-0071 of [Aratu](https://github.com/Salve-Software/aratu), where this began.
- [Compile-time authorization callbacks](https://www.sqlite.org/c3ref/set_authorizer.html) of SQLite. They are made to refuse
  statements; here they tell which tables a statement uses.
- [How to corrupt an SQLite database file](https://www.sqlite.org/howtocorrupt.html), "Multiple copies of SQLite linked into the
  same application": why two copies cannot share a file.

## References

- `crates/aratu-db-engine/`, `scripts/test_reload.py`
