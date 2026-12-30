use std::cell::RefCell;
#[cfg(target_vendor = "apple")]
mod taped;

use std::fs;
use std::rc::Rc;
use std::time::{Duration, Instant};

use aratu::{Config, Headless, batch, column, show, signal, spawn, text};
use serde::Deserialize;

use super::*;

const NOTES: &[&str] = &[
    "CREATE TABLE notes (id INTEGER PRIMARY KEY, title TEXT NOT NULL UNIQUE, done INTEGER)",
    "CREATE TABLE tags (
        note INTEGER NOT NULL REFERENCES notes (id) ON DELETE CASCADE,
        name TEXT NOT NULL
    )",
];

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Note {
    id: i64,
    title: String,
    done: Option<bool>,
}

fn note(id: i64, title: &str, done: Option<bool>) -> Note {
    Note {
        id,
        title: title.into(),
        done,
    }
}

fn app() -> Headless {
    Headless::new(100.0, 100.0, 1.0, || column().child(text("App")))
}

#[test]
fn what_an_app_wrote_is_there_when_it_opens_again() {
    let run = || {
        aratu::run(Config::default(), || {
            let database = Database::open("notes.db", NOTES);
            let notes = database.live::<Note, _>("SELECT * FROM notes", ());
            let add = move || {
                let count = notes.with(Vec::len);
                let insert = "INSERT INTO notes (title) VALUES (?1)";
                database.execute(insert, (count.to_string(),))
            };
            text(move || format!("{} notes", notes.with(Vec::len))).on_tap(add)
        })
    };
    let mut app = Headless::launch(run);
    app.settle();
    for count in 0..3 {
        app.tap(&format!("{count} notes"));
        app.relaunch(run);
        app.settle();
    }
    assert!(app.find("3 notes").is_some());
}

fn wait<T: 'static>(app: &mut Headless, pending: Pending<T>) -> Result<T, Error> {
    let answer = Rc::new(RefCell::new(None));
    let place = Rc::clone(&answer);
    spawn(async move { *place.borrow_mut() = Some(pending.await) });
    app.settle();
    answer.take().expect("an answer")
}

#[test]
fn rows_are_read_into_the_types_of_the_app() {
    #[derive(Debug, PartialEq, Deserialize)]
    #[serde(rename_all = "lowercase")]
    enum Kind {
        Shopping,
    }
    #[derive(Debug, PartialEq, Deserialize)]
    struct List {
        kind: Kind,
        price: f64,
        picture: Vec<u8>,
        items: Vec<String>,
        parent: Option<i64>,
    }

    let mut app = app();
    let database = Database::open("test", NOTES);
    let sql = "SELECT 'shopping' AS kind, 3 AS price, x'0102' AS picture,
        json_array('Milk', 'Bread') AS items, NULL AS parent";
    let lists: Vec<List> = wait(&mut app, database.query(sql, ())).expect("a list");
    let expected = List {
        kind: Kind::Shopping,
        price: 3.0,
        picture: vec![1, 2],
        items: vec!["Milk".into(), "Bread".into()],
        parent: None,
    };
    assert_eq!(lists, [expected]);

    let pairs = database.query("SELECT ?1, ?2", ("água", 7));
    assert_eq!(wait(&mut app, pairs), Ok(vec![("água".to_owned(), 7_u8)]));
    let numbers = database.query("SELECT value FROM json_each('[1, 2, 3]')", ());
    assert_eq!(wait(&mut app, numbers), Ok(vec![1_i64, 2, 3]));
}

#[test]
fn a_row_that_does_not_fit_says_why_and_in_which_column() {
    let mut app = app();
    let database = Database::open("test", NOTES);
    let mut error_of = |sql: &str| {
        let error = wait(&mut app, database.query::<Note>(sql, ()));
        error.expect_err("a row that does not fit").to_string()
    };
    assert_eq!(
        error_of("SELECT 1 AS id, 'Milk' AS title, 'no' AS done"),
        "cannot read a row: column `done`: string \"no\" is not a boolean"
    );
    assert_eq!(
        error_of("SELECT 1 AS id, NULL AS title, 1 AS done"),
        "cannot read a row: column `title`: NULL is not a string, and an `Option` takes both"
    );
    assert_eq!(
        error_of("SELECT 1 AS id, 1 AS done"),
        "cannot read a row: the query has no column `title`"
    );
    let sum = database.query::<f64>("SELECT sum(id) AS sum FROM notes", ());
    let error = wait(&mut app, sum).expect_err("there are no notes");
    assert_eq!(
        error.to_string(),
        "cannot read a row: column `sum`: NULL is not f64, and an `Option` takes both"
    );
}

