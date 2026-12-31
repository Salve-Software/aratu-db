//! An app that syncs while it is closed.

use std::time::Duration;

use aratu::net::{Request, respond_after, respond_with};
use aratu::refresh::{refreshes_every, wake};
use aratu::{Config, Error, Headless, column, list_of, text};
use aratu_db::prelude::*;
use aratu_db::{Moment, TestServer, Tokens, When, sync_in_background};
use serde::Deserialize;
use serde_json::json;

#[derive(Clone, PartialEq, Deserialize, Table)]
#[table(name = "tasks")]
struct Task {
    #[column(primary_key)]
    id: String,
    title: String,
    #[column(updated_at)]
    updated_at: Moment,
}

const INTERVAL: Duration = Duration::from_hours(6);

fn open_with(when: When) -> Db {
    let server = Server::at("https://api.example.com").when(when).table(
        Rest::<Task>::at("/tasks")
            .page_size(10)
            .last_write_wins(Task::updated_at),
    );
    Db::open_synced("tasks.db", tables![Task], server)
}

fn open_database() -> Db {
    open_with(When::NEVER)
}

fn run() -> Result<(), Error> {
    sync_in_background(INTERVAL, open_database);
    aratu::run(Config::default(), || {
        let db = open_database();
        let count = db.select::<Task>().live_count();
        let tasks = db.select::<Task>().limit(5).live();
        let add = move || {
            drop(db.insert(Task {
                id: "new".into(),
                title: "Written offline".into(),
                updated_at: Moment::now(),
            }));
        };
        column()
            .child(text("Add").on_tap(add))
            .child(text(move || format!("{:?} tasks", count.get())))
            .child(list_of(
                tasks,
                |task| task.id.clone(),
                |task| text(move || task.get().title),
            ))
    })
}

#[test]
fn an_app_that_opens_asks_the_system_to_be_woken() {
    let _app = Headless::launch(run);
    assert_eq!(refreshes_every(), Some(INTERVAL));
}

#[test]
fn what_was_written_offline_is_sent_and_what_is_new_is_there_as_the_app_opens() {
    let mut app = Headless::launch(run);
    let server = TestServer::start();
    app.tap("Add");
    app.settle();
    server.add("/tasks", json!({ "title": "From the server" }));
    wake(&mut app, run, []);
    assert_eq!(server.rows("/tasks").len(), 2);
    server.requests();
    app.relaunch(run);
    app.settle();
    assert!(app.find("From the server").is_some() && app.find("Written offline").is_some());
    assert!(server.requests().is_empty());
}

#[test]
fn a_database_that_syncs_as_it_opens_is_still_synced_once() {
    fn run() -> Result<(), Error> {
        sync_in_background(INTERVAL, || open_with(When::default()));
        aratu::run(Config::default(), || {
            open_with(When::default());
            column()
        })
    }
    let mut app = Headless::launch(run);
    let server = TestServer::start();
    app.settle();
    server.requests();
    wake(&mut app, run, []);
    assert_eq!(server.requests(), ["GET /tasks"]);
}

#[test]
fn a_session_in_the_background_ends_in_time_and_the_next_one_goes_on() {
    fn run() -> Result<(), Error> {
        sync_in_background(INTERVAL, || open_with(When::default()));
        aratu::run(Config::default(), || {
            let count = open_database().select::<Task>().live_count();
            text(move || format!("{:?} tasks", count.get()))
        })
    }
    let mut app = Headless::launch(run);
    let server = TestServer::start();
    for number in 0..300 {
        server.add("/tasks", json!({ "title": format!("Task {number}") }));
    }
    let answering = server.clone();
    let answer = move |request: &Request| Ok(answering.answer_to(request));
    respond_after(Duration::from_secs(1), answer.clone());
    wake(&mut app, run, []);
    let first = server.requests().len();
    assert!((5..=18).contains(&first), "{first} requests of 34");
    respond_with(answer);
    wake(&mut app, run, []);
    let rest = server.requests().len();
    assert!(first + rest < 40, "{first} and {rest} requests of 34");
    app.relaunch(run);
    app.settle();
    assert!(app.find("Some(300) tasks").is_some());
}

#[test]
fn nothing_is_asked_while_nobody_is_signed_in() {
    fn open_with_account() -> Db {
        let server = Server::at("https://api.example.com")
            .credentials(OAuth2::new("/auth/refresh"))
            .when(When::NEVER)
            .table(Rest::<Task>::at("/tasks").last_write_wins(Task::updated_at));
        Db::open_synced("tasks.db", tables![Task], server)
    }
    fn run() -> Result<(), Error> {
        sync_in_background(INTERVAL, open_with_account);
        aratu::run(Config::default(), || {
            let db = open_with_account();
            text("Sign in").on_tap(move || db.sign_in(Tokens::new("abc")))
        })
    }
    let mut app = Headless::launch(run);
    let server = TestServer::start();
    server.require_token("abc");
    wake(&mut app, run, []);
    assert!(server.requests().is_empty());
    app.relaunch(run);
    app.tap("Sign in");
    app.settle();
    server.requests();
    wake(&mut app, run, []);
    assert_eq!(server.requests(), ["GET /tasks"]);
}
