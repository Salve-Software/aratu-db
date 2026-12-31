//! What is read on the thread of the database now, and again whenever one of the tables that it read has changed.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use aratu::{FirstAnswer, listen, on_cleanup};

use crate::store::Store;
use crate::{Database, Error};

pub(crate) trait Query: Send + 'static {
    type Answer: Send + 'static;

    fn sql(&self) -> String;

    // `None` is for what the app knows already.
    fn read(&mut self, store: &mut Store, has_changed: bool)
    -> Result<Option<Self::Answer>, Error>;
}

pub(crate) trait Run: Send {
    fn run(&mut self, store: Result<&mut Store, Error>, has_changed: bool);
}

type Answer<Q> = Result<<Q as Query>::Answer, Error>;

struct Followed<Q: Query> {
    query: Q,
    deliver: Box<dyn Fn(Answer<Q>) + Send>,
}

impl<Q: Query> Run for Followed<Q> {
    fn run(&mut self, store: Result<&mut Store, Error>, has_changed: bool) {
        let query = &mut self.query;
        let answer = store.and_then(|store| {
            let read = || query.read(store, has_changed);
            catch_unwind(AssertUnwindSafe(read)).unwrap_or(Err(Error::Panicked))
        });
        if let Err(error) = &answer {
            eprintln!("the live query `{}` failed: {error}", query.sql());
        }
        if let Some(answer) = answer.transpose() {
            (self.deliver)(answer);
        }
    }
}

pub(crate) struct Follow<Q: Query> {
    id: u64,
    database: Database,
    followed: Arc<Mutex<Followed<Q>>>,
}

impl<Q: Query> Clone for Follow<Q> {
    fn clone(&self) -> Self {
        Self {
            id: self.id,
            database: self.database.clone(),
            followed: Arc::clone(&self.followed),
        }
    }
}

impl<Q: Query> Follow<Q> {
    pub(crate) fn update(&self, change: impl FnOnce(&mut Q) + Send + 'static) {
        let (id, followed) = (self.id, Arc::clone(&self.followed));
        self.database.send(move |worker| {
            let mut known = followed.lock().unwrap_or_else(PoisonError::into_inner);
            change(&mut known.query);
            drop(known);
            worker.run_soon(id, followed);
        });
    }
}

pub(crate) fn follow<Q: Query>(
    database: &Database,
    query: Q,
    take: impl Fn(Answer<Q>) + Clone + 'static,
    ask: impl FnOnce(Follow<Q>),
) {
    static LAST_ID: AtomicU64 = AtomicU64::new(0);
    let id = LAST_ID.fetch_add(1, Ordering::Relaxed);
    let first = FirstAnswer::new();
    let later = listen(take.clone());
    let (awaited, sender) = (Arc::clone(&first), later.clone());
    let deliver = move |answer| {
        if let Err(answer) = awaited.offer(answer) {
            sender.send(answer);
        }
    };
    let deliver = Box::new(deliver);
    ask(Follow {
        id,
        database: database.clone(),
        followed: Arc::new(Mutex::new(Followed { query, deliver })),
    });
    let watcher = database.clone();
    on_cleanup(move || watcher.send(move |worker| worker.forget(id)));

    if let Some(answer) = first.wait(|answer| later.send(answer)) {
        take(answer);
    }
}