#[test]
fn a_statement_tells_what_it_changed() {
    let mut app = app();
    let database = Database::open("test", NOTES);
    let insert = "INSERT INTO notes (title) VALUES (?1)";
    let changes = wait(&mut app, database.execute(insert, ("Milk",))).expect("a new note");
    assert_eq!((changes.rows, changes.last_inserted_id), (1, 1));
    let same = wait(&mut app, database.execute(insert, ("Milk",)));
    assert!(matches!(same, Err(Error::Constraint(_))), "{same:?}");
    let mistake = wait(&mut app, database.execute("INSERT INTO", ()));
    assert!(matches!(mistake, Err(Error::Sql(_))), "{mistake:?}");
}

#[test]
fn a_live_query_follows_the_changes() {
    let mut app = app();
    let database = Database::open("test", NOTES);
    let notes: Live<Note> = database.live("SELECT * FROM notes ORDER BY id", ());
    assert!(notes.get().is_empty());
    let runs = signal(0);
    aratu::effect(move || {
        notes.with(|_| ());
        runs.update(|runs| *runs += 1);
    });

    database.execute("INSERT INTO notes (title) VALUES ('Milk'), ('Bread')", ());
    app.settle();
    assert_eq!(notes.get(), [note(1, "Milk", None), note(2, "Bread", None)]);
    let done = database.execute("UPDATE notes SET done = 1 WHERE id = ?1", (2,));
    assert!(wait(&mut app, done).is_ok());
    assert_eq!(notes.get()[1], note(2, "Bread", Some(true)));
    assert_eq!(runs.get(), 3);

    database.execute("UPDATE notes SET done = 1 WHERE id = 2", ());
    database.execute("INSERT INTO tags VALUES (1, 'food')", ());
    app.settle();
    assert_eq!(runs.get(), 3, "the rows are the same");
    database.execute("DELETE FROM notes", ());
    app.settle();
    assert!(notes.get().is_empty());
}

#[test]
fn the_first_rows_of_a_slow_disk_come_after_the_first_frame() {
    let mut app = app();
    let database = Database::open("notes.db", NOTES);
    let insert = database.execute("INSERT INTO notes (title) VALUES (?1)", ("low",));
    wait(&mut app, insert).expect("a note");
    let count = |database: &Database| {
        let notes = database.live::<Note, _>("SELECT * FROM notes", ());
        (notes.with(Vec::len), notes)
    };
    assert_eq!(count(&database).0, 1);
    delay_first_rows();
    let (first, notes) = count(&database);
    assert_eq!(first, 0);
    app.settle();
    assert_eq!(notes.with(Vec::len), 1);
}

#[test]
fn rows_that_are_on_their_way_are_not_taken_for_none() {
    let mut app = app();
    let database = Database::open("notes.db", NOTES);
    delay_first_rows();
    let notes: Live<Note> = database.live("SELECT * FROM notes", ());
    let told = Rc::new(RefCell::new(Vec::new()));
    let telling = Rc::clone(&told);
    aratu::effect(move || {
        let state = (notes.is_loading(), notes.is_empty());
        telling.borrow_mut().push(state);
    });
    app.settle();
    database.execute("INSERT INTO notes (title) VALUES ('Milk')", ());
    app.settle();
    let states = [(true, false), (false, true), (false, false)];
    assert_eq!(*told.borrow(), states);
}

#[cfg(feature = "hosted")]
#[test]
fn a_live_query_of_one_screen_follows_what_another_one_changes() {
    let mut app = app();
    let [list, editor] = [(); 2].map(|()| Database::open("shared.db", NOTES));
    let titles = list.live::<(String,), _>("SELECT title FROM notes", ());
    let insert = editor.execute("INSERT INTO notes (title) VALUES (?1)", ("Bread",));
    wait(&mut app, insert).expect("a change");
    assert_eq!(titles.with(Vec::clone), [("Bread".to_owned(),)]);
    let other = Database::open("other.db", NOTES);
    let count = other.query::<(i64,)>("SELECT count(*) FROM notes", ());
    assert_eq!(wait(&mut app, count), Ok(vec![(0,)]));
}

