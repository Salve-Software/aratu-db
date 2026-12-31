//! The table of the tasks, and what is done with them.

use std::time::Duration;

use aratu_db::prelude::*;
use aratu_db::{Moment, Select};
use serde::Deserialize;

const SAMPLES: u32 = 10_000;
const BETWEEN_SAMPLES: Duration = Duration::from_mins(37);
const SAMPLE_TITLES: [&str; 12] = [
    "Water the plants",
    "Call the dentist",
    "Buy fresh bread",
    "Fix the bicycle",
    "Write to grandma",
    "Return the books",
    "Pay the rent",
    "Clean the windows",
    "Plan the weekend",
    "Learn a new song",
    "Send the photos",
    "Walk on the beach",
];

#[derive(Clone, Debug, PartialEq, Deserialize, Table)]
#[table(
    name = "tasks",
    index = [created_at, title],
    index = [is_done, created_at, title],
    index = [title]
)]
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

fn new_task(title: String, created_at: Moment, number: u32) -> Task {
    Task {
        id: format!("{}-{number}", created_at.unix_millis()),
        title,
        is_done: false,
        created_at,
        updated_at: created_at,
    }
}

pub(crate) fn sample_title(number: u32) -> String {
    let title = SAMPLE_TITLES[number as usize % SAMPLE_TITLES.len()];
    format!("{title} #{number}")
}

pub(crate) fn add(db: Db, title: &str) {
    db.insert(new_task(title.to_owned(), Moment::now(), 0));
}

pub(crate) fn add_samples(db: Db) {
    db.transaction(|tx| {
        let now = tx.now();
        let sample = |number| Task {
            is_done: number % 3 == 0,
            ..new_task(sample_title(number), now - BETWEEN_SAMPLES * number, number)
        };
        tx.insert_all((1..=SAMPLES).map(sample))
    });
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
