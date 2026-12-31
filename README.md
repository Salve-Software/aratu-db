# aratu-db

SQLite for apps made with [Aratu](https://github.com/Salve-Software/aratu): typed tables, queries that the compiler checks, and
lists that follow each write. The screen does not wait for the disk.

<p>
  <img src="docs/assets/tasks-light.png" width="270" alt="The example by day: tasks under a yellow header with a red claw">
  <img src="docs/assets/tasks-dark.png" width="270" alt="The same list at night, in dark red">
</p>

[`examples/tasks`](examples/tasks) has 10,000 tasks with a search, a filter and an order. `cargo run --release -p tasks` opens it.

## Status

In development, and the API still changes. Its tests run on macOS, on Linux and in the simulator of iOS, and it was tried in an
Android emulator. It has not run on a phone yet.

**Sync with a server is planned**, with the tokens of a user, a rule for conflicts in each table, and Studio, to look into the
database from a browser. The [milestones](https://github.com/Salve-Software/aratu-db/milestones) tell how far it is.

## An app with a list

```rust,no_run
use aratu::prelude::*;
use aratu_db::prelude::*;
use serde::Deserialize;

#[derive(Clone, PartialEq, Deserialize, Table)]
#[table(name = "tasks", index = [created_at])]
struct Task {
    #[column(primary_key)]
    id: String,
    title: String,
    #[column(default = false)]
    is_done: bool,
    created_at: Moment,
}

fn app() -> Element {
    let db = Db::open("tasks.db", tables![Task]);
    let newest = db.select::<Task>().order_by(Task::created_at.desc());
    let row = |task: Signal<Task>| text(move || task.get().title);
    infinite_list(newest.pages(30), |task| task.id.clone(), row).fill()
}

fn main() -> Result<(), Error> {
    aratu::run(Config::default(), app)
}
```

The list reads 30 rows, and the next ones before its end is in sight. It shows whatever is written anywhere in the app, and what
the user looks at stays in its place meanwhile.

## What it does

**Tables that change with the app.** Add a field or an index, and the table has it when the app is opened again. There are no
versions and no scripts. What could lose data is refused, with a message that says what to do.

**Queries in Rust.** A column that does not exist or a number in the place of a text does not compile. A value can be a signal,
and the query follows it:

```rust,ignore
let found = Task::title.contains(search).and(Task::is_done.eq(false));
let tasks = db.select::<Task>().filter(found).order_by(Task::created_at.desc()).live();
```

**Writes that nobody has to wait for.** Await one to know that it is on the disk, or to read what went wrong:

```rust,ignore
db.insert(task);
db.update::<Task>().set(Task::is_done, true).filter(Task::id.eq(id)).run().await?;
db.transaction(|tx| {
    tx.upsert_all(tasks)?;
    tx.delete::<Task>().filter(Task::is_done.eq(true)).run()
});
```

**Deleted rows stay**, with the date, for a sync to tell the server. No typed query finds them.

**SQL by hand**, for what the typed queries do not have. It is followed too: `db.live("SELECT …", params)`.

**Advice while you develop.** A query that reads or sorts a whole large table says which index would help.

## How fast it is

| In a table of                         | 10,000 rows | 100,000 rows |
| ------------------------------------- | ----------: | -----------: |
| Open the file and show the first page |      0.3 ms |       0.3 ms |
| Load the next page of 50 rows         |     0.05 ms |      0.08 ms |
| Change a row, until the list shows it |     0.06 ms |      0.06 ms |
| Count the rows that are not done      |      0.1 ms |       1.5 ms |

On an Apple M4. All of it is done by the thread of the database. The one that draws gets rows that are ready, in about 10 µs for
any number of them. [All measurements](docs/benchmarks) have their command, also those that are slower than SQL by hand.

## To use it

```toml
[dependencies]
aratu = { git = "https://github.com/Salve-Software/aratu", tag = "v0.2.0", features = ["components"] }
aratu-db = { git = "https://github.com/Salve-Software/aratu-db", tag = "v0.1.0" }
serde = { version = "1", features = ["derive"] }
```

The page of the [last version](https://github.com/Salve-Software/aratu-db/releases/latest) says which version of Aratu goes with
it. An app and its libraries have to name the same one, in the same words, or Cargo builds two of them.

## More

- [Coming from react-native-salve-db](docs/COMING_FROM_SALVE_DB.md): each of its features, and what to write here.
- [Decisions](docs/adrs): why it is as it is, and what was rejected.
- [Contributing](CONTRIBUTING.md): how to build it, and how the code is written.

## License

MIT or Apache-2.0, at your option.