#[test]
fn a_live_query_tells_why_it_failed_and_goes_on_when_it_can() {
    let mut app = app();
    let database = Database::open("test", NOTES);
    let prices: Live<i64> = database.live("SELECT cents FROM prices", ());
    let error = prices.error();
    assert!(matches!(error, Some(Error::Sql(_))), "{error:?}");
    assert!(!prices.is_loading() && !prices.is_empty(), "nobody knows");

    database.execute("CREATE TABLE prices (cents INTEGER)", ());
    app.settle();
    assert_eq!((prices.error(), prices.is_empty()), (None, true));
    database.execute("INSERT INTO prices VALUES (250)", ());
    app.settle();
    assert_eq!(prices.get(), [250], "it follows a table that came later");

    database.execute("ALTER TABLE prices RENAME TO old_prices", ());
    app.settle();
    assert!(prices.error().is_some());
    assert_eq!(prices.get(), [250], "what was read stays");
    database.execute("ALTER TABLE old_prices RENAME TO prices", ());
    app.settle();
    assert_eq!(prices.error(), None, "the rows are the same as before");
}

#[test]
fn a_row_that_panics_while_it_is_read_does_not_end_the_database() {
    #[derive(Clone, Debug)]
    struct Price;

    impl<'de> Deserialize<'de> for Price {
        fn deserialize<D: serde::Deserializer<'de>>(_: D) -> Result<Self, D::Error> {
            panic!("a mistake in the test")
        }
    }

    let mut app = app();
    let database = Database::open("test", NOTES);
    let insert = "INSERT INTO notes (title) VALUES (?1)";
    let first = database.execute(insert, ("Milk",));
    wait(&mut app, first).expect("a note");
    let prices: Live<Price> = database.live("SELECT title FROM notes", ());
    assert_eq!(prices.error(), Some(Error::Panicked));
    let second = wait(&mut app, database.execute(insert, ("Bread",)));
    assert_eq!(second.map(|changes| changes.rows), Ok(1));
}

#[test]
fn a_live_query_sees_what_a_cascade_and_a_trigger_change() {
    let mut app = app();
    let database = Database::open("test", NOTES);
    let tags: Live<String> = database.live("SELECT name FROM tags", ());
    database.execute("INSERT INTO notes (title) VALUES ('Milk')", ());
    database.execute("INSERT INTO tags VALUES (1, 'food')", ());
    app.settle();
    assert_eq!(tags.get(), ["food"]);
    database.execute("DELETE FROM notes WHERE id = 1", ());
    app.settle();
    assert!(tags.get().is_empty(), "deleted with its note");

    database.execute(
        "CREATE TRIGGER tag AFTER INSERT ON notes BEGIN
            INSERT INTO tags VALUES (new.id, 'new');
        END",
        (),
    );
    database.execute("INSERT INTO notes (title) VALUES ('Bread')", ());
    app.settle();
    assert_eq!(tags.get(), ["new"]);
}

#[test]
fn a_live_query_follows_its_parameters() {
    let mut app = app();
    let database = Database::open("test", NOTES);
    database.execute("INSERT INTO notes (title) VALUES ('Milk'), ('Bread')", ());
    let search = signal(String::new());
    let titles: Live<String> = database.live(
        "SELECT title FROM notes WHERE title LIKE '%' || ?1 || '%' ORDER BY id",
        move || (search.get(),),
    );
    app.settle();
    assert_eq!(titles.get(), ["Milk", "Bread"]);
    search.set("rea".into());
    app.settle();
    assert_eq!(titles.get(), ["Bread"]);
}

