# From TypeScript to an app that syncs

This guide builds a price list for iOS and Android. Its users sign in and change prices, also without a network, and the server
gets the changes once there is one. The finished app is [`examples/prices`](../examples/prices), where all this code is from.

You know TypeScript, and maybe React Native. You do not have to know Rust: each new thing is explained where it comes up.

1. [Begin](#1-begin)
2. [A table](#2-a-table)
3. [A server](#3-a-server)
4. [Write](#4-write)
5. [Show a list](#5-show-a-list)
6. [Tell what waits](#6-tell-what-waits)
7. [Sign in and out](#7-sign-in-and-out)
8. [While the app is closed](#8-while-the-app-is-closed)
9. [Look into the database](#9-look-into-the-database)
10. [Test it](#10-test-it)
11. [Change a table later](#11-change-a-table-later)
12. [When something goes wrong](#12-when-something-goes-wrong)

## 1. Begin

Aratu draws the app and builds it for the phones. [Its guide](https://github.com/Salve-Software/aratu/blob/main/docs/GUIDE.md)
tells how to install it. Then:

```sh
aratu new prices
cd prices
aratu run
```

A window opens with the app, which changes when you save a file. It begins in `src/lib.rs`. What is in `src/welcome` draws the
first screen, and can go once you have one of your own.

`Cargo.toml` is the `package.json` of Rust. Add these two lines to its `[dependencies]`:

```toml
aratu-db = { git = "https://github.com/Salve-Software/aratu-db", tag = "v0.1.2", features = ["background", "studio"] }
serde_json = "1"
```

If your app names another version of Aratu than `v0.2.2`, [these lines](../README.md#to-use-it) let aratu-db take that one too.

Only the parts of a library that are named in `features` are in the app:

| Feature      | What it adds                                                            |
| ------------ | ----------------------------------------------------------------------- |
| `sync`       | a server, with everything in this guide from step 3 on                  |
| `background` | `sync`, also while the app is closed                                    |
| `studio`     | a page in the browser that shows the tables, only while you develop     |

`src/lib.rs` names each file of the app once, as `mod product;` for `src/product.rs`. At the top of a file is what it takes from
others, as `use crate::product::Product;`, which is an `import`.

## 2. A table

A `struct` is a type with fields, as an `interface` is. This one, in [`product.rs`](../examples/prices/src/product.rs), is also
the table:

```rust
#[derive(Clone, Debug, PartialEq, Deserialize, Table)]
#[table(name = "products", index = [name])]
pub(crate) struct Product {
    #[column(primary_key)]
    pub(crate) id: i64,
    pub(crate) name: String,
    pub(crate) price: f64,
    #[column(updated_at)]
    pub(crate) updated_at: Moment,
}
```

- `derive` writes code for the type. `Table` makes the table, and gives you `Product::name` for queries. It needs the others.
- `i64` is a whole number, and `f64` one with a fraction. `Moment` is a `Date`. A text that may be `null` is an `Option<String>`.
- `updated_at` is set by each update, so nobody has to write `updatedAt: Date.now()`.
- The list is sorted by `name`, so there is an index of it. If a query needs one that is missing, the terminal says which.
- `pub(crate)` is `export`, for the files of this app.

[Coming from react-native-salve-db](COMING_FROM_SALVE_DB.md) has all types, and each option of a column.

## 3. A server

One function opens the database and says what syncs. An app without a server calls `Db::open("prices.db", tables![Product])`
there, and writes and shows its rows in the same way.

```rust
pub(crate) fn open_database() -> Db {
    let products = Rest::<Product>::at("/products")
        .list_query("modified_since={since}&page_size={limit}")
        .last_write_wins(Product::updated_at);
    let server = Server::at(ADDRESS)
        .credentials(OAuth2::new("/auth/refresh"))
        .table(products);
    Db::open_synced("prices.db", tables![Product], server)
}
```

- `let` is `const`. The last line of a function has no `;`, and is what it returns.
- `ADDRESS` is where the server is, such as `https://api.example.com`.
- **`Rest`** fetches, sends, changes and deletes rows at `/products`. [What a server has to do](SERVER.md) has the requests, and
  what to write for a server with other ones. This one has another query for its list.
- **`last_write_wins`** says what happens if a price was changed here and on the server: the later change stays. The other rules
  are `server_wins()` and `client_wins()`, and without one of them the app does not compile. If one person changes the name and
  another the price, both changes stay with each rule.
- **`credentials`** says where a token is renewed. Leave it out if the server has no sign-in.

From then on the app syncs by itself: when it opens or comes back, when the network does, a second after a write, and when a
screen reads rows that were fetched more than a minute ago. `Server::when` changes that.

To try this app, start the server that it is made for. It needs Node, and keeps its rows in memory:

```sh
git clone --depth 1 https://github.com/Salve-Software/react-native-salve-db
cd react-native-salve-db
npm install --workspace salve-db-server
REQUIRE_AUTH=true npm run start:pglite --workspace salve-db-server
```

It answers at `http://localhost:4000`. Its user is `demo@salve.dev`, with the password `salve-demo-2026`.

## 4. Write

```rust
pub(crate) fn add(db: Db, name: &str, price: f64) {
    db.insert(Product {
        id: new_key(),
        name: name.to_owned(),
        price,
        updated_at: Moment::now(),
    });
}
```

- Nothing has to wait for it: each list that shows the table gets the row. If you want to know what went wrong, write
  `db.insert(…).await?`. The `?` returns the error, as a `throw` does.
- **`new_key()`** makes a key that no other phone makes. A server that numbers its rows gives the row another one later, and a
  screen that still has the first one finds the row all the same.
- `&str` is a text that is only read here, and `String` one that is kept. `to_owned` makes the second of the first.

```rust
pub(crate) fn change(db: Db, id: i64, name: &str, price: f64) {
    db.update::<Product>()
        .set(Product::name, name)
        .set(Product::price, price)
        .filter(Product::id.eq(id))
        .run();
}

pub(crate) fn delete(db: Db, id: i64) {
    db.delete::<Product>().filter(Product::id.eq(id)).run();
}
```

- `::<Product>` is a type argument, as in `db.delete<Product>()`.
- Without `filter` there is no `run`, so that nobody changes all rows by mistake. `every_row()` says that you mean all.
- A wrong column, or a text in the place of a number, does not compile.
- The server gets the columns that changed, and no others. A deleted row stays in the file with a date, and no query finds it.

Writes that belong together go into a transaction. If one of them fails, none is done:

```rust
    db.transaction(|tx| {
        let now = tx.now();
        // …
        tx.insert_all((1..=SAMPLES).map(sample))
    });
```

## 5. Show a list

```rust
    let products = db.pages_with(30, move || {
        let found = search.with(|search| Product::name.contains(search.as_str()));
        let products = db.select::<Product>().filter(found);
        products.order_by(Product::name.asc())
    });
```

This is in [`list.rs`](../examples/prices/src/list.rs), as all of the next step:

- `search` is a `Signal<String>`, a `useState` that needs no render: the code that reads it runs again when it changes. So this
  query follows what is typed.
- `move || { … }` is `() => { … }`. `move` lets the function keep what it uses, as each function in JavaScript does.
- **`pages_with(30, …)`** loads 30 rows, and the next ones before the end of the list is in sight. For a list that is always short
  there is `db.live_with(…)`, or `.live()` at the end of a query that does not change.

```rust
    let list = infinite_list(products, |product| product.id, row);
    let is_loading = signal(false);
    let refresh = move || {
        spawn(async move {
            let _ = db.sync_all().await;
            is_loading.set(false);
        });
    };
    refreshable(list, is_loading, refresh).into()
```

- `infinite_list` is a `FlatList`. It gets the rows, a `keyExtractor`, and a function that draws a row.
- The list shows the rows of the phone at once, and those of the server as soon as they are there. Nothing here waits for them.
  A user who pulls the list down only makes the app ask sooner.
- `let _ =` says that nobody looks at the result here. The next step shows it.

## 6. Tell what waits

```rust
    let unsent = db.unsent_count();
    let words = move || {
        if db.is_syncing() {
            return "Syncing…".to_owned();
        }
        let waiting = unsent.get().filter(|count| *count > 0);
        let waiting = waiting.map(|count| format!("{} to send", changes(count)));
        if let Some(error) = db.sync_error() {
            let waiting = waiting.unwrap_or_else(|| "Not up to date".to_owned());
            return format!("{waiting}: {error}");
        }
        let synced = || Some(format!("Synced at {}", db.synced_at()?.written("H:mm")));
        waiting.or_else(synced).unwrap_or_default()
    };
```

- `format!` is a template string.
- An `Option` is a value or nothing. `map` changes the value if there is one, as `value && …` does. `unwrap_or_else` is `??`.
- `db.sync_error()` says why the last sync failed, for example "the server cannot be reached".

And the same for one row, where `unsent` is `db.unsent::<Product>()`:

```rust
    let note = memo(move || {
        let mut changes = unsent.get().into_iter();
        let change = changes.find(|change| change.key == id())?;
        Some(change.reason.unwrap_or("Waits for the network".to_owned()))
    });
```

There is a `reason` if the server refused the change. The change waits all the same, and is tried again after some minutes.
`db.retry_refused()` tries it at once, and `db.give_up::<Product>(id)` gives it up and takes the row of the server.

A change that lost a conflict is not gone either: `db.discarded::<Product>()` has it, and `db.bring_back` writes it again.

## 7. Sign in and out

Each server has another sign-in, so the app does that itself, in [`sign_in.rs`](../examples/prices/src/sign_in.rs), and gives the
tokens to the database:

```rust
    let answer: Answer = answer.json().map_err(|_| "The server has a problem.")?;
    let tokens = Tokens::new(answer.access_token).refresh(answer.refresh_token);
    db.sign_in(tokens.user(email));
    Ok(())
```

They are kept where the phone keeps passwords. Each request gets the first one, and if the server refuses it, the second one
gets another. When that is refused too, the user has to sign in again, for which [`lib.rs`](../examples/prices/src/lib.rs) chooses
the screen:

```rust
    let screen = move |state| match state {
        SignIn::SignedIn => list::screen(db),
        SignIn::SignedOut => sign_in::screen(db, "Sign in to see the prices."),
        SignIn::Expired => sign_in::screen(db, "Please sign in again."),
    };
    one_of(move || db.sign_in_state(), screen)
```

- `match` is a `switch` that does not compile if a case is missing.
- `Tokens::user` says who it is. A table with rows of several users can be filtered by it: `Task::user_id.eq(db.user())`.

`db.sign_out()` forgets the tokens and keeps the rows. If somebody else may sign in on the same phone, use `db.reset()`, which
deletes the rows too. Otherwise the second user sees them, and sends what the first one had changed:

```rust
    let leave = move || {
        spawn(async move { drop(db.reset().await) });
    };
```

Changes that the server does not have yet are lost then, so the example asks before it does that.

## 8. While the app is closed

A phone lets a closed app work for some seconds from time to time. One line in `run` makes the app sync then:

```rust
pub fn run() -> Result<(), Error> {
    sync_in_background(Duration::from_hours(6), open_database);
```

Six hours are a wish: the phone decides when, by its battery and by how often the app is used. An iPhone does not do it for an
app that the user has swiped away. A push without a title makes the app sync too, if it has the feature `push` of Aratu.

## 9. Look into the database

The Studio is a program that you install once:

```sh
cargo install --locked --git https://github.com/Salve-Software/aratu-db --tag v0.1.2 aratu-db-studio
aratu-db-studio
```

A page opens in the browser. An app with the feature `studio` shows up there by itself while you develop it, with its tables,
their rows, and how many changes wait for the server. A row that the app writes changes on the page too. What you change there,
the app shows and sends:

- Click a value twice, or press Enter, to write another one. `Save` sends it to the app.
- `New row`, or the arrows at the end of a row, open it as a form.
- A click on the name of a column sorts by it.
- `SQL` runs what you write.

For a real phone the program has to let your network in, and the app has to know the address of your computer, which the program
tells:

```sh
aratu-db-studio --phone
ARATU_DB_STUDIO=192.168.1.20 aratu run ios
```

## 10. Test it

A test runs the whole app without a phone and without a server. `TestServer` keeps the rows in memory:

```rust
#[test]
fn a_product_that_is_made_without_a_network_is_sent_later() {
    let (mut app, server) = signed_in();
    app.set_online(false);
    add(&mut app, "Eggs", "4");
    assert!(app.find("Waits for the network").is_some());
    app.set_online(true);
    app.settle();
    assert_eq!(server.rows("/products").len(), 3);
    assert!(app.find("Waits for the network").is_none());
}
```

`server.add` and `server.change` do what another user would do, and `server.refuse(400, "too dear")` makes the next request fail.
[`tests.rs`](../examples/prices/src/tests.rs) has the rest. `cargo test` runs all of them, in about a second.

## 11. Change a table later

Add a field or an index to the `struct`, and the table has it when the app is opened again. There are no versions and no scripts.
The existing rows get the default of the new field, which `#[column(default = 5)]` sets. Without one a text is empty, a number is
0, a `bool` is `false`, and a date is in 1970. An enum needs a default, or an `Option`.

A change that could lose data is refused, with a message that says what to do. If you remove a field, the file keeps its column.

When a table begins to sync, its rows are sent. If the server has them already, `skip_existing_rows()` leaves that out.

## 12. When something goes wrong

The compiler finds most mistakes. Read its first error, and the lines below it that begin with `= note`:

| The compiler says                                         | What to do                                                             |
| --------------------------------------------------------- | ---------------------------------------------------------------------- |
| `Rest<Product>` does not say who wins …                   | end it with `.last_write_wins(…)`, `.server_wins()` or `.client_wins()` |
| a column of `f64` cannot be compared with `&str`          | give it a value of the type of the column                              |
| no method named `run` found for struct `UnfilteredUpdate` | say which rows: `.filter(…)`, or `.every_row()`                        |
| a column cannot store a `Color`                           | give the enum `#[derive(ColumnEnum, Serialize, Deserialize)]`          |
| use of moved value: `product`                             | the first call took the value, so give it a copy: `product.clone()`    |

While the app runs, the terminal tells the rest:

| The terminal says                                         | What to do                                                             |
| --------------------------------------------------------- | ---------------------------------------------------------------------- |
| the tables cannot be migrated, and none was changed       | the lines below it name each column, and say what it needs             |
| a query on `products` scans the whole table …             | add the index that it names                                            |
| the live query … failed: cannot read a row: column `size` … | a row has a value that the type of the field does not take. Make the field an `Option`, or correct the row |
| a row of the server does not fit into `products`: …       | the server sent `null` or another type. `db.unreadable()` has the row  |
| unable to find application named 'Simulator'              | Xcode 27 calls it another way. Start the simulator before the app: `xcrun simctl boot "iPhone 18 Pro"` |

And `db.sync_error()`, or the `reason` of a change that waits:

| The error says                                            | What to do                                                             |
| --------------------------------------------------------- | ---------------------------------------------------------------------- |
| the server cannot be reached                              | nothing, as it is tried again. If it never works: an emulator of Android calls your computer `10.0.2.2`, and not `localhost` |
| the server answered 400: …                                | the server says what it does not like. If it has other names for the columns, use `snake_case()` or `field(…)` |
| nobody is signed in                                       | call `db.sign_in`. The changes wait until then                         |
| … there is no `items` in it                               | the list is somewhere else in the answer: `rows_in("data", "")`        |
| … a new row has to be answered with the row …             | let the server send the new row back, or keep the key of the app: `with_keys()` |
| … more than 10000 rows have the same date                 | the server has to give the rows of an import dates that differ         |

If there is no error, but rows of the server are missing, then its list has another order than the app expects. See
[what a server has to take care of](SERVER.md#what-it-has-to-take-care-of).
