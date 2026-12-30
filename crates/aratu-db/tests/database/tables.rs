//! The tables of the tests, with every type of column.

use aratu::Moment;
use aratu_db::prelude::*;
use serde::{Deserialize, Serialize};

use crate::app::App;

#[derive(Clone, Debug, PartialEq, Deserialize, Table)]
#[table(name = "projects")]
pub(crate) struct Project {
    #[column(primary_key)]
    pub(crate) id: i64,
    #[column(unique)]
    pub(crate) name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, ColumnEnum)]
#[serde(rename_all = "snake_case")]
pub(crate) enum State {
    ToDo,
    Done,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Table)]
#[table(name = "tasks", index = [project_id, updated_at])]
pub(crate) struct Task {
    #[column(primary_key)]
    pub(crate) id: String,
    #[column(references = Project)]
    pub(crate) project_id: i64,
    pub(crate) title: String,
    #[column(default = State::ToDo)]
    pub(crate) state: State,
    pub(crate) size: Option<f64>,
    pub(crate) photo: Option<Vec<u8>>,
    pub(crate) is_shared: bool,
    #[column(updated_at)]
    pub(crate) updated_at: Moment,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Row)]
#[row(of = Task)]
pub(crate) struct TaskTitle {
    pub(crate) id: String,
    pub(crate) title: String,
}

pub(crate) fn task(id: &str, title: &str) -> Task {
    Task {
        id: id.into(),
        project_id: 1,
        title: title.into(),
        state: State::ToDo,
        size: None,
        photo: None,
        is_shared: false,
        updated_at: Moment::from_unix_millis(0),
    }
}

pub(crate) fn bread() -> Task {
    Task {
        size: Some(2.5),
        photo: Some(vec![0, 255]),
        is_shared: true,
        ..task("b", "Bread")
    }
}

pub(crate) fn app_with_three_tasks() -> App {
    let mut app = App::open(tables![Project, Task]);
    app.run(async |db| {
        let done = Task {
            state: State::Done,
            project_id: 2,
            ..task("c", "100% done")
        };
        for task in [task("a", "Milk"), bread(), done] {
            db.insert(task).await.expect("a new row");
        }
    });
    app
}

pub(crate) fn ids(tasks: Vec<Task>) -> String {
    tasks.into_iter().map(|task| task.id).collect()
}
