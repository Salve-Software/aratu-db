//! One session: it sends what waits, and then fetches what is new.

use std::cell::Cell;
use std::sync::Arc;
use std::time::Instant;

use aratu::{Moment, is_online, now, untrack};
use aratu_db_core::QUEUE;
use aratu_db_engine::{Database, Error, Transaction};

use crate::answer;
use crate::client::Client;
use crate::inbox::{self, Written};
use crate::meeting::Clock;
use crate::outbox::{self, Next};
use crate::plan::Plan;
use crate::queue::{self, Turn};
use crate::remote::Remote;
use crate::row::{Change, Outgoing, ServerRow};
use crate::state::{self, Kept};
use crate::together::together;
use crate::{SyncError, quote};

const MOST_TABLES_AT_ONCE: usize = 4;
const MOST_PROBLEMS_IN_A_ROW: u32 = 3;
const NOT_FOUND: u16 = 404;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Order {
    pub(crate) tables: Vec<usize>,
    pub(crate) fetches: bool,
    pub(crate) is_by_hand: bool,
    pub(crate) until: Option<Instant>,
}

/// What a session did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// How many changes the server took.
    pub sent: usize,
    /// How many changes the server refused. They stay in the queue, with the reason.
    pub refused: usize,
    /// How many rows are new here, or others than before.
    pub saved: usize,
    /// How many rows were deleted here, as the server had deleted them.
    pub deleted: usize,
    /// How many rows of the server do not fit into their table.
    pub unreadable: usize,
}

impl Report {
    fn add(&mut self, written: Written) {
        self.saved += written.saved;
        self.deleted += written.deleted;
        self.unreadable += written.unreadable;
    }
}

pub(crate) struct Source {
    pub(crate) remote: Box<dyn Remote>,
    pub(crate) page: u32,
}

pub(crate) struct Session<'a> {
    pub(crate) database: &'a Database,
    pub(crate) plan: &'a Arc<Plan>,
    pub(crate) sources: &'a [Source],
    pub(crate) client: &'a Client,
    pub(crate) order: Order,
    pub(crate) resets: &'a Cell<u32>,
    pub(crate) resets_before: u32,
}

enum Settled {
    Accepted(Outgoing, Option<ServerRow>),
    Gone(Outgoing, String),
    Refused { position: i64, reason: String },
    Problem { position: i64, reason: String },
}

struct Pushed {
    settled: Settled,
    problem_of_the_server: Option<SyncError>,
}

impl Settled {
    fn keep(self, tx: &mut Transaction<'_>, plan: &Plan, clock: Clock) -> Result<(), Error> {
        match self {
            Self::Accepted(sent, row) => accept(tx, plan, &sent, row, clock),
            Self::Gone(sent, reason) => answer::is_gone(tx, plan, &sent, &reason, clock),
            Self::Refused { position, reason } => {
                queue::refuse(tx, position, &reason, clock.now.unix_millis())
            }
            Self::Problem { position, reason } => queue::note_problem(tx, position, &reason),
        }
    }
}

// The server has the row, so its key is kept even if its values do not fit here, as with a name that has to be unique.
fn accept(
    tx: &mut Transaction<'_>,
    plan: &Plan,
    sent: &Outgoing,
    row: Option<ServerRow>,
    clock: Clock,
) -> Result<(), Error> {
    let only_key = row.as_ref().map(|row| ServerRow {
        key: row.key.clone(),
        values: Vec::new(),
    });
    tx.execute("SAVEPOINT answer", ())?;
    let result = match answer::accept(tx, plan, sent, row, clock) {
        Err(Error::Constraint(reason)) => {
            eprintln!("the answer of the server does not fit: {reason}");
            tx.execute("ROLLBACK TO answer", ())?;
            answer::accept(tx, plan, sent, only_key, clock)
        }
        result => result,
    };
    tx.execute("RELEASE answer", ())?;
    result
}

