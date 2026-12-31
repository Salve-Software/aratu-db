//! An app without a window, with a database.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use aratu::{Config, Error, Headless, column, spawn};
use aratu_db::{Db, Schema};

const LONGEST_WAIT: Duration = Duration::from_mins(1);

type Opened = Rc<RefCell<Option<Db>>>;

pub(crate) struct App {
    headless: Headless,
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
    pub(crate) fn open(schema: Schema) -> Self {
        Self::open_with(move || Db::open("test.db", schema))
    }

    pub(crate) fn open_with(open: impl FnOnce() -> Db + 'static) -> Self {
        let opened = Opened::default();
        let mut headless = Headless::launch(|| run(open, &opened));
        headless.settle();
        Self { headless, opened }
    }

    pub(crate) fn open_again(&mut self, schema: Schema) {
        let open = move || Db::open("test.db", schema);
        self.headless.relaunch(|| run(open, &self.opened));
        self.headless.settle();
    }

    pub(crate) fn db(&self) -> Db {
        self.opened.borrow().expect("a database")
    }

    pub(crate) fn settle(&mut self) {
        self.headless.settle();
    }

    pub(crate) fn run<A: 'static>(&mut self, work: impl AsyncFnOnce(Db) -> A + 'static) -> A {
        let (db, answer, start) = (self.db(), Rc::new(RefCell::new(None)), Instant::now());
        let place = Rc::clone(&answer);
        spawn(async move {
            *place.borrow_mut() = Some(work(db).await);
        });
        while answer.borrow().is_none() && start.elapsed() < LONGEST_WAIT {
            self.headless.advance(1e-6);
        }
        self.headless.settle();
        answer.borrow_mut().take().expect("an answer")
    }
}
