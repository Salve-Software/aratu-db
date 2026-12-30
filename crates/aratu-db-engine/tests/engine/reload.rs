//! What `aratu run` needs of a file, as it puts a new version of the app in place of the old one.

use crate::app::{app_with_notes, wait};

const IS_SQLITE_IN_THE_APP: bool = cfg!(any(feature = "bundled", not(target_vendor = "apple")));

#[test]
fn only_an_app_that_can_reload_does_without_a_wal() {
    let (mut app, database) = app_with_notes(&["Milk"]);
    let can_reload = cfg!(debug_assertions) && IS_SQLITE_IN_THE_APP;
    let expected = if can_reload { "delete" } else { "wal" };
    let journal = database.query::<String>("PRAGMA journal_mode", ());
    assert_eq!(wait(&mut app, journal), Ok(vec![expected.to_owned()]));
}
