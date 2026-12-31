# Tests

`cargo test --workspace`. Every module with logic has tests, and each test runs by itself, without a window and without a user.

## Where they live

| What is tested                          | Where                                                          |
| --------------------------------------- | -------------------------------------------------------------- |
| A private function                      | the same file, in `mod tests`                                  |
| The public API of a crate               | `tests/<name>/`, one file for each subject, all in one program |
| A mistake that must not compile         | `crates/aratu-db/src/refused.rs`                               |
| A message of a derive macro             | `crates/aratu-db-macros/src/table/tests.rs`                    |
| A migration                             | `crates/aratu-db-core/tests/migration/`, on a real database    |
| The sync                                | `crates/aratu-db/tests/sync/`, with a `TestServer` in memory   |
| The sync with a real server             | `scripts/test_server.py`, on a Mac, with the one of react-native-salve-db |
| What the Studio asks an app             | `crates/aratu-db-studio-client/tests/`, by the messages of its page |
| The program of the Studio               | `crates/aratu-db-studio/tests/studio.rs`, with real sockets     |
| Its page                                | `crates/aratu-db-studio/tests/page/` for what it keeps and its SQL, and `scripts/test_studio.mjs`, which uses it with an app in Chrome |
| A file of an older version              | `crates/aratu-db-engine/tests/files/`, which is never made anew |
| The reload of an app during development | `scripts/test_reload.py`, on Android and in a simulator of iOS  |
| All of it on iOS                        | `scripts/test_ios.py`, inside of the oldest iOS that is there  |

A test uses the public API unless it cannot. A test that knows private parts has to change with them.

## Apps without a window

`aratu::Headless` runs an app and drives it like a user. `App` in `crates/aratu-db/tests/database/app.rs` opens a database in
one, and `app.run(async |db| …)` awaits what is asked of it. Each app has a folder of its own, which is deleted with it.

`settle()` waits for the work of the database, and gives up after a few seconds. A test with a lot of work awaits its last answer
first, as the computer may be busy. No test sleeps.

The clock of the app goes on faster while the computer is busy, so a test does not count what happens in a minute. It measures the
pause between two events, which may be longer than planned, but not shorter. `python3 -B scripts/test_busy.py` runs 24 copies of
each test at once, and is worth it after a change of what threads tell each other.

## The sync

`TestServer` answers in the memory of the test, and `respond_with` takes its place for a server that breaks. `App` syncs by hand,
unless its server has a `When`. `random.rs` lets a phone, a server and a network do anything, with every number of `SEED` and
`SEEDS`, and asks whether both have the same rows in the end. A new kind of trouble belongs there.

## Sessions

`tests/engine/taped.rs` uses an app in real time and replays the recorded session. Both have to show the same, with every number
of `SEED`. What an app gets from the database by a new way belongs in that test.

## How to write one

- **The name is a sentence that states the behavior**, with the words of a user of the crate:
  `an_upsert_restores_a_deleted_row`, not `test_upsert`.
- **Three cases:** what should happen, what should **not**, and the edge.
- **One behavior for each test.** If the name needs an "and", it may be two tests.
- **`expect("a new row")`**, never `unwrap()`: it says what was expected.
- **A bug fix starts with the test that fails.** Run it before the fix, to see that it does.

## Performance is tested with counts, not with a clock

A time depends on the computer. A test says how many rows are read, sent or written, and `performance.md` says how times and
instructions are measured.
