//! The Studio asks an app without a window.

#![cfg(debug_assertions)]

use std::cell::RefCell;
use std::rc::Rc;

use aratu::net::{Message, WebSocket, accept_sockets_with};
use aratu::{Headless, column, spawn};
use aratu_db_core::{ColumnKind, ColumnSchema, TableSchema};
use aratu_db_engine::Database;
use serde_json::{Value as Json, json};

const fn column_of(name: &'static str, kind: ColumnKind) -> ColumnSchema {
    ColumnSchema {
        name,
        kind,
        is_nullable: false,
        default: None,
        zero: None,
    }
}

const TASKS: TableSchema = TableSchema {
    name: "tasks",
    primary_key: "id",
    columns: &[
        column_of("id", ColumnKind::Text),
        column_of("title", ColumnKind::Text),
        column_of("is_done", ColumnKind::Boolean),
        ColumnSchema {
            is_nullable: true,
            ..column_of("size", ColumnKind::Integer)
        },
        column_of("updated_at", ColumnKind::DateTime),
    ],
    indexes: &[],
    relations: &[],
    clock: Some("updated_at"),
    can_recreate: false,
};

const SCHEMA: &[&str] = &[
    "CREATE TABLE tasks (id TEXT PRIMARY KEY NOT NULL, title TEXT NOT NULL, is_done INTEGER NOT NULL DEFAULT 0, \
        size INTEGER, updated_at TEXT NOT NULL, deleted_at TEXT)",
    "CREATE TABLE _internal (id INTEGER PRIMARY KEY, key TEXT)",
];

#[derive(Clone, Default)]
struct Page {
    socket: Rc<RefCell<Option<WebSocket>>>,
    heard: Rc<RefCell<Vec<Json>>>,
}

struct Studio {
    app: Headless,
    database: Database,
    page: Page,
}

impl Page {
    fn connect(&self, socket: WebSocket) {
        self.socket.replace(Some(socket.clone()));
        let heard = Rc::clone(&self.heard);
        spawn(async move {
            while let Ok(Some(message)) = socket.receive().await {
                heard.borrow_mut().push(message.parse().expect("JSON"));
            }
        });
    }
}

impl Studio {
    fn open() -> Self {
        let mut app = Headless::new(100.0, 100.0, 1.0, column);
        let page = Page::default();
        let connecting = page.clone();
        accept_sockets_with(move |request, socket| {
            assert_eq!(request.url.trim_end_matches('/'), "ws://localhost:7377");
            connecting.connect(socket);
            Ok(())
        });
        let database = Database::open("app.db", SCHEMA);
        aratu_db_studio_client::start(database.clone(), "app.db", &[&TASKS]);
        app.settle();
        Self {
            app,
            database,
            page,
        }
    }

    fn heard(&self) -> Vec<Json> {
        self.page.heard.take()
    }

    fn ask(&mut self, command: Json) -> Result<Json, String> {
        self.heard();
        let mut command = command;
        command["id"] = "7".into();
        command["deviceId"] = "relayed as it is".into();
        let socket = self.page.socket.borrow().clone().expect("a socket");
        socket.send(Message::json(&command).expect("JSON"));
        self.app.settle();
        let answers = self.heard().into_iter();
        let mut answers = answers.filter(|heard| heard["id"] == "7");
        let answer = answers.next().expect("an answer");
        if answer["ok"] == true {
            Ok(answer["result"].clone())
        } else {
            Err(answer["error"].as_str().expect("a reason").to_owned())
        }
    }

    fn insert(&mut self, id: &str) {
        let sql = "INSERT INTO tasks (id, title, updated_at) VALUES (?1, 'Milk', '2026-12-31T10:00:00.000Z')";
        self.database.execute(sql, (id,));
        self.app.settle();
    }

    fn rows(&mut self) -> Vec<Json> {
        let rows = self.ask(json!({ "type": "queryRows", "table": "tasks" }));
        rows.expect("the rows").as_array().expect("a list").clone()
    }
}

