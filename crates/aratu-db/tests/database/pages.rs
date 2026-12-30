use aratu_db::prelude::*;
use aratu_db::{Db, Order};

use crate::app::App;
use crate::tables::{Project, Task, task};

const PAGE: u32 = 7;

fn app_with_sizes() -> App {
    let mut app = App::open(tables![Project, Task]);
    app.run(async |db| {
        let sized = |number: u32| Task {
            size: (!number.is_multiple_of(4)).then(|| f64::from(number % 4)),
            ..task(&format!("{number:03}"), "")
        };
        let rows = (0..50).map(sized).collect();
        db.insert_all(rows).await.expect("the rows");
    });
    app
}

async fn page_after(db: Db, order: Order<Task>, last: Option<&Task>) -> Vec<Task> {
    let query = db.select::<Task>().order_by(order).limit(PAGE);
    query.after(last).all().await.expect("a page")
}

#[test]
fn pages_have_every_row_once_and_in_order() {
    let mut app = app_with_sizes();
    app.run(async |db| {
        for order in [Task::size.asc(), Task::size.desc(), Task::id.desc()] {
            let mut rows: Vec<Task> = Vec::new();
            loop {
                let page = page_after(db, order, rows.last()).await;
                let is_last = page.len() < PAGE as usize;
                rows.extend(page);
                if is_last {
                    break;
                }
            }
            let all = db.select::<Task>().order_by(order);
            let sizes = |rows: &[Task]| rows.iter().map(|row| row.size).collect::<Vec<_>>();
            let expected = all.all().await.expect("rows");
            assert_eq!(sizes(&rows), sizes(&expected), "{order:?}");
            rows.sort_by(|one, other| one.id.cmp(&other.id));
            rows.dedup();
            assert_eq!(rows.len(), 50, "{order:?}");
        }
    });
}

#[test]
fn changes_before_a_page_do_not_shift_it() {
    let mut app = app_with_sizes();
    app.run(async |db| {
        let first = page_after(db, Task::id.asc(), None).await;
        let last = first.last();
        let before = page_after(db, Task::id.asc(), last).await;
        let deleted = db.delete::<Task>().filter(Task::id.eq(&first[0].id));
        deleted.run().await.expect("a change");
        db.insert(task("000a", "New")).await.expect("a row");
        assert_eq!(page_after(db, Task::id.asc(), last).await, before);
    });
}

#[test]
fn a_transaction_can_read_pages() {
    let mut app = app_with_sizes();
    let (first, second) = app.run(async |db| {
        let work = db.transaction(|tx| {
            let order = Task::size.desc();
            let first = tx.select::<Task>().order_by(order).limit(PAGE);
            let first = first.after(None).all()?;
            let second = tx.select::<Task>().order_by(order).limit(PAGE);
            Ok((first.clone(), second.after(first.last()).all()?))
        });
        work.await.expect("two pages")
    });
    assert_eq!((first.len(), second.len()), (7, 7));
    assert!(!second.iter().any(|row| first.contains(row)));
}
