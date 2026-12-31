use std::cell::RefCell;
use std::rc::Rc;

use aratu::{Headless, batch, effect, memo, scope, signal};
use aratu_db::tables;

use crate::tables::{Task, app_with_three_tasks, ids, task};

#[test]
fn a_live_query_follows_the_writes() {
    let mut app = app_with_three_tasks();
    let db = app.db();
    let ordered = db.select::<Task>().order_by(Task::id.asc());
    let (_scope, tasks) = scope(|| ordered.live());
    app.settle();
    assert_eq!(ids(tasks.get_untracked()), "abc");
    db.insert(task("d", "Rice"));
    app.settle();
    assert_eq!(ids(tasks.get_untracked()), "abcd");
    db.execute("DELETE FROM tasks WHERE id = 'a'", ());
    app.settle();
    assert_eq!(ids(tasks.get_untracked()), "bcd");
}

#[test]
fn a_live_query_follows_its_signals() {
    let mut app = app_with_three_tasks();
    let db = app.db();
    let (search, wanted, limit) = (
        signal(String::new()),
        signal(vec![1_i64, 2]),
        signal(10_u32),
    );
    let (_scope, tasks) = scope(|| {
        let lowercase = memo(move || search.get().to_lowercase());
        let found = Task::title
            .contains(lowercase)
            .and(Task::project_id.in_array(wanted));
        let found = found.and(Task::title.contains(move || search.get()));
        let query = db.select::<Task>().filter(found);
        query.order_by(Task::id.asc()).limit(limit).live()
    });
    let mut shown = move || {
        app.settle();
        ids(tasks.get_untracked())
    };
    assert_eq!(shown(), "abc");
    search.set("D".into());
    assert_eq!(shown(), "bc");
    wanted.set(vec![1]);
    assert_eq!(shown(), "b");
    wanted.set(vec![1, 2]);
    limit.set(1);
    assert_eq!(shown(), "b");
}

#[test]
fn the_filter_and_the_order_of_a_live_query_can_change() {
    let mut app = app_with_three_tasks();
    let db = app.db();
    let (is_by_title, project) = (signal(false), signal(None::<i64>));
    let (_scope, tasks) = scope(|| {
        db.live_with(move || {
            let mut tasks = db.select::<Task>();
            if let Some(project) = project.get() {
                tasks = tasks.filter(Task::project_id.eq(project));
            }
            if is_by_title.get() {
                tasks.order_by(Task::title.asc())
            } else {
                tasks.order_by(Task::id.asc())
            }
        })
    });
    let shown = Rc::new(RefCell::new(Vec::new()));
    let place = Rc::clone(&shown);
    effect(move || place.borrow_mut().push(ids(tasks.get())));
    app.settle();
    is_by_title.set(true);
    app.settle();
    project.set(Some(1));
    app.settle();
    db.insert(task("d", "Apples"));
    app.settle();
    batch(|| (is_by_title.set(false), project.set(None)));
    app.settle();
    assert_eq!(*shown.borrow(), ["abc", "cba", "ba", "dba", "abcd"]);
}

#[test]
fn a_changing_query_can_have_a_limit_from_a_signal() {
    let mut app = app_with_three_tasks();
    let db = app.db();
    let limit = signal(1_u32);
    let query = move || db.select::<Task>().order_by(Task::id.asc()).limit(limit);
    let (_scope, tasks) = scope(|| db.live_with(query));
    app.settle();
    assert_eq!(ids(tasks.get_untracked()), "a");
    limit.set(2);
    app.settle();
    assert_eq!(ids(tasks.get_untracked()), "ab");
}

#[test]
fn a_live_count_follows_the_writes_and_its_signals() {
    let mut app = app_with_three_tasks();
    let db = app.db();
    let search = signal(String::new());
    let query = db.select::<Task>().filter(Task::title.contains(search));
    let (_scope, count) = scope(|| query.live_count());
    app.settle();
    assert_eq!(count.get_untracked(), Some(3));
    search.set("milk".into());
    app.settle();
    assert_eq!(count.get_untracked(), Some(1));
    db.insert(task("d", "Oat milk"));
    app.settle();
    assert_eq!(count.get_untracked(), Some(2));
}

#[test]
fn a_live_count_is_not_known_until_it_is_read() {
    let mut app = app_with_three_tasks();
    Headless::set_slow_disk(true);
    app.open_again(tables![Task]);
    let (_scope, count) = scope(|| app.db().select::<Task>().live_count());
    assert_eq!(count.get_untracked(), None);
    app.settle();
    assert_eq!(count.get_untracked(), Some(3));
}
