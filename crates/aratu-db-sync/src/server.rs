//! The server that a database syncs with, and what an app asks of the sync.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use aratu::{Moment, Reply, now};
use aratu_db_core::{KeysOfTables, TableSchema};
use aratu_db_engine::{Database, Error, Pending, Transaction, Value};

use crate::account::{Account, OAuth2, SignIn, Tokens};
use crate::client::Client;
use crate::engine::{Ended, Engine};
use crate::plan::{Plan, TablePlan};
use crate::remote::Remote;
use crate::session::{Order, Report, Source};
use crate::when::{Triggers, When};
use crate::{SyncError, give_up, queue, setup};

const TIMEOUT: Duration = Duration::from_secs(30);

/// A table, and what it is on the server.
pub struct SyncedTable {
    pub plan: TablePlan,
    pub remote: Box<dyn Remote>,
    /// How many rows are fetched at a time.
    pub page: u32,
}

/// The address of a server, the tokens for it, and the tables that sync with it.
pub struct Server {
    address: String,
    headers: Vec<(String, String)>,
    timeout: Duration,
    oauth: Option<OAuth2>,
    tables: Vec<SyncedTable>,
    when: When,
}

/// The sync of an open database.
#[derive(Clone)]
pub struct Syncing {
    engine: Rc<Engine>,
    keys: Arc<KeysOfTables>,
}

impl PartialEq for Syncing {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.engine, &other.engine)
    }
}

/// What has to be done in the transaction in which a file opens.
pub struct Preparation {
    plan: Arc<Plan>,
    phone: String,
}

impl Server {
    pub fn new(address: &str) -> Self {
        Self {
            address: address.to_owned(),
            headers: Vec::new(),
            timeout: TIMEOUT,
            oauth: None,
            tables: Vec::new(),
            when: When::default(),
        }
    }

    pub fn add_header(&mut self, name: &str, value: &str) {
        self.headers.push((name.to_owned(), value.to_owned()));
    }

    pub fn set_timeout(&mut self, longest: Duration) {
        self.timeout = longest;
    }

    pub fn set_credentials(&mut self, oauth: OAuth2) {
        self.oauth = Some(oauth);
    }

    pub fn set_when(&mut self, when: When) {
        self.when = when;
    }

    pub fn add_table(&mut self, mut table: SyncedTable) {
        table.remote.set_columns(&table.plan.columns);
        table.plan.replaces_keys = table.remote.replaces_keys();
        self.tables.push(table);
    }

    /// Begins to sync a database. `all` are the tables of the app, `name` that of the file, and `phone` a random text.
    pub fn start(
        self,
        database: Database,
        all: &[&'static TableSchema],
        name: &str,
        file: PathBuf,
        phone: String,
    ) -> (Syncing, Preparation) {
        let account = self.oauth.map(|oauth| Account::new(name, &file, oauth));
        let client = Client::new(self.address, self.headers, self.timeout, account);
        let mut tables = self.tables;
        put_parents_first(&mut tables);
        let (mut plans, mut sources) = (Vec::new(), Vec::new());
        for SyncedTable { plan, remote, page } in tables {
            plans.push(plan);
            sources.push(Source { remote, page });
        }
        let plan = Arc::new(Plan::new(all, plans));
        let preparation = Preparation {
            plan: Arc::clone(&plan),
            phone,
        };
        let keys = Arc::new(plan.keys_of_tables(all));
        let engine = Engine::start(database, plan, client, sources, file, self.when);
        (Syncing { engine, keys }, preparation)
    }
}

// So that the rows that others refer to are there first.
fn put_parents_first(tables: &mut Vec<SyncedTable>) {
    let mut sorted: Vec<SyncedTable> = Vec::with_capacity(tables.len());
    while !tables.is_empty() {
        let names: Vec<_> = tables.iter().map(|table| table.plan.schema.name).collect();
        let has_parents_here = |table: &SyncedTable| {
            let own = table.plan.schema;
            let mut parents = own.relations.iter().map(|relation| relation.parent);
            parents.any(|parent| parent != own.name && names.contains(&parent))
        };
        let next = tables.iter().position(|table| !has_parents_here(table));
        sorted.push(tables.remove(next.unwrap_or(0)));
    }
    *tables = sorted;
}

impl Preparation {
    /// Creates the queue and its triggers. `has_migrated` says whether the tables are others than when the file was last open.
    pub fn run(&self, tx: &mut Transaction<'_>, has_migrated: bool) -> Result<(), Error> {
        setup::prepare(tx, &self.plan, &self.phone, has_migrated)
    }
}

impl Syncing {
    /// Begins to sync when it is time for it. The tables have to be there by then.
    pub fn follow(&self) {
        Triggers::follow(&self.engine);
    }

