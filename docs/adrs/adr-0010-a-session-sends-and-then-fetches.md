# ADR-0010: A session sends, and then fetches

**Status:** Accepted
**Date:** 2026-12-31
**Version:** 1.0

---

## Context

The rows of an app and those of its server have to become the same, over a network that breaks at any moment, with servers that
nobody can change for this. A row that was made offline must not be there twice, and nothing may get lost without a word.

## Decision

**A session sends the queue, and then fetches what changed.** So the server knows what the user did before it tells what it has.
Each answer is kept in the transaction in which the next change is read. If the app ends in between, at most one request is sent
again.

**How a server talks is an `Adapter`.** `Rest` is the first, with the requests of `react-native-salve-db`, and an app writes its
own for any other server. The queue, the retries, the keys and the conflicts are around it, and are the same for all.

**A new row goes after the new rows that it refers to**, as the server has to know their keys. Rows that refer to each other in a
circle are sent with `null` at that place, and completed by a second request.

**The key of the server replaces that of the app**, also in the rows that refer to it. `new_key()` makes one that no other phone
has: a UUID for a text, and a number below zero for a server that counts.

**A row is still found by the key that it had before.** It gets the one of the server a second after it was made, and by then
its screen is open. So a typed statement marks its keys, as `?@2` for those of the third table, and the engine gives SQLite the
key that counts now. An open screen shows its row, changes it, and adds others that refer to it. If a new row has got such a key
again, it is the key of the new row. The last 1,000 are kept in the file, for a screen that the phone restores.

**A new row that is sent again has the same `Idempotency-Key`**, with the phone, the row and the time. A server that knows the
header does not make it twice. One that does not can take the key of the app instead, by `with_keys()`.

**An update has only the columns that changed**, so two people can change two columns of a row.

**A page ends at the date of its last row, and the next one begins a millisecond before it.** If all rows of a page have the same
date, a longer page gets past them. The last page of a session is read again the next time as far back as ten seconds: a server
notes the date of a row before others can see it, so a row may be there later than another with a later date.

**No answer comes from what the phone has kept of an earlier one.** A server that allows it to be kept for ten minutes would hide
the new rows of that time.

**Who has the problem decides what happens:**

| The answer                                           | What happens                                                              |
| ---------------------------------------------------- | ------------------------------------------------------------------------- |
| none, or 408, 425, 429, 502, 503, 504                | the request is tried three times, then the session ends                   |
| 401                                                  | the token is renewed once ([ADR-0012](adr-0012-tokens-that-nobody-sees.md)), then the session ends |
| 500                                                  | the next row is sent, and the session ends after three in a row           |
| 404 for an update                                    | the rule of the table decides, as the server has deleted the row          |
| any other                                            | the row stays in the queue with the reason, and the others go on          |

What was refused is tried again after 1, 4 and 16 minutes, up to a day, and at once if somebody asks for it. A session that could
not reach the server is tried again after a minute, up to an hour. A row with which three sessions ended goes last from then on.

**A sync begins by itself**: as the app opens or comes back, as the network does, a second after a write, and when a screen reads
a table that was not fetched for a minute. What is asked for while a session runs is done by the next one, all of it together.
Each of these can be turned off by `When`.

**In the background a session ends after 18 seconds.** The systems end an app after 25, and the next session goes on from there.

## Alternatives Considered

- **Fetching first.** The rows of the server would meet changes that it could have known already, and more of them would be a
  conflict.
- **One request for many changes.** It needs a server that offers it, and tells of each row what became of it. An `Adapter` can
  do it later without another queue.
- **Sending several rows at the same time.** The order would get lost. A row takes 0.3 ms here, and the network the rest.
- **The time of the phone as the position.** A phone whose clock is wrong would miss rows. The date is always one of the server.
- **Reading the last page again as far as it goes.** An import that wrote 10,000 rows in a second would be read again by every
  session. It is a page at most.
- **A connection that stays open**, by which the server tells of changes. Few servers have one, and a phone closes it with the
  app. It could begin a session, as a push does.
- **Ending the session at the first row that is refused.** One wrong row would hold up all the others for ever.
- **Keeping the key of the app, and that of the server beside it.** Nothing would change on the phone that made a row. But a
  link, a push and another request have the key of the server, and that phone alone would not know it.
- **Looking up a replaced key in the SQL.** A table that the statement reads took 5,600 instructions for each key, which is 10% of
  an update, and a function that SQLite calls 1,500. Before the statement runs it takes about 500, and nothing at all in an app
  without a sync.

## Consequences

- A session needs one request for each table, also if nothing is new. Four of them are on their way at the same time: with 20
  tables and a server that takes 50 ms it is done after 265 ms ([measurements](../benchmarks/2026-12-31-sync.md)).
- A server has to give its rows in the order of their dates, and to keep the deleted ones with a date for as long as a phone may
  be away. What it deletes without a trace stays on the phones.
- A server without `Idempotency-Key` that also gives the keys can get a new row twice, if its answer is lost on the way.
- The rows of the last ten seconds are fetched again. They are not written if nothing about them is new.
- A row of a list whose key changes is another row for `list_of`, so a field in it loses the focus. An app that makes its keys
  itself, with `with_keys()`, has none of this. A new server should take them.

## Prior Art

- The [contract](https://github.com/Salve-Software/react-native-salve-db/blob/main/docs/sync-rest-contract.md) of
  `react-native-salve-db`, which `Rest` speaks, and its reference server, against which it is tested.
- [`Idempotency-Key`](https://datatracker.ietf.org/doc/draft-ietf-httpapi-idempotency-key-header/), a draft of the IETF.
- [UUID of the seventh version](https://www.rfc-editor.org/rfc/rfc9562#name-uuid-version-7), RFC 9562.
- [Replication](https://docs.couchdb.org/en/stable/replication/protocol.html) of CouchDB, whose position is a number of the
  server, which an `Adapter` can use as well.

## References

- `crates/aratu-db-sync/src/session.rs`, `crates/aratu-db-sync/src/outbox.rs`, `crates/aratu-db-sync/src/rest.rs`
- `crates/aratu-db/tests/sync/trouble.rs`, `crates/aratu-db/tests/sync/random.rs`
