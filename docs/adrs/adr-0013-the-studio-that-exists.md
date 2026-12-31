# ADR-0013: The Studio that exists

**Status:** Accepted. That there is no page of our own is superseded by ADR-0014
**Date:** 2026-12-31
**Version:** 1.0

---

## Context

While an app is developed somebody wants to see its rows, and to change one without a screen for it. `react-native-salve-db` has a
Studio for that: a program on the computer with a page in the browser, to which the app connects by a WebSocket on port 7377.

## Decision

**An app speaks the protocol of that Studio**, so the published one opens it without a change. The app connects, says who it is,
answers the commands of the page and tells which tables were written. There is one page to maintain, for both libraries.

**It is a crate of its own, behind the feature `studio`, and empty in a release build.** The feature may stay on: the crate begins
with `#![cfg(debug_assertions)]`. The release of an app has the same size with and without it, and none of its texts.

**An app connects by itself**, and tries again every two seconds until the Studio runs. In a test it does not. An emulator of
Android calls the computer `10.0.2.2`, so the app tries that after `localhost`. A phone needs the address of the computer, which
`ARATU_DB_STUDIO` gives as the app is built.

**The thread of the database does the work.** It runs a command and writes the answer as text, with 1,000 rows at most. The UI
thread passes the text on, which took it 4 µs for each burst of writes in a debug build.

**What is typed has to fit the column.** The page sends a text for every value, and SQLite would write `yes` into a column of
numbers. The app could not read the row any more. So the text is read by the type that the app declares, and the page shows what
is expected. An empty text is `NULL` where the column takes it.

**A change is one of the app.** It sets `updated_at`, a new row gets its key, and in a table that syncs it waits for the server.

## Alternatives Considered

- **A Studio of our own.** It would be the same page again.
- **Refusing a release build with the feature**, by an error of the compiler. Everybody would have to turn it off for each release
  and on again.
- **A server in the app**, to which the page connects. A phone would open a port, and a browser could not find it.
- **Opening the file with another program.** Android and iOS keep it where no other program can read it, and an app in development
  has it open.

## Consequences

- The app needs a network, which it asks for in its `Cargo.toml` on Android.
- `execute` runs in a transaction, so `VACUUM` and `BEGIN` are refused.
- A message of the Studio is in the session that `aratu run` records.
- What the protocol lacks, as the names of the columns of a query without rows, is lacking here too.

## Prior Art

- [`@salve-software/salve-db-studio`](https://www.npmjs.com/package/@salve-software/salve-db-studio), whose messages these are.
- [Addresses in the emulator](https://developer.android.com/studio/run/emulator-networking-address) of Android, one of which is
  the computer.

## References

- `crates/aratu-db-studio-client/`
- `scripts/test_salve_studio.mjs`, which lets the published Studio look into an app
