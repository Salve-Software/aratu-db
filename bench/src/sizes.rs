//! What an app does in a table of 10,000 rows, and in one that is ten times larger.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use aratu::{Headless, scope, spawn};
use aratu_db::prelude::*;
use aratu_db::{Column, Error, Moment, Pages, Transaction};
use serde::Deserialize;

use crate::samples::{Pair, Samples};

const SMALL: File = File("small.db", 10_000);
const LARGE: File = File("large.db", 100_000);
const PAGE: usize = 50;
const NEW: i64 = 1_000_000;
const SPREAD: u128 = 0x9e37_79b9_7f4a_7c15_f39c_c060_5ced_c835;

const WORK: [(&str, Work); 12] = [
    ("open the file and show the first page", open),
    ("load the next page", load_pages),
    ("change a row, until a list shows it", change_rows),
    ("insert a row", insert_rows),
    ("delete a row", delete_rows),
    ("read a row by its key", |app, file| {
        let id = id_of(777);
        file.time(app, 20_000, move |tx| {
            let notes = tx.select::<Note>().filter(Note::id.eq(&id));
            notes.first().map(drop)
        })
    }),
    ("read the 50 newest rows of a project", |app, file| {
        file.time(app, 2_000, |tx| {
            let notes = tx.select::<Note>().filter(Note::project_id.eq(3));
            let newest = notes.order_by(Note::updated_at.desc()).limit(50);
            newest.all().map(drop)
        })
    }),
    ("count the rows of a project", |app, file| {
        file.time(app, 100, |tx| {
            let notes = tx.select::<Note>().filter(Note::project_id.eq(3));
            notes.count().map(drop)
        })
    }),
    ("count the rows that are not done", |app, file| {
        file.time(app, 20, |tx| {
            let notes = tx.select::<Note>().filter(Note::is_done.eq(false));
            notes.count().map(drop)
        })
    }),
    ("count all rows", |app, file| {
        file.time(app, 50, |tx| tx.select::<Note>().count().map(drop))
    }),
    ("look for a word in a text of the index", |app, file| {
        file.time(app, 20, |tx| look_for_a_crab(tx, Note::title))
    }),
    ("look for a word in another text", |app, file| {
        file.time(app, 20, |tx| look_for_a_crab(tx, Note::body))
    }),
];

type Work = fn(&mut Headless, File) -> Samples;

#[derive(Clone, PartialEq, Deserialize, Table)]
#[table(name = "notes", index = [project_id, updated_at], index = [is_done, updated_at], index = [updated_at, title])]
struct Note {
    #[column(primary_key)]
    id: String,
    project_id: i64,
    title: String,
    body: String,
    is_done: bool,
    #[column(updated_at)]
    updated_at: Moment,
}

