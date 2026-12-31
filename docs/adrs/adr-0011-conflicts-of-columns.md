# ADR-0011: Conflicts of columns

**Status:** Accepted
**Date:** 2026-12-31
**Version:** 1.0

---

## Context

A row is changed on a phone without a network, and by somebody else on the server. When the two meet, no rule is right for every
table: the later note is mostly the wanted one, but a price is what the server says.

## Decision

**A table that syncs says who wins**, or it does not compile: `last_write_wins(Task::updated_at)`, `server_wins()` or
`client_wins()`.

**Only what both sides changed is a conflict, and only in that column.** If one renamed a task and the other finished it, it is
renamed and finished. The rule decides for a column that both changed to something else.

**What the server only repeats is no change.** A session fetches the rows that it has just sent, and the user may have gone on
meanwhile. So an entry of the queue knows the date of the version that was changed, and a row with this date is the old one. An
answer to a request is compared with what was sent. What the user did last stays in both cases, whoever wins by the rule.

**The clock of the phone is corrected.** The later write wins, and phones are often wrong. Each answer has the time of the
server in its `Date`, and the difference is added before two dates are compared. Below two seconds it is left out, as the header
has whole seconds. If both dates are the same, the change of the user stays.

**What loses is kept**, with both versions, in `_aratu_db_discarded`. `db.discarded::<Task>()` shows it, and `db.bring_back`
writes it again. The last 1,000 are there. A row of the server that does not fit into its table is there too, with the reason,
and does not hold up the others.

**A deletion is a write.** By `last_write_wins` a task that was changed after somebody else deleted it is made again, and one that
was deleted after a change is gone. The server tells when by `deletedAt`.

## Alternatives Considered

- **The rule for the whole row**, as in `react-native-salve-db`. The change of one of the two is lost although they do not
  contradict each other.
- **A rule for each column.** Nothing needs it so far, and it could be added.
- **Asking the app**, by a function that gets both versions. It would run in the middle of a transaction on the thread of the
  database. What it would do can be done later with `db.discarded`.
- **CRDTs**, which need a server that keeps them. An `Adapter` could store one in a column.
- **The versions of the server**, as `ETag` and `If-Match`. Few of the servers in question have them.
- **Trusting the clock of the phone.** One that is ten minutes ahead would win for ten minutes.

## Consequences

- A table without an `#[column(updated_at)]` has no date to know a version by. There the rule also decides about a row that only
  comes back, so by `server_wins` a change that is made while a session runs can be undone. It is kept in `db.discarded`.
- Two changes that only make sense together, as a currency and a price, can come from two people. Such a pair belongs into one
  column, or the table says `whole_rows()`, by which each update has all of them.
- An entry has up to 25 bytes more for the date. It costs no more than the measurement varies, 1.4% of an update.

## Prior Art

- [Conflicts in Figma](https://www.figma.com/blog/how-figmas-multiplayer-technology-works/): the last write wins for each
  property of an object, and not for the object.
- [WatermelonDB](https://watermelondb.dev/docs/Implementation/SyncImpl), where the app wins in the columns that it changed, and
  the server in the others.
- `react-native-salve-db`, from which the three rules and their names are.

## References

- `crates/aratu-db-sync/src/merge.rs`, `crates/aratu-db-sync/src/meeting.rs`, `crates/aratu-db-sync/src/rule.rs`
- `crates/aratu-db/tests/sync/conflicts.rs`, `crates/aratu-db/tests/sync/echoes.rs`
