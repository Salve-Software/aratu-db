//! The table that is measured, with as many rows as an app has after a year or two.

use aratu_db::Moment;
use aratu_db::prelude::*;
use serde::Deserialize;

const ROWS: i64 = 10_000;

#[derive(Clone, PartialEq, Deserialize, Table)]
#[table(name = "tasks", index = [project_id, updated_at], index = [updated_at])]
pub(crate) struct Task {
    #[column(primary_key)]
    pub(crate) id: i64,
    pub(crate) project_id: i64,
    pub(crate) title: String,
    pub(crate) is_done: bool,
    pub(crate) notes: Option<String>,
    #[column(updated_at)]
    pub(crate) updated_at: Moment,
}

pub(crate) fn task(id: i64) -> Task {
    let minutes = id * 7_919 % ROWS;
    Task {
        id,
        project_id: id % 20,
        title: format!("Task number {id}"),
        is_done: id % 3 == 0,
        notes: (id % 2 == 0).then(|| "A note of some words".to_owned()),
        updated_at: Moment::from_unix_millis(1_760_000_000_000 + minutes * 60_000),
    }
}

pub(crate) fn tasks() -> Vec<Task> {
    (0..ROWS).map(task).collect()
}
