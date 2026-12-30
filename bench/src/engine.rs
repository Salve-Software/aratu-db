//! The steps of a list of notes, with SQL by hand: writing, opening, reading, and following a write.

use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use aratu::{Headless, scope};
use aratu_db::database::{Database, Error, Live, Transaction};
use serde::Deserialize;

use crate::samples::Samples;

const NOTES: &[&str] = &["CREATE TABLE notes (id INTEGER PRIMARY KEY, title TEXT, done INTEGER)"];
const INSERT: &str = "INSERT INTO notes (title) VALUES (?1)";

#[derive(Clone, PartialEq, Deserialize)]
struct Note {
    id: i64,
    title: String,
    done: Option<bool>,
}

fn run_there<R: Send + 'static>(
    database: &Database,
    work: impl FnOnce(&mut Transaction<'_>) -> Result<R, Error> + Send + 'static,
) -> R {
    let (sender, receiver) = channel();
    database.transaction(move |tx| {
        let result = work(tx)?;
        sender.send(result).map_err(|_| Error::Closed)
    });
    receiver.recv().expect("an answer")
}

fn fill(database: &Database) {
    run_there(database, |tx| {
        for number in 0..10_000 {
            tx.execute(INSERT, (format!("Note {number}"),))?;
        }
        Ok(())
    });
}

fn time_opening() {
    for count in [100_i64, 1_000, 10_000] {
        let open_and_read = || {
            let start = Instant::now();
            let database = Database::open("engine.db", NOTES);
            let read = run_there(&database, move |tx| {
                let sql = "SELECT id, title, done FROM notes ORDER BY id LIMIT ?1";
                tx.query::<Note>(sql, (count,))
            });
            assert_eq!(read.len(), count as usize);
            start.elapsed()
        };
        Samples::apart(40, open_and_read).print(&format!("open and read {count} notes"));
    }
}

fn time_a_write_until_it_is_shown(app: &mut Headless, database: &Database) {
    let sql = "SELECT id, title, done FROM notes ORDER BY id DESC LIMIT 100";
    let (scope, notes) = scope(|| -> Live<Note> { database.live(sql, ()) });
    app.settle();
    let mut number = 0;
    let write = || {
        number += 1;
        let title = format!("New {number}");
        database.execute(INSERT, (title.clone(),));
        while notes.with(|notes| notes.first().is_none_or(|note| note.title != title)) {
            app.advance(1e-6);
        }
    };
    Samples::measure(500, write).print("from a write to a live list of 100");
    scope.dispose();
}

// The answer waits until the app goes on, so what is timed is only what the UI thread does with it.
fn time_the_ui_thread(app: &mut Headless, database: &Database) {
    for count in [100, 1_000, 10_000] {
        let sql = "SELECT id, title, done FROM notes ORDER BY id LIMIT ?1";
        let (scope, notes) = scope(|| -> Live<Note> { database.live(sql, (count,)) });
        app.settle();
        let mut samples = Vec::new();
        for round in 0..60 {
            database.execute("UPDATE notes SET done = ?1 WHERE id = 1", (round % 2,));
            thread::sleep(Duration::from_millis(8));
            let start = Instant::now();
            app.advance(1e-6);
            samples.push(start.elapsed());
            assert_eq!(notes.with(|notes| notes[0].done), Some(round % 2 == 1));
        }
        let name = format!("show a change in {count} rows, on the UI thread");
        Samples::of(samples).print(&name);
        scope.dispose();
        app.settle();
    }
}

pub(crate) fn run(app: &mut Headless) {
    let database = Database::open("engine.db", NOTES);
    let start = Instant::now();
    fill(&database);
    Samples::once(start.elapsed()).print("insert 10,000 notes in a transaction");
    let mut alone = 0;
    let insert = || {
        alone += 1;
        let title = format!("Alone {alone}");
        run_there(&database, move |tx| tx.execute(INSERT, (title,)));
    };
    Samples::measure(500, insert).print("insert a note alone");
    time_a_write_until_it_is_shown(app, &database);
    time_the_ui_thread(app, &database);
    drop(database);
    time_opening();
}
