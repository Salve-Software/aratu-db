use std::cell::RefCell;
use std::rc::Rc;

use aratu::{Headless, effect};
use aratu_db_engine::Live;

use crate::app::{INSERT, Note, app_with_notes};

const ALL: &str = "SELECT * FROM notes";

#[test]
fn the_first_rows_are_there_at_once() {
    let (_app, database) = app_with_notes(&["Milk"]);
    let notes: Live<Note> = database.live(ALL, ());
    assert_eq!(notes.with(Vec::len), 1);
}

#[test]
fn the_first_rows_of_a_slow_disk_come_later() {
    let (mut app, database) = app_with_notes(&["Milk"]);
    Headless::set_slow_disk(true);
    let notes: Live<Note> = database.live(ALL, ());
    assert_eq!(notes.with(Vec::len), 0);
    app.settle();
    assert_eq!(notes.with(Vec::len), 1);
}

#[test]
fn rows_that_are_still_loading_are_not_reported_as_empty() {
    let (mut app, database) = app_with_notes(&[]);
    Headless::set_slow_disk(true);
    let notes: Live<Note> = database.live(ALL, ());
    let states = Rc::new(RefCell::new(Vec::new()));
    let place = Rc::clone(&states);
    effect(move || {
        let state = (notes.is_loading(), notes.is_empty());
        place.borrow_mut().push(state);
    });
    app.settle();
    database.execute(INSERT, ("Milk",));
    app.settle();
    let expected = [(true, false), (false, true), (false, false)];
    assert_eq!(*states.borrow(), expected);
}
