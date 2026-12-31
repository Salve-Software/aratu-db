//! A session fetches the last rows again, which are mostly those that the app has just sent. That is no conflict.

use std::cell::Cell;

use aratu::net::{Method, Request, respond_with};
use aratu_db::prelude::*;
use serde_json::json;

use crate::app::{App, Task, only_tasks, tasks};

type Declare = fn() -> Server;

const RULES: [Declare; 3] = [
    || only_tasks(tasks().server_wins()),
    || only_tasks(tasks().client_wins()),
    || only_tasks(tasks().last_write_wins(Task::updated_at)),
];

fn app_with_a_task(server: Declare) -> App {
    let mut app = App::open_with(server);
    app.server
        .add("/tasks", json!({ "title": "Milk", "isDone": false }));
    app.sync().expect("a session");
    app
}

fn count_of_conflicts(app: &mut App) -> i64 {
    let sql = "SELECT count(*) FROM _aratu_db_discarded";
    app.run(async move |db| db.query(sql, ()).await)
        .expect("a count")[0]
}

#[test]
fn a_change_that_the_server_refused_stays_as_nobody_else_changed_the_row() {
    for server in RULES {
        let mut app = app_with_a_task(server);
        app.rename("1", "Mine");
        app.server.refuse(400, "no");
        app.sync().expect("a session");
        assert_eq!(app.titles(), ["Mine"]);
        assert_eq!((app.waiting().len(), count_of_conflicts(&mut app)), (1, 0));
    }
}

// The answer to the request for the list has the first title, as it is made before the second one.
#[test]
fn a_change_during_a_session_is_not_undone_by_the_one_before_it() {
    for server in RULES {
        let mut app = app_with_a_task(server);
        app.rename("1", "First");
        let (db, answering, has_renamed) = (app.db(), app.server.clone(), Cell::new(false));
        respond_with(move |request: &Request| {
            let answer = answering.answer_to(request);
            if request.method == Method::Get && !has_renamed.replace(true) {
                let rename = db.update::<Task>().set(Task::title, "Second");
                drop(rename.filter(Task::id.eq("1")).run());
            }
            Ok(answer)
        });
        app.sync().expect("a session");
        assert_eq!(app.titles(), ["Second"]);
        assert_eq!((app.waiting().len(), count_of_conflicts(&mut app)), (1, 0));
    }
}

#[test]
fn a_conflict_is_told_once_however_often_the_row_comes() {
    let mut app = app_with_a_task(RULES[1]);
    app.rename("1", "Mine");
    app.server
        .change("/tasks", "1", json!({ "title": "Theirs" }));
    for _ in 0..3 {
        app.server.refuse(400, "no");
        app.sync().expect("a session");
    }
    assert_eq!(app.titles(), ["Mine"]);
    assert_eq!((app.waiting().len(), count_of_conflicts(&mut app)), (1, 1));
    app.server
        .change("/tasks", "1", json!({ "title": "Another" }));
    app.server.refuse(400, "no");
    app.sync().expect("a session");
    assert_eq!(count_of_conflicts(&mut app), 2);
}

#[test]
fn a_deletion_that_the_server_refused_stays() {
    for server in RULES {
        let mut app = app_with_a_task(server);
        app.delete("1");
        app.server.refuse(400, "no");
        app.sync().expect("a session");
        assert!(app.titles().is_empty());
        assert_eq!(app.waiting(), [("1".to_owned(), "delete".to_owned())]);
    }
}