#[test]
fn a_live_query_follows_its_statement_and_keeps_its_rows_until_then() {
    let mut app = app();
    let database = Database::open("test", NOTES);
    let insert = "INSERT INTO notes (title) VALUES ('Milk'), ('Bread'), ('Salt')";
    wait(&mut app, database.execute(insert, ())).expect("three notes");
    let (order, search) = (signal("id"), signal(None::<String>));
    let titles: Live<String> = database.live_with(move || {
        let (filter, params) = match search.get() {
            Some(search) => ("WHERE title LIKE ?1 || '%'", vec![search]),
            None => ("", Vec::new()),
        };
        let order = order.get();
        (
            format!("SELECT title FROM notes {filter} ORDER BY {order}"),
            params,
        )
    });
    let shown = Rc::new(RefCell::new(Vec::new()));
    let showing = Rc::clone(&shown);
    aratu::effect(move || showing.borrow_mut().push(titles.with(|all| all.join(" "))));

    order.set("title");
    app.settle();
    search.set(Some("M".into()));
    app.settle();
    order.set("id");
    app.settle();
    order.set("no_column");
    app.settle();
    assert!(titles.error().is_some());
    batch(|| (order.set("id DESC"), search.set(None)));
    app.settle();
    assert_eq!(titles.error(), None);
    let expected = [
        "Milk Bread Salt",
        "Bread Milk Salt",
        "Milk",
        "Salt Bread Milk",
    ];
    assert_eq!(*shown.borrow(), expected, "and nothing for the same rows");
    database.execute("DELETE FROM notes WHERE title = 'Bread'", ());
    app.settle();
    assert_eq!(titles.get(), ["Salt", "Milk"]);
}

#[test]
fn who_listens_hears_which_tables_were_written() {
    let mut app = app();
    let database = Database::open("test", NOTES);
    let heard = Rc::new(RefCell::new(Vec::new()));
    let (hearing, is_listening) = (Rc::clone(&heard), signal(true));
    let listener = database.clone();
    let listen = move || {
        let hearing = Rc::clone(&hearing);
        listener.on_change(move |tables| hearing.borrow_mut().push(tables.join(" ")));
        text("Listening")
    };
    app.reload(move || column().child(show(is_listening, listen)));
    let mut tables_after = |sql: &str| {
        let _refused = wait(&mut app, database.execute(sql, ())).err();
        heard.take().join("; ")
    };
    assert_eq!(
        tables_after("INSERT INTO notes (title) VALUES ('Milk')"),
        "notes"
    );
    assert_eq!(
        tables_after("UPDATE notes SET done = 1 WHERE id = 7"),
        "",
        "no such note"
    );
    assert_eq!(tables_after("INSERT INTO tags VALUES (1, 'food')"), "tags");
    assert_eq!(
        tables_after("DELETE FROM notes"),
        "notes tags",
        "by a cascade"
    );
    assert_eq!(
        tables_after("INSERT INTO tags VALUES (1, 'food')"),
        "",
        "there is no note"
    );
    assert_eq!(
        tables_after("CREATE TABLE boats (name TEXT)"),
        "sqlite_master"
    );
    is_listening.set(false);
    assert_eq!(tables_after("INSERT INTO boats VALUES ('Aurora')"), "");
}

#[test]
fn a_transaction_that_fails_changes_nothing() {
    let mut app = app();
    let database = Database::open("test", NOTES);
    let notes: Live<Note> = database.live("SELECT * FROM notes", ());
    let insert = "INSERT INTO notes (title) VALUES (?1)";
    let failed = database.transaction::<()>(move |notes| {
        notes.execute(insert, ("Milk",))?;
        Err(Error::Cancelled("no bread".into()))
    });
    let failed = wait(&mut app, failed);
    assert_eq!(failed, Err(Error::Cancelled("no bread".into())));
    let panicked = database.transaction::<()>(move |notes| {
        notes.execute(insert, ("Milk",))?;
        panic!("a mistake in the test")
    });
    assert_eq!(wait(&mut app, panicked), Err(Error::Panicked));
    assert!(notes.get().is_empty());

    let ids = database.transaction(move |notes| {
        let milk = notes.execute(insert, ("Milk",))?.last_inserted_id;
        let count = notes.query::<i64>("SELECT count(*) FROM notes", ())?;
        Ok((milk, count))
    });
    assert_eq!(wait(&mut app, ids), Ok((1, vec![1])));
    assert_eq!(notes.get().len(), 1);
}

#[test]
fn a_burst_of_changes_runs_a_live_query_once_or_little_more() {
    let mut app = app();
    let database = Database::open("test", NOTES);
    let count: Live<i64> = database.live("SELECT count(*) FROM notes", ());
    let (runs, heard) = (signal(0), signal(0));
    aratu::effect(move || {
        count.with(|_| ());
        runs.update(|runs| *runs += 1);
    });
    database.on_change(move |tables| {
        assert_eq!(tables, ["notes"]);
        heard.update(|heard| *heard += 1);
    });
    for number in 0..500 {
        database.execute(
            "INSERT INTO notes (title) VALUES (?1)",
            (number.to_string(),),
        );
    }
    app.settle();
    assert_eq!(count.get(), [500]);
    assert!(runs.get() < 100, "ran {} times", runs.get());
    assert!((1..100).contains(&heard.get()), "{} times", heard.get());
}

