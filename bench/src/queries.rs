use std::cell::RefCell;
use std::hint::black_box;
use std::sync::mpsc::channel;

use aratu_db::database::Value;
use aratu_db::prelude::*;
use aratu_db::{Moment, Transaction};
use serde::Deserialize;

use crate::samples::Pair;

const ROWS: usize = 10_000;
const COLUMNS: &str = "\"id\", \"project_id\", \"title\", \"is_done\", \"notes\", \"updated_at\"";

#[derive(Clone, PartialEq, Deserialize, Table)]
#[table(name = "tasks", index = [project_id, updated_at], index = [updated_at])]
struct Task {
    #[column(primary_key)]
    id: i64,
    project_id: i64,
    title: String,
    is_done: bool,
    notes: Option<String>,
    #[column(updated_at)]
    updated_at: Moment,
}

fn tasks() -> Vec<Task> {
    let task = |id: i64| Task {
        id,
        project_id: id % 20,
        title: format!("Task number {id}"),
        is_done: id % 3 == 0,
        notes: (id % 2 == 0).then(|| "A note of some words".to_owned()),
        updated_at: Moment::from_unix_millis(1_760_000_000_000 + (id * 7_919 % 10_000) * 60_000),
    };
    (0..ROWS as i64).map(task).collect()
}

fn values(task: Task) -> Vec<Value> {
    vec![
        task.id.into(),
        task.project_id.into(),
        task.title.into(),
        task.is_done.into(),
        task.notes.into(),
        task.updated_at.into(),
    ]
}

fn select_all() -> String {
    format!("SELECT {COLUMNS} FROM \"tasks\" WHERE \"deleted_at\" IS NULL")
}

pub(crate) fn run() {
    let db = Db::open("queries.db", tables![Task]);
    let (sender, receiver) = channel();
    db.transaction(move |tx| {
        let shared = Shared(RefCell::new(tx));
        shared.compare_inserts();
        shared.compare_reads();
        shared.compare_updates();
        shared.compare_lists();
        shared.compare_pages();
        sender.send(()).expect("a receiver");
        Ok(())
    });
    receiver.recv().expect("the end of the transaction");
    compare_building(db);
}

fn compare_building(db: Db) {
    let by_hand = || {
        black_box((
            format!("{} AND \"project_id\" = ?", select_all()),
            vec![Value::from(3)],
        ));
    };
    let typed = || {
        let condition = Task::project_id.eq(3).and(Task::title.contains("a"));
        let query = db.select::<Task>().filter(condition);
        black_box(query.order_by(Task::updated_at.desc()).limit(100).to_sql());
    };
    Pair::measure(20_000, by_hand, typed).print("build a query, on the UI thread");
}

struct Shared<'a, 'b, 'c>(RefCell<&'a mut Transaction<'b, 'c>>);

impl Shared<'_, '_, '_> {
    fn read(&self, sql: &str, params: Vec<Value>) {
        let rows = self.0.borrow_mut().query::<Task>(sql, params);
        black_box(rows.expect("rows").len());
    }

    fn execute(&self, sql: &str, params: Vec<Value>) {
        self.0.borrow_mut().execute(sql, params).expect("a change");
    }

    fn compare_inserts(&self) {
        let all = tasks();
        let insert = format!("INSERT INTO \"tasks\" ({COLUMNS}) VALUES (?, ?, ?, ?, ?, ?)");
        let clear = || self.execute("DELETE FROM tasks", Vec::new());
        let by_hand = || {
            clear();
            for task in all.clone() {
                self.execute(&insert, values(task));
            }
        };
        let typed = || {
            clear();
            let rows = all.clone();
            self.0.borrow_mut().insert_all(rows).expect("the rows");
        };
        Pair::measure(30, by_hand, typed).print("insert 10,000 rows");
    }

    fn compare_reads(&self) {
        let sql = select_all();
        let typed = || {
            let mut tx = self.0.borrow_mut();
            black_box(tx.select::<Task>().all().expect("rows").len());
        };
        Pair::measure(200, || self.read(&sql, vec![]), typed).print("read 10,000 rows");

        let newest = format!("{sql} AND \"project_id\" = ? ORDER BY \"updated_at\" DESC LIMIT 100");
        let typed = || {
            let mut tx = self.0.borrow_mut();
            let query = tx.select::<Task>().filter(Task::project_id.eq(3));
            let query = query.order_by(Task::updated_at.desc()).limit(100);
            black_box(query.all().expect("rows").len());
        };
        let by_hand = || self.read(&newest, vec![3.into()]);
        Pair::measure(5_000, by_hand, typed).print("read the 100 newest rows of a project");

        let one = format!("{sql} AND \"id\" = ? LIMIT 1");
        let typed = || {
            let mut tx = self.0.borrow_mut();
            let query = tx.select::<Task>().filter(Task::id.eq(777));
            black_box(query.first().expect("a row"));
        };
        let by_hand = || self.read(&one, vec![777.into()]);
        Pair::measure(20_000, by_hand, typed).print("read a row by its key");
    }

    fn compare_updates(&self) {
        let sql = "UPDATE \"tasks\" SET \"is_done\" = ?, \"updated_at\" = ? \
            WHERE \"deleted_at\" IS NULL AND \"id\" = ?";
        let now = self.0.borrow().now();
        let by_hand = || self.execute(sql, vec![true.into(), now.into(), 777.into()]);
        let typed = || {
            let mut tx = self.0.borrow_mut();
            let change = tx.update::<Task>().set(Task::is_done, true);
            change.filter(Task::id.eq(777)).run().expect("a change");
        };
        Pair::measure(20_000, by_hand, typed).print("update a row by its key");
    }

    fn compare_lists(&self) {
        for count in [10_i64, 100, 500] {
            let ids: Vec<i64> = (0..count).map(|id| id * 19).collect();
            let places = vec!["?"; ids.len()].join(", ");
            let sql = format!("{} AND \"id\" IN ({places})", select_all());
            let by_hand = || self.read(&sql, ids.iter().map(|id| Value::from(*id)).collect());
            let typed = || {
                let mut tx = self.0.borrow_mut();
                let query = tx.select::<Task>().filter(Task::id.in_array(ids.clone()));
                black_box(query.all().expect("rows").len());
            };
            Pair::measure(2_000, by_hand, typed)
                .print(&format!("read {count} rows with `in_array`"));
        }
    }

    fn compare_pages(&self) {
        let order = "ORDER BY \"updated_at\" DESC, \"id\" DESC";
        let sql = format!("{} {order} LIMIT 50 OFFSET ?", select_all());
        for depth in [0_u32, 5_000, 9_900] {
            let read = format!("{} {order} LIMIT {depth}", select_all());
            let before = self.0.borrow_mut().query::<Task>(&read, ());
            let before = before.expect("rows").pop();
            let typed = || {
                let mut tx = self.0.borrow_mut();
                let query = tx
                    .select::<Task>()
                    .order_by(Task::updated_at.desc())
                    .limit(50);
                black_box(query.after(before.as_ref()).all().expect("rows").len());
            };
            let by_hand = || self.read(&sql, vec![depth.into()]);
            let name = format!("read 50 rows after {depth} (by hand: OFFSET)");
            Pair::measure(1_000, by_hand, typed).print(&name);
        }
    }
}
