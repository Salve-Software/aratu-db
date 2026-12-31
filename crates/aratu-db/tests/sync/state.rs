use aratu::untrack;
use aratu_db::{ChangeKind, Discarded, SyncError, Winner};
use serde_json::json;

use crate::app::{App, Task, only_tasks, task, tasks};

#[test]
fn a_screen_can_tell_what_waits() {
    let mut app = App::open();
    let db = app.db();
    let (_, (count, unsent)) = aratu::scope(move || (db.unsent_count(), db.unsent::<Task>()));
    app.headless.settle();
    assert_eq!((count.get(), unsent.get().len()), (Some(0), 0));
    app.insert(task("a"));
    assert_eq!(count.get(), Some(1));
    let waiting = unsent.get().remove(0);
    assert_eq!(
        (waiting.key.as_str(), waiting.change),
        ("a", ChangeKind::Insert)
    );
    app.sync().expect("a session");
    assert_eq!((count.get(), unsent.get().len()), (Some(0), 0));
}

#[test]
fn a_screen_can_tell_how_the_last_session_ended() {
    let mut app = App::open();
    let db = app.db();
    assert_eq!(untrack(|| db.synced_at()), None);
    app.headless.set_online(false);
    app.sync().expect_err("no network");
    assert_eq!(untrack(|| db.sync_error()), Some(SyncError::Unreachable));
    app.headless.set_online(true);
    app.sync().expect("a session");
    assert_eq!(untrack(|| db.sync_error()), None);
    assert!(untrack(|| db.synced_at()).is_some());
    assert!(!untrack(|| db.is_syncing()));
}

#[test]
fn a_row_that_the_server_refuses_can_be_tried_again_or_given_up() {
    let mut app = App::open();
    app.insert(task("a"));
    app.insert(task("b"));
    app.server.refuse(400, "no");
    app.server.refuse(400, "no");
    app.sync().expect("a session");
    let db = app.db();
    let unsent = aratu::scope(move || db.unsent::<Task>()).1;
    app.headless.settle();
    let reasons: Vec<_> = unsent
        .get()
        .into_iter()
        .map(|unsent| unsent.reason)
        .collect();
    assert_eq!(
        reasons,
        vec![Some("the server answered 400: no".to_owned()); 2]
    );
    app.run(async |db| db.give_up::<Task>("a".into()).await)
        .expect("it is given up");
    app.run(async |db| db.retry_refused().await)
        .expect("a session");
    assert_eq!(app.titles(), ["Task b"]);
    assert_eq!(app.server.rows("/tasks").len(), 1);
}

#[test]
fn a_change_that_is_given_up_leaves_the_row_of_the_server() {
    let mut app = App::open();
    app.server
        .add("/tasks", json!({ "title": "Milk", "isDone": false }));
    app.server
        .add("/tasks", json!({ "title": "Bread", "isDone": false }));
    app.sync().expect("a session");
    app.rename("1", "Mine");
    app.delete("2");
    for id in ["1", "2"] {
        app.run(async move |db| db.give_up::<Task>(id.into()).await)
            .expect("it is given up");
    }
    assert_eq!(app.titles(), ["Milk", "Bread"]);
    assert!(app.waiting().is_empty());
}

fn app_with_a_conflict() -> App {
    let mut app = App::open_with(|| only_tasks(tasks().server_wins()));
    app.server
        .add("/tasks", json!({ "title": "Milk", "isDone": false }));
    app.sync().expect("a session");
    app.rename("1", "Mine");
    app.server
        .change("/tasks", "1", json!({ "title": "Theirs" }));
    app.server.refuse(400, "not now");
    app.sync().expect("a session");
    app
}

#[test]
fn a_version_that_lost_can_be_brought_back() {
    let mut app = app_with_a_conflict();
    let db = app.db();
    let discarded = aratu::scope(move || db.discarded::<Task>()).1;
    app.headless.settle();
    let lost: Discarded<Task> = discarded.get().remove(0);
    assert_eq!(
        (lost.winner, lost.lost.title.as_str()),
        (Winner::Server, "Mine")
    );
    assert_eq!(
        lost.kept.as_ref().map(|task| task.title.as_str()),
        Some("Theirs")
    );
    app.run(async move |db| db.bring_back(lost).await)
        .expect("it is back");
    assert_eq!(app.titles(), ["Mine"]);
    assert!(discarded.get().is_empty());
    app.sync().expect("a session");
    assert_eq!(app.server.rows("/tasks")[0]["title"], json!("Mine"));
}

#[test]
fn a_version_that_lost_can_be_forgotten() {
    let mut app = app_with_a_conflict();
    app.run(async |db| db.forget_discarded(1).await)
        .expect("it is forgotten");
    let left = app.run(async |db| {
        db.query::<i64>("SELECT count(*) FROM _aratu_db_discarded", ())
            .await
    });
    assert_eq!(left, Ok(vec![0]));
}
