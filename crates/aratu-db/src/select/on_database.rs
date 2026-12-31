//! Queries of the UI thread. The database answers them from its own thread.

use std::sync::Arc;

use aratu::{Memo, memo};
use aratu_db_core::Statement;
use aratu_db_engine::{Live, Pending};
use serde::de::DeserializeOwned;

use super::Select;
use super::answer::Answer;
use crate::advice::advise;
use crate::operand::with_current_values;
use crate::{Db, Operand, Table};

impl<T: Table, R: DeserializeOwned + Send + 'static, Extent> Select<T, R, Db, Extent> {
    fn note_read(&self) {
        advise::<T>(self.executor, &self.query, &self.columns);
        #[cfg(feature = "sync")]
        self.executor.note_read::<T>();
    }

    /// Returns the rows as a signal, which `list_of` accepts. It follows the table and the signals of the query until its
    /// scope ends.
    pub fn live(self) -> Live<R> {
        self.note_read();
        let (db, statement) = self.into_statement();
        follow(db, statement)
    }

    /// Reads the rows once.
    pub fn all(self) -> Pending<Vec<R>> {
        self.note_read();
        let (db, statement) = self.into_statement();
        let Statement { sql, params } = with_current_values(statement);
        db.database().query_in_order(sql, params)
    }

    /// Reads the first row, if there is one.
    pub fn first(self) -> Answer<R, Option<R>> {
        Answer::new(self.limit(1).all(), |rows| rows.into_iter().next())
    }

    /// Counts the rows that meet the conditions, without the limit.
    pub fn count(self) -> Answer<i64, i64> {
        #[cfg(feature = "sync")]
        self.executor.note_read::<T>();
        let (db, statement) = self.into_count();
        let Statement { sql, params } = with_current_values(statement);
        Answer::new(db.query(sql, params), |counts| {
            counts.first().copied().unwrap_or_default()
        })
    }

    /// Counts like `count`, and follows the table and the signals of the query. It is `None` until the rows are counted, which
    /// a text shows as nothing.
    pub fn live_count(self) -> Memo<Option<i64>> {
        #[cfg(feature = "sync")]
        self.executor.note_read::<T>();
        let (db, statement) = self.into_count();
        let counts = follow(db, statement);
        memo(move || counts.with(|counts| counts.first().copied()))
    }
}

impl Db {
    /// Returns rows like `Select::live`, for a query that itself changes, such as its filter or its order. The closure reads
    /// signals. The old rows stay until the new ones are read.
    ///
    /// ```no_run
    /// # use aratu::Signal;
    /// # use aratu_db::{Live, Moment, prelude::*};
    /// # use serde::Deserialize;
    /// # #[derive(Clone, PartialEq, Deserialize, Table)]
    /// # #[table(name = "tasks", index = [updated_at])]
    /// # struct Task { #[column(primary_key)] id: i64, title: String, #[column(updated_at)] updated_at: Moment }
    /// fn tasks(db: Db, is_by_title: Signal<bool>) -> Live<Task> {
    ///     db.live_with(move || {
    ///         let tasks = db.select::<Task>();
    ///         if is_by_title.get() {
    ///             tasks.order_by(Task::title.asc())
    ///         } else {
    ///             tasks.order_by(Task::updated_at.desc())
    ///         }
    ///     })
    /// }
    /// ```
    pub fn live_with<T, R, Extent>(
        self,
        query: impl Fn() -> Select<T, R, Self, Extent> + 'static,
    ) -> Live<R>
    where
        T: Table,
        R: DeserializeOwned + Send + 'static,
    {
        #[cfg(feature = "sync")]
        self.note_read::<T>();
        self.database().live_in_order(move || {
            let select = query();
            advise::<T>(self, &select.query, &select.columns);
            let (_, Statement { sql, params }) = select.into_statement();
            let params: Vec<_> = params.iter().map(Operand::get).collect();
            (sql, params)
        })
    }
}

fn follow<R: DeserializeOwned + Send + 'static>(db: Db, statement: Statement<Operand>) -> Live<R> {
    let Statement { sql, params } = statement;
    let sql = Arc::<str>::from(sql);
    db.database().live_in_order(move || {
        let params: Vec<_> = params.iter().map(Operand::get).collect();
        (Arc::clone(&sql), params)
    })
}
