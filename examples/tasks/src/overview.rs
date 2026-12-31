//! The list of the tasks, with a search, a filter and an order.

mod header;
mod row;

use aratu::prelude::*;
use aratu_db::prelude::*;

use crate::claw::Claw;
use crate::task::{self, Filter, Order};
use crate::{Screen, editor};

const FILTERS: [(Filter, &str); 3] = [
    (Filter::All, "All"),
    (Filter::Open, "Open"),
    (Filter::Done, "Done"),
];

const SIDE: f32 = 16.0;
const SHEET_CORNER: f32 = 28.0;
const ROUND: f32 = 100.0;
const ROOM_FOR_THE_BUTTON: f32 = 88.0;

#[derive(Clone, Copy, PartialEq)]
enum Shown {
    Tasks,
    NoTasks,
    NoneLikeThis,
}

pub(crate) fn screen(db: Db, screens: Stack<Screen>) -> Element {
    let claw = Claw::new();
    let is_adding = saved("is_adding", false);
    let add = round_button(icons::ADD, "New task").on_tap(move || is_adding.set(true));
    let add = row()
        .absolute()
        .right(|| SIDE + safe_area().right)
        .bottom(|| SIDE + system_bars().bottom)
        .radius(ROUND)
        .shadow(Shadow::new(20.0))
        .child(add);
    column()
        .fill()
        .child(header::header(db, claw, SHEET_CORNER))
        .child(tasks(db, screens, claw))
        .child(add)
        .child(sheet(is_adding, move || editor::new_task(db, is_adding)))
}

fn tasks(db: Db, screens: Stack<Screen>, claw: Claw) -> Element {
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
    let shown = move || {
        let is_everything = filter.get() == 0 && search.with(String::is_empty);
        match (tasks.is_empty(), is_everything) {
            (false, _) => Shown::Tasks,
            (true, true) => Shown::NoTasks,
            (true, false) => Shown::NoneLikeThis,
        }
    };
    let row = move |task| row::task_row(db, screens, claw, task);
    let content = move |shown| match shown {
        Shown::Tasks => infinite_list(tasks, |task| task.id.clone(), row)
            .gap(8.0)
            .content_insets(|| Insets::bottom(ROOM_FOR_THE_BUTTON + safe_area().bottom)),
        Shown::NoTasks => empty_state("No tasks")
            .message("Add one, or 10,000 to see how fast they are.")
            .action("Add 10,000 tasks", move || task::add_samples(db))
            .into(),
        Shown::NoneLikeThis => empty_state("No tasks")
            .message("None is like this. Try another word or filter.")
            .into(),
    };
    let sides = || Insets {
        top: 0.0,
        bottom: 0.0,
        ..safe_area()
    };
    column()
        .relative()
        .flex(1.0)
        .radius(SHEET_CORNER)
        .corners(Corners::TOP)
        .background(theme::background)
        .clip()
        .padding_edges(sides)
        .child(controls(db, search, filter, is_by_title))
        .child(one_of(shown, content).flex(1.0))
}

fn controls(
    db: Db,
    search: Signal<String>,
    filter: Signal<usize>,
    is_by_title: Signal<bool>,
) -> Element {
    let field = Element::from(search_field(search).placeholder("Search"));
    let sort = move || is_by_title.update(|is_by_title| *is_by_title = !*is_by_title);
    let add = move || task::add_samples(db);
    let first_line = row()
        .align(Align::Center)
        .child(field.flex(1.0))
        .child(icon_button(icons::SORT, "Change the order", sort))
        .child(icon_button(icons::DOWNLOAD, "Add 10,000 tasks", add));
    column()
        .gap(12.0)
        .padding(SIDE)
        .child(first_line)
        .child(segmented(filter, FILTERS.map(|(_, name)| name)))
}
