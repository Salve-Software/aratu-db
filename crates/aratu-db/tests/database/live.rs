use aratu::scope;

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
fn a_live_count_follows_the_writes() {
    let mut app = app_with_three_tasks();
    let db = app.db();
    let query = db.select::<Task>().filter(Task::title.contains("milk"));
    let (_scope, count) = scope(|| query.live_count());
    app.settle();
    assert_eq!(count.get_untracked(), 1);
    db.insert(task("d", "Oat milk"));
    app.settle();
    assert_eq!(count.get_untracked(), 2);
}
