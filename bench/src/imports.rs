//! How long an import takes while a list is shown, which is read again after each burst of writes.

use std::cell::Cell;
use std::pin::Pin;
use std::rc::Rc;
use std::time::{Duration, Instant};

use aratu::{Headless, effect, scope, spawn};
use aratu_db::prelude::*;
use aratu_db::{Live, Moment};

use crate::tasks::{Task, task, tasks};

const NEW: i64 = 1_000_000;
const ROUNDS: usize = 5;

#[derive(Clone, Copy)]
enum Shown {
    Nothing,
    Rows(u32),
    Pages(u32),
}

type Work = Pin<Box<dyn Future<Output = ()>>>;

const LISTS: [(&str, Shown); 5] = [
    ("no list", Shown::Nothing),
    ("100 rows", Shown::Rows(100)),
    ("1,000 rows", Shown::Rows(1_000)),
    ("10,000 rows", Shown::Rows(10_000)),
    ("pages of 50", Shown::Pages(50)),
];

struct Import {
    name: &'static str,
    count: i64,
    run: fn(Db, i64) -> Work,
}

const IMPORTS: [Import; 4] = [
    Import {
        name: "10,000 rows in one transaction",
        count: 10_000,
        run: |db, count| {
            Box::pin(async move {
                let rows = (0..count).map(new_task).collect();
                db.insert_all(rows).await.expect("the rows");
            })
        },
    },
    Import {
        name: "10,000 rows, 100 in each transaction",
        count: 10_000,
        run: |db, count| {
            Box::pin(async move {
                for first in (0..count).step_by(100) {
                    let rows = (first..first + 100).map(new_task).collect();
                    db.insert_all(rows).await.expect("the rows");
                }
            })
        },
    },
    Import {
        name: "10,000 rows, none of them awaited",
        count: 10_000,
        run: |db, count| {
            Box::pin(async move {
                (0..count - 1).for_each(|id| drop(db.insert(new_task(id))));
                db.insert(new_task(count - 1)).await.expect("the last row");
            })
        },
    },
    Import {
        name: "200 rows, each of them awaited",
        count: 200,
        run: |db, count| {
            Box::pin(async move {
                for id in 0..count {
                    db.insert(new_task(id)).await.expect("a row");
                }
            })
        },
    },
];

// Newer than all that are there, so that each of them comes into the list.
fn new_task(id: i64) -> Task {
    let minutes = 100_000 + id;
    Task {
        updated_at: Moment::from_unix_millis(1_760_000_000_000 + minutes * 60_000),
        ..task(NEW + id)
    }
}

fn show(db: Db, shown: Shown) -> Option<Live<Task>> {
    let newest = db.select::<Task>().order_by(Task::updated_at.desc());
    match shown {
        Shown::Nothing => None,
        Shown::Rows(count) => Some(newest.limit(count).live()),
        Shown::Pages(page) => Some(*newest.pages(page)),
    }
}

fn time(app: &mut Headless, db: Db, import: &Import, shown: Shown) -> (Duration, u32) {
    let updates = Rc::new(Cell::new(0));
    let count = Rc::clone(&updates);
    let (scope, ()) = scope(|| {
        if let Some(rows) = show(db, shown) {
            effect(move || {
                rows.with(|_| ());
                count.set(count.get() + 1);
            });
        }
    });
    app.settle();
    updates.set(0);
    let is_done = Rc::new(Cell::new(false));
    let (done, work) = (Rc::clone(&is_done), (import.run)(db, import.count));
    let start = Instant::now();
    spawn(async move {
        work.await;
        done.set(true);
    });
    while !is_done.get() {
        app.advance(1e-6);
    }
    let time = start.elapsed();
    scope.dispose();
    db.execute("DELETE FROM tasks WHERE id >= ?1", (NEW,));
    app.settle();
    (time, updates.get())
}

// The lists take turns, so that other work of the computer slows all of them.
fn compare(app: &mut Headless, db: Db, import: &Import) {
    let mut times = LISTS.map(|_| Vec::new());
    for _ in 0..ROUNDS {
        for ((_, shown), times) in LISTS.iter().zip(&mut times) {
            times.push(time(app, db, import, *shown));
        }
    }
    for ((list, _), times) in LISTS.iter().zip(&mut times) {
        times.sort_unstable();
        let (time, updates) = times[ROUNDS / 2];
        let milliseconds = time.as_secs_f64() * 1e3;
        let name = format!("{}, {list}", import.name);
        println!("{name:52} {milliseconds:9.2} ms {updates:6} updates");
    }
}

pub(crate) fn run(app: &mut Headless) {
    let db = Db::open("imports.db", tables![Task]);
    db.insert_all(tasks());
    app.settle();
    for import in &IMPORTS {
        compare(app, db, import);
    }
}
