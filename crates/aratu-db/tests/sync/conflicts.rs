use aratu_db::{Client, Moment, Pulled, Pushed, SyncError, prelude::*};
use serde_json::json;

use crate::app::{App, Task, only_tasks, tasks};

type Discarded = (String, String, String);

fn app_with_a_task(server: impl FnOnce() -> Server + 'static) -> App {
    let mut app = App::open_with(server);
    app.server.add(
        "/tasks",
        json!({ "title": "Milk", "isDone": false, "projectId": null }),
    );
    app.sync().expect("a session");
    app
}

fn discarded(app: &mut App) -> Vec<Discarded> {
    let sql = "SELECT winner, lost ->> 'title', kept ->> 'title' FROM _aratu_db_discarded";
    app.run(async move |db| db.query(sql, ()).await)
        .expect("what was discarded")
}

fn change_both(app: &mut App, is_later_here: bool) {
    if is_later_here {
        app.server
            .change("/tasks", "1", json!({ "title": "Theirs" }));
        app.wait(60);
        app.rename("1", "Mine");
    } else {
        app.rename("1", "Mine");
        app.wait(60);
        app.server
            .change("/tasks", "1", json!({ "title": "Theirs" }));
    }
}

// The change of the app is refused at first, so that both versions meet when the rows are fetched.
fn sync_with_a_conflict(app: &mut App) {
    app.server.refuse(400, "not now");
    app.sync().expect("a session");
}

#[test]
fn the_later_change_of_the_server_wins() {
    let mut app = app_with_a_task(|| only_tasks(tasks().last_write_wins(Task::updated_at)));
    change_both(&mut app, false);
    sync_with_a_conflict(&mut app);
    assert_eq!(app.titles(), ["Theirs"]);
    assert!(app.waiting().is_empty());
    let expected = ("server".into(), "Mine".into(), "Theirs".into());
    assert_eq!(discarded(&mut app), [expected]);
}

#[test]
fn the_later_change_of_the_app_wins_and_is_sent() {
    let mut app = app_with_a_task(|| only_tasks(tasks().last_write_wins(Task::updated_at)));
    change_both(&mut app, true);
    sync_with_a_conflict(&mut app);
    assert_eq!(app.titles(), ["Mine"]);
    let expected = ("app".into(), "Theirs".into(), "Mine".into());
    assert_eq!(discarded(&mut app), [expected]);
    app.sync().expect("a session");
    assert_eq!(app.server.rows("/tasks")[0]["title"], json!("Mine"));
}

#[test]
fn the_server_wins_if_the_table_says_so() {
    let mut app = app_with_a_task(|| only_tasks(tasks().server_wins()));
    change_both(&mut app, true);
    sync_with_a_conflict(&mut app);
    assert_eq!(app.titles(), ["Theirs"]);
    assert!(app.waiting().is_empty());
}

#[test]
fn the_app_wins_if_the_table_says_so() {
    let mut app = app_with_a_task(|| only_tasks(tasks().client_wins()));
    change_both(&mut app, false);
    sync_with_a_conflict(&mut app);
    assert_eq!(app.titles(), ["Mine"]);
    app.sync().expect("a session");
    assert_eq!(app.server.rows("/tasks")[0]["title"], json!("Mine"));
}

#[test]
fn changes_of_different_columns_are_both_kept() {
    let mut app = app_with_a_task(|| only_tasks(tasks().last_write_wins(Task::updated_at)));
    app.rename("1", "Mine");
    app.server.change("/tasks", "1", json!({ "isDone": true }));
    app.sync().expect("a session");
    let task = app.tasks().remove(0);
    assert_eq!((task.title.as_str(), task.is_done), ("Mine", true));
    let row = app.server.rows("/tasks").remove(0);
    assert_eq!(
        (&row["title"], &row["isDone"]),
        (&json!("Mine"), &json!(true))
    );
    assert!(discarded(&mut app).is_empty());
}

#[test]
fn a_row_that_the_server_deleted_later_is_deleted() {
    let mut app = app_with_a_task(|| only_tasks(tasks().last_write_wins(Task::updated_at)));
    app.rename("1", "Mine");
    app.wait(60);
    app.server.delete("/tasks", "1");
    app.sync().expect("a session");
    assert!(app.tasks().is_empty());
    assert!(app.waiting().is_empty());
}

#[test]
fn a_row_that_was_changed_after_the_server_deleted_it_is_made_again() {
    let mut app = app_with_a_task(|| only_tasks(tasks().last_write_wins(Task::updated_at)));
    app.server.delete("/tasks", "1");
    app.wait(60);
    app.rename("1", "Mine");
    app.sync().expect("a session");
    app.sync().expect("a session");
    assert_eq!(app.server.rows("/tasks")[0]["title"], json!("Mine"));
    assert_eq!(app.titles(), ["Mine"]);
}

#[test]
fn a_row_that_was_deleted_here_comes_back_if_the_server_changed_it_later() {
    let mut app = app_with_a_task(|| only_tasks(tasks().last_write_wins(Task::updated_at)));
    app.delete("1");
    app.wait(60);
    app.server
        .change("/tasks", "1", json!({ "title": "Theirs" }));
    sync_with_a_conflict(&mut app);
    assert_eq!(app.titles(), ["Theirs"]);
    assert!(app.waiting().is_empty());
}

struct SlowTasks;

impl Adapter for SlowTasks {
    type Table = Task;

    async fn pull(
        &self,
        client: &Client,
        _: Option<String>,
        _: u32,
    ) -> Result<Pulled<Task>, SyncError> {
        let read = |_: Vec<serde_json::Value>| Pulled {
            saved: Vec::new(),
            deleted: Vec::new(),
            cursor: None,
            has_more: false,
        };
        client.get("/tasks").read(read).await
    }

    async fn push(&self, _: &Client, change: Pushed<Task>) -> Result<Option<Task>, SyncError> {
        aratu::sleep(std::time::Duration::from_secs(5)).await;
        Ok(match change {
            Pushed::Insert(task) => Some(Task {
                id: "1".into(),
                ..task
            }),
            Pushed::Update(task) => Some(Task {
                updated_at: Moment::now(),
                ..task
            }),
            Pushed::Delete(_) => None,
        })
    }
}

#[test]
fn what_the_user_writes_while_a_row_is_sent_is_not_lost() {
    for server in [
        || only_tasks(SlowTasks.server_wins()),
        || only_tasks(SlowTasks.last_write_wins(Task::updated_at)),
        || only_tasks(SlowTasks.client_wins()),
    ] {
        let mut app = App::open_with(server);
        app.insert(crate::app::task("a"));
        let _session = app.db().sync_all();
        app.headless.advance(1.0);
        app.rename("a", "Milk");
        app.wait(6);
        assert_eq!(app.titles(), ["Milk"]);
        assert_eq!(app.tasks()[0].id, "1");
        assert_eq!(app.waiting(), [("1".into(), "update".into())]);
        app.sync().expect("a session");
        assert!(app.waiting().is_empty());
    }
}

#[test]
fn a_row_that_is_deleted_while_it_is_sent_is_deleted_on_the_server_too() {
    let mut app = App::open_with(|| only_tasks(SlowTasks.server_wins()));
    app.insert(crate::app::task("a"));
    let _session = app.db().sync_all();
    app.headless.advance(1.0);
    app.delete("a");
    app.wait(6);
    assert!(app.tasks().is_empty());
    assert_eq!(app.waiting(), [("1".into(), "delete".into())]);
}
