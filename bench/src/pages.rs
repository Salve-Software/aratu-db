//! A list that is loaded page by page. By hand, a live query gets a larger `LIMIT` for each page.

use std::thread;
use std::time::{Duration, Instant};

use aratu::{Headless, Signal, scope, signal};
use aratu_db::prelude::*;
use aratu_db::{Live, Pages};

use crate::samples::{Pair, Samples};
use crate::tasks::{Task, tasks};

const PAGE: usize = 50;
const PAGES: usize = 19;
// The rows that are loaded when the middle one of so many pages comes.
const UNTIL_THE_MIDDLE: usize = PAGES / 2 * PAGE;
const CHANGES: i64 = 60;
const TIME_TO_ANSWER: Duration = Duration::from_millis(8);

fn time_until(app: &mut Headless, rows: Live<Task>, count: usize) -> Duration {
    let start = Instant::now();
    while rows.with(Vec::len) < count {
        app.advance(1e-6);
    }
    start.elapsed()
}

// The answer waits until the app goes on, so what is timed is only what the UI thread does with it.
fn time_the_ui_thread(app: &mut Headless) -> Duration {
    thread::sleep(TIME_TO_ANSWER);
    let start = Instant::now();
    app.advance(1e-6);
    let time = start.elapsed();
    app.settle();
    time
}

fn time_loading(
    app: &mut Headless,
    loaded: usize,
    rows: Live<Task>,
    load: impl Fn(usize),
) -> Samples {
    while rows.with(Vec::len) < loaded {
        load(rows.with(Vec::len) + PAGE);
        app.settle();
    }
    let page = |page: usize| {
        let count = loaded + page * PAGE;
        load(count);
        let time = time_until(app, rows, count);
        app.settle();
        time
    };
    Samples::of((1..=PAGES).map(page).collect())
}

fn compare_loading(app: &mut Headless, db: Db, loaded: usize) {
    let sql = "SELECT * FROM tasks WHERE deleted_at IS NULL \
        ORDER BY updated_at DESC, id DESC LIMIT ?1";
    let limit: Signal<i64> = signal(loaded as i64);
    let (by_hand, rows) = scope(|| db.live(sql, move || (limit.get(),)));
    let load = |count: usize| limit.set(count as i64);
    let samples = time_loading(app, loaded, rows, load);
    by_hand.dispose();
    app.settle();

    let (typed, pages) = scope(|| list(db));
    let load = |_| pages.fetch_next_page();
    let pair = Pair::new(samples, time_loading(app, loaded, *pages, load));
    let loaded = loaded + UNTIL_THE_MIDDLE;
    pair.print(&format!("load a page after {loaded} rows (by hand: LIMIT)"));
    typed.dispose();
    app.settle();
}

fn list(db: Db) -> Pages<Task> {
    let query = db.select::<Task>().order_by(Task::updated_at.desc());
    query.pages(PAGE as u32)
}

fn time_what_is_shown(app: &mut Headless, db: Db, loaded: usize) {
    let (scope, pages) = scope(|| list(db));
    app.settle();
    while pages.with(Vec::len) < loaded {
        pages.fetch_next_page();
        app.settle();
    }
    let first = pages.with(|tasks| tasks[0].clone());
    let changes = (0..CHANGES).map(|round| {
        let change = db.update::<Task>().set(Task::project_id, round);
        let change = change.set(Task::updated_at, first.updated_at);
        change.filter(Task::id.eq(first.id)).run();
        time_the_ui_thread(app)
    });
    let name = format!("show a change in {loaded} rows, on the UI thread");
    Samples::of(changes.collect()).print(&name);
    let added = (0..PAGES).map(|_| {
        pages.fetch_next_page();
        time_the_ui_thread(app)
    });
    let loaded = loaded + UNTIL_THE_MIDDLE;
    let name = format!("show a page after {loaded} rows, on the UI thread");
    Samples::of(added.collect()).print(&name);
    scope.dispose();
    app.settle();
}

pub(crate) fn run(app: &mut Headless) {
    let db = Db::open("pages.db", tables![Task]);
    db.insert_all(tasks());
    app.settle();
    for loaded in [50, 550, 9_050] {
        compare_loading(app, db, loaded);
    }
    for loaded in [50, 550, 9_050] {
        time_what_is_shown(app, db, loaded);
    }
}
