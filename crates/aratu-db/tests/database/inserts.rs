use aratu_db::prelude::*;
use aratu_db::{Db, Error};

use crate::app::App;
use crate::tables::{Project, Task, task};

async fn titles(db: Db) -> Vec<String> {
    let sql = "SELECT title FROM tasks WHERE deleted_at IS NULL ORDER BY id";
    db.query(sql, ()).await.expect("rows")
}

#[test]
fn inserting_an_existing_key_fails() {
    let mut app = App::open(tables![Project, Task]);
    app.run(async |db| {
        let changes = db.insert(task("a", "Milk")).await;
        assert_eq!(changes.expect("a new row").rows, 1);
        let again = db.insert(task("a", "Bread")).await;
        assert!(matches!(again, Err(Error::Constraint(_))), "{again:?}");
        assert_eq!(titles(db).await, ["Milk"]);
    });
}

#[test]
fn an_upsert_inserts_or_replaces() {
    let mut app = App::open(tables![Project, Task]);
    app.run(async |db| {
        db.upsert(task("a", "Milk")).await.expect("a new row");
        db.upsert(task("b", "Bread")).await.expect("a new row");
        db.upsert(task("a", "Oat milk")).await.expect("a change");
        assert_eq!(titles(db).await, ["Oat milk", "Bread"]);
    });
}

#[test]
fn an_upsert_restores_a_deleted_row() {
    let mut app = App::open(tables![Project, Task]);
    app.run(async |db| {
        db.insert(task("a", "Milk")).await.expect("a new row");
        let delete = "UPDATE tasks SET deleted_at = 'now'";
        db.execute(delete, ()).await.expect("a change");
        assert!(titles(db).await.is_empty());
        db.upsert(task("a", "Milk again")).await.expect("a change");
        assert_eq!(titles(db).await, ["Milk again"]);
    });
}
