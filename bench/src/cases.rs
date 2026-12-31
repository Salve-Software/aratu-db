//! One case alone, for `scripts/cost.py` to count its instructions.

mod synced;

use std::hint::black_box;

use aratu::{Headless, Scope, scope, spawn};
use aratu_db::prelude::*;
use aratu_db::{Error, Live, Pages, Transaction};

use crate::tasks::{Task, task, tasks};

const NEW: i64 = 1_000_000;
const CASES: [Case; 20] = [
    Case("build a query", 100_000, build_queries),
    Case("open a file", 200, open_files),
    Case("await a query", 1_000, await_queries),
    Case("insert a row", 20_000, insert_rows),
    Case("upsert a row", 20_000, upsert_rows),
    Case("update a row by its key", 20_000, update_rows),
    Case("read a row by its key", 40_000, read_by_key),
    Case("read 100 rows with in_array", 1_000, read_by_list),
    Case("read 1,000 rows", 100, read_many),
    Case("read the first page of 50", 2_000, read_first_page),
    Case("read a late page of 50", 2_000, read_late_page),
    Case("follow a write with 100 rows", 400, follow_with_100),
    Case("follow a write with 1,000 rows", 100, follow_with_1000),
    Case("follow a write with a page of 100", 400, follow_a_page),
    Case("follow a write with 10 pages of 100", 100, follow_ten_pages),
    Case("load the next page of 50", 190, load_pages),
    Case("insert a row that syncs", 20_000, synced::insert_rows),
    Case("update a row that syncs", 20_000, synced::update_rows),
    Case("send a row to a server", 2_000, synced::send_rows),
    Case("fetch 100 rows of a server", 200, synced::fetch_rows),
];

// The rounds are as many as it takes for the work of the case to be more than that of preparing it.
struct Case(&'static str, i64, fn(&mut Stage<'_>, i64));

struct Stage<'a> {
    app: &'a mut Headless,
    db: Db,
}

impl Stage<'_> {
    fn wait(&mut self, work: impl Future<Output = ()> + 'static) {
        spawn(work);
        self.app.settle();
    }

    fn run_there(
        &mut self,
        work: impl FnOnce(&mut Transaction<'_, '_>) -> Result<(), Error> + Send + 'static,
    ) {
        let done = self.db.transaction(work);
        self.wait(async move { done.await.expect("the case") });
    }
}

pub(crate) fn print_all() {
    for Case(name, rounds, _) in CASES {
        println!("{name}\t{rounds}");
    }
}

pub(crate) fn run(app: &mut Headless, name: &str, rounds: i64) {
    let mut cases = CASES.iter();
    let case = cases.find(|Case(known, ..)| *known == name);
    let Case(_, _, run) = case.expect("the name of a case");
    let db = Db::open("cases.db", tables![Task]);
    let mut stage = Stage { app, db };
    stage.run_there(|tx| tx.insert_all(tasks()));
    run(&mut stage, rounds);
}

fn build_queries(stage: &mut Stage<'_>, rounds: i64) {
    for round in 0..rounds {
        let filter = Task::project_id.eq(round).and(Task::title.contains("a"));
        let query = stage.db.select::<Task>().filter(filter);
        black_box(query.order_by(Task::updated_at.desc()).limit(100).to_sql());
    }
}

fn open_files(stage: &mut Stage<'_>, rounds: i64) {
    for _ in 0..rounds {
        let (scope, _db) = scope(|| Db::open("other.db", tables![Task]));
        stage.app.settle();
        scope.dispose();
        stage.app.settle();
    }
}

fn await_queries(stage: &mut Stage<'_>, rounds: i64) {
    let db = stage.db;
    stage.wait(async move {
        for round in 0..rounds {
            let query = db.select::<Task>().filter(Task::id.eq(round));
            black_box(query.first().await.expect("a row"));
        }
    });
}

fn insert_rows(stage: &mut Stage<'_>, rounds: i64) {
    stage.run_there(move |tx| {
        let mut ids = NEW..NEW + rounds;
        ids.try_for_each(|id| tx.insert(task(id)).map(drop))
    });
}

