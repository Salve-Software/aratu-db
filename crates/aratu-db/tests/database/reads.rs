use aratu_db::Value;
use aratu_db::prelude::*;

use crate::app::App;
use crate::tables::{Project, State, Task, TaskTitle, app_with_three_tasks, bread, ids};

#[test]
fn a_row_is_read_as_it_was_written() {
    let mut app = app_with_three_tasks();
    let read = app.run(async |db| db.select::<Task>().filter(Task::id.eq("b")).all().await);
    assert_eq!(read, Ok(vec![bread()]));
}

#[test]
fn first_is_one_row_or_none() {
    let mut app = app_with_three_tasks();
    app.run(async |db| {
        let ordered = || db.select::<Task>().order_by(Task::id.desc());
        let last = ordered().first().await.expect("a query");
        assert_eq!(last.map(|task| task.id), Some("c".into()));
        let none = ordered().filter(Task::id.eq("z")).first().await;
        assert_eq!(none, Ok(None));
    });
}

#[test]
fn an_enum_is_stored_by_its_serde_name() {
    let mut app = app_with_three_tasks();
    let states = app.run(async |db| {
        let sql = "SELECT DISTINCT state FROM tasks";
        db.query::<String>(sql, ()).await
    });
    assert_eq!(states.expect("rows"), ["to_do", "done"]);
}

#[test]
fn a_second_order_sorts_equal_rows() {
    let mut app = app_with_three_tasks();
    let tasks = app.run(async |db| {
        let ordered = db.select::<Task>().order_by(Task::project_id.desc());
        ordered.order_by(Task::title.asc()).all().await
    });
    assert_eq!(ids(tasks.expect("rows")), "cba");
}

#[test]
fn limit_and_offset_select_a_range() {
    let mut app = app_with_three_tasks();
    app.run(async |db| {
        let ordered = || db.select::<Task>().order_by(Task::id.asc());
        let second = ordered().limit(1).offset(1).all().await;
        assert_eq!(ids(second.expect("rows")), "b");
        let without_first = ordered().offset(1).all().await;
        assert_eq!(ids(without_first.expect("rows")), "bc");
    });
}

#[test]
fn a_struct_can_read_some_columns() {
    let mut app = app_with_three_tasks();
    let shared = app.run(async |db| {
        let shared = db.select::<TaskTitle>().filter(Task::is_shared.eq(true));
        shared.all().await
    });
    let bread = TaskTitle {
        id: "b".into(),
        title: "Bread".into(),
    };
    assert_eq!(shared, Ok(vec![bread]));
}

#[test]
fn a_tuple_can_read_some_columns() {
    let mut app = app_with_three_tasks();
    let done = app.run(async |db| {
        let done = db.select::<Task>().filter(Task::state.eq(State::Done));
        done.columns((Task::state, Task::title)).all().await
    });
    assert_eq!(done, Ok(vec![(State::Done, "100% done".to_owned())]));
}

#[test]
fn count_ignores_the_limit() {
    let mut app = app_with_three_tasks();
    app.run(async |db| {
        assert_eq!(db.select::<Task>().count().await, Ok(3));
        let first = db.select::<Task>().filter(Task::project_id.eq(1)).limit(1);
        assert_eq!(first.count().await, Ok(2));
    });
}

#[test]
fn to_sql_has_the_statement_and_its_parameters() {
    let app = App::open(tables![Project, Task]);
    let query = app.db().select::<TaskTitle>();
    let query = query.filter(Task::project_id.eq(1));
    let query = query.order_by(Task::title.desc()).to_sql();
    let expected = "SELECT \"id\", \"title\" FROM \"tasks\" \
        WHERE \"deleted_at\" IS NULL AND \"project_id\" = ? ORDER BY \"title\" DESC";
    assert_eq!(query.sql, expected);
    assert_eq!(query.params, [Value::Integer(1)]);
}
