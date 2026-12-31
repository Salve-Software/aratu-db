# Checks, lints and formatting

```sh
sh scripts/check.sh            # everything
sh scripts/check.sh --lint     # everything but the tests
sh scripts/check.sh source     # one part, as the CI runs them side by side: the script lists them
```

**Run it before each commit that touches code.** The goal is zero errors and zero warnings.

| Part           | What it refuses                                                                    |
| -------------- | ---------------------------------------------------------------------------------- |
| `source`       | what rustfmt would change, what breaks `structure.md` and `comments.md`, and links in the documentation that lead nowhere |
| `lint`         | the lints below, on this computer                                                  |
| `lint-ios`, `lint-android`, `lint-linux` | the same for another platform, if its target is installed |
| `test`         | see `tests.md`                                                                     |
| `page`         | what the page of the Studio keeps and its SQL, if there is Node 22                  |
| `studio`       | the page with a real app, on a Mac with Chrome. Port 7377 has to be free           |
| `docs`         | a warning of `cargo doc`                                                           |

## Lints

They are in `[workspace.lints]` in the root `Cargo.toml`, and every crate inherits them. No crate has lints of its own.

- **`clippy::pedantic`.** The ones that are off are listed there. Turn another one off only if it flags correct code more often
  than wrong code.
- **`unsafe_code = "deny"`**, and `forbid` in the libraries. An app needs what `aratu::main!` writes for Android.
- **`unreachable_pub`**: what another crate cannot reach is not `pub`.

## Leaving a lint out

Only with `#[expect(lint, reason = "…")]`, in the smallest scope. `expect` warns when it is no longer needed, and `allow` stays
forever. A change of many files for a new lint is a commit of its own, `style: …`.

## Commits

`git config core.hooksPath .githooks` turns on two hooks. One runs `source` before each commit, and the other refuses a message
that is not a Conventional Commit or whose subject has more than 50 characters.
