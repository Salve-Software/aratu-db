//! What a sync costs: each write of the app, and each row that goes to a server or comes from it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use aratu::net::{Request, Response, fetch, respond_after, respond_with};
use aratu::{Headless, background, scope, spawn};
use aratu_db::prelude::*;
use aratu_db::{Error, Moment, Transaction, When};
use serde::Deserialize;
use serde_json::json;

use crate::samples::{Pair, Samples};
use crate::tasks::{Task, task};

const ROWS: i64 = 10_000;
const ADDRESS: &str = "https://bench.example";
const TIME_FOR_OTHERS: Duration = Duration::from_millis(4);

pub(crate) fn server(page: u32) -> Server {
    let tasks = Rest::<Task>::at("/tasks").page_size(page);
    let server = Server::at(ADDRESS).when(When::NEVER);
    server.table(tasks.last_write_wins(Task::updated_at))
}

fn wait<R: 'static>(app: &mut Headless, work: impl Future<Output = R> + 'static) -> R {
    let result = Rc::new(RefCell::new(None));
    let place = Rc::clone(&result);
    spawn(async move { *place.borrow_mut() = Some(work.await) });
    while result.borrow().is_none() {
        app.advance(1e-6);
    }
    result.take().expect("a result")
}

// All other threads are done with their part before the UI thread goes on, so that only its own work is timed.
fn time_of_the_ui_thread(app: &mut Headless, work: impl Future<Output = ()> + 'static) -> Duration {
    let is_done = Rc::new(Cell::new(false));
    let done = Rc::clone(&is_done);
    spawn(async move {
        work.await;
        done.set(true);
    });
    let mut time = Duration::ZERO;
    while !is_done.get() {
        thread::sleep(TIME_FOR_OTHERS);
        let start = Instant::now();
        app.advance(1e-6);
        time += start.elapsed();
    }
    time
}

type Work = fn(&mut Transaction<'_, '_>, i64) -> Result<(), Error>;

const WRITES: [(&str, Work); 4] = [
    ("insert", |tx, id| tx.insert(task(id)).map(drop)),
    ("update", |tx, id| {
        let tasks = tx
            .update::<Task>()
            .set(Task::title, format!("Another {id}"));
        tasks.filter(Task::id.eq(id)).run().map(drop)
    }),
    ("upsert without a change", |tx, id| {
        let same = Task {
            title: format!("Another {id}"),
            ..task(id)
        };
        tx.upsert(same).map(drop)
    }),
    ("delete", |tx, id| {
        tx.delete::<Task>().filter(Task::id.eq(id)).run().map(drop)
    }),
];

fn time_writes(app: &mut Headless) {
    println!(
        "{:44} {:>12} {:>12}",
        "for each row", "no sync", "with a sync"
    );
    let (scope, (plain, synced)) = scope(|| {
        let plain = Db::open("plain.db", tables![Task]);
        (
            plain,
            Db::open_synced("synced.db", tables![Task], server(100)),
        )
    });
    app.settle();
    for (name, write) in WRITES {
        let mut both = [Vec::new(), Vec::new()];
        for round in 0..5_i64 {
            for (place, db) in [(0, plain), (1, synced)] {
                let first = round * ROWS;
                let start = Instant::now();
                let all = db
                    .transaction(move |tx| (first..first + ROWS).try_for_each(|id| write(tx, id)));
                wait(app, all).expect("the writes");
                both[place].push(start.elapsed() / ROWS as u32);
            }
        }
        let [plain, synced] = both.map(Samples::of);
        Pair::new(plain, synced).print(&format!("{name}, 10,000 in a transaction"));
    }
    for (name, write) in &WRITES[..2] {
        let mut both = [Vec::new(), Vec::new()];
        for id in 0..1_000 {
            for (place, db) in [(0, plain), (1, synced)] {
                let write = *write;
                let start = Instant::now();
                wait(app, db.transaction(move |tx| write(tx, 1_000_000 + id))).expect("a write");
                both[place].push(start.elapsed());
            }
        }
        let [plain, synced] = both.map(Samples::of);
        Pair::new(plain, synced).print(&format!("{name}, alone"));
    }
    scope.dispose();
    app.settle();
}