#[test]
fn migrations_run_once_and_the_file_keeps_the_rows() {
    let path = std::env::temp_dir().join(format!("aratu-{}.db", std::process::id()));
    let open = |migrations| Store::open(&path, migrations);
    let insert = "INSERT INTO notes (title) VALUES (?1)";
    let mut store = open(&NOTES[..1]).expect("a new file");
    store.execute(insert, &("Milk",).into()).expect("a note");
    assert!(
        store
            .execute("INSERT INTO tags VALUES (1, 'food')", &().into())
            .is_err()
    );
    drop(store);

    let mut store = open(NOTES).expect("the same file");
    store
        .execute("INSERT INTO tags VALUES (1, 'food')", &().into())
        .expect("a tag");
    let titles = store.query::<String>("SELECT title FROM notes", &().into(), |_| Ok(()));
    assert_eq!(titles, Ok(vec!["Milk".to_owned()]));
    drop(store);

    let older = open(&NOTES[..1]).err();
    assert!(matches!(older, Some(Error::Open(_))), "{older:?}");
    for suffix in ["", "-wal", "-shm"] {
        let _ = fs::remove_file(format!("{}{suffix}", path.display()));
    }
}

#[test]
fn a_database_that_does_not_open_answers_with_the_reason() {
    let mut app = app();
    let database = Database::open("test", &["CREATE TABLE"]);
    let answer = wait(&mut app, database.execute("SELECT 1", ()));
    assert!(matches!(answer, Err(Error::Open(_))), "{answer:?}");
    let error = database.live::<Note, _>("SELECT * FROM notes", ()).error();
    assert!(matches!(error, Some(Error::Open(_))), "{error:?}");
}

#[test]
#[ignore = "prints times"]
fn time_the_steps_of_a_list_of_notes() {
    fn median(mut times: Vec<Duration>) -> Duration {
        times.sort();
        times[times.len() / 2]
    }

    let path = std::env::temp_dir().join(format!("aratu-time-{}.db", std::process::id()));
    let mut store = Store::open(&path, NOTES).expect("a new file");
    let insert = "INSERT INTO notes (title) VALUES (?1)";
    let start = Instant::now();
    let filled = store.transaction(|notes| {
        for number in 0..10_000 {
            notes.execute(insert, (format!("Note {number}"),))?;
        }
        Ok(())
    });
    println!("10,000 inserts in a transaction: {:?}", start.elapsed());
    filled.expect("the notes");
    let mut alone = Vec::new();
    for number in 0..500 {
        let start = Instant::now();
        let title = (format!("Another {number}"),).into();
        store.execute(insert, &title).expect("a note");
        alone.push(start.elapsed());
    }
    println!("an insert alone: {:?}", median(alone));
    drop(store);

    let sql = "SELECT id, title, done FROM notes ORDER BY id LIMIT ?1";
    for count in [100, 1_000, 10_000] {
        let opened = (0..21).map(|_| {
            let start = Instant::now();
            let mut store = Store::open(&path, NOTES).expect("the file");
            let notes = store.query::<Note>(sql, &(count,).into(), |_| Ok(()));
            assert_eq!(notes.map(|notes| notes.len()), Ok(count as usize));
            start.elapsed()
        });
        println!(
            "open the file and read {count} notes: {:?}",
            median(opened.collect())
        );
    }

    let mut app = app();
    let database = Database::open("test", NOTES);
    let notes: Live<Note> = database.live("SELECT * FROM notes ORDER BY id DESC LIMIT 100", ());
    app.settle();
    let mut latencies = Vec::new();
    for number in 0..500 {
        let start = Instant::now();
        database.execute(insert, (number.to_string(),));
        while notes.with(|notes| {
            notes
                .first()
                .is_none_or(|note| note.title != number.to_string())
        }) {
            app.advance(1e-6);
        }
        latencies.push(start.elapsed());
    }
    println!("from a write to the list of 100: {:?}", median(latencies));
    for suffix in ["", "-wal", "-shm"] {
        let _ = fs::remove_file(format!("{}{suffix}", path.display()));
    }
}
