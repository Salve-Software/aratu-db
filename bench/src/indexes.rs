//! What an index may hold beside its columns, with a number and with a text as the key. ADR-0007 decides between them.

use std::sync::mpsc::channel;
use std::time::Instant;

use aratu::Headless;
use aratu_db::Error;
use aratu_db::database::{Database, Transaction, Value};

use crate::samples::Samples;

const ROWS: i64 = 100_000;
const SPREAD: u128 = 0x9e37_79b9_7f4a_7c15_f39c_c060_5ced_c835;
const KEYS: [&str; 2] = ["INTEGER", "TEXT"];
const COLUMNS: [&str; 4] = [
    "project_id, updated_at",
    "updated_at",
    "priority",
    "is_done",
];
const FORMS: [(&str, Form); 4] = [
    ("(columns)", |columns| format!("({columns})")),
    ("(columns, deleted_at)", |columns| {
        format!("({columns}, deleted_at)")
    }),
    ("(columns, key, deleted_at)", |columns| {
        format!("({columns}, id, deleted_at)")
    }),
    ("(columns) WHERE deleted_at IS NULL", |columns| {
        format!("({columns}) WHERE deleted_at IS NULL")
    }),
];

type Form = fn(&str) -> String;

fn key(kind: &str, number: i64) -> Value {
    if kind == "INTEGER" {
        Value::from(number)
    } else {
        let spread = (number as u128 + 1).wrapping_mul(SPREAD);
        Value::from(format!("{spread:032x}"))
    }
}

fn fill(tx: &mut Transaction<'_>, kind: &str, form: Form) -> Result<(), Error> {
    let columns = "project_id INTEGER NOT NULL, priority INTEGER NOT NULL, is_done INTEGER NOT NULL, \
        title TEXT NOT NULL, updated_at TEXT NOT NULL, deleted_at TEXT";
    let table = format!("CREATE TABLE tasks (id {kind} PRIMARY KEY NOT NULL, {columns})");
    tx.execute(&table, ())?;
    for (number, columns) in COLUMNS.iter().enumerate() {
        let sql = format!("CREATE INDEX index_{number} ON tasks {}", form(columns));
        tx.execute(&sql, ())?;
    }
    let insert = "INSERT INTO tasks VALUES (?, ?, ?, ?, ?, ?, NULL)";
    for number in 0..ROWS {
        let values = vec![
            key(kind, number),
            (number % 20).into(),
            (number % 5).into(),
            (number % 3 == 0).into(),
            format!("Task number {number}").into(),
            format!("2026-01-01T{:06}Z", number * 7_919 % ROWS).into(),
        ];
        tx.execute(insert, values)?;
    }
    Ok(())
}

fn time(tx: &mut Transaction<'_>, rounds: usize, texts: &str) -> f64 {
    let mut read = || drop(tx.query::<String>(texts, ()).expect("rows"));
    Samples::measure(rounds, &mut read).median_in_microseconds()
}

fn measure(tx: &mut Transaction<'_>, kind: &str, form: Form) -> Result<[f64; 7], Error> {
    let start = Instant::now();
    fill(tx, kind, form)?;
    let inserted = start.elapsed().as_secs_f64() * 1e3;
    let newest = "SELECT title FROM tasks WHERE deleted_at IS NULL AND project_id = 3 \
        ORDER BY updated_at DESC, id DESC LIMIT 50";
    let urgent = "SELECT title FROM tasks WHERE deleted_at IS NULL \
        ORDER BY priority DESC, id DESC LIMIT 50";
    let all = "SELECT title FROM tasks WHERE deleted_at IS NULL";
    let open = "SELECT CAST(count(*) AS TEXT) FROM tasks WHERE deleted_at IS NULL AND is_done = 0";
    let newest = time(tx, 1_000, newest);
    let urgent = time(tx, 30, urgent);
    let counted = time(tx, 30, open);
    let all = time(tx, 10, all) / 1e3;
    let mut number = 0;
    let deleted = Samples::measure(2_000, || {
        number += 1;
        let delete = "UPDATE tasks SET deleted_at = '2026' WHERE deleted_at IS NULL AND id = ?";
        let one = vec![key(kind, number * 41 % ROWS)];
        tx.execute(delete, one).expect("a deleted row");
    });
    let deleted = deleted.median_in_microseconds();
    let bytes = "SELECT page_count * page_size FROM pragma_page_count, pragma_page_size";
    let size = tx.query::<i64>(bytes, ())?.iter().sum::<i64>() as f64 / 1e6;
    Ok([newest, urgent, counted, all, deleted, inserted, size])
}

fn compare(kind: &'static str, number: usize) {
    let (name, form) = FORMS[number];
    let (sender, receiver) = channel();
    let database = Database::open_unversioned(&format!("indexes-{kind}-{number}.db"));
    database.transaction(move |tx| {
        let measured = measure(tx, kind, form)?;
        sender.send(measured).expect("a receiver");
        Ok(())
    });
    let [newest, urgent, counted, all, deleted, inserted, size] =
        receiver.recv().expect("the measurements");
    let name = format!("{kind}: {name}");
    println!(
        "{name:44} {newest:6.1} µs {urgent:6.0} µs {counted:6.0} µs {all:6.1} ms {deleted:6.1} µs {inserted:6.0} ms {size:6.1} MB"
    );
}

pub(crate) fn run(_: &mut Headless) {
    let titles = [
        "newest", "priority", "count", "all", "delete", "insert", "file",
    ];
    let titles = titles.map(|title| format!("{title:>9}")).join(" ");
    println!("{:44} {titles}", "100,000 rows, four indexes");
    for kind in KEYS {
        (0..FORMS.len()).for_each(|number| compare(kind, number));
    }
}
