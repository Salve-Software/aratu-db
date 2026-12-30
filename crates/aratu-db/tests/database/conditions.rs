use aratu::Moment;
use aratu_db::{Condition, and, or};

use crate::tables::{State, Task, app_with_three_tasks, ids};

fn assert_found(cases: impl IntoIterator<Item = (Condition<Task>, &'static str)>) {
    let mut app = app_with_three_tasks();
    for (condition, expected) in cases {
        let query = app.db().select::<Task>().filter(condition);
        let query = query.order_by(Task::id.asc());
        let sql = query.to_sql();
        let found = app.run(async |_| query.all().await).expect("rows");
        assert_eq!(ids(found), expected, "{sql:?}");
    }
}

#[test]
fn comparisons_find_the_matching_rows() {
    assert_found([
        (Task::title.eq("Milk"), "a"),
        (Task::title.ne("Milk"), "bc"),
        (Task::project_id.gt(1), "c"),
        (Task::project_id.gte(1), "abc"),
        (Task::project_id.lt(2), "ab"),
        (Task::project_id.lte(0), ""),
        (Task::state.eq(State::Done), "c"),
        (Task::is_shared.eq(true), "b"),
        (Task::photo.eq(vec![0, 255]), "b"),
        (Task::updated_at.lte(Moment::from_unix_millis(0)), "abc"),
    ]);
}

#[test]
fn an_optional_column_is_compared_by_its_inner_value() {
    assert_found([
        (Task::size.gt(1.0), "b"),
        (Task::size.ne(1.0), "b"),
        (Task::size.is_null(), "ac"),
        (Task::size.is_not_null(), "b"),
    ]);
}

#[test]
fn conditions_can_be_combined() {
    let (milk, shared) = (Task::title.eq("Milk"), Task::is_shared.eq(true));
    assert_found([
        (!milk.clone(), "bc"),
        (milk.clone().or(shared.clone()), "ab"),
        (milk.clone().and(shared.clone()), ""),
        (milk.clone().or(shared.clone()).and(milk.clone()), "a"),
        (milk.clone().or(shared.clone().and(milk.clone())), "a"),
        (!(milk.or(shared)), "c"),
    ]);
}

#[test]
fn a_list_of_conditions_can_be_empty() {
    assert_found([
        (
            and([Task::project_id.eq(1), Task::is_shared.eq(false)]),
            "a",
        ),
        (or([Task::id.eq("a"), Task::id.eq("b")]), "ab"),
        (and([]), "abc"),
        (or([]), ""),
    ]);
}
