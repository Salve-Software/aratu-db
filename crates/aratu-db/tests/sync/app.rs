//! An app that syncs with a server in the memory of the test.

use std::cell::RefCell;
use std::rc::Rc;
use std::thread::yield_now;
use std::time::{Duration, Instant};

use aratu::{Config, Error, Headless, column, spawn};
use aratu_db::prelude::*;
use aratu_db::{Moment, Report, Schema, SyncError, TestServer, When};
use serde::Deserialize;

const LONGEST_WAIT: Duration = Duration::from_mins(1);
const ADDRESS: &str = "https://api.example.com";

#[derive(Clone, Debug, PartialEq, Deserialize, Table)]
#[table(name = "projects")]
pub(crate) struct Project {
    #[column(primary_key)]
    pub(crate) id: String,
    pub(crate) name: String,
    #[column(updated_at)]
    pub(crate) updated_at: Moment,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Table)]
#[table(name = "tasks", index = [updated_at])]
pub(crate) struct Task {
    #[column(primary_key)]
    pub(crate) id: String,
    #[column(references = Project)]
    pub(crate) project_id: Option<String>,
    pub(crate) title: String,
    #[column(default = false)]
    pub(crate) is_done: bool,
    #[column(updated_at)]
    pub(crate) updated_at: Moment,
}

pub(crate) const TABLES: Schema = tables![Project, Task];

pub(crate) fn project(id: &str) -> Project {
    Project {
        id: id.to_owned(),
        name: format!("Project {id}"),
        updated_at: Moment::now(),
    }
}

pub(crate) fn task(id: &str) -> Task {
    Task {
        id: id.to_owned(),
        project_id: None,
        title: format!("Task {id}"),
        is_done: false,
        updated_at: Moment::now(),
    }
}

pub(crate) fn tasks() -> Rest<Task> {
    Rest::at("/tasks")
}

pub(crate) fn server() -> Server {
    Server::at(ADDRESS).when(When::NEVER)
}

pub(crate) fn last_write_wins() -> Server {
    server()
        .table(Rest::<Project>::at("/projects").last_write_wins(Project::updated_at))
        .table(tasks().last_write_wins(Task::updated_at))
}

pub(crate) fn only_tasks(tasks: impl aratu_db::IntoSynced) -> Server {
    server().table(tasks)
}

type Opened = Rc<RefCell<Option<Db>>>;

pub(crate) struct App {
    pub(crate) headless: Headless,
    pub(crate) server: TestServer,
    opened: Opened,
}

fn run(open: impl FnOnce() -> Db + 'static, opened: &Opened) -> Result<(), Error> {
    let opened = Rc::clone(opened);
    aratu::run(Config::default(), move || {
        *opened.borrow_mut() = Some(open());
        column()
    })
}

impl App {
    pub(crate) fn open() -> Self {
        Self::open_with(last_write_wins)
    }

    pub(crate) fn open_with(server: impl FnOnce() -> Server + 'static) -> Self {
        Self::open_by(move || Db::open_synced("test.db", TABLES, server()))
    }

    pub(crate) fn open_by(open: impl FnOnce() -> Db + 'static) -> Self {
        Self::launch(open, TestServer::start)
    }

    pub(crate) fn launch(
        open: impl FnOnce() -> Db + 'static,
        server: impl FnOnce() -> TestServer,
    ) -> Self {
        let opened = Opened::default();
        let mut headless = Headless::launch(|| run(open, &opened));
        let server = server();
        headless.settle();
        Self {
            headless,
            server,
            opened,
        }
    }

    pub(crate) fn open_again(&mut self, server: impl FnOnce() -> Server + 'static) {
        let open = move || Db::open_synced("test.db", TABLES, server());
        self.headless.relaunch(|| run(open, &self.opened));
        self.headless.settle();
    }

    pub(crate) fn db(&self) -> Db {
        self.opened.borrow().expect("a database")
    }

    pub(crate) fn run<A: 'static>(&mut self, work: impl AsyncFnOnce(Db) -> A + 'static) -> A {
        let (db, answer, start) = (self.db(), Rc::new(RefCell::new(None)), Instant::now());
        let place = Rc::clone(&answer);
        spawn(async move {
            *place.borrow_mut() = Some(work(db).await);
        });
        while answer.borrow().is_none() && start.elapsed() < LONGEST_WAIT {
            self.headless.advance(1e-3);
            yield_now();
        }
        self.headless.settle();
        answer.borrow_mut().take().expect("an answer")
    }

    pub(crate) fn sync(&mut self) -> Result<Report, SyncError> {
        self.run(async |db| db.sync_all().await)
    }

    pub(crate) fn insert(&mut self, row: impl Table) {
        self.run(async move |db| db.insert(row).await)
            .expect("a new row");
    }

    pub(crate) fn rename(&mut self, id: &str, title: &str) {
        let (id, title) = (id.to_owned(), title.to_owned());
        self.run(async move |db| {
            let tasks = db.update::<Task>().set(Task::title, title);
            tasks.filter(Task::id.eq(id)).run().await
        })
        .expect("another title");
    }

    pub(crate) fn delete(&mut self, id: &str) {
        let id = id.to_owned();
        self.run(async move |db| db.delete::<Task>().filter(Task::id.eq(id)).run().await)
            .expect("a deletion");
    }

    pub(crate) fn tasks(&mut self) -> Vec<Task> {
        self.run(async |db| db.select::<Task>().order_by(Task::id.asc()).all().await)
            .expect("the tasks")
    }

    pub(crate) fn titles(&mut self) -> Vec<String> {
        self.tasks().into_iter().map(|task| task.title).collect()
    }

    pub(crate) fn waiting(&mut self) -> Vec<(String, String)> {
        let sql = "SELECT row_key, change FROM _aratu_db_queue ORDER BY position";
        self.run(async move |db| db.query(sql, ()).await)
            .expect("the queue")
    }

    pub(crate) fn wait(&mut self, seconds: u32) {
        for _ in 0..seconds {
            self.headless.advance(1.0);
            self.headless.settle();
        }
    }
}
