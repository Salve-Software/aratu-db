//! An app that never stops writing. It notes each write that was confirmed in a text file, to compare it with the database.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::time::Duration;

use aratu::prelude::*;
use aratu::system::data_directory;
use aratu_db_engine::{Database, Live, Pending};

aratu::main!(run);

const VERSION: i64 = 0;
const ROWS: i64 = 20;
const LAST_WRITES: i64 = 150;
const MIGRATIONS: &[&str] = &["
    CREATE TABLE writes (version INTEGER, is_last INTEGER, filler TEXT);
    CREATE INDEX writes_version ON writes (version, is_last);
"];

pub fn run() -> Result<(), Error> {
    aratu::run(Config::default(), app)
}

fn note(notes: &Path, line: &str) {
    let file = OpenOptions::new().create(true).append(true).open(notes);
    writeln!(file.expect("the notes"), "{line} {VERSION}").expect("a note");
}

fn write(database: &Database, is_last: bool) -> Pending<()> {
    database.transaction(move |tx| {
        for _ in 0..ROWS {
            let row = (VERSION, is_last, "x".repeat(300));
            tx.execute("INSERT INTO writes VALUES (?1, ?2, ?3)", row)?;
        }
        Ok(())
    })
}

fn app() -> Element {
    let notes = data_directory().join("confirmed.txt");
    let database = Database::open("reload.db", MIGRATIONS);
    let count: Live<i64> = database.live("SELECT count(*) FROM writes", ());
    note(&notes, "open");
    let (writer, confirmed) = (database.clone(), notes.clone());
    spawn(async move {
        loop {
            match write(&writer, false).await {
                Ok(()) => note(&confirmed, "confirmed"),
                Err(error) => note(&confirmed, &format!("failed: {error}")),
            }
            sleep(Duration::from_millis(3)).await;
        }
    });
    on_cleanup(move || {
        (0..LAST_WRITES).for_each(|_| drop(write(&database, true)));
        drop(database.transaction(move |_| {
            note(&notes, "ended");
            Ok(())
        }));
    });
    column().fill().center().child(text(move || {
        format!("Version {VERSION}: {:?} rows", count.get())
    }))
}
