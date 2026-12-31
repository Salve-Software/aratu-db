//! An app in real time that the Studio can look into. `scripts/test_studio.mjs` starts the Studio and asks it.

#![cfg(debug_assertions)]

use std::time::Duration;

use aratu::{Config, Error, column, tape_live};
use aratu_db::prelude::*;
use aratu_db::{Moment, When};
use serde::Deserialize;

#[derive(Clone, PartialEq, Deserialize, Table)]
#[table(name = "tasks", index = [updated_at])]
struct Task {
    #[column(primary_key)]
    id: String,
    title: String,
    #[column(default = false)]
    is_done: bool,
    size: Option<i64>,
    #[column(updated_at)]
    updated_at: Moment,
}

fn app() -> Result<(), Error> {
    aratu::run(Config::default(), || {
        let server = Server::at("http://localhost:1").when(When::NEVER);
        let server = server.table(Rest::<Task>::at("/tasks").last_write_wins(Task::updated_at));
        let db = Db::open_synced("studio.db", tables![Task], server);
        let tasks = ["Milk", "Bread", "Butter"].map(|title| Task {
            id: new_key(),
            title: title.to_owned(),
            is_done: title == "Milk",
            size: None,
            updated_at: Moment::now(),
        });
        db.insert_all(tasks.into());
        column()
    })
}

#[test]
fn the_studio_looks_into_an_app() {
    let seconds = std::env::var("STUDIO_SECONDS");
    let Some(seconds) = seconds.ok().and_then(|seconds| seconds.parse().ok()) else {
        return;
    };
    let folder = aratu::system::data_directory();
    std::fs::create_dir_all(&folder).expect("the folder of this program");
    tape_live(
        [300.0, 500.0],
        Vec::new(),
        Duration::from_secs(seconds),
        app,
    );
    std::fs::remove_dir_all(folder).expect("the folder of this program");
}
