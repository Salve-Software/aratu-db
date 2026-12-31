use std::cell::RefCell;
use std::rc::Rc;

use aratu::{column, show, signal, text};
use aratu_db_engine::{Database, Live};

use crate::app::{INSERT, app_with_notes, wait};

type Heard = Rc<RefCell<Vec<String>>>;

fn listen_to(database: &Database) -> Heard {
    let heard = Heard::default();
    let place = Rc::clone(&heard);
    database.on_change(move |tables| place.borrow_mut().push(tables.join(" ")));
    heard
}

#[test]
fn on_change_names_the_written_tables() {
    let (mut app, database) = app_with_notes(&[]);
    let heard = listen_to(&database);
    let mut tables_after = |sql: &str| {
        wait(&mut app, database.execute(sql, ())).expect("a statement");
        heard.take().join("; ")
    };
    let insert = "INSERT INTO notes (title) VALUES ('Milk')";
    assert_eq!(tables_after(insert), "notes");
    assert_eq!(tables_after("INSERT INTO tags VALUES (1, 'food')"), "tags");
    assert_eq!(tables_after("DELETE FROM notes"), "notes tags");
    let create = "CREATE TABLE boats (name TEXT)";
    assert_eq!(tables_after(create), "sqlite_master");
}

#[test]
fn on_change_ignores_statements_that_changed_nothing() {
    let (mut app, database) = app_with_notes(&["Milk"]);
    let heard = listen_to(&database);
    let none = database.execute("UPDATE notes SET done = 1 WHERE id = 7", ());
    wait(&mut app, none).expect("no such note");
    let refused = database.execute("INSERT INTO tags VALUES (7, 'food')", ());
    wait(&mut app, refused).expect_err("no such note");
    assert!(heard.borrow().is_empty());
}

#[test]
fn on_change_ends_with_its_scope() {
    let (mut app, database) = app_with_notes(&[]);
    let (heard, is_listening) = (Heard::default(), signal(true));
    let (place, listened) = (Rc::clone(&heard), database.clone());
    let screen = move || {
        let place = Rc::clone(&place);
        listened.on_change(move |tables| place.borrow_mut().push(tables.join(" ")));
        text("Listening")
    };
    app.reload(move || column().child(show(is_listening, screen)));
    wait(&mut app, database.execute(INSERT, ("Milk",))).expect("a new note");
    assert_eq!(heard.take(), ["notes"]);
    is_listening.set(false);
    app.settle();
    wait(&mut app, database.execute(INSERT, ("Bread",))).expect("a new note");
    assert!(heard.borrow().is_empty());
}

#[test]
fn on_change_comes_after_the_live_queries() {
    let (mut app, database) = app_with_notes(&[]);
    let count: Live<i64> = database.live("SELECT count(*) FROM notes", ());
    let counted = signal(0);
    database.on_change(move |_| counted.set(count.with(|count| count[0])));
    database.execute(INSERT, ("Milk",));
    app.settle();
    assert_eq!(counted.get(), 1);
}

#[test]
fn on_change_does_not_hear_of_each_write_of_a_burst() {
    let (mut app, database) = app_with_notes(&[]);
    let heard = listen_to(&database);
    for number in 1..200 {
        database.execute(INSERT, (number.to_string(),));
    }
    wait(&mut app, database.execute(INSERT, ("Milk",))).expect("the last note");
    let count = heard.borrow().len();
    assert!((1..150).contains(&count), "{count} times");
}

#[test]
fn on_change_does_not_hear_of_a_table_that_is_written_without_telling() {
    let (mut app, database) = app_with_notes(&[]);
    let heard = listen_to(&database);
    let count: Live<i64> = database.live("SELECT count(*) FROM notes", ());
    let silent = database.transaction(|tx| {
        tx.without_telling("notes", |tx| {
            tx.execute(INSERT, ("Milk",))?;
            tx.execute("INSERT INTO tags VALUES (1, 'food')", ())
        })
    });
    wait(&mut app, silent).expect("a note with a tag");
    assert_eq!((heard.take(), count.get()), (vec!["tags".into()], vec![1]));
    let half_silent = database.transaction(|tx| {
        tx.without_telling("notes", |tx| tx.execute(INSERT, ("Bread",)))?;
        tx.execute(INSERT, ("Eggs",))
    });
    wait(&mut app, half_silent).expect("two notes");
    assert_eq!((heard.take(), count.get()), (vec!["notes".into()], vec![3]));
}
