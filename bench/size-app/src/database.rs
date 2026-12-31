//! The list of the app, from a table.

use aratu_db::prelude::*;
use aratu_db::{Moment, Pages};
use serde::Deserialize;

#[derive(Clone, PartialEq, Deserialize, Table)]
#[table(name = "tasks", index = [updated_at])]
pub(crate) struct Task {
    #[column(primary_key)]
    pub(crate) id: String,
    pub(crate) title: String,
    #[column(updated_at)]
    updated_at: Moment,
}

#[cfg(not(feature = "sync"))]
fn open() -> Db {
    Db::open("tasks.db", tables![Task])
}

#[cfg(feature = "sync")]
fn open() -> Db {
    let tasks = Rest::<Task>::at("/tasks").last_write_wins(Task::updated_at);
    let server = Server::at("https://api.example.com").credentials(OAuth2::new("/auth/refresh"));
    Db::open_synced("tasks.db", tables![Task], server.table(tasks))
}

#[cfg(feature = "background")]
pub(crate) fn sync_in_background() {
    aratu_db::sync_in_background(std::time::Duration::from_hours(6), open);
}

pub(crate) fn tasks() -> (Pages<Task>, impl Fn()) {
    let db = open();
    let newest = db.select::<Task>().order_by(Task::updated_at.desc());
    let add = move || {
        db.insert(Task {
            id: new_key(),
            title: "Water the plants".to_owned(),
            updated_at: Moment::now(),
        });
    };
    (newest.pages(30), add)
}
