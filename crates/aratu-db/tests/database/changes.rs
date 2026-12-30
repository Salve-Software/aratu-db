use aratu::Moment;
use aratu_db::prelude::*;

use crate::app::App;
use crate::tables::{Project, Task, app_with_three_tasks};

fn home(id: i64) -> Project {
    let name = "Home".to_owned();
    Project { id, name }
}

#[test]
fn an_update_changes_only_the_matching_rows() {
    let mut app = app_with_three_tasks();
    app.run(async |db| {
        let change = db.update::<Task>().set(Task::title, "Oat milk");
        let change = change.set(Task::size, 1.0).filter(Task::id.eq("a"));
        assert_eq!(change.run().await.expect("a change").rows, 1);
        let changed = db.select::<Task>().filter(Task::title.eq("Oat milk"));
        let changed = changed.all().await.expect("rows");
        assert_eq!(changed.len(), 1);
        assert_eq!(changed[0].size, Some(1.0));
    });
}

#[test]
fn an_update_sets_updated_at() {
    let mut app = app_with_three_tasks();
    app.run(async |db| {
        let now = Moment::now();
        let change = db.update::<Task>().set(Task::title, "Oat milk");
        let change = change.filter(Task::id.eq("a")).run();
        change.await.expect("a change");
        let milk = db.select::<Task>().filter(Task::id.eq("a")).first();
        let milk = milk.await.expect("a query").expect("a row");
        assert_eq!(milk.updated_at, now);
    });
}

#[test]
fn an_update_can_choose_updated_at_itself() {
    let mut app = app_with_three_tasks();
    let long_ago = Moment::from_unix_millis(1);
    let changed = app.run(async move |db| {
        let change = db.update::<Task>().set(Task::updated_at, long_ago);
        let change = change.every_row().run();
        change.await.expect("a change");
        let changed = db.select::<Task>().filter(Task::updated_at.eq(long_ago));
        changed.count().await
    });
    assert_eq!(changed, Ok(3));
}

#[test]
fn an_optional_column_can_be_set_to_none() {
    let mut app = app_with_three_tasks();
    app.run(async |db| {
        let change = db.update::<Task>().set(Task::size, None).every_row();
        assert_eq!(change.run().await.expect("a change").rows, 3);
        let empty = db.select::<Task>().filter(Task::size.is_null());
        assert_eq!(empty.count().await, Ok(3));
    });
}

#[test]
fn a_deleted_row_is_no_longer_found_or_changed() {
    let mut app = app_with_three_tasks();
    app.run(async |db| {
        let milk = || Task::id.eq("a");
        let delete = || db.delete::<Task>().filter(milk()).run();
        assert_eq!(delete().await.expect("a change").rows, 1);
        assert_eq!(delete().await.expect("a change").rows, 0);
        let change = db.update::<Task>().set(Task::title, "").filter(milk());
        assert_eq!(change.run().await.expect("a change").rows, 0);
        assert_eq!(db.select::<Task>().count().await, Ok(2));
    });
}

#[test]
fn a_deleted_row_stays_in_the_table_with_the_time() {
    let mut app = app_with_three_tasks();
    app.run(async |db| {
        let delete = db.delete::<Task>().filter(Task::id.eq("a")).run();
        delete.await.expect("a change");
        let deleted = "SELECT id FROM tasks WHERE deleted_at = updated_at";
        let deleted = db.query::<String>(deleted, ()).await;
        assert_eq!(deleted.expect("rows"), ["a"]);
    });
}

#[test]
fn a_unique_value_can_be_used_again_after_a_deletion() {
    let mut app = App::open(tables![Project]);
    app.run(async |db| {
        db.insert(home(1)).await.expect("a new name");
        db.insert(home(2)).await.expect_err("a duplicate name");
        let deleted = db.delete::<Project>().every_row().run().await;
        assert_eq!(deleted.expect("a change").rows, 1);
        db.insert(home(2)).await.expect("a free name");
        assert_eq!(db.select::<Project>().all().await, Ok(vec![home(2)]));
    });
}
