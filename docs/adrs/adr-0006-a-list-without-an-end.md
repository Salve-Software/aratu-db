# ADR-0006: A list without an end

**Status:** Accepted
**Date:** 2026-12-30
**Version:** 1.0

---

## Context

An app with 100,000 tasks shows them in one list, of which a person sees ten at a time. A live query reads all of its rows, and
again after each write. A list with pages reads the next rows when they are needed, but then somebody has to put the pages
together, keep them up to date, and keep the place in the list while a sync writes above it.

## Decision

**The thread of the database knows what is loaded.** `pages(30)` returns a `Pages`, which is a `Live` that asks for more rows. A
page begins after the last row by its key, so a late one costs as much as an early one. After a write one statement reads the
loaded rows again, and stops at the first row that is not needed.

**At its start a list keeps its number of rows, and once it is scrolled its last row.** New rows push others out at the end while
the list is at its start, so a sync that brings 10,000 rows does not load them. Farther down nothing is taken away from under
the eyes of the user, however many rows come above. A list tells which of the two it is by `near_start`.

**Whether a row is past the end is decided in Rust**, by comparing it with the last one as SQLite sorts. The statement needs no
second condition, and no other statement has to ask whether there is a next page. A test compares it with SQLite itself.

**A page is added, and after a write the whole list is exchanged.** The UI thread does neither row by row.

**`infinite_list` asks for the next page 800 points before the end.** It asks once the list has placed its rows: `near_end` is
also told with the old ones, and each page would bring one more that nobody needs.

**Another query shows its first rows.** Who has scrolled and then searches for a word would look at the middle of what was
found. `infinite_list` goes to its start once the first page of another query is there. For this it binds the position of the
list, so an app that binds one of its own does it by itself.

**A query with a `limit` has no pages.** It has another type, and the compiler says so.

## Alternatives Considered

- **A live query whose `LIMIT` grows.** The next page reads all pages before it again: 5.3 ms after 9,500 rows, and 37 µs here
  ([the measurements](../benchmarks/2026-12-30-pages.md)).
- **`OFFSET`, a statement for each page.** A row that is inserted meanwhile shows twice, and a deleted one hides another.
- **Always keeping the number of rows**, as `react-native-salve-db` does. Who has scrolled loses what they look at when a sync
  brings more rows above it than are loaded.
- **Always keeping the last row.** A first sync loads the whole table into a list that shows its ten newest rows.
- **Sending only what changed.** The UI thread would move the rows of the list by itself, which takes longer the more there are.
  To exchange the list takes about 10 µs for any number.
- **The end as a condition in the SQL.** With `NULL` in the order that is up to two statements for the rows before the end, and
  another one for those after it.
- **Noting the place of each row that is read.** It made a write 2% dearer with 1,000 rows. If there is a next page it is known
  beforehand which row will be the last, so only a list that ends does it.

## Consequences

- After a write a list costs as much as a live query with the rows that it has loaded: 0.7% more in instructions for 1,000.
- Loaded rows stay until the scope of the list ends, also those far above. Nothing measured needs it otherwise yet.
- A `list_of` finds its place again if it moved by up to 512 rows. A single write that puts more above it moves the list.
- An order without an index sorts all rows after each write. A development build says which index is missing.
- The next page takes one frame more than it would have to, as it waits for the rows to be placed.

## Prior Art

- [Scrolling window queries](https://www.sqlite.org/rowvalue.html#scrolling_window_queries) in the documentation of SQLite: how a
  comparison of rows finds the next page, and why `OFFSET` takes longer the farther it goes.
- [We need tool support for keyset pagination](https://use-the-index-luke.com/no-offset), Markus Winand.
- [Infinite queries](https://tanstack.com/query/latest/docs/framework/react/guides/infinite-queries) of TanStack Query, from
  which the names are, as in `react-native-salve-db`. It fetches each page again, one after the other.
- [`PagingConfig`](https://developer.android.com/reference/kotlin/androidx/paging/PagingConfig) of Android has a `maxSize`, past
  which pages are dropped. That is what this would need if the memory of a long list became a problem.

## References

- `crates/aratu-db-engine/src/pages/`, `crates/aratu-db-engine/src/position.rs`
- `crates/aratu-db/src/select/pages.rs`, `crates/aratu-db/src/infinite_list.rs`