    /// Sends and fetches all tables. The result comes with the end of the session.
    pub fn sync_all(&self) -> Reply<Result<Report, SyncError>> {
        self.engine.ask(self.engine.order_for_all(true))
    }

    /// Sends and fetches one table, or returns `None` if it does not sync.
    pub fn sync(&self, table: &str) -> Option<Reply<Result<Report, SyncError>>> {
        let tables = vec![self.engine.plan.position(table)?];
        Some(self.engine.ask(Order {
            tables,
            ..self.engine.order_for_all(true)
        }))
    }

    /// Sends and fetches as much as is possible in a time.
    pub fn sync_for(&self, longest: Duration) -> Reply<Result<Report, SyncError>> {
        self.engine.ask(Order {
            until: Some(now() + longest),
            ..self.engine.order_for_all(false)
        })
    }

    /// Fetches a table that a screen reads, if that was not done for a while.
    pub fn note_read(&self, table: &str) {
        let Some(place) = self.engine.plan.position(table) else {
            return;
        };
        let since_asked = self.engine.asked_at(place).map(Moment::elapsed);
        if self.engine.triggers.is_old(since_asked) && !self.engine.is_asked_to_fetch(place) {
            drop(self.engine.ask(Order {
                tables: vec![place],
                ..self.engine.order_for_all(false)
            }));
        }
    }

    /// Returns whether a session runs. Reactive.
    pub fn is_running(&self) -> bool {
        self.engine.is_running.get()
    }

    /// Returns how the last session ended. Reactive.
    pub fn last(&self) -> Option<Ended> {
        self.engine.last.get()
    }

    /// Returns when all tables were fetched for the last time. Reactive.
    pub fn synced_at(&self) -> Option<Moment> {
        self.engine.synced_at.get()
    }

    /// Tries at once what the server refused.
    pub fn retry(&self) -> Reply<Result<Report, SyncError>> {
        drop(self.engine.database.transaction(queue::forget_refusals));
        self.sync_all()
    }

    /// Forgets a change that waits, and takes the row as the server has it. A row that only the app has is deleted.
    pub async fn give_up(&self, table: &str, key: Value) -> Result<(), SyncError> {
        let Some(place) = self.engine.plan.position(table) else {
            return Ok(());
        };
        give_up::give_up(&self.engine, place, key).await
    }

    /// Deletes all rows of the app, what waits, and the tokens. The next session fetches everything again.
    pub fn reset(&self) -> Pending<()> {
        self.sign_out();
        self.engine.forget_sessions();
        let plan = Arc::clone(&self.engine.plan);
        self.engine
            .database
            .transaction(move |tx| setup::reset(tx, &plan))
    }

    /// Returns by which columns a row is found with a key that it had before.
    pub fn keys(&self) -> &Arc<KeysOfTables> {
        &self.keys
    }

    fn account(&self) -> Option<&Account> {
        self.engine.client.account()
    }

    /// Keeps the tokens of a user who signed in, and syncs.
    pub fn sign_in(&self, tokens: &Tokens) {
        if let Some(account) = self.account() {
            account.sign_in(tokens);
            drop(self.engine.ask(self.engine.order_for_all(false)));
        }
    }

    /// Forgets the tokens. The rows stay, and so does what waits.
    pub fn sign_out(&self) {
        if let Some(account) = self.account() {
            account.sign_out();
        }
    }

    /// Returns whether somebody is signed in. Reactive.
    pub fn sign_in_state(&self) -> SignIn {
        self.account().map_or(SignIn::SignedOut, Account::state)
    }

    /// Returns who is signed in. Reactive.
    pub fn user(&self) -> Option<String> {
        self.account().and_then(Account::user)
    }
}
