//! A server that has a problem: with everything, with one row, or with the order of its writes.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use aratu::net::{Error, Method, Request, Response, respond_after, respond_with};
use aratu_db::SyncError;
use serde_json::{Value as Json, json};

use crate::app::{App, last_write_wins, task};

fn app_with_five_tasks() -> App {
    let mut app = App::open();
    for id in ["a", "b", "c", "d", "e"] {
        app.insert(task(id));
    }
    app
}

fn answer_all(app: &App) {
    let server = app.server.clone();
    respond_with(move |request: &Request| Ok(server.answer_to(request)));
}

fn answer_with_status(status: u16) -> Rc<Cell<usize>> {
    let count = Rc::new(Cell::new(0));
    let counting = Rc::clone(&count);
    respond_with(move |_: &Request| {
        counting.set(counting.get() + 1);
        Ok(Response {
            status,
            ..Response::default()
        })
    });
    count
}

fn is_about(request: &Request, title: &str) -> bool {
    String::from_utf8_lossy(&request.body).contains(title)
}

#[test]
fn a_server_that_is_down_is_not_asked_for_each_row() {
    for status in [429, 502, 503, 504] {
        let mut app = app_with_five_tasks();
        let count = answer_with_status(status);
        let error = app.sync().expect_err("the server is down");
        assert!(matches!(error, SyncError::Refused { status: known, .. } if known == status));
        assert_eq!(count.get(), 3);
        assert_eq!(app.waiting().len(), 5);
        answer_all(&app);
        assert_eq!(app.sync().map(|report| report.sent), Ok(5));
    }
}

#[test]
fn a_server_that_fails_with_every_row_is_given_up_after_some() {
    let mut app = app_with_five_tasks();
    let count = answer_with_status(500);
    app.sync().expect_err("the server fails");
    assert_eq!(count.get(), 9);
}

#[test]
fn one_row_that_the_server_fails_with_does_not_hold_up_the_others() {
    let mut app = app_with_five_tasks();
    let server = app.server.clone();
    respond_with(move |request: &Request| {
        if is_about(request, "Task b") {
            return Ok(Response {
                status: 500,
                ..Response::default()
            });
        }
        Ok(server.answer_to(request))
    });
    let report = app.sync().expect("a session");
    assert_eq!((report.sent, report.refused), (4, 1));
}

#[test]
fn a_request_may_take_as_long_as_the_app_allows() {
    let answer_slowly = || {
        respond_after(Duration::from_secs(2), |_: &Request| {
            Ok(Response {
                status: 200,
                body: "[]".into(),
                ..Response::default()
            })
        });
    };
    let mut patient = App::open();
    answer_slowly();
    patient.sync().expect("a session");
    let mut hasty = App::open_with(|| last_write_wins().timeout(Duration::from_secs(1)));
    answer_slowly();
    assert_eq!(hasty.sync(), Err(SyncError::TimedOut));
}

#[test]
fn a_row_that_always_takes_too_long_goes_last() {
    let mut app = app_with_five_tasks();
    let server = app.server.clone();
    respond_with(move |request: &Request| {
        if is_about(request, "Task a") {
            return Err(Error::TimedOut);
        }
        Ok(server.answer_to(request))
    });
    for waiting in [5, 5, 5, 1, 1] {
        assert_eq!(app.sync(), Err(SyncError::TimedOut));
        assert_eq!(app.waiting().len(), waiting);
    }
    answer_all(&app);
    app.sync().expect("a session");
    assert!(app.waiting().is_empty());
}

#[test]
fn a_server_that_knows_nobody_ends_the_session_and_blames_no_row() {
    let mut app = app_with_five_tasks();
    let count = answer_with_status(401);
    let error = app.sync().expect_err("nobody is known");
    assert!(matches!(error, SyncError::Refused { status: 401, .. }));
    assert_eq!(count.get(), 1);
    let sql = "SELECT count(*) FROM _aratu_db_queue WHERE error IS NOT NULL";
    let blamed = app.run(async move |db| db.query::<i64>(sql, ()).await);
    assert_eq!(blamed, Ok(vec![0]));
}

// A transaction of the server that takes a while writes a row with a date that is over by the time that others see it.
#[test]
fn a_row_that_the_server_tells_of_too_late_is_fetched_all_the_same() {
    let mut app = App::open();
    let hidden = Rc::new(RefCell::new(Some("Late")));
    for title in ["Early", "Late", "Last"] {
        app.server
            .add("/tasks", json!({ "title": title, "isDone": false }));
        app.wait(1);
    }
    let (server, hiding) = (app.server.clone(), Rc::clone(&hidden));
    respond_with(move |request: &Request| {
        let answer = server.answer_to(request);
        let Some(title) = *hiding.borrow() else {
            return Ok(answer);
        };
        if request.method != Method::Get {
            return Ok(answer);
        }
        let mut rows: Vec<Json> = serde_json::from_slice(&answer.body).expect("a list");
        rows.retain(|row| row["title"] != title);
        let body = serde_json::to_vec(&rows).expect("a list");
        Ok(Response { body, ..answer })
    });
    app.sync().expect("a session");
    assert_eq!(app.titles(), ["Early", "Last"]);
    app.sync().expect("a session");
    hidden.take();
    let report = app.sync().expect("a session");
    assert_eq!(app.titles(), ["Early", "Late", "Last"]);
    assert_eq!(report.saved, 1);
}
