use std::cell::Cell;
use std::rc::Rc;

use aratu::scope;
use aratu_db::prelude::*;

use crate::app::App;
use crate::tables::{Project, Task, app_with_three_tasks, task};

fn count_changes_of<T: Table>(app: &App) -> Rc<Cell<u32>> {
    let changes = Rc::new(Cell::new(0));
    let place = Rc::clone(&changes);
    let (_scope, ()) = scope(|| {
        app.db()
            .on_change_of::<T>(move || place.set(place.get() + 1));
    });
    changes
}

#[test]
fn only_changes_of_the_table_are_told_and_once_for_each_burst() {
    let mut app = app_with_three_tasks();
    let (of_tasks, of_projects) = (
        count_changes_of::<Task>(&app),
        count_changes_of::<Project>(&app),
    );
    app.run(async |db| {
        let rows = vec![task("d", "Rice"), task("e", "Salt")];
        db.insert_all(rows).await.expect("two rows");
    });
    assert_eq!((of_tasks.get(), of_projects.get()), (1, 0));
    app.run(async |db| {
        let name = "Home".to_owned();
        let added = db.insert(Project { id: 1, name });
        added.await.expect("a row");
        let same = db.update::<Task>().set(Task::title, "Milk");
        let none = same.filter(Task::id.eq("nobody"));
        none.run().await.expect("no change");
    });
    assert_eq!((of_tasks.get(), of_projects.get()), (1, 1));
}

#[test]
fn a_change_is_told_once_the_live_queries_have_it() {
    let mut app = app_with_three_tasks();
    let db = app.db();
    let seen = Rc::new(Cell::new(0));
    let place = Rc::clone(&seen);
    let (_scope, ()) = scope(|| {
        let tasks = db.select::<Task>().live();
        db.on_change_of::<Task>(move || place.set(tasks.with_untracked(Vec::len)));
    });
    db.insert(task("d", "Rice"));
    app.settle();
    assert_eq!(seen.get(), 4);
}
