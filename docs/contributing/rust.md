# How we write Rust

As the large projects of the community write it today, and as Aratu does.

## Workspace

- **Dependencies go in one direction.** `architecture.md` has the map.
- **The versions of dependencies are in the root**, in `[workspace.dependencies]`. A crate says `name.workspace = true`.
- **`Cargo.lock` is committed.**
- **A new dependency needs a reason.** It costs time to compile and bytes in every app.
- **Of Aratu, only the crate `aratu`**, and only what its documentation lists. The rest changes in any version.

## Public API

- **`lib.rs` is the facade.** It declares private modules and exports with `pub use`.
- **Names are those of the field**, as in SQL, Drizzle, Diesel or Room, and never metaphors: `filter`, `order_by`, `upsert`.
- **Names follow the [API Guidelines](https://rust-lang.github.io/api-guidelines/naming.html)**: getters without `get_`,
  conversions `as_`, `to_` and `into_`.
- **An app that is written wrong gets a useful error.** Each public trait has `#[diagnostic::on_unimplemented]` with what to write
  instead. A person who has never written Rust has to understand it.
- **A step that is missing has a name that says so.** `run` does not exist for an `UnfilteredUpdate`.
- **`#[must_use]`** on what does nothing by itself, with a message.
- **`#[doc(hidden)]`** on what is only public for the macros.

## Idioms

- **Early return** with `let … else` and `?` instead of nesting.
- **One assignment for each statement.**
- **A new name for a new value**, unless a builder goes on under the same one.
- **Iterator chains up to what fits in one reading.** Past that, a loop or a closure with a name.
- **An `enum` instead of a `bool` parameter** when the call does not say what `true` means.

## Errors

- **`Error` is one enum**, which the engine defines and every crate returns.
- **`unwrap()` nowhere.** `expect("a new row")` says what was expected: in tests, or for what the code itself guarantees.
- **Messages are in English, in lowercase and without a final period.** They say what to do, if there is something to do.
- **A token or a password never gets into a message or a log.**

## `unsafe`

Forbidden in the libraries, each of which says so in its `lib.rs`. SQLite is only reached through `rusqlite`. An app has the
function that `aratu::main!` writes for the system to call, and nothing else.
