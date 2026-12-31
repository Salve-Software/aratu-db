//! Syncs while nobody sees the app.

use std::rc::Rc;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use aratu::Scope;
use aratu::refresh::{on_refresh, refresh_every};

use crate::Db;

// The systems end an app that takes longer than 25 seconds, and the last request needs some of them.
const LONGEST: Duration = Duration::from_secs(18);

static INTERVAL: Mutex<Option<Duration>> = Mutex::new(None);

struct Opened(Scope);

impl Drop for Opened {
    fn drop(&mut self) {
        self.0.dispose();
    }
}

/// Syncs about this often while the app is closed, and when its server sends a message without a title. `open` opens the
/// database as the app does, or with a server that has fewer tables.
///
/// ```no_run
/// # use std::time::Duration;
/// # use aratu::{Config, Element, column};
/// # use aratu_db::{Moment, prelude::*, sync_in_background};
/// # use serde::Deserialize;
/// # #[derive(Clone, PartialEq, Deserialize, Table)]
/// # #[table(name = "tasks")]
/// # struct Task { #[column(primary_key)] id: String, title: String, #[column(updated_at)] updated_at: Moment }
/// fn open_database() -> Db {
///     let server = Server::at("https://api.example.com")
///         .table(Rest::<Task>::at("/tasks").last_write_wins(Task::updated_at));
///     Db::open_synced("tasks.db", tables![Task], server)
/// }
///
/// pub fn run() -> Result<(), aratu::Error> {
///     sync_in_background(Duration::from_hours(6), open_database);
///     aratu::run(Config::default(), app)
/// }
/// # fn app() -> Element { open_database(); column() }
/// ```
///
/// It belongs in `run`, before `aratu::run`. The system decides when it is time, by the battery and by how often the app is
/// used. An app that also tells its user of new rows calls `on_refresh` itself, with `Db::sync_for` in it.
pub fn sync_in_background(interval: Duration, open: impl Fn() -> Db + 'static) {
    *wanted_interval() = Some(interval);
    let open = Rc::new(open);
    on_refresh(move |_| work(Rc::clone(&open)));
}

fn wanted_interval() -> MutexGuard<'static, Option<Duration>> {
    INTERVAL.lock().unwrap_or_else(PoisonError::into_inner)
}

async fn work(open: Rc<impl Fn() -> Db>) {
    let (scope, db) = aratu::scope(|| open());
    let _opened = Opened(scope);
    let _ = db.sync_for(LONGEST).await;
}

pub(crate) fn begin() {
    let interval = *wanted_interval();
    if let Some(interval) = interval {
        refresh_every(interval);
    }
}
