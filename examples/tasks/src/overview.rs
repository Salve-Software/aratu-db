//! The list of the tasks.

use aratu::components::{
    caption, empty_state, icon_button, icons, list_row, page, search_field, segmented, separator,
    swipe_action, swipeable,
};
use aratu::{Element, Signal, Stack, column, number, saved, show};
use aratu_db::prelude::*;

use crate::Screen;
use crate::task::{self, Filter, Order, Task};

const FILTERS: [(Filter, &str); 3] = [
    (Filter::All, "All"),
    (Filter::Open, "Open"),
    (Filter::Done, "Done"),
];

pub(crate) fn screen(db: Db, screens: Stack<Screen>) -> Element {
    let search = saved("search", String::new());
    let filter = saved("filter", 0);
    let is_by_title = saved("is_by_title", false);
    let order = move || {
        if is_by_title.get() {
            Order::Title
        } else {
            Order::Newest
        }
    };
    let tasks = db.pages_with(30, move || {
        let (filter, _) = FILTERS[filter.get()];
        search.with(|search| task::find(db, search, filter, order()))
    });
    let open = task::find(db, "", Filter::Open, Order::Newest).live_count();
    let controls = column()
        .gap(8.0)
        .padding(16.0)
        .child(search_field(search).placeholder("Search"))
        .child(segmented(filter, FILTERS.map(|(_, name)| name)))
        .child(caption(move || {
            let open = open.get()?;
            Some(format!("{} open", number(open, 0)))
        }));
    let list = infinite_list(
        tasks,
        |task| task.id.clone(),
        move |task| task_row(db, screens, task),
    );
    let content = column()
        .child(controls)
        .child(show(
            move || tasks.is_empty(),
            || empty_state("No tasks").into(),
        ))
        .child(list.flex(1.0));
    page("Tasks")
        .action(icons::DOWNLOAD, "Add 10,000 tasks", move || {
            task::add_samples(db);
        })
        .action(icons::SORT, "Change the order", move || {
            is_by_title.update(|is_by_title| *is_by_title = !*is_by_title);
        })
        .action(icons::ADD, "New task", move || {
            screens.push(Screen::NewTask);
        })
        .filled_by(content)
        .into()
}

fn task_row(db: Db, screens: Stack<Screen>, task: Signal<Task>) -> Element {
    let id = move || task.with_untracked(|task| task.id.clone());
    let is_done = move || task.with(|task| task.is_done);
    let circle = move || {
        if is_done() {
            icons::CIRCLE_CHECK
        } else {
            icons::CIRCLE
        }
    };
    let name = move || {
        let verb = if is_done() { "Reopen" } else { "Finish" };
        task.with(|task| format!("{verb} {}", task.title))
    };
    let finish = move || {
        let is_done = task.with_untracked(|task| task.is_done);
        task::finish(db, &id(), !is_done);
    };
    let title = list_row(move || task.with(|task| task.title.clone()))
        .leading(icon_button(circle, name, finish))
        .chevron()
        .on_tap(move || screens.push(Screen::Editor(id())));
    let delete = swipe_action("Delete", move || task::delete(db, &id()));
    let row = column().child(title).child(separator());
    swipeable(row)
        .trailing(delete.icon(icons::DELETE).destructive())
        .item(id)
        .into()
}
