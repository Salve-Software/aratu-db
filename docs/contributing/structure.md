# Structure of the code

Files that can be read in one go, and modules that say where things live. `scripts/check_source.py` refuses what breaks these
limits.

## Files

- **At most 800 lines**, tests included. Past 400, look for the second subject.
- **One concept for each file**, which its name states. No `utils`, `helpers`, `common` or `misc`.
- **Children go in a folder next to the module**: `select.rs` and `select/after.rs`. No `mod.rs`.
- **The same order in every file:** types, public functions, `impl` blocks, private functions, tests.
- **The page of the Studio** has the same limits: one component or one subject for each file of `page/`, in lines of 130
  characters at most. What others wrote is in `page/library/`, as it came.

## Functions

- **At most 100 lines** (`clippy::too_many_lines`), and most have fewer than 30.
- A function with stages is several functions. If a blank line separates two steps, name them.
- The same few lines a third time become a function.

## Modules and visibility

- **`pub use` only in `lib.rs`**, which has no logic.
- **No `pub(crate) use`.** Call through the module, which says where things live.
- **The narrowest visibility that compiles:** private, `pub(super)`, `pub(crate)`, `pub`. No `pub(in path)`.
- **Imports in three groups:** `std`, other crates, this crate. No `use super::*` outside of tests.

## Moving code

- A commit that moves code changes no behavior, and a commit that changes behavior moves no code.
