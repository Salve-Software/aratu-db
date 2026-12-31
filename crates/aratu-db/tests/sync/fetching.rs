use aratu::fetch;
use aratu::net::{Error, Method, Request, reach_servers, respond_with};
use aratu_db::prelude::*;
use aratu_db::{Report, SyncError, TestServer, When};
use serde_json::json;

use crate::app::{App, TABLES, Task, only_tasks, task, tasks};
use crate::http::serve;

fn add_tasks(app: &App, count: usize) {
    for number in 0..count {
        let title = format!("Task {number}");
        app.server.add(
            "/tasks",
            json!({ "title": title, "isDone": false, "projectId": null }),
        );
    }
}

#[test]
fn rows_of_the_server_come_and_are_not_sent_back() {
    let mut app = App::open();
    add_tasks(&app, 2);
    let report = app.sync().expect("a session");
    let expected = Report {
        saved: 2,
        ..Report::default()
    };
    assert_eq!(report, expected);
    assert_eq!(app.titles(), ["Task 0", "Task 1"]);
    assert!(app.waiting().is_empty());
}

#[test]
fn a_change_of_the_server_replaces_a_row_that_did_not_change_here() {
    let mut app = App::open();
    add_tasks(&app, 1);
    app.sync().expect("a session");
    app.server
        .change("/tasks", "1", json!({ "title": "Milk", "isDone": true }));
    app.sync().expect("a session");
    let tasks = app.tasks();
    assert_eq!((tasks[0].title.as_str(), tasks[0].is_done), ("Milk", true));
}

#[test]
fn a_row_that_the_server_deleted_is_deleted() {
    let mut app = App::open();
    add_tasks(&app, 2);
    app.sync().expect("a session");
    app.server.delete("/tasks", "1");
    let report = app.sync().expect("a session");
    assert_eq!(report.deleted, 1);
    assert_eq!(app.titles(), ["Task 1"]);
    assert!(app.waiting().is_empty());
}

#[test]
fn many_rows_come_page_by_page() {
    let mut app =
        App::open_with(|| only_tasks(tasks().last_write_wins(Task::updated_at).page_size(10)));
    add_tasks(&app, 25);
    app.sync().expect("a session");
    assert_eq!(app.tasks().len(), 25);
    assert_eq!(app.server.requests().len(), 3);
}

#[test]
fn a_session_with_nothing_new_changes_nothing() {
    let mut app = App::open();
    add_tasks(&app, 3);
    app.sync().expect("a session");
    assert_eq!(app.sync(), Ok(Report::default()));
    assert_eq!(app.server.requests().len(), 4);
}

#[test]
fn a_session_goes_on_where_the_last_one_ended() {
    let mut app =
        App::open_with(|| only_tasks(tasks().last_write_wins(Task::updated_at).page_size(10)));
    add_tasks(&app, 25);
    app.run(async |db| {
        let session = db.sync_all();
        drop(session);
    });
    app.open_again(|| only_tasks(tasks().last_write_wins(Task::updated_at).page_size(10)));
    app.sync().expect("a session");
    assert_eq!(app.tasks().len(), 25);
}

#[test]
fn one_table_can_be_synced_alone() {
    let mut app = App::open();
    app.insert(task("a"));
    app.run(async |db| db.sync::<Task>().await)
        .expect("a session");
    let requests = app.server.requests();
    assert_eq!(requests, ["POST /tasks", "GET /tasks"]);
}

#[test]
fn a_table_that_fails_does_not_hold_up_the_others() {
    let mut app = App::open();
    add_tasks(&app, 1);
    let server = app.server.clone();
    respond_with(move |request: &Request| {
        if request.url.contains("/projects") {
            return Err(Error::Unreachable);
        }
        Ok(server.answer_to(request))
    });
    assert_eq!(app.sync(), Err(SyncError::Unreachable));
    assert_eq!(app.titles(), ["Task 0"]);
}

