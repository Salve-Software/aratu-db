use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use aratu::net::{Error, Method, Request, Response, respond_with};
use aratu::{AppState, now, scope};
use aratu_db::When;
use aratu_db::prelude::*;
use serde_json::json;

use crate::app::{App, Project, TABLES, Task, last_write_wins, only_tasks, task, tasks};

fn app_with(when: When) -> App {
    App::open_with(move || last_write_wins().when(when))
}

const NEVER: When = When::NEVER;

fn count(app: &App) -> usize {
    app.server.requests().len()
}

fn leave_and_come_back(app: &mut App) {
    for state in [
        AppState::Inactive,
        AppState::Hidden,
        AppState::Inactive,
        AppState::Active,
    ] {
        app.headless.set_app_state(state);
    }
    app.headless.settle();
}

#[test]
fn an_app_that_syncs_only_when_it_is_told_asks_nothing() {
    let mut app = app_with(NEVER);
    app.insert(task("a"));
    leave_and_come_back(&mut app);
    app.headless.set_online(false);
    app.headless.set_online(true);
    app.wait(120);
    app.tasks();
    assert_eq!(count(&app), 0);
}

#[test]
fn the_rows_are_there_after_the_app_opens() {
    let mut app = app_with(When {
        app_opens: true,
        ..NEVER
    });
    app.headless.settle();
    count(&app);
    app.server
        .add("/tasks", json!({ "title": "Milk", "isDone": false }));
    leave_and_come_back(&mut app);
    assert_eq!(app.titles(), ["Milk"]);
}

#[test]
fn what_waits_is_sent_once_the_network_is_back() {
    let mut app = app_with(When {
        network_returns: true,
        ..NEVER
    });
    app.headless.set_online(false);
    app.insert(task("a"));
    assert_eq!(count(&app), 0);
    app.headless.set_online(true);
    app.headless.settle();
    assert_eq!(app.server.rows("/tasks").len(), 1);
}

#[test]
fn a_write_is_sent_after_a_pause_and_several_together() {
    let written = Some(Duration::from_mins(1));
    let mut app = app_with(When { written, ..NEVER });
    app.insert(task("a"));
    app.wait(40);
    app.rename("a", "Milk");
    app.wait(40);
    assert_eq!(count(&app), 0);
    app.wait(40);
    assert_eq!(app.server.requests(), ["POST /tasks"]);
    assert_eq!(app.server.rows("/tasks")[0]["title"], json!("Milk"));
    app.wait(600);
    assert_eq!(count(&app), 0);
}

#[test]
fn what_is_written_during_a_session_is_sent_after_it() {
    let written = Some(Duration::from_secs(1));
    let mut app = app_with(When { written, ..NEVER });
    aratu::net::delay_answers(Duration::from_secs(5));
    app.insert(task("a"));
    app.headless.advance(2.0);
    app.insert(task("b"));
    app.wait(20);
    app.wait(20);
    assert_eq!(app.server.rows("/tasks").len(), 2);
}

#[test]
fn a_screen_that_reads_old_rows_fetches_that_table() {
    let read = Some(Duration::from_mins(1));
    let mut app = app_with(When { read, ..NEVER });
    app.run(async |db| db.select::<Project>().all().await)
        .expect("projects");
    assert_eq!(app.server.requests(), ["GET /projects"]);
    app.run(async |db| db.select::<Project>().all().await)
        .expect("projects");
    assert_eq!(count(&app), 0);
    app.wait(61);
    app.run(async |db| db.select::<Project>().all().await)
        .expect("projects");
    assert_eq!(app.server.requests(), ["GET /projects"]);
}

#[test]
fn a_live_list_shows_what_comes_because_it_is_read() {
    let read = Some(Duration::from_mins(1));
    let mut app = app_with(When { read, ..NEVER });
    app.server
        .add("/tasks", json!({ "title": "Milk", "isDone": false }));
    let db = app.db();
    let tasks = aratu::scope(move || db.select::<Task>().live()).1;
    app.headless.settle();
    assert_eq!(tasks.get()[0].title, "Milk");
}

#[test]
fn a_row_that_waits_for_another_does_not_keep_the_app_busy() {
    let written = Some(Duration::from_secs(1));
    let mut app = app_with(When { written, ..NEVER });
    app.server.refuse(400, "no");
    app.insert(crate::app::project("home"));
    app.insert(Task {
        project_id: Some("home".into()),
        ..task("a")
    });
    for _ in 0..10 {
        app.wait(2);
    }
    assert_eq!(app.server.requests(), ["POST /projects"]);
}

fn sessions_of(app: &App) -> Rc<Cell<usize>> {
    let (db, count) = (app.db(), Rc::new(Cell::new(0)));
    let sessions = Rc::clone(&count);
    aratu::scope(move || {
        aratu::effect(move || count.set(count.get() + usize::from(db.is_syncing())));
    });
    sessions
}

