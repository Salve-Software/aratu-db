use std::cell::Cell;
use std::rc::Rc;

use aratu::net::{Error, Request, Response, respond_with};
use aratu_db::prelude::*;
use aratu_db::{Moment, TestServer};
use serde::Deserialize;
use serde_json::json;

use crate::app::{
    App, Project, TABLES, Task, last_write_wins, only_tasks, project, server, task, tasks,
};

fn answer_all(server: &TestServer) {
    let server = server.clone();
    respond_with(move |request: &Request| Ok(server.answer_to(request)));
}

fn lose_every_answer(server: &TestServer) {
    let server = server.clone();
    respond_with(move |request: &Request| {
        server.answer_to(request);
        Err(Error::TimedOut)
    });
}

#[test]
fn a_new_row_is_not_made_twice_if_the_answer_gets_lost() {
    let mut app = App::open();
    app.insert(task("a"));
    lose_every_answer(&app.server);
    app.sync().expect_err("no answer came");
    assert_eq!(app.server.rows("/tasks").len(), 1);
    app.open_again(last_write_wins);
    answer_all(&app.server);
    app.sync().expect("a session");
    assert_eq!(app.server.rows("/tasks").len(), 1);
    assert_eq!(app.tasks()[0].id, "1");
    assert!(app.waiting().is_empty());
}

#[test]
fn a_change_after_a_lost_answer_reaches_the_server() {
    let mut app = App::open();
    app.insert(task("a"));
    lose_every_answer(&app.server);
    app.sync().expect_err("no answer came");
    app.rename("a", "Milk");
    answer_all(&app.server);
    app.sync().expect("a session");
    app.sync().expect("a session");
    assert_eq!(app.server.rows("/tasks").len(), 1);
    assert_eq!(app.server.rows("/tasks")[0]["title"], json!("Milk"));
    assert_eq!(app.titles(), ["Milk"]);
}

#[test]
fn a_new_row_that_was_deleted_after_a_lost_answer_is_deleted_on_the_server() {
    let mut app = App::open();
    app.insert(task("a"));
    lose_every_answer(&app.server);
    app.sync().expect_err("no answer came");
    app.delete("a");
    answer_all(&app.server);
    app.sync().expect("a session");
    app.sync().expect("a session");
    assert!(app.server.rows("/tasks").is_empty());
    assert!(app.tasks().is_empty() && app.waiting().is_empty());
}

#[test]
fn a_server_that_keeps_the_keys_of_the_app_is_not_asked_twice() {
    let with_keys = || only_tasks(tasks().with_keys().last_write_wins(Task::updated_at));
    let mut app = App::open_with(with_keys);
    app.insert(task("a"));
    lose_every_answer(&app.server);
    app.sync().expect_err("no answer came");
    let server = app.server.clone();
    respond_with(move |request: &Request| {
        let is_again = request.method == aratu::net::Method::Post;
        if is_again {
            return Ok(Response {
                status: 409,
                ..Response::default()
            });
        }
        Ok(server.answer_to(request))
    });
    app.sync().expect("a session");
    assert_eq!(app.tasks()[0].id, "a");
    assert!(app.waiting().is_empty());
}

#[test]
fn a_row_waits_for_the_one_that_it_refers_to() {
    let mut app = App::open();
    app.insert(project("home"));
    app.insert(Task {
        project_id: Some("home".into()),
        ..task("a")
    });
    app.server.refuse(400, "no name");
    app.sync().expect("a session");
    assert!(app.server.rows("/tasks").is_empty());
    assert_eq!(app.waiting().len(), 2);
    app.sync().expect("a session");
    assert_eq!(app.server.rows("/tasks")[0]["projectId"], json!("1"));
    assert!(app.waiting().is_empty());
}

#[test]
fn what_a_server_refused_is_tried_again_later_and_at_once_if_somebody_asks() {
    let mut app = App::open();
    app.insert(task("a"));
    app.server.refuse(400, "no");
    app.sync().expect("a session");
    app.sync().expect("a session");
    assert_eq!(app.server.rows("/tasks").len(), 1);
}

#[derive(Clone, Debug, PartialEq, Deserialize, Table)]
#[table(name = "people")]
struct Person {
    #[column(primary_key)]
    id: String,
    #[column(references = Person)]
    friend_id: Option<String>,
}

#[test]
fn rows_that_refer_to_each_other_are_sent_all_the_same() {
    let people = || server().table(Rest::<Person>::at("/people").server_wins());
    let mut app = App::open_by(move || Db::open_synced("people.db", tables![Person], people()));
    let person = |id: &str, friend: &str| Person {
        id: id.to_owned(),
        friend_id: Some(friend.to_owned()),
    };
    app.insert(person("a", "b"));
    app.insert(person("b", "a"));
    app.insert(person("c", "c"));
    app.sync().expect("a session");
    app.sync().expect("a session");
    let rows = app.server.rows("/people");
    let mut friends: Vec<_> = rows
        .iter()
        .map(|row| (row["id"].to_string(), row["friendId"].clone()))
        .collect();
    friends.sort_by(|a, b| a.0.cmp(&b.0));
    let (first, second, third) = (json!("1"), json!("2"), json!("3"));
    assert_eq!(
        friends,
        [
            ("1".into(), second),
            ("2".into(), first),
            ("3".into(), third)
        ]
    );
    assert!(app.waiting().is_empty());
}

