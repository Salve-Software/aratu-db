use aratu::{Scope, scope, signal};
use aratu_db::prelude::*;
use aratu_db::{Db, Order, Pages};

use crate::app::App;
use crate::tables::{Project, Task, TaskTitle, task};

const PAGE: u32 = 7;

fn sized(number: u32) -> Task {
    Task {
        size: (!number.is_multiple_of(4)).then(|| f64::from(number % 4)),
        ..task(&format!("{number:03}"), &format!("Task {number}"))
    }
}

fn app_with_sizes(count: u32) -> App {
    let mut app = App::open(tables![Project, Task]);
    app.run(async move |db| {
        let rows = (0..count).map(sized).collect();
        db.insert_all(rows).await.expect("the rows");
    });
    app
}

fn follow(db: Db, order: Order<Task>) -> (Scope, Pages<Task>) {
    scope(|| db.select::<Task>().order_by(order).pages(PAGE))
}

fn load_all<R>(app: &mut App, pages: Pages<R>) {
    while pages.has_next_page() {
        pages.fetch_next_page();
        app.settle();
    }
}

fn read_all(app: &mut App, order: [Order<Task>; 2]) -> Vec<Task> {
    app.run(async move |db| {
        let [order, key] = order;
        let query = db.select::<Task>().order_by(order).order_by(key);
        query.all().await.expect("all rows")
    })
}

#[test]
fn pages_have_every_row_once_and_in_order() {
    let mut app = app_with_sizes(50);
    let orders = [
        [Task::size.asc(), Task::id.asc()],
        [Task::size.desc(), Task::id.desc()],
        [Task::title.asc(), Task::id.asc()],
        [Task::id.desc(), Task::id.desc()],
    ];
    for order in orders {
        let (_scope, tasks) = follow(app.db(), order[0]);
        assert_eq!(tasks.with(Vec::len), PAGE as usize);
        load_all(&mut app, tasks);
        assert_eq!(
            tasks.get_untracked(),
            read_all(&mut app, order),
            "{order:?}"
        );
    }
}

#[test]
fn a_query_without_an_order_is_sorted_by_its_key() {
    let mut app = app_with_sizes(20);
    let (_scope, tasks) = scope(|| app.db().select::<Task>().pages(PAGE));
    load_all(&mut app, tasks);
    let ids = tasks.with(|tasks| tasks.iter().map(|task| task.id.clone()).collect::<Vec<_>>());
    assert!(ids.is_sorted() && ids.len() == 20);
}

#[test]
fn pages_follow_the_writes_and_skip_deleted_rows() {
    let mut app = app_with_sizes(30);
    let db = app.db();
    let (_scope, tasks) = follow(db, Task::id.asc());
    tasks.fetch_next_page();
    app.settle();
    db.update::<Task>()
        .set(Task::title, "Changed")
        .filter(Task::id.eq("010"))
        .run();
    db.delete::<Task>().filter(Task::id.eq("003")).run();
    db.insert(task("000a", "New"));
    app.settle();
    let shown = tasks.get_untracked();
    assert_eq!(shown.len(), 14);
    assert_eq!(shown[1].title, "New");
    assert!(shown.iter().any(|task| task.title == "Changed"));
    assert!(!shown.iter().any(|task| task.id == "003"));
}

#[test]
fn a_row_does_not_need_the_columns_of_the_order() {
    let mut app = app_with_sizes(30);
    let db = app.db();
    let expected = read_all(&mut app, [Task::size.desc(), Task::id.desc()]).into_iter();
    let expected: Vec<_> = expected.map(|task| (task.id, task.title)).collect();
    let (_scope, (titles, pairs)) = scope(|| {
        let titles = db.select::<TaskTitle>().order_by(Task::size.desc());
        let pairs = db.select::<Task>().order_by(Task::size.desc());
        let pairs = pairs.columns((Task::id, Task::title));
        (titles.pages(PAGE), pairs.pages(PAGE))
    });
    load_all(&mut app, titles);
    load_all(&mut app, pairs);
    assert_eq!(pairs.get_untracked(), expected);
    let titles = titles.get_untracked().into_iter();
    let titles: Vec<_> = titles.map(|task| (task.id, task.title)).collect();
    assert_eq!(titles, expected);
}

#[test]
fn a_filter_that_changes_begins_with_the_first_page() {
    let mut app = app_with_sizes(50);
    let db = app.db();
    let search = signal(String::new());
    let query = db.select::<Task>().filter(Task::title.contains(search));
    let (_scope, tasks) = scope(|| query.order_by(Task::id.asc()).pages(PAGE));
    tasks.fetch_next_page();
    app.settle();
    assert_eq!(tasks.with(Vec::len), 14);
    search.set("task 4".into());
    app.settle();
    let ids = tasks.with(|tasks| tasks.iter().map(|task| task.id.clone()).collect::<Vec<_>>());
    assert_eq!(ids, ["004", "040", "041", "042", "043", "044", "045"]);
    load_all(&mut app, tasks);
    assert_eq!(tasks.with(Vec::len), 11);
}

#[test]
fn another_order_begins_with_its_first_page_and_the_same_one_does_not() {
    let mut app = app_with_sizes(30);
    let db = app.db();
    let (order, is_changed) = (signal(1), signal(false));
    let (_scope, tasks) = scope(|| {
        db.pages_with(PAGE, move || {
            is_changed.get();
            let tasks = db.select::<Task>();
            match order.get() {
                1 => tasks.order_by(Task::id.asc()),
                _ => tasks.order_by(Task::id.desc()),
            }
        })
    });
    tasks.fetch_next_page();
    app.settle();
    is_changed.set(true);
    app.settle();
    assert_eq!(tasks.with(Vec::len), 14);
    order.set(2);
    app.settle();
    assert_eq!(tasks.with(Vec::len), PAGE as usize);
    assert_eq!(tasks.with(|tasks| tasks[0].id.clone()), "029");
}

#[test]
fn whatever_is_written_the_pages_are_the_first_rows() {
    for seed in 1..=6_u64 {
        let mut state = seed * 104_729;
        let mut random = move |below: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % below) as u32
        };
        let mut app = app_with_sizes(random(60));
        let db = app.db();
        let order = if seed % 2 == 0 {
            [Task::size.asc(), Task::id.asc()]
        } else {
            [Task::size.desc(), Task::id.desc()]
        };
        let (_scope, tasks) = follow(db, order[0]);
        for step in 0..30 {
            for _ in 0..random(4) {
                let (one, other) = (sized(random(80)), sized(random(80)));
                match random(3) {
                    0 => drop(db.upsert(one)),
                    1 => drop(db.delete::<Task>().filter(Task::id.eq(one.id)).run()),
                    _ => {
                        let change = db.update::<Task>().set(Task::size, other.size);
                        change.filter(Task::id.eq(one.id)).run();
                    }
                }
            }
            match random(3) {
                0 => tasks.fetch_next_page(),
                1 => tasks.at_start().set(random(2) == 0),
                _ => {}
            }
            app.settle();
            let (all, shown) = (read_all(&mut app, order), tasks.get_untracked());
            assert_eq!(shown, all[..shown.len()], "seed {seed}, step {step}");
            assert!(shown.len() >= all.len().min(PAGE as usize));
            assert_eq!(tasks.has_next_page(), shown.len() < all.len());
        }
    }
}
