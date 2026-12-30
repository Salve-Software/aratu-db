//! The tables of the tests, with every type of column.

use aratu::Moment;
use aratu_db::prelude::*;
use serde::{Deserialize, Serialize};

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
