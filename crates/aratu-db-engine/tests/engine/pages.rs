//! A list of notes that is loaded page by page, by SQL that is written by hand.

use std::sync::atomic::{AtomicUsize, Ordering};

use aratu::{Headless, Signal, effect, signal};
use aratu_db_engine::{Database, Error, PagedQuery, Pages, Params, SortedBy, Value};
use serde::{Deserialize, Deserializer};

use crate::app::{Note, app_with_notes, wait};

const PAGE: usize = 10;

#[derive(Clone, Debug, PartialEq)]
struct ByTitle {
    column: &'static str,
    search: String,
    order: [SortedBy; 1],
}

impl ByTitle {
    fn with(search: &str, is_descending: bool) -> Self {
        Self {
            column: "title",
            search: format!("%{search}%"),
            order: [SortedBy {
                column: 1,
                is_descending,
            }],
        }
    }

    fn statement(&self, condition: &str, limit: &str) -> String {
        let column = self.column;
        let direction = if self.order[0].is_descending {
            "DESC"
        } else {
            "ASC"
        };
        format!(
            "SELECT id, {column}, done FROM notes WHERE title LIKE ?1 {condition} \
             ORDER BY {column} {direction} {limit}"
        )
    }
}

impl PagedQuery for ByTitle {
    fn order(&self) -> &[SortedBy] {
        &self.order
    }

    fn first(&self, limit: Option<usize>) -> (String, Params) {
        let limit = limit.map(|limit| format!("LIMIT {limit}"));
        let sql = self.statement("", &limit.unwrap_or_default());
        (sql, [self.search.clone()].into())
    }

    fn after(&self, end: &[Value], limit: usize) -> Vec<(String, Params)> {
        let is_descending = self.order[0].is_descending;
        let condition = if is_descending {
            "AND title < ?2"
        } else {
            "AND title > ?2"
        };
        let sql = self.statement(condition, &format!("LIMIT {limit}"));
        let params = [self.search.clone().into(), end[0].clone()];
        vec![(sql, params.into())]
    }
}

fn insert(app: &mut Headless, database: &Database, titles: impl IntoIterator<Item = String>) {
    let titles: Vec<_> = titles
        .into_iter()
        .map(|title| format!("\"{title}\""))
        .collect();
    let sql = "INSERT INTO notes (title) SELECT value FROM json_each(?1)";
    let titles = format!("[{}]", titles.join(","));
    wait(app, database.execute(sql, (titles,))).expect("new notes");
}

fn app_with_numbers(count: usize) -> (Headless, Database) {
    let (mut app, database) = app_with_notes(&[]);
    let titles = (0..count).map(|number| format!("{number:03}"));
    insert(&mut app, &database, titles);
    (app, database)
}

fn ascending(database: &Database) -> Pages<Note> {
    database.pages(PAGE, || ByTitle::with("", false))
}

fn fetch(app: &mut Headless, notes: Pages<Note>) {
    notes.fetch_next_page();
    app.settle();
}

fn count_updates(notes: Pages<Note>) -> Signal<i32> {
    let updates = signal(0);
    effect(move || {
        notes.with(|_| ());
        updates.update(|updates| *updates += 1);
    });
    updates
}

fn first_and_last(notes: Pages<Note>) -> (String, String) {
    notes.with(|notes| {
        let title = |note: Option<&Note>| note.expect("a note").title.clone();
        (title(notes.first()), title(notes.last()))
    })
}

fn assert_shows(notes: Pages<Note>, first: &str, last: &str, count: usize) {
    assert_eq!(first_and_last(notes), (first.into(), last.into()));
    assert_eq!(notes.with(Vec::len), count);
}

#[test]
fn the_first_page_is_there_at_once() {
    let (_app, database) = app_with_numbers(25);
    let notes = ascending(&database);
    assert_shows(notes, "000", "009", PAGE);
    assert!(notes.has_next_page() && !notes.is_fetching_next_page());
    assert!(!notes.is_loading() && !notes.is_empty());
}

