//! A server gives a new row another key a second after it was made, while screens still have the first one.

use aratu::{Scope, scope};
use aratu_db::Live;

use crate::app::{App, Project, Task, last_write_wins, only_tasks, project, task, tasks};

fn synced_app() -> App {
    let mut app = App::open();
    app.insert(project("home"));
    app.insert(Task {
        project_id: Some("home".into()),
        ..task("first")
    });
    app
}

fn open_screens(app: &App) -> (Scope, (Live<Project>, Live<Task>)) {
    let db = app.db();
    scope(move || {
        let project = db.select::<Project>().filter(Project::id.eq("home"));
        let tasks = db.select::<Task>().filter(Task::project_id.eq("home"));
        (project.live(), tasks.live())
    })
}

#[test]
fn a_screen_that_is_open_still_shows_its_row() {
    let mut app = synced_app();
    let (_screens, (project, tasks)) = open_screens(&app);
    app.headless.settle();
    app.sync().expect("a session");
    assert_eq!((project.get()[0].id.as_str(), tasks.get().len()), ("1", 1));
    app.server
        .change("/projects", "1", serde_json::json!({ "name": "Garden" }));
    app.sync().expect("a session");
    assert_eq!(project.get()[0].name, "Garden");
}

#[test]
fn a_row_is_changed_and_deleted_by_the_key_that_a_screen_has() {
    let mut app = synced_app();
    app.sync().expect("a session");
    app.rename("first", "Renamed");
    app.sync().expect("a session");
    assert_eq!(app.server.rows("/tasks")[0]["title"], "Renamed");
    app.delete("first");
    app.sync().expect("a session");
    assert!(app.server.rows("/tasks").is_empty() && app.tasks().is_empty());
}

#[test]
fn a_new_row_can_refer_to_the_key_that_a_screen_has() {
    let mut app = synced_app();
    app.sync().expect("a session");
    let of_home = |id| Task {
        project_id: Some("home".into()),
        ..task(id)
    };
    app.insert(of_home("second"));
    app.run(async move |db| db.insert_all(vec![of_home("third")]).await)
        .expect("a new row");
    app.run(async |db| {
        let tasks = db
            .update::<Task>()
            .set(Task::project_id, Some("home".to_owned()));
        tasks.filter(Task::id.eq("first")).run().await
    })
    .expect("the same project");
    let projects = app.tasks().into_iter().filter_map(|task| task.project_id);
    assert_eq!(projects.collect::<Vec<_>>(), ["1", "1", "1"]);
}

#[test]
fn a_whole_row_with_its_first_key_is_written_over_the_one_that_is_there() {
    let mut app = synced_app();
    app.sync().expect("a session");
    let edited = Task {
        title: "Edited".into(),
        ..task("first")
    };
    let again = edited.clone();
    app.run(async move |db| db.upsert(edited).await)
        .expect("it is written");
    app.run(async move |db| db.upsert_all(vec![again]).await)
        .expect("it is written");
    assert_eq!(app.titles(), ["Edited"]);
    assert_eq!(app.waiting().len(), 1);
}

#[test]
fn a_list_of_keys_and_a_transaction_find_the_rows() {
    let mut app = synced_app();
    app.sync().expect("a session");
    let found = app.run(async |db| {
        db.transaction(|tx| {
            let listed = tx
                .select::<Task>()
                .filter(Task::id.in_array(["first", "none"]));
            let listed = listed.count()?;
            let others = tx.select::<Task>().filter(Task::id.ne("first")).count()?;
            let first = tx.select::<Task>().filter(Task::id.eq("first")).first()?;
            Ok((listed, others, first.map(|task| task.id)))
        })
        .await
    });
    assert_eq!(found, Ok((1, 0, Some("2".to_owned()))));
}

#[test]
fn a_key_is_found_after_the_app_opens_again_and_not_after_a_reset() {
    let mut app = synced_app();
    app.sync().expect("a session");
    app.open_again(last_write_wins);
    app.rename("first", "Renamed");
    assert_eq!(app.titles(), ["Renamed"]);
    app.run(async |db| db.reset().await).expect("a reset");
    let left = app.run(async |db| {
        db.query::<i64>("SELECT count(*) FROM _aratu_db_replaced", ())
            .await
    });
    assert_eq!(left, Ok(vec![0]));
}

#[test]
fn a_new_row_with_a_key_that_another_one_had_is_a_row_of_its_own() {
    let mut app = synced_app();
    app.sync().expect("a session");
    app.insert(Task {
        title: "Another".into(),
        ..task("first")
    });
    app.rename("first", "Renamed");
    assert_eq!(app.titles(), ["Task first", "Renamed"]);
}

#[test]
fn a_row_that_sql_makes_with_such_a_key_is_one_of_its_own_too() {
    let mut app = synced_app();
    app.sync().expect("a session");
    let title = |tasks: Vec<Task>| tasks.into_iter().map(|task| task.title).collect::<Vec<_>>();
    let titles = app.run(async move |db| {
        let first = || db.select::<Task>().filter(Task::id.eq("first"));
        let before = title(first().all().await?);
        let copied = "INSERT INTO tasks (id, title, is_done, updated_at) \
            SELECT 'first', 'Another', is_done, updated_at FROM tasks";
        db.execute(copied, ()).await?;
        let listed = db.select::<Task>().filter(Task::id.in_array(["first"]));
        Ok::<_, aratu_db::Error>((
            before,
            title(first().all().await?),
            title(listed.all().await?),
        ))
    });
    let one = |title: &str| vec![title.to_owned()];
    let expected = (one("Task first"), one("Another"), one("Another"));
    assert_eq!(titles, Ok(expected));
}

#[test]
fn a_change_is_given_up_by_the_key_that_a_screen_has() {
    let mut app = synced_app();
    app.sync().expect("a session");
    app.rename("first", "Renamed");
    app.run(async |db| db.give_up::<Task>("first".into()).await)
        .expect("it is given up");
    assert_eq!(app.titles(), ["Task first"]);
    assert!(app.waiting().is_empty());
}

#[test]
fn keys_that_the_app_makes_are_not_looked_up() {
    let sql = |app: &App| {
        let db = app.db();
        let task = db.select::<Task>().filter(Task::id.eq("a"));
        task.to_sql().sql
    };
    let app = App::open_with(|| only_tasks(tasks().with_keys().server_wins()));
    assert!(sql(&app).ends_with("\"id\" = ?"));
    let app = App::open_with(|| only_tasks(tasks().server_wins()));
    assert!(sql(&app).ends_with("\"id\" = ?@0"));
}

#[test]
fn a_row_that_is_not_there_is_still_not_there() {
    let mut app = synced_app();
    app.sync().expect("a session");
    let missing = app.run(async |db| {
        let missing = db.select::<Task>().filter(Task::id.eq("none")).first();
        missing.await.map(|task| task.is_none())
    });
    assert_eq!(missing, Ok(true));
}