#[test]
fn an_app_says_who_it_is_and_tells_of_each_change() {
    let mut studio = Studio::open();
    let greeting = studio.heard().remove(0);
    assert_eq!(
        (&greeting["role"], &greeting["dbName"]),
        (&json!("app"), &json!("app.db"))
    );
    assert_eq!(greeting["platform"], std::env::consts::OS);
    assert!(
        greeting["deviceId"]
            .as_str()
            .is_some_and(|id| id.len() == 16)
    );
    studio.insert("a");
    assert_eq!(
        studio.heard(),
        [json!({ "type": "change", "tables": ["tasks"] })]
    );
}

#[test]
fn an_app_connects_again_as_the_same_one_once_the_studio_is_back() {
    let mut studio = Studio::open();
    let first = studio.heard();
    studio.page.socket.take().expect("a socket").close();
    studio.app.settle();
    assert!(studio.heard().is_empty());
    studio.app.advance(2.1);
    studio.app.settle();
    assert_eq!(studio.heard(), first);
    studio.insert("a");
    assert_eq!(studio.heard().len(), 1);
}

#[test]
fn the_page_reads_tables_columns_and_rows() {
    let mut studio = Studio::open();
    let tables = studio.ask(json!({ "type": "listTables" }));
    assert_eq!(
        tables,
        Ok(json!([{ "name": "_internal" }, { "name": "tasks" }]))
    );
    let columns = studio.ask(json!({ "type": "tableInfo", "table": "tasks" }));
    let columns = columns.expect("the columns");
    let id = json!({
        "cid": 0, "name": "id", "type": "TEXT", "notnull": 1, "dflt_value": null, "pk": 1, "kind": "text", "isMade": true,
    });
    assert_eq!(
        (columns.as_array().map(Vec::len), &columns[0]),
        (Some(6), &id)
    );
    for id in ["a", "b", "c"] {
        studio.insert(id);
    }
    let page = json!({ "type": "queryRows", "table": "tasks", "limit": 2, "offset": 1 });
    let page = studio.ask(page).expect("a page");
    let ids: Vec<_> = page
        .as_array()
        .expect("a list")
        .iter()
        .map(|row| &row["id"])
        .collect();
    assert_eq!(ids, ["b", "c"]);
}

#[test]
fn a_column_is_told_as_the_app_declares_it() {
    let mut studio = Studio::open();
    let mut told = |table: &str| {
        let columns = studio.ask(json!({ "type": "tableInfo", "table": table }));
        let columns = columns.expect("the columns");
        let columns = columns.as_array().expect("a list").iter();
        let told = columns.map(|column| (column["kind"].clone(), column["isMade"] == true));
        told.collect::<Vec<_>>()
    };
    let expected = [
        ("text", true),
        ("text", false),
        ("boolean", false),
        ("integer", false),
        ("date", true),
        ("date", false),
    ];
    assert_eq!(
        told("tasks"),
        expected.map(|(kind, is_made)| (json!(kind), is_made))
    );
    assert_eq!(told("_internal"), [(Json::Null, true), (Json::Null, false)]);
}

#[test]
fn a_new_row_gets_its_key_and_its_date() {
    let mut studio = Studio::open();
    let values = json!({ "title": "Milk", "is_done": "true", "size": "" });
    let inserted = studio.ask(json!({ "type": "insertRow", "table": "tasks", "values": values }));
    assert_eq!(inserted, Ok(json!({ "inserted": true })));
    let row = studio.rows().remove(0);
    assert_eq!(row["id"].as_str().map(str::len), Some(36));
    assert_eq!((&row["is_done"], &row["size"]), (&json!(1), &Json::Null));
    assert!(
        row["updated_at"]
            .as_str()
            .is_some_and(|date| date.ends_with('Z'))
    );
}