#[test]
fn a_table_that_begins_to_sync_sends_what_it_has() {
    let mut app = App::open_by(|| Db::open("test.db", TABLES));
    app.insert(task("a"));
    app.insert(project("home"));
    app.open_again(last_write_wins);
    app.sync().expect("a session");
    assert_eq!(app.server.rows("/tasks").len(), 1);
    assert_eq!(app.server.rows("/projects").len(), 1);
}

#[test]
fn a_table_can_leave_what_it_has_unsent() {
    let mut app = App::open_by(|| Db::open("test.db", TABLES));
    app.insert(task("a"));
    app.open_again(|| only_tasks(tasks().server_wins().skip_existing_rows()));
    app.insert(task("b"));
    app.sync().expect("a session");
    assert_eq!(app.server.rows("/tasks")[0]["title"], json!("Task b"));
}

#[test]
fn a_phone_with_a_wrong_clock_does_not_win_by_it() {
    let mut app = App::open();
    app.server.add(
        "/tasks",
        json!({ "title": "Milk", "isDone": false, "projectId": null }),
    );
    app.sync().expect("a session");
    app.rename("1", "Mine");
    let server = app.server.clone();
    let is_first = Cell::new(true);
    respond_with(move |request: &Request| {
        let there = Moment::now().unix_millis() - 600_000;
        if is_first.replace(false) {
            return Ok(Response {
                status: 400,
                headers: date_header(there),
                ..Response::default()
            });
        }
        let row =
            json!([{ "id": 1, "title": "Theirs", "isDone": false, "updatedAt": there + 60_000 }]);
        let mut answer = server.answer_to(request);
        if request.url.contains("/tasks") {
            answer.body = row.to_string().into_bytes();
        }
        answer.headers = date_header(there);
        Ok(answer)
    });
    app.sync().expect("a session");
    assert_eq!(app.titles(), ["Theirs"]);
}

fn date_header(millis: i64) -> Vec<(String, String)> {
    let moment = Moment::from_unix_millis(millis).to_string();
    let (year, rest) = moment.split_at(4);
    let (month, day, time) = (&rest[1..3], &rest[4..6], &rest[7..15]);
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = months[month.parse::<usize>().expect("a month") - 1];
    vec![(
        "Date".into(),
        format!("Thu, {day} {month} {year} {time} GMT"),
    )]
}

#[derive(Clone, Debug, PartialEq, Deserialize, Table)]
#[table(name = "tags")]
struct Tag {
    #[column(primary_key)]
    id: String,
    #[column(unique)]
    name: String,
}

#[test]
fn a_name_that_has_to_be_unique_does_not_stop_the_sync() {
    let tags = || server().table(Rest::<Tag>::at("/tags").server_wins());
    let mut app = App::open_by(move || Db::open_synced("tags.db", tables![Tag], tags()));
    let tag = |id: &str, name: &str| Tag {
        id: id.into(),
        name: name.into(),
    };
    app.server.add("/tags", json!({ "name": "food" }));
    app.insert(tag("a", "food"));
    app.insert(tag("b", "home"));
    app.server.add("/tags", json!({ "name": "work" }));
    app.sync().expect("a session");
    let names = app.run(async |db| db.select::<Tag>().order_by(Tag::name.asc()).all().await);
    let names: Vec<_> = names
        .expect("tags")
        .into_iter()
        .map(|tag| tag.name)
        .collect();
    assert_eq!(names, ["food", "home", "work"]);
}

#[test]
fn sessions_that_are_asked_for_at_the_same_time_are_one() {
    let mut app = App::open();
    app.insert(task("a"));
    let requests = Rc::new(Cell::new(0));
    let results = app.run(async |db| {
        let (first, second, third) = (db.sync_all(), db.sync_all(), db.sync::<Project>());
        (first.await, second.await, third.await)
    });
    assert!(results.0.is_ok() && results.0 == results.1 && results.1 == results.2);
    requests.set(app.server.requests().len());
    assert_eq!(requests.get(), 3);
}

#[test]
fn a_change_during_a_session_is_sent_by_the_next_that_is_asked_for() {
    let mut app = App::open();
    app.run(async |db| {
        let first = db.sync_all();
        aratu::sleep(std::time::Duration::from_millis(1)).await;
        db.insert(task("a"));
        let second = db.sync_all();
        first.await.expect("a session");
        second.await.expect("a session");
    });
    assert_eq!(app.server.rows("/tasks").len(), 1);
}