// The answers are made beforehand, as a server makes them somewhere else.
pub(crate) fn pages(rows: i64, page: i64) -> Vec<Vec<u8>> {
    let body = |first: i64| {
        let rows = (first..(first + page).min(rows)).map(|id| {
            let task = task(id);
            json!({
                "id": id, "projectId": task.project_id, "title": task.title, "isDone": task.is_done,
                "notes": task.notes, "updatedAt": 1_760_000_000_000_i64 + id, "deletedAt": null,
            })
        });
        serde_json::to_vec(&rows.collect::<Vec<_>>()).expect("rows")
    };
    (0..rows).step_by(page as usize).map(body).collect()
}

pub(crate) fn answer_with(pages: Vec<Vec<u8>>, page: i64) {
    respond_with(move |request| {
        let since = request.url.split_once("updatedAfter=").expect("a date").1;
        let since: i64 = since
            .split('&')
            .next()
            .expect("a date")
            .parse()
            .expect("a number");
        let place = if since == 0 {
            0
        } else {
            (since - 1_760_000_000_000 + 1) / page + 1
        };
        let body = pages
            .get(place as usize)
            .cloned()
            .unwrap_or_else(|| b"[]".to_vec());
        Ok(Response {
            status: 200,
            body,
            ..Response::default()
        })
    });
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TaskOfServer {
    id: i64,
    project_id: i64,
    title: String,
    is_done: bool,
    notes: Option<String>,
    updated_at: i64,
}

impl From<TaskOfServer> for Task {
    fn from(task: TaskOfServer) -> Self {
        Self {
            id: task.id,
            project_id: task.project_id,
            title: task.title,
            is_done: task.is_done,
            notes: task.notes,
            updated_at: Moment::from_unix_millis(task.updated_at),
        }
    }
}

async fn fetch_by_hand(db: Db, page: i64) {
    let mut since = 0;
    loop {
        let address = format!("{ADDRESS}/tasks?updatedAfter={since}&limit={page}");
        let answer = fetch(address).await.expect("an answer");
        let rows = background(move || {
            let rows = serde_json::from_slice::<Vec<TaskOfServer>>(&answer.body).expect("rows");
            let last = rows.last().map(|row| row.updated_at);
            (rows.into_iter().map(Task::from).collect::<Vec<_>>(), last)
        });
        let (rows, last) = rows.await;
        let is_last = (rows.len() as i64) < page;
        db.upsert_all(rows).await.expect("the rows");
        since = last.map_or(since, |last| last - 1);
        if is_last {
            return;
        }
    }
}

fn time_fetching(app: &mut Headless) {
    println!(
        "{:44} {:>12} {:>12}",
        "10,000 new rows", "by hand", "with a sync"
    );
    for page in [100, 1_000] {
        let answers = pages(ROWS, page);
        let (mut both, mut ui) = ([Vec::new(), Vec::new()], [Vec::new(), Vec::new()]);
        for round in 0..8 {
            for (place, is_synced) in [(0, false), (1, true)] {
                let name = format!("fetch-{page}-{round}-{place}.db");
                let (scope, db) = scope(|| {
                    if is_synced {
                        Db::open_synced(&name, tables![Task], server(page as u32))
                    } else {
                        Db::open(&name, tables![Task])
                    }
                });
                app.settle();
                answer_with(answers.clone(), page);
                let work = async move {
                    if is_synced {
                        db.sync_all().await.expect("a session");
                    } else {
                        fetch_by_hand(db, page).await;
                    }
                };
                if round % 2 == 0 {
                    let start = Instant::now();
                    wait(app, work);
                    both[place].push(start.elapsed());
                } else {
                    ui[place].push(time_of_the_ui_thread(app, work));
                }
                let count = wait(app, db.select::<Task>().count()).expect("the rows");
                assert_eq!(count, ROWS);
                scope.dispose();
                app.settle();
            }
        }
        let [by_hand, synced] = both.map(Samples::of);
        Pair::new(by_hand, synced).print(&format!("{page} at a time"));
        let [by_hand, synced] = ui.map(Samples::of);
        Pair::new(by_hand, synced).print("  of that on the UI thread");
    }
}

// Answers each new row with the next key.
pub(crate) fn give_keys(first: i64) {
    let next = Cell::new(first);
    respond_with(move |request: &Request| {
        let key = next.replace(next.get() + 1);
        let row = format!("{{\"id\": {key}, \"updatedAt\": 1760000000000}}");
        let is_list = request.url.contains('?');
        let body = if is_list { "[]".to_owned() } else { row };
        Ok(Response {
            status: 200,
            body: body.into(),
            ..Response::default()
        })
    });
}

fn time_sending(app: &mut Headless) {
    const COUNT: i64 = 200;
    let (scope, db) = scope(|| Db::open_synced("send.db", tables![Task], server(100)));
    app.settle();
    give_keys(10_000_000);
    let (mut times, mut ui) = (Vec::new(), Vec::new());
    for round in 0..6 {
        let first = round * COUNT;
        let rows = (first..first + COUNT).map(task).collect();
        wait(app, db.insert_all(rows)).expect("new rows");
        let work = async move {
            let report = db.sync_all().await.expect("a session");
            assert_eq!(report.sent as i64, COUNT);
        };
        if round % 2 == 0 {
            let start = Instant::now();
            wait(app, work);
            times.push(start.elapsed() / COUNT as u32);
        } else {
            ui.push(time_of_the_ui_thread(app, work) / COUNT as u32);
        }
    }
    Samples::of(times).print("send a new row");
    Samples::of(ui).print("  of that on the UI thread");
    scope.dispose();
    app.settle();
}

macro_rules! many_tables {
    ($($table:ident $name:literal)*) => {
        $(#[derive(Clone, PartialEq, Deserialize, Table)]
        #[table(name = $name)]
        struct $table {
            #[column(primary_key)]
            id: i64,
            title: String,
            #[column(updated_at)]
            updated_at: Moment,
        })*

        fn open_many(is_synced: bool) -> Db {
            let tables = tables![$($table),*];
            if !is_synced {
                return Db::open("many-plain.db", tables);
            }
            let server = Server::at(ADDRESS).when(When::NEVER)
                $(.table(Rest::<$table>::at(concat!("/", $name)).last_write_wins($table::updated_at)))*;
            Db::open_synced("many-synced.db", tables, server)
        }
    };
}

many_tables! {
    A "a" B "b" C "c" D "d" E "e" F "f" G "g" H "h" I "i" J "j" K "k" L "l" M "m" N "n" O "o" P "p" Q "q" R "r" S "s" T "t"
}

fn time_an_open_app(app: &mut Headless) {
    let mut both = [Vec::new(), Vec::new()];
    for round in 0..41 {
        for (place, is_synced) in [(0, false), (1, true)] {
            thread::sleep(Duration::from_millis(1));
            let start = Instant::now();
            let (scope, db) = scope(|| open_many(is_synced));
            wait(app, db.query::<i64>("SELECT count(*) FROM a", ())).expect("an open file");
            if round > 0 {
                both[place].push(start.elapsed());
            }
            scope.dispose();
            app.settle();
        }
    }
    let [plain, synced] = both.map(Samples::of);
    Pair::new(plain, synced).print("open a file with 20 tables");
}

fn time_sessions_without_news(app: &mut Headless) {
    let (scope, db) = scope(|| open_many(true));
    app.settle();
    let nothing = |_: &Request| {
        Ok(Response {
            status: 200,
            body: b"[]".to_vec(),
            ..Response::default()
        })
    };
    respond_with(nothing);
    let session = |app: &mut Headless| wait(app, db.sync_all()).map(drop).expect("a session");
    Samples::measure(100, || session(app)).print("a session of 20 tables without news");
    let ui = (0..20).map(|_| time_of_the_ui_thread(app, async move { drop(db.sync_all().await) }));
    Samples::of(ui.collect()).print("  of that on the UI thread");
    respond_after(Duration::from_millis(50), nothing);
    let start = aratu::now();
    session_with_a_slow_server(app, db);
    let time = aratu::now().duration_since(start);
    println!(
        "{:44} {:12} {:9.0} ms",
        "  if each answer takes 50 ms",
        "",
        time.as_secs_f64() * 1e3
    );
    scope.dispose();
    app.settle();
}

fn session_with_a_slow_server(app: &mut Headless, db: Db) {
    let is_done = Rc::new(Cell::new(false));
    let done = Rc::clone(&is_done);
    spawn(async move {
        db.sync_all().await.expect("a session");
        done.set(true);
    });
    while !is_done.get() {
        app.advance(1e-3);
        thread::sleep(Duration::from_micros(200));
    }
}

pub(crate) fn run(app: &mut Headless) {
    time_writes(app);
    time_fetching(app);
    time_sending(app);
    time_an_open_app(app);
    time_sessions_without_news(app);
}
