//! A list and a button, with a database or without one. `scripts/size.py` compares what each takes.

#[cfg(feature = "database")]
mod database;

use aratu::prelude::*;

aratu::main!(run);

pub fn run() -> Result<(), Error> {
    #[cfg(feature = "background")]
    database::sync_in_background();
    aratu::run(Config::default(), app)
}

#[cfg(feature = "database")]
fn app() -> Element {
    let (tasks, add) = database::tasks();
    let row = |task: Signal<database::Task>| text(move || task.get().title);
    let list = aratu_db::infinite_list(tasks, |task| task.id.clone(), row);
    screen(add, list)
}

#[cfg(not(feature = "database"))]
fn app() -> Element {
    let titles = signal(Vec::new());
    let add = move || titles.update(|titles| titles.push(titles.len()));
    let row = |number: Signal<usize>| text(move || format!("Task {}", number.get()));
    screen(add, list_of(titles, |number| *number, row))
}

fn screen(add: impl Fn() + 'static, list: Element) -> Element {
    let button = text("Add").on_tap(add);
    column().fill().child(button).child(list.flex(1.0))
}
