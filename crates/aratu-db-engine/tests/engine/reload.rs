//! What `aratu run` needs of a file, as it puts a new version of the app in place of the old one.

use crate::app::{app_with_notes, wait};

#[test]
fn only_an_app_that_can_reload_does_without_a_wal() {
    let (mut app, database) = app_with_notes(&["Milk"]);
    let expected = if cfg!(debug_assertions) {
        "delete"
    } else {
        "wal"
    };
    let journal = database.query::<String>("PRAGMA journal_mode", ());
    assert_eq!(wait(&mut app, journal), Ok(vec![expected.to_owned()]));
}