fn upsert_rows(stage: &mut Stage<'_>, rounds: i64) {
    stage.run_there(move |tx| {
        let mut ids = 0..rounds;
        ids.try_for_each(|id| tx.upsert(task(id % 10_000)).map(drop))
    });
}

fn update_rows(stage: &mut Stage<'_>, rounds: i64) {
    stage.run_there(move |tx| {
        for round in 0..rounds {
            let change = tx.update::<Task>().set(Task::is_done, round % 2 == 0);
            change.filter(Task::id.eq(round % 10_000)).run()?;
        }
        Ok(())
    });
}

fn read_by_key(stage: &mut Stage<'_>, rounds: i64) {
    stage.run_there(move |tx| {
        for round in 0..rounds {
            let query = tx.select::<Task>().filter(Task::id.eq(round % 10_000));
            black_box(query.first()?);
        }
        Ok(())
    });
}

fn read_by_list(stage: &mut Stage<'_>, rounds: i64) {
    stage.run_there(move |tx| {
        for round in 0..rounds {
            let ids = (0..100).map(|id| (id * 97 + round) % 10_000);
            let query = tx.select::<Task>().filter(Task::id.in_array(ids));
            black_box(query.all()?);
        }
        Ok(())
    });
}

fn read_many(stage: &mut Stage<'_>, rounds: i64) {
    stage.run_there(move |tx| {
        for _ in 0..rounds {
            black_box(tx.select::<Task>().limit(1_000).all()?);
        }
        Ok(())
    });
}

fn read_pages(stage: &mut Stage<'_>, rounds: i64, last: Option<Task>) {
    stage.run_there(move |tx| {
        for _ in 0..rounds {
            let query = tx.select::<Task>().order_by(Task::updated_at.desc());
            black_box(query.limit(50).after(last.as_ref()).all()?);
        }
        Ok(())
    });
}

fn read_first_page(stage: &mut Stage<'_>, rounds: i64) {
    read_pages(stage, rounds, None);
}

fn read_late_page(stage: &mut Stage<'_>, rounds: i64) {
    let mut rows = tasks();
    rows.sort_by_key(|task| task.updated_at);
    let last = rows.swap_remove(100);
    read_pages(stage, rounds, Some(last));
}

fn change_first_row(stage: &mut Stage<'_>, rounds: i64, rows: Live<Task>) {
    let shown = rows.with(|rows| rows[0].id);
    for round in 0..rounds {
        let change = stage.db.update::<Task>().set(Task::project_id, round);
        let change = change.set(Task::updated_at, task(shown).updated_at);
        change.filter(Task::id.eq(shown)).run();
        stage.app.settle();
    }
}

fn follow(stage: &mut Stage<'_>, rounds: i64, count: u32) {
    let query = stage.db.select::<Task>().order_by(Task::updated_at.desc());
    let (_scope, rows) = scope(|| query.limit(count).live());
    stage.app.settle();
    change_first_row(stage, rounds, rows);
}

fn follow_with_100(stage: &mut Stage<'_>, rounds: i64) {
    follow(stage, rounds, 100);
}

fn follow_with_1000(stage: &mut Stage<'_>, rounds: i64) {
    follow(stage, rounds, 1_000);
}

fn pages(stage: &mut Stage<'_>, page: u32, count: i64) -> (Scope, Pages<Task>) {
    let query = stage.db.select::<Task>().order_by(Task::updated_at.desc());
    let (scope, pages) = scope(|| query.pages(page));
    for _ in 1..count {
        pages.fetch_next_page();
        stage.app.settle();
    }
    (scope, pages)
}

fn follow_a_page(stage: &mut Stage<'_>, rounds: i64) {
    let (_scope, pages) = pages(stage, 100, 1);
    change_first_row(stage, rounds, *pages);
}

fn follow_ten_pages(stage: &mut Stage<'_>, rounds: i64) {
    let (_scope, pages) = pages(stage, 100, 10);
    change_first_row(stage, rounds, *pages);
}

fn load_pages(stage: &mut Stage<'_>, rounds: i64) {
    let (_scope, pages) = pages(stage, 50, 1 + rounds);
    assert_eq!(pages.with(Vec::len) as i64, 50 + 50 * rounds);
}
