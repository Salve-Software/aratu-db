use aratu::Headless;
use aratu_db_engine::{Database, Live};
use serde::Deserialize;

use crate::app::{Note, app_with_notes, note, wait};

fn error_of(app: &mut Headless, database: &Database, sql: &str) -> String {
    let error = wait(app, database.query::<Note>(sql, ()));
    error.expect_err("a row that does not fit").to_string()
}

#[test]
fn a_struct_takes_the_columns_by_name() {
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

    let (mut app, database) = app_with_notes(&[]);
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
}

#[test]
fn a_struct_can_take_the_columns_in_order() {
    let (mut app, database) = app_with_notes(&["Milk"]);
    let sql = "SELECT id, title AS name, done AS is_done FROM notes";
    let by_name = database.query::<Note>(sql, ());
    wait(&mut app, by_name).expect_err("columns with other names");
    let in_order = database.query_in_order::<Note>(sql, ());
    assert_eq!(wait(&mut app, in_order), Ok(vec![note(1, "Milk")]));
    let live: Live<Note> = database.live_in_order(move || (sql, ()));
    assert_eq!(live.get(), [note(1, "Milk")]);
}

#[test]
fn a_tuple_takes_the_columns_by_position() {
    let (mut app, database) = app_with_notes(&[]);
    let pairs = database.query("SELECT ?1, ?2", ("água", 7));
    assert_eq!(wait(&mut app, pairs), Ok(vec![("água".to_owned(), 7_u8)]));
    let numbers = database.query("SELECT value FROM json_each('[1, 2, 3]')", ());
    assert_eq!(wait(&mut app, numbers), Ok(vec![1_i64, 2, 3]));
}

#[test]
fn an_error_names_the_column_that_does_not_fit() {
    let (mut app, database) = app_with_notes(&[]);
    assert_eq!(
        error_of(
            &mut app,
            &database,
            "SELECT 1 AS id, 'Milk' AS title, 'no' AS done"
        ),
        "cannot read a row: column `done`: string \"no\" is not a boolean"
    );
    assert_eq!(
        error_of(&mut app, &database, "SELECT 1 AS id, 1 AS done"),
        "cannot read a row: the query has no column `title`"
    );
}

#[test]
fn an_error_suggests_an_option_for_null() {
    let (mut app, database) = app_with_notes(&[]);
    assert_eq!(
        error_of(
            &mut app,
            &database,
            "SELECT 1 AS id, NULL AS title, 1 AS done"
        ),
        "cannot read a row: column `title`: NULL is not a string, and an `Option` takes both"
    );
    let sum = database.query::<f64>("SELECT sum(id) AS sum FROM notes", ());
    let error = wait(&mut app, sum).expect_err("no notes to sum");
    assert_eq!(
        error.to_string(),
        "cannot read a row: column `sum`: NULL is not f64, and an `Option` takes both"
    );
}