#[test]
fn each_page_is_added_until_there_is_no_other() {
    let (mut app, database) = app_with_numbers(25);
    let notes = ascending(&database);
    notes.fetch_next_page();
    assert!(notes.is_fetching_next_page());
    notes.fetch_next_page();
    app.settle();
    assert!(!notes.is_fetching_next_page());
    assert_shows(notes, "000", "019", 20);
    assert!(notes.has_next_page());
    fetch(&mut app, notes);
    assert_shows(notes, "000", "024", 25);
    assert!(!notes.has_next_page());
    notes.fetch_next_page();
    assert!(!notes.is_fetching_next_page());
}

#[test]
fn a_last_page_that_is_full_is_the_last_one() {
    let (mut app, database) = app_with_numbers(20);
    let notes = ascending(&database);
    fetch(&mut app, notes);
    assert_shows(notes, "000", "019", 20);
    assert!(!notes.has_next_page());
}

#[test]
fn a_list_without_rows_is_empty_and_gets_its_first_one() {
    let (mut app, database) = app_with_numbers(0);
    let notes = ascending(&database);
    assert!(notes.is_empty() && !notes.is_loading() && !notes.has_next_page());
    insert(&mut app, &database, ["Milk".into()]);
    assert_shows(notes, "Milk", "Milk", 1);
}

#[test]
fn a_write_keeps_the_pages_that_are_loaded() {
    let (mut app, database) = app_with_numbers(50);
    let notes = ascending(&database);
    fetch(&mut app, notes);
    fetch(&mut app, notes);
    let done = database.execute("UPDATE notes SET done = 1 WHERE title = '015'", ());
    wait(&mut app, done).expect("a change");
    assert_shows(notes, "000", "029", 30);
    assert_eq!(notes.with(|notes| notes[15].done), Some(true));
}

#[test]
fn a_deleted_row_makes_room_for_the_next_one() {
    let (mut app, database) = app_with_numbers(50);
    let notes = ascending(&database);
    for is_at_start in [true, false] {
        notes.at_start().set(is_at_start);
        let first = first_and_last(notes).0;
        let deleted = database.execute("DELETE FROM notes WHERE title = ?1", (first,));
        wait(&mut app, deleted).expect("a change");
        assert_eq!(notes.with(Vec::len), PAGE);
    }
    assert_shows(notes, "002", "011", PAGE);
}

#[test]
fn the_next_rows_come_if_all_that_are_loaded_go() {
    let (mut app, database) = app_with_numbers(50);
    let notes = ascending(&database);
    notes.at_start().set(false);
    let deleted = database.execute("DELETE FROM notes WHERE title < '020'", ());
    wait(&mut app, deleted).expect("a change");
    assert_shows(notes, "020", "029", PAGE);
}

#[test]
fn new_rows_push_others_out_while_the_list_is_at_its_start() {
    let (mut app, database) = app_with_numbers(50);
    let notes = ascending(&database);
    fetch(&mut app, notes);
    let new = (0..500).map(|number| format!("-{number:03}"));
    insert(&mut app, &database, new);
    assert_shows(notes, "-000", "-019", 20);
    assert!(notes.has_next_page());
}

#[test]
fn new_rows_push_none_out_once_the_list_is_scrolled() {
    let (mut app, database) = app_with_numbers(50);
    let notes = ascending(&database);
    fetch(&mut app, notes);
    notes.at_start().set(false);
    let new = (0..500).map(|number| format!("-{number:03}"));
    insert(&mut app, &database, new);
    assert_shows(notes, "-000", "019", 520);
    fetch(&mut app, notes);
    assert_shows(notes, "-000", "029", 530);
    notes.at_start().set(true);
    insert(&mut app, &database, ["-0000".into()]);
    assert_shows(notes, "-000", "028", 530);
}

#[test]
fn a_page_that_is_asked_for_with_a_write_has_each_row_once() {
    let (mut app, database) = app_with_numbers(50);
    let notes = ascending(&database);
    notes.at_start().set(false);
    app.settle();
    database.execute("UPDATE notes SET title = '013a' WHERE title = '003'", ());
    notes.fetch_next_page();
    database.execute("UPDATE notes SET title = '003a' WHERE title = '014'", ());
    app.settle();
    let titles: Vec<_> = notes.with(|notes| notes.iter().map(|note| note.title.clone()).collect());
    let mut sorted = titles.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(titles, sorted);
    assert_shows(notes, "000", "019", 20);
}

