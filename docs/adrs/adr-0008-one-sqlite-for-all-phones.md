# ADR-0008: One SQLite for all phones

**Status:** Accepted
**Date:** 2026-12-30
**Version:** 1.0

---

## Context

An app for Android had the SQLite that is built into it, and one for iOS and macOS that of the system, which adds nothing to its
size. Which one that is depends on the phone: 3.39.0 on iOS 16.0, which is the oldest that Aratu supports, and 3.43.2 on iOS
18.3.

From version 0.41 on, `rusqlite` needs SQLite 3.45.3. The callback that tells the engine which tables a statement reads calls
`sqlite3_set_clientdata` there, which is from 3.44. So **on iOS 18.3 an app ended as soon as it opened a database**. No test saw
that, as they ran on a Mac with macOS 26 and on Linux. The module that Aratu had until its version 0.1.2 has the same defect.

## Decision

**SQLite is built into each app, on every platform.** What is tested on a Mac is what runs on a phone, and a correction of
SQLite reaches all phones with the next version of the app.

**A checkpoint waits until the disk has it**, by `PRAGMA checkpoint_fullfsync`. Apple's own SQLite does so without being asked,
and another one does not. Without it the disk may write in another order, and a file can be damaged when the power fails.

**While an app is developed, the versions of a reload take turns on Apple's platforms too** (ADR-0001). Each has its own copy of
SQLite now.

**The tests run inside of iOS as well**, with `scripts/test_ios.py`: every week, and before a version.

## Alternatives Considered

- **`rusqlite` 0.40, the last one for an older SQLite.** It worked on iOS 18.3, at no cost. But it brings SQLite 3.53.2 for
  Android, which has a known defect ([RUSTSEC-2026-0459](https://rustsec.org/advisories/RUSTSEC-2026-0459)), and it gets no
  other.
- **The newest `rusqlite` without that callback.** `EXPLAIN` tells which tables a statement reads too, but SQLite says that no
  app should rely on what it prints. Calling the function of SQLite by hand needs `unsafe`, and `rusqlite` does not support a
  SQLite this old, so another function could be missing in any of its versions.
- **Only iOS with a new SQLite.** That leaves out the phones that most people have.

## Consequences

- An app for iOS or macOS is larger. The program of `bench/` has 4.4 MB instead of 3.4, and 0.5 MB more to download, if SQLite
  is built as Aratu's tool does it for Android. Without its options it is 1.7 MB and 0.9 MB more.
- Most of it gets faster. In instructions, on an M4: to read a row by its key takes 38% less, a page of 50 rows 23% less, and
  all cases of `scripts/cost.py` together 11% less. To insert a row takes 6% more and to open a file 28% more, which is not to
  be seen in the time that they take.
- SQL by hand can use what SQLite 3.55 has, on every phone.
- The first build of an app for iOS or macOS compiles SQLite too, as one for Android does.
- All tests pass inside of iOS 18.3 and 27.0. There was no iOS 16 or 17 to try. An app that never stops writing lost no row in
  five reloads, neither on iOS nor on Android.

## Prior Art

- [Which SQLite each iOS has](https://github.com/yapstudios/YapDatabase/wiki/SQLite-version-(bundled-with-OS)), as users of
  YapDatabase saw it.
- [`rusqlite` 0.44](https://github.com/rusqlite/rusqlite/tree/v0.44.0#readme) says which SQLite it needs.
- [`PRAGMA checkpoint_fullfsync`](https://www.sqlite.org/pragma.html#pragma_checkpoint_fullfsync).
- [`BundledSQLiteDriver`](https://developer.android.com/kotlin/multiplatform/sqlite) of Android's own libraries: the same
  decision, for the same reason.

## References

- `crates/aratu-db-engine/Cargo.toml`, `crates/aratu-db-engine/src/{store,turns}.rs`, `scripts/test_ios.py`
