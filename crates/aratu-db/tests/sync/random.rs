//! Whatever happens to an app and its server, both have the same rows once they could talk.

use std::cell::RefCell;
use std::rc::Rc;

use aratu::net::{Error, Request, Response, respond_with};
use aratu_db::TestServer;
use aratu_db::prelude::*;
use serde_json::{Value as Json, json};

use crate::app::{App, Project, Task, last_write_wins, only_tasks, project, task, tasks};

const STEPS: usize = 40;

struct Random(u64);

impl Random {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % limit
    }

    fn one_of<T: Clone>(&mut self, all: &[T]) -> Option<T> {
        let place = self.below(all.len().max(1) as u64) as usize;
        all.get(place).cloned()
    }
}

type Shared = Rc<RefCell<Random>>;

// A request may not reach the server, or its answer may get lost on the way back.
fn lose_some_answers(server: &TestServer, random: &Shared) {
    let (server, random) = (server.clone(), Rc::clone(random));
    respond_with(move |request: &Request| {
        let fate = random.borrow_mut().below(10);
        if fate == 0 {
            return Err(Error::Unreachable);
        }
        let answer: Response = server.answer_to(request);
        if fate == 1 {
            Err(Error::TimedOut)
        } else {
            Ok(answer)
        }
    });
}

// The keys that the app gave its rows, which a screen may still have after the server gave others.
#[derive(Default)]
struct FirstKeys {
    projects: Vec<String>,
    tasks: Vec<String>,
}

fn change_the_app(app: &mut App, random: &mut Random, step: usize, first: &mut FirstKeys) {
    let tasks = app.tasks().into_iter().map(|task| task.id);
    let ids: Vec<_> = tasks.chain(first.tasks.iter().cloned()).collect();
    let projects = app.run(async |db| db.select::<Project>().all().await);
    let projects = projects.expect("projects").into_iter();
    let projects = projects.map(|project| project.id);
    let projects: Vec<_> = projects.chain(first.projects.iter().cloned()).collect();
    match (random.below(6), random.one_of(&ids)) {
        (0, _) => {
            first.projects.push(format!("p{step}"));
            app.insert(project(&format!("p{step}")));
        }
        (1, Some(id)) => app.delete(&id),
        (2 | 3, Some(id)) => app.rename(&id, &format!("App {step}")),
        (4, Some(id)) => app
            .run(async move |db| {
                let tasks = db.update::<Task>().set(Task::is_done, true);
                tasks.filter(Task::id.eq(id)).run().await
            })
            .map(drop)
            .expect("a change"),
        _ => {
            first.tasks.push(format!("t{step}"));
            app.insert(Task {
                project_id: random.one_of(&projects),
                ..task(&format!("t{step}"))
            });
        }
    }
}

fn change_the_server(server: &TestServer, random: &mut Random, step: usize) {
    let ids: Vec<_> = server
        .rows("/tasks")
        .iter()
        .map(|row| row["id"].to_string())
        .collect();
    match (random.below(4), random.one_of(&ids)) {
        (0, Some(id)) => server.delete("/tasks", &id),
        (1 | 2, Some(id)) => {
            server.change("/tasks", &id, json!({ "title": format!("Server {step}") }));
        }
        _ => {
            server.add(
                "/tasks",
                json!({ "title": format!("New {step}"), "isDone": false, "projectId": null }),
            );
        }
    }
}

fn rows_of_server(server: &TestServer) -> Vec<(String, String, bool, Option<String>)> {
    let text = |json: &Json| {
        json.as_str()
            .map_or_else(|| json.to_string(), str::to_owned)
    };
    let rows = server.rows("/tasks").into_iter().map(|row| {
        let project = Some(&row["projectId"]).filter(|id| !id.is_null()).map(text);
        (
            text(&row["id"]),
            text(&row["title"]),
            row["isDone"] == true,
            project,
        )
    });
    let mut rows: Vec<_> = rows.collect();
    rows.sort();
    rows
}

fn rows_of_app(app: &mut App) -> Vec<(String, String, bool, Option<String>)> {
    let rows = app.tasks().into_iter();
    let mut rows: Vec<_> = rows
        .map(|task| (task.id, task.title, task.is_done, task.project_id))
        .collect();
    rows.sort();
    rows
}

fn play(seed: u64, server_of_app: fn() -> Server) {
    let random = Rc::new(RefCell::new(Random(seed * 7_919 + 1)));
    let mut app = App::open_with(server_of_app);
    lose_some_answers(&app.server, &random);
    let mut first = FirstKeys::default();
    for step in 0..STEPS {
        let choice = random.borrow_mut().below(10);
        let mut own = Random(random.borrow_mut().below(u64::MAX - 1) + 1);
        match choice {
            0..=4 => change_the_app(&mut app, &mut own, step, &mut first),
            5 | 6 => change_the_server(&app.server, &mut own, step),
            7 => drop(app.sync()),
            8 => app.open_again(server_of_app),
            _ => app.wait(30),
        }
        if choice == 8 {
            lose_some_answers(&app.server, &random);
        }
    }
    let server = app.server.clone();
    respond_with(move |request: &Request| Ok(server.answer_to(request)));
    for _ in 0..4 {
        app.wait(1);
        app.sync()
            .unwrap_or_else(|error| panic!("seed {seed}: {error}"));
    }
    assert_eq!(
        rows_of_app(&mut app),
        rows_of_server(&app.server),
        "seed {seed}"
    );
    assert!(app.waiting().is_empty(), "seed {seed}: {:?}", app.waiting());
}

fn seeds() -> std::ops::Range<u64> {
    let number_of = |name: &str| std::env::var(name).ok()?.parse::<u64>().ok();
    let first = number_of("SEED").unwrap_or(1);
    first..first + number_of("SEEDS").unwrap_or(15)
}

#[test]
fn the_later_change_is_on_both_sides() {
    seeds().for_each(|seed| play(seed, last_write_wins));
}

#[test]
fn a_server_that_wins_has_the_same_rows() {
    seeds().for_each(|seed| play(seed, || only_tasks(tasks().server_wins())));
}

#[test]
fn an_app_that_wins_has_the_same_rows() {
    seeds().for_each(|seed| play(seed, || only_tasks(tasks().client_wins())));
}