#[test]
fn rows_that_did_not_change_are_not_sent() {
    let (mut app, database) = app_with_numbers(50);
    let notes = ascending(&database);
    fetch(&mut app, notes);
    let updates = count_updates(notes);
    for is_at_start in [true, false] {
        notes.at_start().set(is_at_start);
        let same = "UPDATE notes SET done = done WHERE title = '003'";
        wait(&mut app, database.execute(same, ())).expect("a change");
        insert(&mut app, &database, [format!("9{is_at_start}")]);
    }
    assert_eq!(updates.get(), 1);
}

#[test]
fn a_row_behind_the_last_page_is_told_without_the_rows() {
    let (mut app, database) = app_with_numbers(10);
    let notes = ascending(&database);
    let updates = count_updates(notes);
    assert!(!notes.has_next_page());
    insert(&mut app, &database, ["010".into()]);
    assert!(notes.has_next_page());
    assert_eq!(updates.get(), 1);
}

#[test]
fn another_query_begins_with_its_first_page() {
    let (mut app, database) = app_with_numbers(50);
    let (search, is_descending) = (signal(String::new()), signal(false));
    let query = move || ByTitle::with(&search.get(), is_descending.get());
    let notes: Pages<Note> = database.pages(PAGE, query);
    fetch(&mut app, notes);
    assert_eq!(notes.starts(), 1);
    is_descending.set(true);
    assert_shows(notes, "000", "019", 20);
    app.settle();
    assert_shows(notes, "049", "040", PAGE);
    assert_eq!(notes.starts(), 2);
    fetch(&mut app, notes);
    assert_shows(notes, "049", "030", 20);
    search.set("1".into());
    app.settle();
    assert_shows(notes, "041", "013", PAGE);
}

#[test]
fn the_same_query_keeps_its_pages() {
    let (mut app, database) = app_with_numbers(50);
    let search = signal("0");
    let query = move || ByTitle::with(search.get().trim(), false);
    let notes: Pages<Note> = database.pages(PAGE, query);
    fetch(&mut app, notes);
    let updates = count_updates(notes);
    search.set("0 ");
    app.settle();
    assert_shows(notes, "000", "019", 20);
    assert_eq!((updates.get(), notes.starts()), (1, 1));
}

#[test]
fn the_end_of_a_list_that_is_near_loads_the_next_page() {
    let (mut app, database) = app_with_numbers(50);
    let notes = ascending(&database);
    app.settle();
    assert_eq!(notes.with(Vec::len), PAGE);
    notes.near_end().set(true);
    app.settle();
    assert_eq!(notes.with(Vec::len), 20);
    assert!(
        !notes.near_end().get(),
        "nobody knows before the list has them"
    );
}

#[test]
fn rows_of_a_slow_disk_come_later() {
    let (mut app, database) = app_with_numbers(25);
    Headless::set_slow_disk(true);
    let notes = ascending(&database);
    assert!(notes.is_loading() && !notes.is_empty() && !notes.has_next_page());
    app.settle();
    assert_shows(notes, "000", "009", PAGE);
    assert!(!notes.is_loading() && notes.has_next_page());
}

#[test]
fn a_page_that_cannot_be_read_keeps_the_rows() {
    let (mut app, database) = app_with_numbers(25);
    let notes = ascending(&database);
    let run = |app: &mut Headless, sql: &str| {
        wait(app, database.execute(sql, ())).expect("a change");
    };
    run(
        &mut app,
        "UPDATE notes SET done = 'maybe' WHERE title = '012'",
    );
    assert_eq!(notes.error(), None);
    fetch(&mut app, notes);
    let error = notes.error();
    assert!(matches!(error, Some(Error::Row(_))), "{error:?}");
    assert_shows(notes, "000", "009", PAGE);
    assert!(notes.has_next_page() && !notes.is_fetching_next_page());

    notes.near_end().set(true);
    app.settle();
    assert!(notes.near_end().get(), "it does not try for ever");
    fetch(&mut app, notes);
    assert!(notes.error().is_some());
    run(&mut app, "UPDATE notes SET done = 1 WHERE title = '012'");
    assert_eq!(notes.error(), None);
}

