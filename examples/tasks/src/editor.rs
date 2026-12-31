//! What is written of a task: a new one in a sheet, and one that is there on a screen of its own.

use aratu::prelude::*;
use aratu_db::prelude::*;
use aratu_db::{Live, Moment};

use crate::task::{self, Task};

pub(crate) fn new_task(db: Db, is_open: Signal<bool>) -> Element {
    let title = saved("new_title", String::new());
    let is_empty = move || title.with(|title| title.trim().is_empty());
    let add = move || {
        if !is_empty() {
            task::add(db, title.get_untracked().trim());
            title.set(String::new());
            is_open.set(false);
        }
    };
    let field = text_field(title)
        .label("Title")
        .placeholder("What to do")
        .focused(signal(true))
        .on_submit(move |_| add());
    scroll()
        .gap(16.0)
        .child(heading("New task"))
        .child(field)
        .child(button("Add").on_tap(add).disabled(is_empty))
}

pub(crate) fn screen(db: Db, id: String) -> Element {
    let found = db.select::<Task>().filter(Task::id.eq(&id)).live();
    let fields = move || match found.with_untracked(|found| found.first().cloned()) {
        Some(task) => fields_of(db, task, found),
        None => column(),
    };
    page("Task")
        .child(show(move || !found.with(Vec::is_empty), fields))
        .into()
}

fn fields_of(db: Db, task: Task, found: Live<Task>) -> Element {
    let Task { id, title, .. } = task;
    let [renamed, finished, deleted] = [id.clone(), id.clone(), id];
    let is_done = binding(
        move || found.with(|found| found.first().is_some_and(|task| task.is_done)),
        move |is_done| task::finish(db, &finished, is_done),
    );
    let written = move |moment: fn(&Task) -> Moment| {
        move || {
            let moment = found.with(|found| found.first().map(moment));
            moment.map(|moment| moment.written("d MMM H:mm"))
        }
    };
    let rename = move |title: &str| {
        let title = title.trim();
        if !title.is_empty() {
            task::rename(db, &renamed, title);
        }
    };
    let delete = move || {
        task::delete(db, &deleted);
        go_back();
    };
    let state = card()
        .child(list_row("Done").switch(is_done))
        .child(list_row("Created").value(written(|task| task.created_at)))
        .child(list_row("Changed").value(written(|task| task.updated_at)));
    column()
        .gap(16.0)
        .child(text_field(signal(title)).label("Title").on_blur(rename))
        .child(state)
        .child(
            button("Delete task")
                .kind(ButtonKind::PlainDanger)
                .on_tap(delete),
        )
}
