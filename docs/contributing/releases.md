# How a version is made

By merging. Nobody chooses a number: it follows from what the commits say of themselves.

| Branch           | Has                         | Makes                            |
| ---------------- | --------------------------- | -------------------------------- |
| `develop`        | all work                    | nothing                          |
| `release/v0.2.0` | what goes into that version | a beta with each push, `0.2.0-beta.1` |
| `main`           | the last version            | the version, `0.2.0`             |

## What a commit has to say

| Commit                                          | After `0.2.3` | From 1.0 on, after `1.2.3` |
| ----------------------------------------------- | ------------- | -------------------------- |
| `fix(engine): …`, `perf: …`                     | `0.2.4`       | `1.2.4`                    |
| `feat(db): …`                                   | `0.2.4`       | `1.3.0`                    |
| `feat(db)!: …`                                  | `0.3.0`       | `2.0.0`                    |
| `docs: …`, `test: …`, `refactor: …`, `ci: …`    | none          | none                       |

The highest of all counts. The `!` is for whatever an app has to change something for, and the body says what:

```text
feat(db)!: name the order of a page

BREAKING CHANGE: `pages(30)` takes the place of `after(row).limit(30)`.
```

`python3 -B scripts/release.py next` tells the version that `main` would get now, and why.

## To bring out a version

1. Make its branch from `develop`, and open a pull request into `main`:

   ```sh
   git fetch origin && git switch --detach origin/develop
   git push origin "HEAD:refs/heads/$(python3 -B scripts/release.py branch)"
   ```

2. Try the beta in an app that `aratu new` made. Run what the pipeline does not, each with `python3 -B`:
   - `scripts/test_ios.py`, inside of the oldest iOS and of the newest
   - `scripts/test_server.py`, with a real server
   - `scripts/test_busy.py`, in 24 copies at once
   - `scripts/test_reload.py`, on Android and on iOS, if the engine has changed
   - `scripts/test_salve_studio.mjs`, with `node`, if what the Studio asks an app for has changed
3. Correct what is wrong with pull requests into that branch. Each one makes another beta.
4. Merge it, with a merge commit.
5. Bring the corrections back into `develop`.

A version that is out is never changed or taken away. The next one corrects it.

## The version of Aratu

An app and its libraries have to name the same version of Aratu, in the same words, or Cargo builds two of them. The page of each
version says which one it needs.

While `Cargo.toml` names a commit of Aratu and not a version, nothing comes out: neither a version nor a beta. So `main` can be
brought up to date in the meantime.
