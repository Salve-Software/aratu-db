//! Uses two apps with a database in real time, and replays the recorded sessions.

use std::fs;
use std::time::Duration;

use aratu::{
    Config, Error, Input, Lived, Pointer, Replay, Signal, column, list_of, row, run, signal, spawn,
    tape_live, text,
};
use aratu_db_engine::{Database, Live, PagedQuery, Pages, Params, SortedBy, Value};

const SCHEMA: &[&str] =
    &["CREATE TABLE notes (id INTEGER PRIMARY KEY, title TEXT, is_done INTEGER)"];
const SIZE: [f32; 2] = [300.0, 500.0];

fn app_with_live_rows() -> Result<(), Error> {
    run(Config::default(), || {
        let notes = Database::open("taped.db", SCHEMA);
        let (shows_done, count, writes) = (signal(true), signal(0), signal(0));
        let all: Live<(i64, String)> = notes.live_with(move || {
            if shows_done.get() {
                ("SELECT id, title FROM notes ORDER BY id DESC", Vec::new())
            } else {
                ("SELECT id, title FROM notes WHERE is_done = ?1", vec![0])
            }
        });
        notes.on_change(move |_| writes.update(|writes| *writes += 1));
        let (adding, finishing, clearing) = (notes.clone(), notes.clone(), notes.clone());
        let add = move || {
            let notes = adding.clone();
            spawn(async move {
                for _ in 0..3 {
                    let added = notes.execute(
                        "INSERT INTO notes (title, is_done) VALUES (?1, 0)",
                        (format!("Note {}", count.get_untracked()),),
                    );
                    count.update(|count| *count += 1);
                    added.await.expect("a row more");
                }
            });
        };
        let finish = move |id: i64| {
            let done = finishing.execute("UPDATE notes SET is_done = 1 WHERE id = ?1", (id,));
            drop(done);
        };
        let clear = move || {
            let cleared = clearing.transaction(|notes| {
                notes.execute("DELETE FROM notes WHERE is_done = 1", ())?;
                notes.query::<(i64,)>("SELECT COUNT(*) FROM notes", ())
            });
            spawn(async move {
                let left = cleared.await.expect("a count");
                count.set(1_000 + left[0].0);
            });
        };
        let item = move |note: Signal<(i64, String)>| {
            let finish = finish.clone();
            let id = note.with_untracked(|(id, _)| *id);
            let title = move || note.with(|(id, title)| format!("{id} {title}"));
            let done = move || finish(id);
            row().padding(8.0).on_tap(done).child(text(title))
        };
        let rows = list_of(all, |(id, _)| *id, item);
        let show = move || shows_done.update(|shown| *shown = !*shown);
        column()
            .fill()
            .child(text("Add").on_tap(add).padding(10.0))
            .child(text("Show").on_tap(show).padding(10.0))
            .child(text("Clear").on_tap(clear).padding(10.0))
            .child(text(move || {
                let (rows, count) = (all.with(Vec::len), count.get());
                format!("{rows} rows, {count}, {} writes", writes.get())
            }))
            .child(rows.flex(1.0))
    })
}

#[derive(PartialEq)]
struct ById([SortedBy; 1]);

impl ById {
    fn statement(&self, condition: &str, limit: Option<usize>) -> String {
        let direction = if self.0[0].is_descending {
            "DESC"
        } else {
            "ASC"
        };
        let limit = limit.map_or(-1, |limit| limit as i64);
        format!("SELECT id, title FROM notes {condition} ORDER BY id {direction} LIMIT {limit}")
    }
}

impl PagedQuery for ById {
    fn order(&self) -> &[SortedBy] {
        &self.0
    }

    fn first(&self, limit: Option<usize>) -> (String, Params) {
        (self.statement("", limit), ().into())
    }

    fn after(&self, end: &[Value], limit: usize) -> Vec<(String, Params)> {
        let condition = if self.0[0].is_descending {
            "WHERE id < ?1"
        } else {
            "WHERE id > ?1"
        };
        let sql = self.statement(condition, Some(limit));
        vec![(sql, [end[0].clone()].into())]
    }
}