#[test]
fn an_app_that_opens_fetches_each_table_once_however_many_screens_read_it() {
    let app = App::open_by(|| {
        let db = Db::open_synced("test.db", TABLES, last_write_wins().when(When::default()));
        for _ in 0..3 {
            db.select::<Task>().live();
            db.select::<Project>().live_count();
        }
        db
    });
    let sessions = sessions_of(&app);
    let mut app = app;
    app.wait(30);
    assert_eq!(sessions.get(), 0);
    assert_eq!(app.server.requests(), ["GET /projects", "GET /tasks"]);
}

type Tries = Rc<RefCell<Vec<Instant>>>;

fn answer_and_note(answer: impl Fn() -> Result<Response, Error> + 'static) -> Tries {
    let tries = Tries::default();
    let noted = Rc::clone(&tries);
    respond_with(move |_: &Request| {
        noted.borrow_mut().push(now());
        answer()
    });
    tries
}

// The clock of a test goes on while the computer is busy, so a pause may be longer than it should be, but not shorter.
fn minutes_between(app: &mut App, tries: &Tries, count: usize) -> Vec<u64> {
    for _ in 0..200 {
        if tries.borrow().len() < count {
            app.wait(30);
        }
    }
    let pauses = tries.borrow();
    let pauses = pauses.windows(2).map(|pair| (pair[1] - pair[0]).as_secs());
    pauses.map(|pause| pause / 60).take(count - 1).collect()
}

fn are_at_least(pauses: &[u64], least: &[u64]) -> bool {
    let mut both = pauses.iter().zip(least);
    pauses.len() == least.len() && both.all(|(pause, least)| pause >= least)
}

#[test]
fn what_the_server_refused_is_sent_again_by_itself_and_less_often_each_time() {
    let written = Some(Duration::from_secs(1));
    let mut app = app_with(When { written, ..NEVER });
    let tries = answer_and_note(|| {
        Ok(Response {
            status: 400,
            ..Response::default()
        })
    });
    let sessions = sessions_of(&app);
    app.insert(task("a"));
    let pauses = minutes_between(&mut app, &tries, 4);
    assert!(are_at_least(&pauses, &[1, 4, 16]), "{pauses:?} minutes");
    assert!(sessions.get() < 10, "{} sessions", sessions.get());
    let server = app.server.clone();
    respond_with(move |request: &Request| Ok(server.answer_to(request)));
    app.run(async |db| db.retry_refused().await)
        .expect("a session");
    assert_eq!(app.server.rows("/tasks").len(), 1);
}

#[test]
fn a_server_that_is_down_is_tried_less_and_less_often() {
    let written = Some(Duration::from_secs(1));
    let mut app = app_with(When { written, ..NEVER });
    let tries = answer_and_note(|| Err(Error::Unreachable));
    app.insert(task("a"));
    let pauses = minutes_between(&mut app, &tries, 12);
    let least = [0, 0, 1, 0, 0, 2, 0, 0, 4, 0, 0];
    assert!(are_at_least(&pauses, &least), "{pauses:?} minutes");
    let server = app.server.clone();
    respond_with(move |request: &Request| Ok(server.answer_to(request)));
    app.wait(65 * 60);
    assert_eq!(app.server.rows("/tasks").len(), 1);
}

#[test]
fn what_a_session_notes_in_the_queue_is_not_taken_for_a_write_of_the_app() {
    let mut app = app_with(NEVER);
    app.insert(task("a"));
    respond_with(|_: &Request| Err(Error::Unreachable));
    let (db, told) = (app.db(), Rc::new(RefCell::new(Vec::new())));
    let noted = Rc::clone(&told);
    let (_listening, ()) = scope(move || {
        db.on_change(move |tables| noted.borrow_mut().extend(tables.to_vec()));
    });
    for _ in 0..4 {
        app.sync().expect_err("no server");
    }
    assert!(told.borrow().is_empty(), "{told:?}");
}

#[test]
fn what_is_written_while_rows_are_fetched_is_sent_soon() {
    let written = Some(Duration::from_secs(1));
    let mut app = app_with(When { written, ..NEVER });
    respond_with(|_: &Request| Err(Error::Unreachable));
    app.insert(task("a"));
    app.wait(10);
    let (server, db) = (app.server.clone(), app.db());
    let is_first = Cell::new(true);
    respond_with(move |request: &Request| {
        if request.method == Method::Get && is_first.replace(false) {
            drop(db.insert(task("b")));
        }
        Ok(server.answer_to(request))
    });
    app.sync().expect("a session");
    app.wait(10);
    assert_eq!(app.server.rows("/tasks").len(), 2);
}

#[test]
fn a_table_that_does_not_sync_asks_nothing() {
    let read = Some(Duration::from_mins(1));
    let mut app = App::open_with(move || {
        let when = When { read, ..NEVER };
        only_tasks(tasks().last_write_wins(Task::updated_at)).when(when)
    });
    app.run(async |db| db.select::<Project>().all().await)
        .expect("projects");
    assert_eq!(count(&app), 0);
}
