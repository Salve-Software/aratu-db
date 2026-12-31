//! The table of the tasks, and what is done with them.

use std::time::Duration;

use aratu_db::prelude::*;
use aratu_db::{Moment, Select};
use serde::Deserialize;

const SAMPLES: u32 = 10_000;

#[derive(Clone, Debug, PartialEq, Deserialize, Table)]
#[table(name = "tasks", index = [created_at], index = [is_done, created_at], index = [title])]
pub(crate) struct Task {
    #[column(primary_key)]
    pub(crate) id: String,
    pub(crate) title: String,
    #[column(default = false)]
    pub(crate) is_done: bool,
    pub(crate) created_at: Moment,
    #[column(updated_at)]
    pub(crate) updated_at: Moment,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Filter {
    All,
    Open,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Order {
    Newest,
    Title,
}

pub(crate) fn find(db: Db, search: &str, filter: Filter, order: Order) -> Select<Task, Task, Db> {
    let mut tasks = db.select::<Task>();
    if !search.is_empty() {
        tasks = tasks.filter(Task::title.contains(search));
    }
    if filter != Filter::All {
        tasks = tasks.filter(Task::is_done.eq(filter == Filter::Done));
    }
    match order {
        Order::Newest => tasks.order_by(Task::created_at.desc()),
        Order::Title => tasks.order_by(Task::title.asc()),
    }
}

fn new_task(title: String, number: u32) -> Task {
    let now = Moment::now();
    let created_at = now - Duration::from_secs(number.into());
    Task {
        id: format!("{}-{number}", now.unix_millis()),
        title,
        is_done: false,
        created_at,
        updated_at: now,
    }
}

pub(crate) fn add(db: Db, title: &str) {
    db.insert(new_task(title.to_owned(), 0));
}

pub(crate) fn add_samples(db: Db) {
    let samples = (1..=SAMPLES).map(|number| new_task(format!("Task {number}"), number));
    db.transaction(move |tx| tx.insert_all(samples));
}

pub(crate) fn rename(db: Db, id: &str, title: &str) {
    let rename = db.update::<Task>().set(Task::title, title);
    rename.filter(Task::id.eq(id)).run();
}

pub(crate) fn finish(db: Db, id: &str, is_done: bool) {
    let finish = db.update::<Task>().set(Task::is_done, is_done);
    finish.filter(Task::id.eq(id)).run();
}

pub(crate) fn delete(db: Db, id: &str) {
    db.delete::<Task>().filter(Task::id.eq(id)).run();
}
