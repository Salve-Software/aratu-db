//! A server that `Rest` does not fit: it numbers its changes, and takes the keys of the app.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use aratu::net::{Method, Request, Response, respond_with};
use aratu_db::prelude::*;
use aratu_db::{Client, Moment, Pulled, Pushed, SyncError};
use serde::Deserialize;
use serde_json::{Value as Json, json};

use crate::app::{App, Task, last_write_wins, only_tasks, server, task};

#[derive(Default)]
struct Log {
    changes: BTreeMap<String, (u64, Option<Json>)>,
    number: u64,
}

impl Log {
    fn write(&mut self, id: &str, document: Option<Json>) {
        self.number += 1;
        self.changes.insert(id.into(), (self.number, document));
    }

    fn after(&self, number: u64) -> Json {
        let changes = self.changes.iter().filter(|(_, (at, _))| *at > number);
        let changes = changes.map(|(id, (_, document))| json!({ "id": id, "document": document }));
        json!({ "changes": changes.collect::<Vec<_>>(), "last": self.number })
    }

    fn answer(&mut self, request: &Request) -> Response {
        let (_, path) = request.url.rsplit_once('/').unwrap_or_default();
        let body = match (request.method, path.strip_prefix("changes?after=")) {
            (Method::Get, Some(number)) => self.after(number.parse().expect("a number")),
            (Method::Put, _) => {
                self.write(path, serde_json::from_slice(&request.body).ok());
                Json::Null
            }
            (Method::Delete, _) => {
                self.write(path, None);
                Json::Null
            }
            _ => panic!("{} {}", request.method.name(), request.url),
        };
        Response {
            status: 200,
            body: body.to_string().into_bytes(),
            ..Response::default()
        }
    }
}

#[derive(Deserialize)]
struct Changes {
    changes: Vec<Change>,
    last: u64,
}

#[derive(Deserialize)]
struct Change {
    id: String,
    document: Option<Document>,
}

#[derive(Deserialize)]
struct Document {
    text: String,
    at: i64,
}

struct ByNumber;

impl Adapter for ByNumber {
    type Table = Task;
    const KEEPS_KEYS: bool = true;

    async fn pull(
        &self,
        client: &Client,
        cursor: Option<String>,
        _: u32,
    ) -> Result<Pulled<Task>, SyncError> {
        let after = cursor.unwrap_or_else(|| "0".into());
        let read = |changes: Changes| {
            let mut pulled = Pulled {
                saved: Vec::new(),
                deleted: Vec::new(),
                cursor: Some(changes.last.to_string()),
                has_more: false,
            };
            for Change { id, document } in changes.changes {
                match document {
                    Some(Document { text, at }) => pulled.saved.push(Task {
                        title: text,
                        updated_at: Moment::from_unix_millis(at),
                        ..task(&id)
                    }),
                    None => pulled.deleted.push(id),
                }
            }
            pulled
        };
        client
            .get("/changes")
            .query([("after", &after)])
            .read(read)
            .await
    }

    async fn push(&self, client: &Client, change: Pushed<Task>) -> Result<Option<Task>, SyncError> {
        match change {
            Pushed::Insert(task) | Pushed::Update(task) => {
                let document = json!({ "text": task.title, "at": task.updated_at.unix_millis() });
                let request = client.put(&format!("/tasks/{}", task.id));
                request.json(&document)?.send().await?;
            }
            Pushed::Delete(id) => client.delete(&format!("/tasks/{id}")).send().await?,
        }
        Ok(None)
    }
}

fn app_with_a_log() -> (App, Rc<RefCell<Log>>) {
    let app = App::open_with(|| only_tasks(ByNumber.last_write_wins(Task::updated_at)));
    let log = Rc::new(RefCell::new(Log::default()));
    let answering = Rc::clone(&log);
    respond_with(move |request: &Request| Ok(answering.borrow_mut().answer(request)));
    (app, log)
}

#[test]
fn an_adapter_sends_and_fetches_by_its_own_requests() {
    let (mut app, log) = app_with_a_log();
    app.insert(task("a"));
    app.insert(task("b"));
    log.borrow_mut()
        .write("c", Some(json!({ "text": "Milk", "at": 5 })));
    let report = app.sync().expect("a session");
    assert_eq!((report.sent, report.saved), (2, 1));
    assert_eq!(app.titles(), ["Task a", "Task b", "Milk"]);
    app.rename("c", "Bread");
    app.delete("a");
    log.borrow_mut().write("b", None);
    let report = app.sync().expect("a session");
    assert_eq!((report.sent, report.deleted), (2, 1));
    assert_eq!(app.titles(), ["Bread"]);
    let log = log.borrow();
    assert_eq!(
        log.changes["c"].1.as_ref().expect("a document")["text"],
        "Bread"
    );
    assert_eq!((&log.changes["a"].1, &log.changes["b"].1), (&None, &None));
}

#[test]
fn a_change_is_given_up_by_an_adapter_that_cannot_ask_for_one_row() {
    let (mut app, log) = app_with_a_log();
    log.borrow_mut()
        .write("c", Some(json!({ "text": "Milk", "at": 5 })));
    app.sync().expect("a session");
    app.rename("c", "Bread");
    app.run(async |db| db.give_up::<Task>("c".into()).await)
        .expect("it is given up");
    assert_eq!(app.titles(), ["Milk"]);
    assert!(app.waiting().is_empty());
}

#[test]
fn headers_are_sent_with_each_request_or_with_those_of_one_table() {
    let mut app = App::open_with(|| {
        let tasks = crate::app::tasks().header("X-List", "tasks");
        let projects = Rest::<crate::app::Project>::at("/projects").server_wins();
        let server = server().header("X-App", "7");
        server.table(projects).table(tasks.server_wins())
    });
    let seen = Rc::new(RefCell::new(Vec::new()));
    let (seeing, server) = (Rc::clone(&seen), app.server.clone());
    respond_with(move |request: &Request| {
        let header = |name: &str| {
            let mut headers = request.headers.iter();
            let header = headers.find(|(known, _)| known == name);
            header.map(|(_, value)| value.clone())
        };
        seeing
            .borrow_mut()
            .push((header("X-App"), header("X-List")));
        Ok(server.answer_to(request))
    });
    app.insert(task("a"));
    app.sync().expect("a session");
    let (all, list) = (Some("7".to_owned()), Some("tasks".to_owned()));
    let expected = [
        (all.clone(), list.clone()),
        (all.clone(), None),
        (all, list),
    ];
    let mut seen = seen.take();
    seen[1..].sort_by_key(|(_, list)| list.clone());
    assert_eq!(seen, expected);
}

#[test]
fn a_server_says_how_long_to_wait_and_is_not_waited_for_too_long() {
    for (seconds, is_sent) in [("10", true), ("600", false)] {
        let mut app = App::open_with(last_write_wins);
        let count = Rc::new(RefCell::new(0));
        let (counting, server) = (Rc::clone(&count), app.server.clone());
        respond_with(move |request: &Request| {
            *counting.borrow_mut() += 1;
            if *counting.borrow() > 1 {
                return Ok(server.answer_to(request));
            }
            let headers = vec![("Retry-After".to_owned(), seconds.to_owned())];
            Ok(Response {
                status: 429,
                headers,
                ..Response::default()
            })
        });
        app.insert(task("a"));
        let start = aratu::now();
        let _session = app.db().sync::<Task>();
        app.wait(5);
        assert_eq!(*count.borrow(), 1);
        app.wait(15);
        assert_eq!(app.waiting().is_empty(), is_sent);
        assert!(start.elapsed() < Duration::from_mins(1));
    }
}
