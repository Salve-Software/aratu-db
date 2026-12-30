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
