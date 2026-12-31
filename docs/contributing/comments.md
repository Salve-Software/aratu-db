# Comments

**Few, short and in plain English.** The code says what it does. A comment is for what the code cannot say:

| Kind  | Where                                   | What it says                                          |
| ----- | --------------------------------------- | ----------------------------------------------------- |
| `//!` | at the top of a module                  | what is in it, if the name of the file does not say so |
| `///` | above a public item                     | what a caller cannot see in the name and the types    |
| `//`  | above a declaration, rarely             | a why: a bug of a system, or where a number comes from |

- Nothing inside a function, on a field, on a variant or in a test.
- No `///` on a private item. If it cannot be understood without one, its name is wrong.
- `///` has two lines at most, besides an example.
- A file has two `//` at most, or one for each 100 lines.

`scripts/check_source.py` refuses the rest.

## Plain English

Sentences begin with a verb and use the words that the field already has: row, column, index, transaction, scope. No metaphors
and no riddles. Somebody who reads English as a second language has to understand them.

| ❌                                                    | ✅                                             |
| ----------------------------------------------------- | ---------------------------------------------- |
| "What rows have to fulfil, and how that is written."  | "The conditions of a query, as SQL."           |
| "An app gets newer, and its database goes along."     | "Migrates the tables when the database opens." |
| `a_row_is_there_again_once_it_is_written`             | `an_upsert_restores_a_deleted_row`             |

## Where the context goes

| What it is                               | Where it goes          |
| ---------------------------------------- | ---------------------- |
| Why the code is as it is                 | the commit message     |
| A decision with a rejected alternative   | `docs/adrs/`           |
| A convention of the project              | `docs/contributing/`   |
| A number that was measured               | `docs/benchmarks/`     |

**A test is worth more than a comment.** If removing a line breaks something, write the test that fails.
