use aratu_db::SyncError;
use serde_json::json;

use crate::app::{App, Project, Task, project, task};

#[test]
fn a_new_row_gets_the_key_of_the_server() {
    let mut app = App::open();
    app.insert(task("a"));
    let report = app.sync().expect("a session");
    assert_eq!((report.sent, report.refused), (1, 0));
    let tasks = app.tasks();
    assert_eq!(
        (tasks[0].id.as_str(), tasks[0].title.as_str()),
        ("1", "Task a")
    );
    assert!(app.waiting().is_empty());
    assert_eq!(app.server.rows("/tasks")[0]["title"], json!("Task a"));
}

#[test]
fn a_change_sends_only_the_columns_that_changed() {
    let mut app = App::open();
    app.insert(task("a"));
    app.sync().expect("a session");
    app.server.bodies();
    app.rename("1", "Milk");
    app.sync().expect("a session");
    let bodies = app.server.bodies();
    let fields: Vec<_> = bodies[0].as_object().expect("a row").keys().collect();
    assert_eq!(fields, ["title", "updatedAt"]);
    assert_eq!(app.server.rows("/tasks")[0]["title"], json!("Milk"));
}

#[test]
fn a_deleted_row_is_deleted_on_the_server() {
    let mut app = App::open();
    app.insert(task("a"));
    app.sync().expect("a session");
    app.delete("1");
    app.sync().expect("a session");
    assert!(app.server.rows("/tasks").is_empty());
    assert!(app.waiting().is_empty());
}

#[test]
fn rows_are_sent_in_the_order_in_which_they_were_written() {
    let mut app = App::open();
    for id in ["c", "a", "b"] {
        app.insert(task(id));
    }
    app.sync().expect("a session");
    let titles = app.server.rows("/tasks");
    let titles: Vec<_> = titles.iter().map(|row| row["title"].clone()).collect();
    assert_eq!(titles, ["Task c", "Task a", "Task b"]);
}

#[test]
fn a_row_goes_after_the_new_row_that_it_refers_to() {
    let mut app = App::open();
    let home = Some("home".to_owned());
    app.insert(Task {
        project_id: home,
        ..task("a")
    });
    app.insert(project("home"));
    app.sync().expect("a session");
    let sent: Vec<_> = app.server.requests().into_iter().take(2).collect();
    assert_eq!(sent, ["POST /projects", "POST /tasks"]);
    assert_eq!(app.server.rows("/tasks")[0]["projectId"], json!("1"));
    assert_eq!(app.tasks()[0].project_id.as_deref(), Some("1"));
}

#[test]
fn without_a_network_everything_waits() {
    let mut app = App::open();
    app.insert(task("a"));
    app.headless.set_online(false);
    assert_eq!(app.sync(), Err(SyncError::Unreachable));
    assert_eq!(app.waiting(), [("a".into(), "insert".into())]);
    app.headless.set_online(true);
    app.sync().expect("a session");
    assert_eq!(app.server.rows("/tasks").len(), 1);
}

#[test]
fn a_row_that_the_server_refuses_does_not_hold_up_the_others() {
    let mut app = App::open();
    app.insert(task("a"));
    app.insert(task("b"));
    app.server.refuse(400, "the title is too short");
    let report = app.sync().expect("a session");
    assert_eq!((report.sent, report.refused), (1, 1));
    assert_eq!(app.waiting(), [("a".into(), "insert".into())]);
    let reasons = app.run(async |db| {
        db.query::<String>("SELECT error FROM _aratu_db_queue", ())
            .await
    });
    let reason = "the server answered 400: the title is too short";
    assert_eq!(reasons, Ok(vec![reason.to_owned()]));
}

#[test]
fn a_server_that_is_too_busy_is_asked_again() {
    let mut app = App::open();
    app.insert(task("a"));
    app.server.refuse(503, "later");
    app.server.refuse(503, "later");
    let report = app.sync().expect("a session");
    assert_eq!((report.sent, report.refused), (1, 0));
}

#[test]
fn what_was_written_in_an_undone_transaction_is_not_sent() {
    let mut app = App::open();
    let result = app.run(async |db| {
        db.transaction(|tx| {
            tx.insert(task("a"))?;
            Err::<(), _>(aratu_db::Error::Cancelled("no".into()))
        })
        .await
    });
    assert!(result.is_err());
    app.sync().expect("a session");
    assert!(app.server.rows("/tasks").is_empty());
}

#[test]
fn what_waits_outlives_the_app() {
    let mut app = App::open();
    app.insert(task("a"));
    app.open_again(crate::app::last_write_wins);
    app.sync().expect("a session");
    assert_eq!(app.server.rows("/tasks").len(), 1);
}

#[test]
fn a_database_without_a_server_says_so() {
    let mut app = App::open_by(|| aratu_db::Db::open("test.db", crate::app::TABLES));
    let error = app.sync().expect_err("there is no server");
    assert!(error.to_string().contains("Db::open_synced"), "{error}");
    let _ = Project::name;
}
