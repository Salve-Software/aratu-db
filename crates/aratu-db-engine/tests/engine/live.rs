use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::thread::{self, ThreadId};

use aratu::{Signal, batch, effect, signal};
use aratu_db_engine::{Error, Live};
use serde::{Deserialize, Deserializer};

use crate::app::{INSERT, Note, app_with_notes, note, wait};

fn count_updates<T>(rows: Live<T>) -> Signal<i32> {
    let updates = signal(0);
    effect(move || {
        rows.with(|_| ());
        updates.update(|updates| *updates += 1);
    });
    updates
}

#[test]
fn a_live_query_follows_the_writes() {
    let (mut app, database) = app_with_notes(&[]);
    let notes: Live<Note> = database.live("SELECT * FROM notes ORDER BY id", ());
    assert!(notes.get().is_empty());
    database.execute("INSERT INTO notes (title) VALUES ('Milk'), ('Bread')", ());
    app.settle();
    assert_eq!(notes.get(), [note(1, "Milk"), note(2, "Bread")]);
    database.execute("UPDATE notes SET done = 1 WHERE id = ?1", (2,));
    app.settle();
    assert_eq!(notes.get()[1].done, Some(true));
    database.execute("DELETE FROM notes", ());
    app.settle();
    assert!(notes.get().is_empty());
}

#[test]
fn rows_that_did_not_change_are_not_sent() {
    let (mut app, database) = app_with_notes(&["Milk"]);
    let updates = count_updates::<Note>(database.live("SELECT * FROM notes", ()));
    database.execute("UPDATE notes SET title = 'Milk' WHERE id = 1", ());
    database.execute("INSERT INTO tags VALUES (1, 'food')", ());
    app.settle();
    assert_eq!(updates.get(), 1);
    database.execute("UPDATE notes SET done = 1 WHERE id = 1", ());
    app.settle();
    assert_eq!(updates.get(), 2);
}

#[test]
fn a_live_query_follows_a_cascade() {
    let (mut app, database) = app_with_notes(&["Milk"]);
    let tags: Live<String> = database.live("SELECT name FROM tags", ());
    database.execute("INSERT INTO tags VALUES (1, 'food')", ());
    app.settle();
    assert_eq!(tags.get(), ["food"]);
    database.execute("DELETE FROM notes WHERE id = 1", ());
    app.settle();
    assert!(tags.get().is_empty());
}

#[test]
fn a_live_query_follows_a_trigger() {
    let (mut app, database) = app_with_notes(&[]);
    let tags: Live<String> = database.live("SELECT name FROM tags", ());
    let trigger = "CREATE TRIGGER tag AFTER INSERT ON notes BEGIN
        INSERT INTO tags VALUES (new.id, 'new');
    END";
    database.execute(trigger, ());
    database.execute(INSERT, ("Bread",));
    app.settle();
    assert_eq!(tags.get(), ["new"]);
}

#[test]
fn a_live_query_follows_a_temporary_trigger_that_came_later() {
    let (mut app, database) = app_with_notes(&["Milk"]);
    let tags: Live<String> = database.live("SELECT name FROM tags", ());
    database.execute(
        "CREATE TEMP TRIGGER tagged AFTER INSERT ON main.notes BEGIN INSERT INTO tags VALUES (NEW.id, 'new'); END",
        (),
    );
    database.execute(INSERT, ("Bread",));
    app.settle();
    assert_eq!(tags.get(), ["new"]);
}

#[test]
fn a_live_query_follows_its_parameters() {
    let (mut app, database) = app_with_notes(&["Milk", "Bread"]);
    let search = signal(String::new());
    let sql = "SELECT title FROM notes WHERE title LIKE '%' || ?1 || '%' ORDER BY id";
    let titles: Live<String> = database.live(sql, move || (search.get(),));
    app.settle();
    assert_eq!(titles.get(), ["Milk", "Bread"]);
    search.set("rea".into());
    app.settle();
    assert_eq!(titles.get(), ["Bread"]);
}

#[test]
fn only_the_last_of_several_quick_changes_is_read() {
    static READ: AtomicUsize = AtomicUsize::new(0);

    #[derive(Clone)]
    struct Counted(i64);

    impl<'de> Deserialize<'de> for Counted {
        fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
            READ.fetch_add(1, Ordering::Relaxed);
            i64::deserialize(from).map(Self)
        }
    }

    let (mut app, database) = app_with_notes(&[]);
    let wanted = signal(0);
    let numbers: Live<Counted> = database.live("SELECT ?1", move || (wanted.get(),));
    let (go_on, busy) = channel();
    database.transaction(move |_| {
        busy.recv().expect("the end of the wait");
        Ok(())
    });
    (1..=100).for_each(|number| wanted.set(number));
    go_on.send(()).expect("a thread that waits");
    app.settle();
    assert_eq!(numbers.with(|numbers| numbers[0].0), 100);
    let read = READ.load(Ordering::Relaxed);
    assert!(read < 10, "{read} numbers were read");
}

