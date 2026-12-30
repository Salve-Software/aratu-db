//! An app that wrote its SQL by hand begins to use typed tables on the same file.

use aratu_db::database::{Database, Live};
use aratu_db::prelude::*;
use serde::Deserialize;

use crate::app::App;

const MIGRATIONS: &[&str] = &[
    "CREATE TABLE notes (id INTEGER PRIMARY KEY, title VARCHAR(80) NOT NULL, body TEXT)",
    "CREATE TABLE tags (note INTEGER NOT NULL REFERENCES notes (id) ON DELETE CASCADE, name TEXT NOT NULL)",
];

#[derive(Clone, Debug, PartialEq, Deserialize, Table)]
#[table(name = "notes", index = [title])]
struct Note {
    #[column(primary_key)]
    id: i64,
    title: String,
    body: String,
}

fn app_with_sql_by_hand() -> App {
    App::open_with(|| {
        let by_hand = Database::open("test.db", MIGRATIONS);
        by_hand.execute("INSERT INTO notes (title) VALUES ('Milk')", ());
        by_hand.execute("INSERT INTO tags VALUES (1, 'food')", ());
        Db::open("test.db", tables![Note])
    })
}

#[test]
fn typed_tables_adopt_the_rows_of_an_existing_file() {
    let mut app = app_with_sql_by_hand();
    app.run(async |db| {
        assert_eq!(db.error(), None);
        let milk = Note {
            id: 1,
            title: "Milk".into(),
            body: String::new(),
        };
        assert_eq!(db.select::<Note>().all().await, Ok(vec![milk]));
    });
}

#[test]
fn a_table_that_is_rebuilt_keeps_the_rows_that_refer_to_it() {
    let mut app = app_with_sql_by_hand();
    let tags = app.run(async |db| db.query::<String>("SELECT name FROM tags", ()).await);
    assert_eq!(tags, Ok(vec!["food".to_owned()]));
}

#[test]
fn both_ways_follow_the_writes_of_each_other() {
    let mut app = app_with_sql_by_hand();
    let db = app.db();
    let (_scope, titles) = aratu::scope(|| {
        let titles: Live<String> = db.database().live("SELECT title FROM notes", ());
        titles
    });
    let change = db.update::<Note>().set(Note::title, "Oat milk");
    change.every_row().run();
    app.settle();
    assert_eq!(titles.get_untracked(), ["Oat milk"]);
}
