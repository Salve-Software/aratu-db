# ADR-0012: Tokens that nobody sees

**Status:** Accepted
**Date:** 2026-12-31
**Version:** 1.0

---

## Context

Most servers want to know who asks. An app gets two tokens as its user signs in: one that counts for minutes, and one that gets
the next. A server often takes the second one only once. Whoever loses it has to sign in again.

## Decision

**The app signs in, and the sync does the rest.** The sign-in of each server is another one, so the app does it with `fetch` and
hands over what it got: `db.sign_in(Tokens::new(…).refresh(…).user(…))`. From then on each request has the token, in the header
and with the word that the server wants.

**The tokens are in the keychain or the key store of the phone**, by `aratu::system::secret`, and never in the database. A copy of
the file has none.

**A token is renewed when the server refuses it**, and not by a clock. It is renewed once for all requests that failed with it,
and they are sent again.

**The whole process has the same tokens.** Android may open an app while its work in the background still runs, on another thread
with signals of its own. If that renews a token, the app would renew it with the one that does not count any more, and its user
would be signed out.

**Only an answer of the server signs somebody out**: 400, 401 or 403 to the request for another token. A network that breaks does
not. `db.sign_in_state()` is `Expired` then, and the rows and the queue stay.

**`sign_out` keeps the rows, and `reset` deletes everything.** An app knows whether the next one may be somebody else.

**No message has a token.** Servers repeat what they got, so what one says is searched for the tokens before it is kept or shown.
A recorded session has neither the tokens nor the header.

## Alternatives Considered

- **A trait for any kind of sign-in.** `OAuth2` with its settings covers those that were asked for. A server with a key that never
  changes needs `Server::header` only, and an `Adapter` can add what it wants to a request.
- **Renewing a minute before the end.** It needs the clock of the phone to be right, and the answer to say when the token ends.
  A refused request costs one more, and is always right.
- **The tokens in the database**, encrypted. The key would have to be kept somewhere, which is what the key store is for.
- **`reset` with each `sign_out`.** What the user wrote without a network would be gone.

## Consequences

- An app that lets somebody else sign in has to call `reset` before, or the changes of the first user are sent with the token of
  the second.
- While nobody is signed in nothing syncs, also no table that everybody may read.
- An app that wants to know that the phone cannot keep a token asks `aratu::system::on_storage_error`.

## Prior Art

- [RFC 6749, section 6](https://www.rfc-editor.org/rfc/rfc6749#section-6): how a token is renewed, which `OAuth2::standard` does.
- [RFC 9700, section 4.14](https://www.rfc-editor.org/rfc/rfc9700#section-4.14): why a refresh token counts once.
- The credentials of `react-native-salve-db`, whose request `OAuth2::new` sends.

## References

- `crates/aratu-db-sync/src/account.rs`, `crates/aratu-db-sync/src/client.rs`
- `crates/aratu-db/tests/sync/account.rs`
