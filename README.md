# aratu-db

SQLite for apps made with [Aratu](https://github.com/Salve-Software/aratu): typed tables, queries that the compiler checks, lists
that follow each write, and a sync with your server. The screen waits neither for the disk nor for the network.

<p>
  <img src="docs/assets/tasks-light.png" width="270" alt="The example by day: tasks under a yellow header with a red claw">
  <img src="docs/assets/tasks-dark.png" width="270" alt="The same list at night, in dark red">
</p>

[`examples/tasks`](examples/tasks) has 10,000 tasks with a search, a filter and an order. `cargo run --release -p tasks` opens it.

**[The guide](docs/GUIDE.md) builds an app that syncs, step by step.** It is for people who know TypeScript, and not Rust.

## Status

In development, and the API still changes. Its tests run on macOS, on Linux and in the simulator of iOS. Both examples were used
by hand in that simulator and in an emulator of Android, with a real server. It has not run on a phone yet.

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
    #[column(updated_at)]
    updated_at: Moment,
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

## With your server

```rust,ignore
let tasks = Rest::<Task>::at("/tasks").last_write_wins(Task::updated_at);
let server = Server::at("https://api.example.com")
    .credentials(OAuth2::new("/auth/refresh"))
    .table(tasks);
let db = Db::open_synced("tasks.db", tables![Task], server);
```

The rest of the app stays as it is. It reads and writes the phone, and what it writes waits in the file until there is a network.

<p>
  <img src="docs/assets/prices-light.png" width="270" alt="A price list, in which the row of the eggs waits for the network">
  <img src="docs/assets/prices-dark.png" width="270" alt="The same list at night">
</p>

**Nothing that the user wrote gets lost.** It is sent in its order, and again after an error. A row that the server refuses says
why, and the others go on.

**Two people can change the same row.** If one changes the title and the other the date, both changes stay. If both change the
title, the rule of the table decides: the later change, the server, or the app. What lost is kept, and can be brought back.

**It syncs by itself**: when the app opens, when the network comes back, after each write, and also while the app is closed.

**Tokens are where the phone keeps passwords.** They are renewed when they expire, and are in no log and in no message.

**The server can stay as it is.** Its paths, queries, names and dates may be others, and for one without REST an app writes two
functions. [What a server has to do](docs/SERVER.md) fits on a page. [`examples/prices`](examples/prices) is the app above.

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

**Deleted rows stay**, with the date, so that a server gets to know of it. No typed query finds them.

**SQL by hand**, for what the typed queries do not have. It is followed too: `db.live("SELECT …", params)`.

**Advice while you develop.** A query that reads or sorts a whole large table says which index would help.

**A Studio.** A page in the browser shows the tables of the app that you develop, and its rows as the app writes them. You can
change them there, and run SQL:

```sh
cargo install --locked --git https://github.com/Salve-Software/aratu-db --tag v0.1.2 aratu-db-studio
aratu-db-studio
```

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/studio-dark.webp">
    <img src="docs/assets/studio-light.webp" width="860" alt="The products of an app, under a yellow header with a red claw">
  </picture>
</p>

## How fast it is

| In a table of                         | 10,000 rows | 100,000 rows |
| ------------------------------------- | ----------: | -----------: |
| Open the file and show the first page |      0.3 ms |       0.3 ms |
| Load the next page of 50 rows         |     0.05 ms |      0.08 ms |
| Change a row, until the list shows it |     0.06 ms |      0.06 ms |
| Count the rows that are not done      |      0.1 ms |       1.5 ms |

On an Apple M4. All of it is done by the thread of the database. The one that draws gets rows that are ready, in about 10 µs for
any number of them.

**With a sync** a write takes up to 9 µs more, as it also goes into the queue. A thousand new rows of a server are in the table
within 3 ms, besides the time of the network.

[All measurements](docs/benchmarks) have their command, also those that are slower than SQL by hand.

## To use it

```toml
[dependencies]
aratu = { git = "https://github.com/Salve-Software/aratu", tag = "v0.2.2", features = ["components"] }
aratu-db = { git = "https://github.com/Salve-Software/aratu-db", tag = "v0.1.2", features = ["sync"] }
serde = { version = "1", features = ["derive"] }
```

| Feature      | What it adds                                          | An app gets larger by          |
| ------------ | ----------------------------------------------------- | ------------------------------ |
| none         | tables, queries and lists, with SQLite                | 1.3 MB on Android, 2 MB on iOS |
| `sync`       | a server, conflicts and tokens                        | 0.4 MB                         |
| `background` | a sync while the app is closed                        | less than 0.05 MB              |
| `studio`     | a page with the tables, while you develop             | nothing                        |

**Another version of Aratu.** Cargo takes two tags for two libraries, so an app with a newer Aratu than the one of aratu-db would
get both. These lines at the end of its `Cargo.toml` give everything the Aratu of the app:

```toml
[patch."https://github.com/Salve-Software/aratu"]
aratu = { git = "https://github.com//Salve-Software/aratu", tag = "v0.2.2" }
```

The tag is the one that the app names, and the two slashes are meant: Cargo replaces a source only by one with another address. It
works for each Aratu that begins with the same `0.2`, as such a version takes nothing away.

## More

- [Coming from react-native-salve-db](docs/COMING_FROM_SALVE_DB.md): each of its features, and what to write here.
- [Decisions](docs/adrs): why it is as it is, and what was rejected.
- [Contributing](CONTRIBUTING.md): how to build it, and how the code is written.

## License

MIT or Apache-2.0, at your option.
