use aratu::{memo, scope, signal};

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
fn a_live_count_follows_the_writes_and_its_signals() {
    let mut app = app_with_three_tasks();
    let db = app.db();
    let search = signal(String::new());
    let query = db.select::<Task>().filter(Task::title.contains(search));
    let (_scope, count) = scope(|| query.live_count());
    app.settle();
    assert_eq!(count.get_untracked(), 3);
    search.set("milk".into());
    app.settle();
    assert_eq!(count.get_untracked(), 1);
    db.insert(task("d", "Oat milk"));
    app.settle();
    assert_eq!(count.get_untracked(), 2);
}
