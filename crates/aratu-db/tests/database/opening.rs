//! Opens a database again with other tables, as a new version of an app does.

use aratu_db::prelude::*;
use aratu_db::{Db, Error};
use serde::Deserialize;

use crate::app::App;

mod first {
    use super::*;

    #[derive(Deserialize, Table)]
    #[table(name = "notes")]
    pub(super) struct Note {
        #[column(primary_key)]
        id: i64,
        title: String,
    }
}

mod second {
    use super::*;

    #[derive(Deserialize, Table)]
    #[table(name = "notes", index = [title])]
    pub(super) struct Note {
        #[column(primary_key)]
        id: i64,
        title: Option<String>,
        #[column(default = "it's new")]
        body: String,
        #[column(default = -1.5)]
        weight: f64,
    }
}

mod with_another_key {
    use super::*;

    #[derive(Deserialize, Table)]
    #[table(name = "notes")]
    pub(super) struct Note {
        #[column(primary_key)]
        title: String,
    }
}

async fn read(db: Db, sql: &str) -> Vec<String> {
    db.query(sql, ()).await.expect("rows")
}

async fn write(db: Db, sql: &str) {
    db.execute(sql, ()).await.expect("a change");
}

fn app_with_a_note() -> App {
    let mut app = App::open(tables![first::Note]);
    app.run(async |db| write(db, "INSERT INTO notes (id, title) VALUES (1, 'Milk')").await);
    app
}

fn saved_state(app: &mut App) -> Vec<String> {
    app.run(async |db| read(db, "SELECT value FROM _aratu_db WHERE key = 'schema'").await)
}

#[test]
fn rows_survive_a_change_of_the_tables() {
    let mut app = app_with_a_note();
    app.open_again(tables![second::Note]);
    app.run(async |db| {
        assert!(db.is_ready());
        write(db, "INSERT INTO notes (id, title) VALUES (2, NULL)").await;
        let notes = "SELECT concat_ws('|', id, title, body, weight) FROM notes ORDER BY id";
        assert_eq!(
            read(db, notes).await,
            ["1|Milk|it's new|-1.5", "2|it's new|-1.5"]
        );
        let indexes = "SELECT name FROM sqlite_master WHERE type = 'index' AND tbl_name = 'notes'";
        assert_eq!(read(db, indexes).await, ["notes__title__index"]);
    });
}

#[test]
fn a_table_that_other_code_changed_is_migrated_again() {
    let mut app = app_with_a_note();
    let first = saved_state(&mut app);
    app.open_again(tables![first::Note]);
    assert_eq!(saved_state(&mut app), first);
    app.run(async |db| write(db, "DROP TABLE notes").await);
    app.open_again(tables![first::Note]);
    assert_ne!(saved_state(&mut app), first);
    let notes = app.run(async |db| read(db, "SELECT title FROM notes").await);
    assert!(notes.is_empty());
}

#[test]
fn a_failed_migration_is_an_error_and_changes_nothing() {
    let mut app = app_with_a_note();
    app.open_again(tables![with_another_key::Note]);
    app.run(async |db| {
        assert!(!db.is_ready());
        let Some(Error::Cancelled(reason)) = db.error() else {
            panic!("{:?}", db.error());
        };
        let expected = "its primary key is `id`, but the app declares `title`";
        assert!(reason.contains(expected), "{reason}");
    });
    app.open_again(tables![first::Note]);
    let notes = app.run(async |db| read(db, "SELECT title FROM notes").await);
    assert_eq!(notes, ["Milk"]);
}