#[test]
fn live_with_keeps_the_rows_until_the_next_statement_is_read() {
    let (mut app, database) = app_with_notes(&["Milk", "Bread", "Salt"]);
    let (order, search) = (signal("id"), signal(None::<String>));
    let titles: Live<String> = database.live_with(move || {
        let (filter, params) = match search.get() {
            Some(search) => ("WHERE title LIKE ?1 || '%'", vec![search]),
            None => ("", Vec::new()),
        };
        let order = order.get();
        let sql = format!("SELECT title FROM notes {filter} ORDER BY {order}");
        (sql, params)
    });
    let shown = Rc::new(RefCell::new(Vec::new()));
    let place = Rc::clone(&shown);
    effect(move || {
        let row = titles.with(|titles| titles.join(" "));
        place.borrow_mut().push(row);
    });

    order.set("title");
    app.settle();
    search.set(Some("M".into()));
    app.settle();
    order.set("id");
    app.settle();
    batch(|| (order.set("id DESC"), search.set(None)));
    app.settle();
    let expected = [
        "Milk Bread Salt",
        "Bread Milk Salt",
        "Milk",
        "Salt Bread Milk",
    ];
    assert_eq!(*shown.borrow(), expected);
}

#[test]
fn live_with_keeps_the_rows_if_a_statement_fails() {
    let (mut app, database) = app_with_notes(&["Milk", "Bread"]);
    let order = signal("id");
    let titles: Live<String> = database.live_with(move || {
        let sql = format!("SELECT title FROM notes ORDER BY {}", order.get());
        (sql, ())
    });
    order.set("no_column");
    app.settle();
    assert!(titles.error().is_some());
    assert_eq!(titles.get(), ["Milk", "Bread"]);
    order.set("title");
    app.settle();
    assert_eq!(titles.error(), None);
    assert_eq!(titles.get(), ["Bread", "Milk"]);
}

#[test]
fn a_live_query_recovers_once_its_table_exists() {
    let (mut app, database) = app_with_notes(&[]);
    let prices: Live<i64> = database.live("SELECT cents FROM prices", ());
    app.settle();
    let error = prices.error();
    assert!(matches!(error, Some(Error::Sql(_))), "{error:?}");
    assert!(!prices.is_loading() && !prices.is_empty());

    database.execute("CREATE TABLE prices (cents INTEGER)", ());
    app.settle();
    assert_eq!((prices.error(), prices.is_empty()), (None, true));
    database.execute("INSERT INTO prices VALUES (250)", ());
    app.settle();
    assert_eq!(prices.get(), [250]);

    database.execute("ALTER TABLE prices RENAME TO old_prices", ());
    app.settle();
    assert!(prices.error().is_some());
    assert_eq!(prices.get(), [250]);
    database.execute("ALTER TABLE old_prices RENAME TO prices", ());
    app.settle();
    assert_eq!(prices.error(), None);
}

#[test]
fn a_panic_while_reading_a_row_does_not_stop_the_database() {
    #[derive(Clone, Debug)]
    struct Price;

    impl<'de> Deserialize<'de> for Price {
        fn deserialize<D: Deserializer<'de>>(_: D) -> Result<Self, D::Error> {
            panic!("a mistake in the test")
        }
    }

    let (mut app, database) = app_with_notes(&["Milk"]);
    let prices: Live<Price> = database.live("SELECT title FROM notes", ());
    assert_eq!(prices.error(), Some(Error::Panicked));
    let second = wait(&mut app, database.execute(INSERT, ("Bread",)));
    assert_eq!(second.map(|changes| changes.rows), Ok(1));
}

#[test]
fn the_ui_thread_does_not_free_the_rows_of_a_long_list() {
    static UI_THREAD: OnceLock<ThreadId> = OnceLock::new();
    static FREED_THERE: AtomicUsize = AtomicUsize::new(0);

    #[derive(Clone, Deserialize)]
    #[expect(dead_code, reason = "only the memory of a row matters")]
    struct Title(String);

    impl Drop for Title {
        fn drop(&mut self) {
            if UI_THREAD.get() == Some(&thread::current().id()) {
                FREED_THERE.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    UI_THREAD
        .set(thread::current().id())
        .expect("a test that runs once");
    let (mut app, database) = app_with_notes(&[]);
    let titles: Vec<String> = (0..500).map(|number| format!("\"{number}\"")).collect();
    let insert = "INSERT INTO notes (title) SELECT value FROM json_each(?1)";
    let titles = (format!("[{}]", titles.join(",")),);
    wait(&mut app, database.execute(insert, titles)).expect("500 notes");
    let notes: Live<Title> = database.live("SELECT title FROM notes ORDER BY id", ());
    app.settle();
    database.execute("UPDATE notes SET title = 'Milk' WHERE id = 1", ());
    app.settle();
    assert_eq!(notes.with(Vec::len), 500);
    assert_eq!(FREED_THERE.load(Ordering::Relaxed), 0);
}

#[test]
fn a_live_query_is_not_updated_for_each_write_of_a_burst() {
    let (mut app, database) = app_with_notes(&[]);
    let count: Live<i64> = database.live("SELECT count(*) FROM notes", ());
    let updates = count_updates(count);
    for number in 1..200 {
        database.execute(INSERT, (number.to_string(),));
    }
    wait(&mut app, database.execute(INSERT, ("Milk",))).expect("the last note");
    assert_eq!(count.get(), [200]);
    assert!(updates.get() < 150, "{} updates", updates.get());
}