#[test]
fn a_row_that_does_not_fit_is_kept_aside_and_the_others_come() {
    let mut app = App::open();
    app.server
        .add("/tasks", json!({ "title": null, "isDone": false }));
    add_tasks(&app, 1);
    let report = app.sync().expect("a session");
    assert_eq!((report.saved, report.unreadable), (1, 1));
    assert_eq!(app.titles(), ["Task 0"]);
    let kept = app.run(async |db| {
        let sql = "SELECT reason, lost FROM _aratu_db_discarded";
        db.query::<(String, String)>(sql, ()).await
    });
    let (reason, row) = kept.expect("the row").remove(0);
    assert_eq!(reason, "`title` is `null`, and only an `Option` takes that");
    assert!(row.contains("\"title\":null"), "{row}");
}

#[test]
fn a_column_that_is_only_here_stays() {
    let only_title = || only_tasks(tasks().server_wins().only_here(Task::is_done));
    let mut app = App::open_with(only_title);
    add_tasks(&app, 1);
    app.sync().expect("a session");
    app.run(async |db| {
        let tasks = db.update::<Task>().set(Task::is_done, true);
        tasks.every_row().run().await
    })
    .expect("a change");
    assert!(app.waiting().is_empty());
    app.server
        .change("/tasks", "1", json!({ "title": "Milk", "isDone": false }));
    app.sync().expect("a session");
    let tasks = app.tasks();
    assert_eq!((tasks[0].title.as_str(), tasks[0].is_done), ("Milk", true));
}

#[test]
fn a_server_with_other_names_and_dates_is_understood() {
    let rest = || {
        let rest = Rest::<Task>::at("/v2/tasks").snake_case().dates_as_text();
        let rest = rest
            .list_query("after={since}&top={limit}")
            .rows_in("data.items", "data");
        only_tasks(rest.field(Task::title, "TITLE").server_wins())
    };
    let mut app = App::open_with(rest);
    aratu::net::respond_with(|request| {
        assert!(
            request
                .url
                .ends_with("?after=1970-01-01T00%3A00%3A00.000Z&top=100"),
            "{}",
            request.url
        );
        let row = json!({ "id": 7, "TITLE": "Milk", "is_done": 1, "updated_at": "2026-12-31T10:00:00+00:00" });
        let body = json!({ "data": { "items": [row] } }).to_string();
        Ok(aratu::net::Response {
            status: 200,
            body: body.into(),
            ..Default::default()
        })
    });
    app.sync().expect("a session");
    let task = app.tasks().remove(0);
    assert_eq!(
        (task.id.as_str(), task.title.as_str(), task.is_done),
        ("7", "Milk", true)
    );
    assert_eq!(task.updated_at.to_string(), "2026-12-31T10:00:00.000Z");
}

#[test]
fn many_rows_with_the_same_date_come_by_a_longer_page() {
    let mut app = App::open_with(|| only_tasks(tasks().server_wins().page_size(2)));
    aratu::net::respond_with(|request| {
        let limit = request.url.rsplit_once('=').expect("a limit").1;
        let limit: usize = limit.parse().expect("a number");
        let is_first = request.url.contains("updatedAfter=0&");
        let since_first = request.url.contains("updatedAfter=999&");
        let rows = (0..5)
            .map(|id| json!({ "id": id, "title": "Milk", "isDone": false, "updatedAt": 1000 }));
        let rows: Vec<_> = rows
            .filter(|_| is_first || since_first)
            .take(limit)
            .collect();
        let body = serde_json::to_vec(&rows).expect("rows");
        Ok(aratu::net::Response {
            status: 200,
            body,
            ..Default::default()
        })
    });
    app.sync().expect("a session");
    assert_eq!(app.tasks().len(), 5);
}

// Aratu sends no requests on Linux.
#[test]
fn rows_never_come_from_what_the_phone_kept_of_an_answer() {
    if cfg!(target_os = "linux") {
        return;
    }
    let address = serve(|_| {});
    let to = address.clone();
    reach_servers();
    let tasks = || tasks().last_write_wins(Task::updated_at);
    let open = move || {
        let server = Server::at(&to).when(When::NEVER).table(tasks());
        Db::open_synced("test.db", TABLES, server)
    };
    let mut app = App::launch(open, TestServer::default);
    assert_eq!(app.sync().expect("a session").saved, 0);
    app.run(async move |_| {
        let row = Request::new(Method::Post, format!("{address}/tasks"));
        let row = row.json(&json!({ "title": "Milk", "isDone": false }));
        fetch(row.expect("a body"))
            .await
            .expect("a row of somebody else");
    });
    assert_eq!(app.sync().expect("a session").saved, 1);
}