#[derive(Clone, Copy)]
struct File(&'static str, i64);

impl File {
    fn fill(self, app: &mut Headless) {
        let Self(name, count) = self;
        let notes = (0..count).map(|number| note(number, number * 7_919 % count));
        let (scope, db) = scope(|| Db::open(name, tables![Note]));
        db.insert_all(notes.collect());
        app.settle();
        scope.dispose();
    }

    fn open(self) -> Db {
        Db::open(self.0, tables![Note])
    }

    fn time(
        self,
        app: &mut Headless,
        rounds: usize,
        work: impl Fn(&mut Transaction<'_, '_>) -> Result<(), Error> + Send + 'static,
    ) -> Samples {
        let (scope, db) = scope(|| self.open());
        let (sender, receiver) = channel();
        db.transaction(move |tx| {
            let samples = Samples::measure(rounds, || work(tx).expect("an answer"));
            sender.send(samples).expect("a receiver");
            Ok(())
        });
        let samples = receiver.recv().expect("the end of the transaction");
        scope.dispose();
        app.settle();
        samples
    }
}

// As random as the keys that apps make, which a server may get before others.
fn id_of(number: i64) -> String {
    format!("{:032x}", (number as u128 + 1).wrapping_mul(SPREAD))
}

fn note(number: i64, minutes: i64) -> Note {
    Note {
        id: id_of(number),
        project_id: number % 20,
        title: format!("Note number {number}"),
        body: format!("Some words of note {number}, as many as fit in a line"),
        is_done: number % 3 == 0,
        updated_at: Moment::from_unix_millis(1_760_000_000_000 + minutes * 60_000),
    }
}

// No row has the word, so all of them are looked at, from the newest to the oldest.
fn look_for_a_crab(tx: &mut Transaction<'_, '_>, text: Column<Note, String>) -> Result<(), Error> {
    let notes = tx.select::<Note>().filter(text.contains("crab"));
    let newest = notes.order_by(Note::updated_at.desc()).limit(50);
    newest.all().map(drop)
}

fn newest(db: Db) -> Pages<Note> {
    let notes = db.select::<Note>().order_by(Note::updated_at.desc());
    notes.pages(PAGE as u32)
}

fn time_until(app: &mut Headless, start: Instant, is_over: impl Fn() -> bool) -> Duration {
    while !is_over() {
        app.advance(1e-6);
    }
    start.elapsed()
}

fn time_writes<A>(app: &mut Headless, write: impl AsyncFn(i64) -> A + 'static) -> Samples {
    let write = Rc::new(write);
    let mut number = 0;
    Samples::measure(1_000, || {
        number += 1;
        let is_over = Rc::new(Cell::new(false));
        let (over, write) = (Rc::clone(&is_over), Rc::clone(&write));
        let start = Instant::now();
        spawn(async move {
            write(number).await;
            over.set(true);
        });
        time_until(app, start, || is_over.get());
    })
}

fn open(app: &mut Headless, file: File) -> Samples {
    Samples::apart(60, || {
        let start = Instant::now();
        let (scope, notes) = scope(|| newest(file.open()));
        let time = time_until(app, start, || notes.with(Vec::len) == PAGE);
        scope.dispose();
        app.settle();
        time
    })
}

fn load_pages(app: &mut Headless, file: File) -> Samples {
    let (scope, notes) = scope(|| newest(file.open()));
    app.settle();
    let samples = Samples::measure(100, || {
        let count = notes.with(Vec::len) + PAGE;
        notes.fetch_next_page();
        time_until(app, Instant::now(), || notes.with(Vec::len) == count);
    });
    scope.dispose();
    app.settle();
    samples
}

fn change_rows(app: &mut Headless, file: File) -> Samples {
    let (scope, (db, notes)) = scope(|| (file.open(), newest(file.open())));
    app.settle();
    let mut project = 100;
    let samples = Samples::measure(500, || {
        project += 1;
        let change = db.update::<Note>().set(Note::project_id, project);
        change.filter(Note::id.eq(id_of(777))).run();
        let is_shown = || notes.with(|notes| notes[0].project_id == project);
        time_until(app, Instant::now(), is_shown);
    });
    scope.dispose();
    app.settle();
    samples
}

fn insert_rows(app: &mut Headless, file: File) -> Samples {
    let (scope, db) = scope(|| file.open());
    let samples = time_writes(app, async move |number| {
        db.insert(note(NEW + number, NEW + number)).await
    });
    scope.dispose();
    app.settle();
    samples
}

fn delete_rows(app: &mut Headless, file: File) -> Samples {
    let (scope, db) = scope(|| file.open());
    let samples = time_writes(app, async move |number| {
        let note = Note::id.eq(id_of(NEW + number));
        db.delete::<Note>().filter(note).run().await
    });
    scope.dispose();
    app.settle();
    samples
}

pub(crate) fn run(app: &mut Headless) {
    for file in [SMALL, LARGE] {
        file.fill(app);
    }
    println!("{:44} {:>12} {:>12}", "in a table of", "10,000", "100,000");
    for (name, work) in WORK {
        Pair::new(work(app, SMALL), work(app, LARGE)).print(name);
    }
}