#[test]
fn a_changed_row_gets_another_date_and_a_value_of_its_column() {
    let mut studio = Studio::open();
    studio.insert("a");
    let mut change = |column: &str, value: &str| {
        let values = json!({ column: value });
        let key = json!({ "type": "updateRow", "table": "tasks", "primaryKey": "id", "primaryKeyValue": "a" });
        let mut command = key;
        command["values"] = values;
        studio.ask(command)
    };
    let done = Ok(json!({ "updated": true }));
    assert_eq!(change("title", "Bread"), done);
    assert_eq!(change("size", "12"), done);
    assert_eq!(
        change("size", "large"),
        Err("`size` takes a whole number".into())
    );
    assert_eq!(
        change("is_done", "yes"),
        Err("`is_done` takes true or false".into())
    );
    let date = "`deleted_at` takes a date as 2026-12-31T10:00:00.000Z";
    assert_eq!(change("deleted_at", "today"), Err(date.into()));
    assert_eq!(change("deleted_at", ""), done);
    let row = studio.rows().remove(0);
    assert_eq!((&row["title"], &row["size"]), (&json!("Bread"), &json!(12)));
    assert_ne!(row["updated_at"], "2026-12-31T10:00:00.000Z");
}

#[test]
fn a_row_that_is_gone_cannot_be_changed() {
    let mut studio = Studio::open();
    let command = json!({
        "type": "updateRow", "table": "tasks", "values": { "title": "Bread" },
        "primaryKey": "id", "primaryKeyValue": "a",
    });
    let error = studio.ask(command);
    assert_eq!(error, Err("Studio: the row is not there any more".into()));
}

#[test]
fn rows_and_tables_are_deleted_but_no_internal_table() {
    let mut studio = Studio::open();
    for id in ["a", "b", "c"] {
        studio.insert(id);
    }
    let delete = json!({ "type": "deleteRow", "table": "tasks", "primaryKey": "id", "primaryKeyValue": "a" });
    assert_eq!(studio.ask(delete), Ok(json!({ "deleted": true })));
    assert_eq!(studio.rows().len(), 2);
    let truncate = studio.ask(json!({ "type": "truncateTable", "table": "tasks" }));
    assert_eq!(truncate, Ok(json!({ "truncated": true })));
    assert!(studio.rows().is_empty());
    let drop = |table: &str| json!({ "type": "dropTable", "table": table });
    assert_eq!(studio.ask(drop("tasks")), Ok(json!({ "dropped": true })));
    let refusal = "Studio: internal tables can only be truncated, not dropped";
    assert_eq!(studio.ask(drop("_internal")), Err(refusal.into()));
}

#[test]
fn sql_by_hand_returns_its_rows_and_not_too_many() {
    let mut studio = Studio::open();
    let mut run = |sql: &str| studio.ask(json!({ "type": "execute", "sql": sql }));
    assert_eq!(
        run("SELECT 1 AS b, 'x' AS a"),
        Ok(json!([{ "b": 1, "a": "x" }]))
    );
    assert_eq!(
        run("INSERT INTO _internal (key) VALUES ('a')"),
        Ok(json!([]))
    );
    assert_eq!(
        run("SELECT count(*) AS count FROM _internal"),
        Ok(json!([{ "count": 1 }]))
    );
    let error = run("SELECT * FROM missing").expect_err("no such table");
    assert!(error.contains("no such table: missing"), "{error}");
    let many = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n) SELECT i FROM n";
    let many = run(many).expect("some rows");
    let many = many.as_array().expect("a list");
    assert_eq!(
        (many.len(), &many[1_000]),
        (1_001, &json!({ "…": "only the first 1000 rows are shown" }))
    );
}

#[test]
fn what_is_no_command_is_left_alone() {
    let mut studio = Studio::open();
    studio.heard();
    let socket = studio.page.socket.borrow().clone().expect("a socket");
    for text in [
        "",
        "{",
        "[]",
        r#"{"type":"listTables"}"#,
        r#"{"id":7,"type":"listTables"}"#,
    ] {
        socket.send(Message::Text(text.to_owned()));
    }
    studio.app.settle();
    assert!(studio.heard().is_empty());
    let error = studio.ask(json!({ "type": "fly" }));
    assert_eq!(error, Err("Studio: unknown command type \"fly\"".into()));
}
