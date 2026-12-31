//! Tasks in a database. `task` has the table and what is done with it, and each screen has a file of its own.
//!
//! `cargo run --release -p tasks` opens it in a window.

mod claw;
mod editor;
mod look;
mod overview;
mod task;
#[cfg(test)]
mod tests;

use aratu::prelude::*;
use aratu_db::prelude::*;
use serde::{Deserialize, Serialize};

use task::Task;

aratu::main!(run);

pub fn run() -> Result<(), Error> {
    let config = Config {
        title: "Tasks".into(),
        size: (420.0, 800.0),
        ..look::THEME.config()
    };
    aratu::run(config, app)
}

#[derive(Clone, Serialize, Deserialize)]
enum Screen {
    Overview,
    Editor(String),
}

fn app() -> Element {
    set_theme(look::THEME);
    let db = Db::open("tasks.db", tables![Task]);
    let screens = Stack::saved("screens", Screen::Overview);
    stack(screens, move |screen| match screen {
        Screen::Overview => overview::screen(db, screens),
        Screen::Editor(id) => editor::screen(db, id),
    })
}
