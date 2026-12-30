use aratu::Moment;
use aratu_db::Error;

use crate::tables::{State, Task, TaskTitle, app_with_three_tasks, ids, task};

#[test]
fn a_transaction_sees_its_own_writes() {
    let mut app = app_with_three_tasks();
    let left = app.run(async |db| {
        let work = db.transaction(|tx| {
            tx.upsert_all([task("d", "Rice"), task("a", "Oat milk")])?;
            tx.delete::<Task>().filter(Task::id.eq("b")).run()?;
            let first = tx.select::<Task>().order_by(Task::id.asc()).first()?;
            assert_eq!(first.map(|task| task.title), Some("Oat milk".into()));
            let done = tx.update::<Task>().set(Task::state, State::Done);
            assert_eq!(done.filter(Task::id.eq("d")).run()?.rows, 1);
            let done = tx.select::<Task>().filter(Task::state.eq(State::Done));
            done.count()
        });
        work.await
    });
    assert_eq!(left, Ok(2));
}

#[test]
fn an_error_undoes_the_whole_transaction() {
    let mut app = app_with_three_tasks();
    app.run(async |db| {
        let work = db.transaction(|tx| {
            tx.delete::<Task>().every_row().run()?;
            Err::<(), _>(Error::Cancelled("stop".into()))
        });
        assert_eq!(work.await, Err(Error::Cancelled("stop".into())));
        assert_eq!(db.select::<Task>().count().await, Ok(3));
    });
}

#[test]
fn sql_by_hand_can_be_mixed_with_typed_queries() {
    let mut app = app_with_three_tasks();
    let titles = app.run(async |db| {
        let work = db.transaction(|tx| {
            tx.execute("UPDATE tasks SET size = 9 WHERE id = ?1", ("a",))?;
            tx.select::<TaskTitle>().filter(Task::size.eq(9.0)).all()
        });
        work.await
    });
    assert_eq!(titles.expect("rows")[0].title, "Milk");
}

#[test]
fn updated_at_is_when_the_transaction_was_requested() {
    let mut app = app_with_three_tasks();
    app.run(async |db| {
        let now = Moment::now();
        let work = db.transaction(|tx| {
            let change = tx.update::<Task>().set(Task::title, "Rice");
            change.filter(Task::id.eq("a")).run()?;
            tx.select::<Task>().filter(Task::id.eq("a")).first()
        });
        let rice = work.await.expect("a query").expect("a row");
        assert_eq!(rice.updated_at, now);
    });
}

#[test]
fn a_list_is_inserted_as_a_whole_or_not_at_all() {
    let mut app = app_with_three_tasks();
    app.run(async |db| {
        let rows = vec![task("d", "Rice"), task("e", "Eggs")];
        db.insert_all(rows).await.expect("two new rows");
        let rows = vec![task("f", "Salt"), task("a", "Milk")];
        let failed = db.insert_all(rows).await;
        assert!(matches!(failed, Err(Error::Constraint(_))), "{failed:?}");
        let tasks = db.select::<Task>().order_by(Task::id.asc()).all();
        assert_eq!(ids(tasks.await.expect("rows")), "abcde");
    });
}

#[test]
fn a_list_can_be_inserted_over_existing_rows() {
    let mut app = app_with_three_tasks();
    app.run(async |db| {
        let rows = vec![task("a", "Oat milk"), task("d", "Rice")];
        db.upsert_all(rows).await.expect("a change and a new row");
        let titles = db.select::<Task>().order_by(Task::id.asc());
        let titles = titles.columns((Task::title,)).limit(1).all().await;
        assert_eq!(titles, Ok(vec![("Oat milk".to_owned(),)]));
        assert_eq!(db.select::<Task>().count().await, Ok(4));
    });
}
