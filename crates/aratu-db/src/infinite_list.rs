use std::hash::Hash;

use aratu::{Element, Signal, effect, list_of, signal, untrack};
use aratu_db_engine::Pages;

// A fast finger throws a list about this far in 100 ms, and a page takes less.
const DISTANCE_TO_THE_END: f32 = 800.0;

/// A `list_of` pages, which loads the next one before its end is in sight.
///
/// ```no_run
/// # use aratu::{Element, Signal, column, text};
/// # use aratu_db::{Moment, prelude::*};
/// # use serde::Deserialize;
/// # #[derive(Clone, PartialEq, Deserialize, Table)]
/// # #[table(name = "tasks", index = [updated_at])]
/// # struct Task { #[column(primary_key)] id: i64, title: String, #[column(updated_at)] updated_at: Moment }
/// fn tasks(db: Db) -> Element {
///     let tasks = db.select::<Task>().order_by(Task::updated_at.desc()).pages(30);
///     let row = |task: Signal<Task>| text(move || task.get().title);
///     infinite_list(tasks, |task| task.id, row).flex(1.0)
/// }
/// ```
///
/// What the user looks at stays in place when rows come above it. While the list is at its start, new rows show at once, and as
/// many leave its end. Another query shows its first rows, unless the app binds a `position` of its own. Another list, such as
/// a grid of its own, does the same with `near_end`, `at_start` and `starts`.
#[track_caller]
pub fn infinite_list<R: Clone + PartialEq + 'static, K: Hash>(
    pages: Pages<R>,
    key: impl Fn(&R) -> K + 'static,
    row: impl Fn(Signal<R>) -> Element + 'static,
) -> Element {
    let position = signal(0.0);
    let mut starts = untrack(|| pages.starts());
    effect(move || {
        let now = pages.starts();
        if now != starts {
            starts = now;
            position.update(|position| *position = 0.0);
        }
    });
    list_of(pages, key, row)
        .position(position)
        .near_start(0.0, pages.at_start())
        .near_end(DISTANCE_TO_THE_END, pages.near_end())
}
