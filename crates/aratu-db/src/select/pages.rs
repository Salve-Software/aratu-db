//! A query whose pages are loaded one after the other, for a list without an end.

use std::marker::PhantomData;

use aratu_db_core::{Condition, Count, Order, Query, Statement, ranges_after};
use aratu_db_engine::{PagedQuery, Pages, Params, SortedBy, Value};
use serde::de::DeserializeOwned;

use super::{Select, position};
use crate::advice::advise;
use crate::marker::WithoutLimit;
use crate::{Db, Operand, Table};

impl<T: Table, R: DeserializeOwned + Send + 'static, Extent: 'static> Select<T, R, Db, Extent> {
    /// Returns the rows as a signal like `live`, but only the first `page` of them, and more when the list comes to its end.
    ///
    /// ```no_run
    /// # use aratu_db::{Moment, prelude::*};
    /// # use serde::Deserialize;
    /// # #[derive(Clone, PartialEq, Deserialize, Table)]
    /// # #[table(name = "tasks", index = [updated_at])]
    /// # struct Task { #[column(primary_key)] id: i64, title: String, #[column(updated_at)] updated_at: Moment }
    /// # fn example(db: Db) {
    /// let tasks = db.select::<Task>().order_by(Task::updated_at.desc()).pages(30);
    /// if tasks.has_next_page() {
    ///     tasks.fetch_next_page();
    /// }
    /// # }
    /// ```
    ///
    /// A page should be about twice as tall as the screen. Give the table an index of the columns in the filter and the order.
    pub fn pages(self, page: u32) -> Pages<R>
    where
        Extent: WithoutLimit,
    {
        self.advise_on_pages();
        #[cfg(feature = "sync")]
        self.executor.note_read::<T>();
        let database = self.executor.database();
        let query = move || PagedSelect::with_current_values(&self);
        database.pages(page.max(1) as usize, query)
    }

    fn advise_on_pages(&self) {
        let mut query = self.query.clone();
        query.end_order_with(T::KEY.name);
        advise::<T>(self.executor, &query, &self.columns);
    }
}

impl Db {
    /// Returns pages like `Select::pages`, for a query that itself changes, such as its filter or its order. Another query
    /// begins again with its first page.
    pub fn pages_with<T, R, Extent>(
        self,
        page: u32,
        query: impl Fn() -> Select<T, R, Self, Extent> + 'static,
    ) -> Pages<R>
    where
        T: Table,
        R: DeserializeOwned + Send + 'static,
        Extent: WithoutLimit + 'static,
    {
        #[cfg(feature = "sync")]
        self.note_read::<T>();
        self.database().pages(page.max(1) as usize, move || {
            let select = query();
            select.advise_on_pages();
            PagedSelect::with_current_values(&select)
        })
    }
}

struct PagedSelect<T> {
    query: Query<Value>,
    columns: String,
    order: Vec<SortedBy>,
    table: PhantomData<fn() -> T>,
}

impl<T> PartialEq for PagedSelect<T> {
    fn eq(&self, other: &Self) -> bool {
        self.query == other.query && self.columns == other.columns
    }
}

impl<T: Table> PagedSelect<T> {
    fn with_current_values<R, Executor, Extent>(select: &Select<T, R, Executor, Extent>) -> Self {
        let mut query = select.query.map(&mut Operand::get);
        query.end_order_with(T::KEY.name);
        let mut columns = select.columns.to_string();
        let order = query.order.iter().map(|order| SortedBy {
            column: place_in(&mut columns, order),
            is_descending: order.is_descending,
        });
        Self {
            order: order.collect(),
            query,
            columns,
            table: PhantomData,
        }
    }

    fn statement(&self, range: Option<Condition<Value>>, limit: Option<usize>) -> (String, Params) {
        let mut query = self.query.clone();
        if let Some(range) = range {
            query.filter(range);
        }
        query.limit = limit.map(|limit| Count::Fixed(limit as i64));
        let Statement { sql, params } = query.into_statement(T::NAME, &self.columns);
        (sql, params.into())
    }
}

// A row that lacks a column of the order gets it at its end, where its type does not see it.
fn place_in(columns: &mut String, order: &Order) -> usize {
    let name = format!("\"{}\"", order.column);
    let mut names = columns.split(", ");
    if let Some(place) = names.position(|known| known == name) {
        return place;
    }
    let count = columns.split(", ").count();
    columns.push_str(", ");
    columns.push_str(&name);
    count
}

impl<T: Table> PagedQuery for PagedSelect<T> {
    fn order(&self) -> &[SortedBy] {
        &self.order
    }

    fn first(&self, limit: Option<usize>) -> (String, Params) {
        self.statement(None, limit)
    }

    fn after(&self, end: &[Value], limit: usize) -> Vec<(String, Params)> {
        let order = self.query.order.iter().zip(end);
        let end = order.map(|(order, value)| position::<T, _>(order, value.clone(), |value| value));
        let ranges = ranges_after(&end.collect::<Vec<_>>()).into_iter();
        let statements = ranges.map(|range| self.statement(Some(range), Some(limit)));
        statements.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_column_of_the_order_that_a_row_lacks_is_at_its_end() {
        let order = |column| Order {
            column,
            is_descending: false,
        };
        let mut columns = "\"id\", \"title\"".to_owned();
        assert_eq!(place_in(&mut columns, &order("title")), 1);
        assert_eq!(columns, "\"id\", \"title\"");
        assert_eq!(place_in(&mut columns, &order("size")), 2);
        assert_eq!(place_in(&mut columns, &order("at")), 3);
        assert_eq!(place_in(&mut columns, &order("size")), 2);
        assert_eq!(columns, "\"id\", \"title\", \"size\", \"at\"");
    }
}
