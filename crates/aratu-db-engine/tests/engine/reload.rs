//! What `aratu run` needs of a file, as it puts a new version of the app in place of the old one. `scripts/test_reload.py` tries it.

use crate::app::{app_with_notes, wait};

#[test]
fn a_test_has_the_journal_of_an_app_that_is_shipped() {
    let (mut app, database) = app_with_notes(&["Milk"]);
    let journal = database.query::<String>("PRAGMA journal_mode", ());
    assert_eq!(wait(&mut app, journal), Ok(vec!["wal".to_owned()]));
}

#[test]
fn a_test_does_not_wait_for_the_disk() {
    let (mut app, database) = app_with_notes(&["Milk"]);
    let expected = i64::from(!cfg!(debug_assertions));
    let synchronous = database.query::<i64>("PRAGMA synchronous", ());
    assert_eq!(wait(&mut app, synchronous), Ok(vec![expected]));
}