#[test]
fn a_panic_while_reading_a_page_does_not_stop_it() {
    static ROWS_BEFORE_THE_PANIC: AtomicUsize = AtomicUsize::new(12);

    #[derive(Clone, Debug)]
    struct Fragile;

    impl<'de> Deserialize<'de> for Fragile {
        fn deserialize<D: Deserializer<'de>>(_: D) -> Result<Self, D::Error> {
            let left = ROWS_BEFORE_THE_PANIC.load(Ordering::Relaxed);
            assert!(left > 0, "a mistake in the test");
            ROWS_BEFORE_THE_PANIC.store(left - 1, Ordering::Relaxed);
            Ok(Self)
        }
    }

    let (mut app, database) = app_with_numbers(50);
    let notes: Pages<Fragile> = database.pages(PAGE, || ByTitle::with("", false));
    notes.fetch_next_page();
    app.settle();
    assert_eq!(notes.error(), Some(Error::Panicked));
    assert_eq!(notes.with(Vec::len), PAGE);
    ROWS_BEFORE_THE_PANIC.store(1_000, Ordering::Relaxed);
    notes.fetch_next_page();
    app.settle();
    assert_eq!(notes.error(), None);
    assert_eq!(notes.with(Vec::len), 20);
}

fn all_titles(app: &mut Headless, database: &Database, query: &ByTitle) -> Vec<String> {
    let (sql, params) = query.first(None);
    let notes = wait(app, database.query::<Note>(sql, params));
    let notes = notes.expect("all notes").into_iter();
    notes.map(|note| note.title).collect()
}

fn random_write(database: &Database, random: &mut impl FnMut(u64) -> u64) {
    let title = format!("{:03}", random(200));
    let other = format!("{:03}", random(200));
    let write = match random(5) {
        0 | 1 => (
            "INSERT OR IGNORE INTO notes (title) VALUES (?1)",
            vec![title],
        ),
        2 => ("DELETE FROM notes WHERE title = ?1", vec![title]),
        3 => (
            "UPDATE OR IGNORE notes SET title = ?2 WHERE title = ?1",
            vec![title, other],
        ),
        _ => (
            "DELETE FROM notes WHERE title BETWEEN ?1 AND ?1 || 'z'",
            vec![title],
        ),
    };
    drop(database.execute(write.0, write.1));
}

#[test]
fn whatever_happens_the_rows_are_the_first_ones_of_the_query() {
    let number_of = |name: &str| std::env::var(name).ok()?.parse::<u64>().ok();
    let first = number_of("SEED").unwrap_or(1);
    let count = number_of("SEEDS").unwrap_or(10);
    for seed in first..first + count {
        let mut state = seed * 7_919;
        let mut random = move |below: u64| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state % below
        };
        let (mut app, database) = app_with_numbers(random(120) as usize);
        let query = signal(ByTitle::with("", false));
        let notes: Pages<Note> = database.pages(PAGE, move || query.get());
        for step in 0..40 {
            let end = notes.with(|notes| notes.last().map(|note| note.title.clone()));
            let was_scrolled = !notes.at_start().get();
            let is_another = random(12) == 0;
            (0..random(4)).for_each(|_| random_write(&database, &mut random));
            match random(4) {
                0 => notes.fetch_next_page(),
                1 => notes.at_start().set(random(2) == 0),
                2 => notes.near_end().set(true),
                _ => {}
            }
            if is_another {
                let search = random(10).to_string();
                query.set(ByTitle::with(&search, random(2) == 0));
            }
            (0..random(3)).for_each(|_| random_write(&database, &mut random));
            app.settle();

            let place = format!("seed {seed}, step {step}");
            let all = all_titles(&mut app, &database, &query.get_untracked());
            let shown = notes.with(|notes| notes.iter().map(|note| note.title.clone()).collect());
            let shown: Vec<_> = shown;
            assert_eq!(shown, all[..shown.len()], "{place}");
            assert!(shown.len() >= PAGE.min(all.len()), "{place}");
            assert_eq!(notes.has_next_page(), shown.len() < all.len(), "{place}");
            assert!(!notes.is_fetching_next_page(), "{place}");
            let is_scrolled = was_scrolled && !notes.at_start().get();
            let still_there = end.filter(|end| is_scrolled && !is_another && all.contains(end));
            if let Some(end) = still_there {
                assert!(shown.contains(&end), "{place}: {end} is gone");
            }
        }
    }
}