impl Session<'_> {
    pub(crate) async fn run(&self) -> Result<Report, SyncError> {
        let mut report = Report::default();
        self.send(&mut report).await?;
        if self.order.fetches {
            self.fetch(&mut report).await?;
        }
        Ok(report)
    }

    fn is_over(&self) -> bool {
        self.order.until.is_some_and(|until| now() >= until)
    }

    async fn transaction<R: Send + 'static>(
        &self,
        statements: impl FnOnce(&mut Transaction<'_>) -> Result<R, Error> + Send + 'static,
    ) -> Result<R, SyncError> {
        if self.resets.get() != self.resets_before {
            return Err(Error::Cancelled("the database was reset".to_owned()).into());
        }
        let work = move |tx: &mut Transaction<'_>| tx.without_telling(QUEUE, statements);
        Ok(self.database.transaction(work).await?)
    }

    fn clock(&self) -> Clock {
        Clock {
            now: Moment::now(),
            millis_ahead: self.client.millis_ahead(),
        }
    }

    async fn send(&self, report: &mut Report) -> Result<(), SyncError> {
        let names = self.order.tables.iter();
        let names = names.map(|table| quote(self.plan.tables[*table].name()));
        let first_round = Turn {
            names_in_sql: names.collect::<Vec<_>>().join(", "),
            began: Moment::now().unix_millis(),
            is_by_hand: self.order.is_by_hand,
            is_last_round: false,
        };
        let last_round = Turn {
            is_last_round: true,
            ..first_round.clone()
        };
        self.send_round(first_round, report).await?;
        self.send_round(last_round, report).await
    }

    // The answer to a request is kept in the same transaction in which the next one is read.
    async fn send_round(&self, turn: Turn, report: &mut Report) -> Result<(), SyncError> {
        let (mut after, mut settled) = (0, None);
        let (mut problem, mut problems_in_a_row) = (None, 0);
        loop {
            let (plan, turn) = (Arc::clone(self.plan), turn.clone());
            let (clock, is_over) = (self.clock(), problem.is_some() || self.is_over());
            let answered = settled.take();
            let next = self.transaction(move |tx| {
                match answered {
                    Some(settled) => Settled::keep(settled, tx, &plan, clock)?,
                    None => queue::remove_absent(tx)?,
                }
                if is_over {
                    return Ok(None);
                }
                outbox::next(tx, &plan, &turn, after, clock.now.unix_millis())
            });
            let Some(next) = next.await? else {
                return problem.map_or(Ok(()), Err);
            };
            after = next.after;
            let pushed = self.push(next, report).await?;
            settled = Some(pushed.settled);
            let is_fine = pushed.problem_of_the_server.is_none();
            problems_in_a_row = if is_fine { 0 } else { problems_in_a_row + 1 };
            problem = pushed.problem_of_the_server.filter(|error| {
                !error.may_be_about_one_row() || problems_in_a_row >= MOST_PROBLEMS_IN_A_ROW
            });
        }
    }

    async fn push(&self, next: Next, report: &mut Report) -> Result<Pushed, SyncError> {
        let sent = next.outgoing;
        let (remote, position) = (&self.sources[sent.table].remote, sent.position);
        let error = match remote.push(self.client, &sent).await {
            Ok(row) => {
                report.sent += 1;
                return Ok(Pushed {
                    settled: Settled::Accepted(sent, row),
                    problem_of_the_server: None,
                });
            }
            Err(error) => error,
        };
        let reason = error.to_string();
        if error.is_for_now() && !error.may_be_about_one_row() && untrack(is_online) {
            return Ok(Pushed {
                settled: Settled::Problem { position, reason },
                problem_of_the_server: Some(error),
            });
        }
        if error.ends_session() {
            return Err(error);
        }
        report.refused += 1;
        let is_gone = sent.change == Change::Update && error.status() == Some(NOT_FOUND);
        let settled = if is_gone {
            Settled::Gone(sent, reason)
        } else {
            Settled::Refused { position, reason }
        };
        Ok(Pushed {
            settled,
            problem_of_the_server: Some(error).filter(SyncError::is_for_now),
        })
    }

    async fn fetch(&self, report: &mut Report) -> Result<(), SyncError> {
        let tables = self.order.tables.iter();
        let fetched = tables.map(|table| self.fetch_table(*table));
        let mut failure = None;
        for fetched in together(MOST_TABLES_AT_ONCE, fetched).await {
            match fetched {
                Ok(written) => report.add(written),
                Err(error) => failure = Some(failure.unwrap_or(error)),
            }
        }
        failure.map_or(Ok(()), Err)
    }

    async fn fetch_table(&self, table: usize) -> Result<Written, SyncError> {
        let Source { remote, page } = &self.sources[table];
        let name = self.plan.tables[table].name();
        let kept = self.transaction(move |tx| state::read(tx, &Kept::Cursor(name)));
        let (mut cursor, mut all) = (kept.await?, Written::default());
        while !self.is_over() {
            let fetched = remote.pull(self.client, cursor.clone(), *page).await?;
            let next = fetched.cursor.clone();
            let has_more = fetched.has_more && next != cursor;
            if fetched.rows.is_empty() && next.is_none() {
                break;
            }
            let (plan, clock) = (Arc::clone(self.plan), self.clock());
            let write =
                move |tx: &mut Transaction<'_>| inbox::write_page(tx, &plan, table, fetched, clock);
            let written = self.transaction(write).await?;
            all.saved += written.saved;
            all.deleted += written.deleted;
            all.unreadable += written.unreadable;
            cursor = next.or(cursor);
            if !has_more {
                break;
            }
        }
        Ok(all)
    }
}
