# Contributing to aratu-db

aratu-db is in development, and its API still changes. Problems, questions and patches are welcome.

## Before a large change

Open an issue first, and say what you want to do and why. A change that chooses between approaches needs a decision record in
[`docs/adrs/`](docs/adrs), and it is quicker to agree on that before the code is written.

## Building and checking

You need stable Rust, 1.95 or newer. The Android NDK and the targets of the phones are only needed for their lints.

```sh
cargo test --workspace                # the tests, on a real database and without a window
sh scripts/check.sh                   # everything: format, structure, lints for each platform, tests, documentation
sh scripts/check.sh --lint            # everything but the tests
git config core.hooksPath .githooks   # checks each commit before it is made
```

`scripts/check.sh` has to pass before a change goes in.

## How the code is written

|                                                         |                                                             |
| ------------------------------------------------------- | ----------------------------------------------------------- |
| [`architecture.md`](docs/contributing/architecture.md)  | the crates, what depends on what, and what always holds     |
| [`rust.md`](docs/contributing/rust.md)                  | how Rust is written here, and how an API is designed        |
| [`structure.md`](docs/contributing/structure.md)        | how large files and functions may be, and where things live |
| [`comments.md`](docs/contributing/comments.md)          | few comments, in plain English                              |
| [`lint.md`](docs/contributing/lint.md)                  | the checks, and how to leave a lint out                     |
| [`tests.md`](docs/contributing/tests.md)                | where tests live, and how they are named                    |
| [`performance.md`](docs/contributing/performance.md)    | what may run on the UI thread, and how a cost is measured   |
| [`adr.md`](docs/contributing/adr.md)                    | when and how a decision is recorded                         |
| [`releases.md`](docs/contributing/releases.md)          | how a version is made of the commits                        |

## Commits and pull requests

- Pull requests go into `develop`. `main` has the last version.
- Branches are named after what they do: `feat/live-pages`, `fix/reload-journal`.
- [Conventional Commits](https://www.conventionalcommits.org), as in `fix(engine): migrate without foreign keys`. The subject has
  at most 50 characters and begins with a verb. The body says why.
- One subject for each commit. Each one compiles and passes the tests of the crates that it changes.
- A bug fix begins with a test that fails.
- A change of code that runs often comes with its numbers, before and after.
- A pull request is merged with a merge commit, never squashed, so that each commit stays.
- Everything is in English.

## Reporting a problem

Say which versions of aratu-db and of the system you use, what you did, what you expected and what happened. The smallest code
that shows it helps most: a test with `Headless` runs on any computer.
