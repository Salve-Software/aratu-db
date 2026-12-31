//! A server that tells at another address what was deleted, so that each page takes two requests.

use std::cell::RefCell;
use std::rc::Rc;

use aratu::net::{Method, Request, Response, respond_with};
use aratu_db::prelude::*;
use aratu_db::{Client, Pulled, Pushed, SyncError};
use serde::Deserialize;
use serde_json::{Value as Json, json};

use crate::app::{App, Task, only_tasks, task};

#[derive(Deserialize)]
struct Changed {
    id: String,
    title: String,
    at: i64,
}

#[derive(Deserialize)]
struct Deleted {
    id: String,
    at: i64,
}

struct TwoLists;

impl Adapter for TwoLists {
    type Table = Task;
    const KEEPS_KEYS: bool = true;

    async fn pull(
        &self,
        client: &Client,
        cursor: Option<String>,
        limit: u32,
    ) -> Result<Pulled<Task>, SyncError> {
        let cursor = cursor.unwrap_or_else(|| "0 0".to_owned());
        let (changed_at, deleted_at) = cursor.split_once(' ').expect("two numbers");
        let most = limit.to_string();
        let page = |path, after| client.get(path).query([("after", after), ("limit", &most)]);
        let changed = page("/tasks", changed_at);
        let changed: Vec<Changed> = changed.read(|rows| rows).await?;
        let deleted = page("/tasks/deleted", deleted_at);
        let deleted: Vec<Deleted> = deleted.read(|rows| rows).await?;
        let last_change = changed.last().map(|row| row.at.to_string());
        let last_deletion = deleted.last().map(|row| row.at.to_string());
        let is_full = |count: usize| count >= limit as usize;
        Ok(Pulled {
            cursor: Some(format!(
                "{} {}",
                last_change.as_deref().unwrap_or(changed_at),
                last_deletion.as_deref().unwrap_or(deleted_at)
            )),
            has_more: is_full(changed.len()) || is_full(deleted.len()),
            saved: changed
                .into_iter()
                .map(|row| Task {
                    title: row.title,
                    ..task(&row.id)
                })
                .collect(),
            deleted: deleted.into_iter().map(|row| row.id).collect(),
        })
    }

    async fn push(&self, client: &Client, change: Pushed<Task>) -> Result<Option<Task>, SyncError> {
        match change {
            Pushed::Insert(task) | Pushed::Update(task) => {
                let request = client.put(&format!("/tasks/{}", task.id));
                request.json(&task.title)?.send().await?;
            }
            Pushed::Delete(id) => client.delete(&format!("/tasks/{id}")).send().await?,
        }
        Ok(None)
    }
}

#[derive(Default)]
struct Lists {
    changed: Vec<Json>,
    deleted: Vec<Json>,
    requests: Vec<String>,
}

impl Lists {
    fn answer(&mut self, request: &Request) -> Response {
        let (_, asked) = request.url.split_once(".com").expect("a path");
        self.requests
            .push(format!("{} {asked}", request.method.name()));
        let (path, query) = asked.split_once('?').unwrap_or((asked, ""));
        let list = if path.ends_with("deleted") {
            &self.deleted
        } else {
            &self.changed
        };
        let number = |name: &str| {
            let mut pairs = query.split('&').filter_map(|pair| pair.split_once('='));
            let found = pairs.find(|(known, _)| *known == name);
            found.map_or(0, |(_, value)| value.parse().expect("a number"))
        };
        let after = number("after");
        let rows = list.iter().filter(|row| row["at"].as_i64() > Some(after));
        let rows: Vec<_> = rows.take(number("limit") as usize).cloned().collect();
        let is_list = request.method == Method::Get;
        Response {
            status: 200,
            body: Json::from(if is_list { rows } else { Vec::new() })
                .to_string()
                .into(),
            ..Response::default()
        }
    }
}

#[test]
fn rows_and_deletions_come_from_two_addresses() {
    let mut app =
        App::open_with(|| only_tasks(TwoLists.last_write_wins(Task::updated_at).page_size(2)));
    let lists = Rc::new(RefCell::new(Lists::default()));
    let answering = Rc::clone(&lists);
    respond_with(move |request: &Request| Ok(answering.borrow_mut().answer(request)));
    let row = |at: i64| json!({ "id": format!("{at}"), "title": format!("Task {at}"), "at": at });
    lists.borrow_mut().changed = (1..=5).map(row).collect();
    let report = app.sync().expect("a session");
    assert_eq!((report.saved, report.deleted), (5, 0));
    lists.borrow_mut().deleted = [2, 4, 5].map(row).into();
    lists.borrow_mut().changed.push(row(7));
    lists.borrow_mut().requests.clear();
    app.delete("1");
    let report = app.sync().expect("a session");
    assert_eq!((report.sent, report.saved, report.deleted), (1, 1, 3));
    assert_eq!(app.titles(), ["Task 3", "Task 7"]);
    let expected = [
        "DELETE /tasks/1",
        "GET /tasks?after=5&limit=2",
        "GET /tasks/deleted?after=0&limit=2",
        "GET /tasks?after=7&limit=2",
        "GET /tasks/deleted?after=4&limit=2",
    ];
    assert_eq!(lists.borrow().requests, expected);
}
