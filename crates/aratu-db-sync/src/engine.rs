//! Runs the sessions of a database, one after the other.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::future::poll_fn;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Poll, Waker};
use std::time::Duration;

use aratu::{Moment, Reply, ReplySender, Signal, reply, signal, sleep, spawn};
use aratu_db_engine::Database;

use crate::SyncError;
use crate::client::Client;
use crate::plan::Plan;
use crate::queue::{self, Rest};
use crate::remote::Remote;
use crate::session::{Order, Report, Session, Source};
use crate::when::{Triggers, When};

type Outcome = Result<Report, SyncError>;

// The app and what it does in the background may be on two threads, and a change must not be sent by both.
static SYNCING: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
const PAUSE: Duration = Duration::from_millis(200);

/// How the last session ended.
#[derive(Clone, Debug, PartialEq)]
pub struct Ended {
    pub at: Moment,
    pub result: Outcome,
}

pub(crate) struct Engine {
    pub(crate) database: Database,
    pub(crate) plan: Arc<Plan>,
    pub(crate) client: Client,
    pub(crate) is_running: Signal<bool>,
    pub(crate) last: Signal<Option<Ended>>,
    pub(crate) synced_at: Signal<Option<Moment>>,
    asked_at: Vec<Cell<Option<Moment>>>,
    sources: Vec<Source>,
    file: PathBuf,
    next: RefCell<Option<Wanted>>,
    waker: RefCell<Option<Waker>>,
    resets: Cell<u32>,
    pub(crate) triggers: Triggers,
}

struct Wanted {
    order: Order,
    waiting: Vec<ReplySender<Outcome>>,
}

struct Turn<'a>(&'a PathBuf);

impl<'a> Turn<'a> {
    fn take(file: &'a PathBuf) -> Option<Self> {
        let mut syncing = SYNCING.lock().unwrap_or_else(PoisonError::into_inner);
        syncing.insert(file.clone()).then_some(Self(file))
    }

    async fn wait_for(file: &'a PathBuf) -> Self {
        loop {
            match Self::take(file) {
                Some(turn) => return turn,
                None => sleep(PAUSE).await,
            }
        }
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut syncing = SYNCING.lock().unwrap_or_else(PoisonError::into_inner);
        syncing.remove(self.0);
    }
}

impl Engine {
    pub(crate) fn start(
        database: Database,
        plan: Arc<Plan>,
        client: Client,
        sources: Vec<Source>,
        file: PathBuf,
        when: When,
    ) -> Rc<Self> {
        let asked_at = plan.tables.iter().map(|_| Cell::new(None)).collect();
        let engine = Rc::new(Self {
            database,
            plan,
            client,
            is_running: signal(false),
            last: signal(None),
            synced_at: signal(None),
            sources,
            file,
            next: RefCell::new(None),
            waker: RefCell::new(None),
            asked_at,
            resets: Cell::new(0),
            triggers: Triggers::new(when),
        });
        spawn(run_sessions(Rc::downgrade(&engine)));
        engine
    }

    pub(crate) fn order_for_all(&self, is_by_hand: bool) -> Order {
        Order {
            tables: (0..self.sources.len()).collect(),
            fetches: true,
            is_by_hand,
            until: None,
        }
    }

    pub(crate) fn source(&self, table: usize) -> &dyn Remote {
        &*self.sources[table].remote
    }

    pub(crate) fn is_asked_to_fetch(&self, table: usize) -> bool {
        let next = self.next.borrow();
        let next = next.as_ref().filter(|wanted| wanted.order.fetches);
        next.is_some_and(|wanted| wanted.order.tables.contains(&table))
    }

    fn is_signed_out(&self) -> bool {
        let account = self.client.account();
        account.is_some_and(|account| account.token().is_none())
    }

    pub(crate) fn asked_at(&self, table: usize) -> Option<Moment> {
        self.asked_at[table].get()
    }

    pub(crate) fn forget_sessions(&self) {
        self.resets.set(self.resets.get() + 1);
        self.asked_at.iter().for_each(|asked| asked.set(None));
        self.synced_at.set(None);
        self.last.set(None);
    }

    pub(crate) fn ask(&self, order: Order) -> Reply<Outcome> {
        let (sender, outcome) = reply();
        if !order.is_by_hand && self.is_signed_out() {
            sender.send(Err(SyncError::SignedOut));
            return outcome;
        }
        let mut next = self.next.borrow_mut();
        match next.as_mut() {
            Some(wanted) => {
                wanted.order.add(order);
                wanted.waiting.push(sender);
            }
            None => {
                *next = Some(Wanted {
                    order,
                    waiting: vec![sender],
                });
            }
        }
        if let Some(waker) = self.waker.take() {
            waker.wake();
        }
        outcome
    }

    async fn run(&self, order: Order) -> Outcome {
        let _turn = Turn::wait_for(&self.file).await;
        let is_whole = order.fetches && order.tables.len() == self.sources.len();
        if order.fetches {
            let tables = order.tables.iter();
            tables.for_each(|table| self.asked_at[*table].set(Some(Moment::now())));
        }
        let resets = self.resets.get();
        let session = Session {
            database: &self.database,
            plan: &self.plan,
            sources: &self.sources,
            client: &self.client,
            order,
            resets: &self.resets,
            resets_before: resets,
        };
        self.is_running.set(true);
        let result = session.run().await;
        if self.resets.get() == resets {
            self.keep(result.clone(), is_whole);
        }
        self.is_running.set(false);
        result
    }

    fn keep(&self, result: Outcome, is_whole: bool) {
        let at = Moment::now();
        if is_whole && result.is_ok() {
            self.synced_at.set(Some(at));
        }
        self.last.set(Some(Ended { at, result }));
    }

    async fn rest(&self) -> Option<Rest> {
        self.database.transaction(queue::rest).await.ok()
    }
}

impl Order {
    fn add(&mut self, other: Self) {
        let new = other.tables.into_iter();
        let new: Vec<_> = new.filter(|table| !self.tables.contains(table)).collect();
        self.tables.extend(new);
        self.tables.sort_unstable();
        self.fetches |= other.fetches;
        self.is_by_hand |= other.is_by_hand;
        self.until = self.until.into_iter().chain(other.until).max();
    }
}

async fn run_sessions(engine: Weak<Engine>) {
    while let Some(wanted) = next_order(&engine).await {
        let Some(running) = engine.upgrade() else {
            return;
        };
        let outcome = running.run(wanted.order).await;
        let is_reached = !outcome.as_ref().is_err_and(SyncError::is_for_now);
        if let Some(rest) = running.rest().await {
            let triggers = &running.triggers;
            triggers.send_the_rest(&engine, rest, is_reached);
        }
        for sender in wanted.waiting {
            sender.send(outcome.clone());
        }
    }
}

async fn next_order(engine: &Weak<Engine>) -> Option<Wanted> {
    poll_fn(|cx| {
        let Some(engine) = engine.upgrade() else {
            return Poll::Ready(None);
        };
        if let Some(wanted) = engine.next.take() {
            return Poll::Ready(Some(wanted));
        }
        engine.waker.replace(Some(cx.waker().clone()));
        Poll::Pending
    })
    .await
}
