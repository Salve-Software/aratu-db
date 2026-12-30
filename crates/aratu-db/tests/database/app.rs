//! An app without a window, with a database.

use std::cell::RefCell;
use std::rc::Rc;

use aratu::{Config, Error, Headless, column, spawn};
use aratu_db::{Db, Schema};

type Opened = Rc<RefCell<Option<Db>>>;

pub(crate) struct App {
    headless: Headless,
    opened: Opened,
}

fn run(schema: Schema, opened: &Opened) -> Result<(), Error> {
    let opened = Rc::clone(opened);
    aratu::run(Config::default(), move || {
        *opened.borrow_mut() = Some(Db::open("test.db", schema));
        column()
    })
}

impl App {
    pub(crate) fn open(schema: Schema) -> Self {
        let opened = Opened::default();
        let mut headless = Headless::launch(|| run(schema, &opened));
        headless.settle();
        Self { headless, opened }
    }

    pub(crate) fn open_again(&mut self, schema: Schema) {
        self.headless.relaunch(|| run(schema, &self.opened));
        self.headless.settle();
    }

    pub(crate) fn db(&self) -> Db {
        self.opened.borrow().expect("a database")
    }

    pub(crate) fn settle(&mut self) {
        self.headless.settle();
    }

    pub(crate) fn run<A: 'static>(&mut self, work: impl AsyncFnOnce(Db) -> A + 'static) -> A {
        let (db, answer) = (self.db(), Rc::new(RefCell::new(None)));
        let place = Rc::clone(&answer);
        spawn(async move {
            *place.borrow_mut() = Some(work(db).await);
        });
        self.headless.settle();
        answer.borrow_mut().take().expect("an answer")
    }
}