fn app_with_pages() -> Result<(), Error> {
    run(Config::default(), || {
        let notes = Database::open("taped.db", SCHEMA);
        let fill = "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 300)
            INSERT INTO notes (title) SELECT 'Note ' || i FROM n WHERE NOT EXISTS (SELECT 1 FROM notes)";
        notes.execute(fill, ());
        let is_descending = signal(true);
        let pages: Pages<(i64, String)> = notes.pages(20, move || {
            ById([SortedBy {
                column: 0,
                is_descending: is_descending.get(),
            }])
        });
        let deleting = notes.clone();
        let add = move || {
            for number in 0..3 {
                let title = format!("New {number}");
                notes.execute("INSERT INTO notes (title) VALUES (?1)", (title,));
            }
        };
        let item = move |note: Signal<(i64, String)>| {
            let notes = deleting.clone();
            let id = note.with_untracked(|(id, _)| *id);
            let delete = move || drop(notes.execute("DELETE FROM notes WHERE id = ?1", (id,)));
            let title = move || note.with(|(id, title)| format!("{id} {title}"));
            row().padding(8.0).on_tap(delete).child(text(title))
        };
        let rows = list_of(pages, |(id, _)| *id, item)
            .near_start(0.0, pages.at_start())
            .near_end(400.0, pages.near_end());
        let turn = move || is_descending.update(|is_descending| *is_descending = !*is_descending);
        column()
            .fill()
            .child(text("Add").on_tap(add).padding(10.0))
            .child(text("Turn").on_tap(turn).padding(10.0))
            .child(text(move || {
                let (rows, has_next) = (pages.with(Vec::len), pages.has_next_page());
                format!("{rows} rows, {has_next}, {}", pages.is_fetching_next_page())
            }))
            .child(rows.flex(1.0))
    })
}

fn script(seed: u64, count: u64) -> Vec<(Duration, Input)> {
    let mut state = seed * 7_919 + 1;
    let mut random = move |below: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state % below
    };
    let pointer = Pointer::Touch(1);
    let mut at = 60;
    let step = |_| {
        at += random(90);
        let reach = random(3) * 160 + 150;
        let (x, y) = (12.0 + random(40) as f32, 8.0 + random(reach) as f32);
        let time = Duration::from_millis(at);
        if random(3) == 0 {
            let (y, dy) = (300.0, random(1_200) as f32 - 400.0);
            return vec![(time, Input::Scroll { x, y, dx: 0.0, dy })];
        }
        vec![
            (time, Input::Down { x, y, pointer }),
            (time, Input::Up { x, y, pointer }),
        ]
    };
    (0..count).flat_map(step).collect()
}

fn assert_replays(app: fn() -> Result<(), Error>, seed: u64, seconds: u64) {
    let length = Duration::from_secs(seconds);
    let Lived { tape, read, .. } = tape_live(SIZE, script(seed, seconds * 20), length, app);
    let mut replay = Replay::of(&tape, app).expect("a tape");
    replay.play();
    let differs = replay.difference().cloned();
    let (calls, arrivals) = (replay.calls(), replay.arrivals());
    println!(
        "{calls} calls, {arrivals} arrivals, {} bytes, differs at {differs:?}",
        tape.len()
    );
    let again = replay.elements().into_iter();
    let again: Vec<String> = again
        .map(|element| format!("{} {}", element.label, element.value))
        .collect();
    assert_eq!(again, read);
    assert_eq!(differs, None);
}

#[test]
fn a_recorded_session_is_replayed_exactly() {
    let number_of = |name: &str| std::env::var(name).ok()?.parse::<u64>().ok();
    let seed = number_of("SEED").unwrap_or(3);
    let seconds = number_of("SECONDS").unwrap_or(1);
    let folder = aratu::system::data_directory();
    for app in [app_with_live_rows, app_with_pages] {
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).expect("the folder of this program");
        for launch in 0..2 {
            assert_replays(app, seed + 100 * launch, seconds);
        }
    }
    fs::remove_dir_all(folder).expect("the folder of this program");
}
