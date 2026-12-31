//! The rows of a list that are loaded, as the thread of the database knows them.

use std::marker::PhantomData;
use std::mem;
use std::ops::ControlFlow;

use rusqlite::Row;
use serde::de::DeserializeOwned;

use super::PagedQuery;
use crate::Error;
use crate::follow::Query;
use crate::position::{Position, SortedBy};
use crate::row::{self, Columns};
use crate::store::{RowsHasher, Store};

pub(super) enum News<T> {
    None,
    More(Vec<T>),
    All(Vec<T>),
}

pub(super) struct Loaded<T> {
    pub(super) rows: News<T>,
    pub(super) has_next: bool,
    pub(super) answered: u32,
    pub(super) starts: u32,
}

#[derive(Clone, Default)]
struct Rows {
    count: usize,
    end: Position,
    hasher: RowsHasher,
}

impl Rows {
    fn in_order(order: &[SortedBy]) -> Self {
        Self {
            end: Position::in_order(order),
            ..Self::default()
        }
    }

    fn add<T: DeserializeOwned>(
        &mut self,
        row: &Row<'_>,
        order: &[SortedBy],
        may_be_last: bool,
    ) -> Result<T, Error> {
        let value = row::read(row, Columns::InOrder)?;
        self.hasher.add(row)?;
        if may_be_last {
            self.end.note(row, order)?;
        }
        self.count += 1;
        Ok(value)
    }

    fn count_and_hash(&self) -> (usize, u64) {
        (self.count, self.hasher.finish())
    }
}

struct Found<T> {
    rows: Vec<T>,
    loaded: Rows,
    has_next: bool,
}

struct Extent {
    page: usize,
    wanted: usize,
    asked: u32,
    answered: u32,
    starts: u32,
    is_at_start: bool,
    is_known: bool,
    loaded: Rows,
    has_next: bool,
}

impl Extent {
    fn of_first_page(page: usize) -> Self {
        Self {
            page,
            wanted: page,
            asked: 0,
            answered: 0,
            starts: 0,
            is_at_start: true,
            is_known: false,
            loaded: Rows::default(),
            has_next: false,
        }
    }

    fn read<T: DeserializeOwned>(
        &mut self,
        query: &impl PagedQuery,
        store: &mut Store,
        has_changed: bool,
    ) -> Result<Option<Loaded<T>>, Error> {
        let (had_next, is_asked) = (self.has_next, self.asked != self.answered);
        if self.is_known && !has_changed && !is_asked {
            return Ok(None);
        }
        let was_known = mem::take(&mut self.is_known);
        let rows = if was_known && !has_changed {
            self.read_on(query, store)?
        } else {
            let before = was_known.then(|| self.loaded.count_and_hash());
            let rows = self.read_again(query, store)?;
            if before == Some(self.loaded.count_and_hash()) {
                News::None
            } else {
                News::All(rows)
            }
        };
        self.is_known = true;
        self.answered = self.asked;
        let is_news = is_asked || had_next != self.has_next || !matches!(rows, News::None);
        Ok(is_news.then_some(Loaded {
            rows,
            has_next: self.has_next,
            answered: self.answered,
            starts: self.starts,
        }))
    }

    // Which row will be the last is known beforehand if there is a next page. Only a list that ends notes the place of each.
    fn read_again<T: DeserializeOwned>(
        &mut self,
        query: &impl PagedQuery,
        store: &mut Store,
    ) -> Result<Vec<T>, Error> {
        let mut found = self.read_window(query, store, !self.has_next)?;
        if self.has_next && !found.has_next {
            found = self.read_window(query, store, true)?;
        }
        self.loaded = found.loaded;
        self.has_next = found.has_next;
        Ok(found.rows)
    }

    // At the start of a list its rows make room for new ones. Farther down the last one stays, so that no row is taken away
    // from under the eyes of the user, however many come before it.
    fn read_window<T: DeserializeOwned>(
        &self,
        query: &impl PagedQuery,
        store: &mut Store,
        may_end: bool,
    ) -> Result<Found<T>, Error> {
        let has_end = !self.is_at_start && self.loaded.count > 0;
        let end = has_end.then_some(&self.loaded.end);
        let limit = end.is_none().then_some(self.wanted + 1);
        let (sql, params) = query.first(limit);
        let mut found = Found {
            rows: Vec::with_capacity(self.wanted.max(self.loaded.count) + self.page),
            loaded: Rows::in_order(query.order()),
            has_next: false,
        };
        store.each_row(&sql, &params, |row| {
            let count = found.loaded.count;
            if count >= self.wanted {
                let is_past = |end: &Position| end.is_before(row, query.order());
                found.has_next = end.map_or(Ok(true), is_past)?;
            }
            if found.has_next {
                return Ok(ControlFlow::Break(()));
            }
            let may_be_last = may_end || count + 1 >= self.wanted;
            let value = found.loaded.add(row, query.order(), may_be_last)?;
            found.rows.push(value);
            Ok(ControlFlow::Continue(()))
        })?;
        Ok(found)
    }

    fn read_on<T: DeserializeOwned>(
        &mut self,
        query: &impl PagedQuery,
        store: &mut Store,
    ) -> Result<News<T>, Error> {
        let missing = self.wanted.saturating_sub(self.loaded.count);
        let mut rows = Vec::with_capacity(missing);
        let mut loaded = self.loaded.clone();
        let mut has_next = false;
        for (sql, params) in query.after(&self.loaded.end.values(), missing + 1) {
            store.each_row(&sql, &params, |row| {
                if rows.len() == missing {
                    has_next = true;
                    return Ok(ControlFlow::Break(()));
                }
                rows.push(loaded.add(row, query.order(), true)?);
                Ok(ControlFlow::Continue(()))
            })?;
            if has_next {
                break;
            }
        }
        self.loaded = loaded;
        self.has_next = has_next;
        let has_more = !rows.is_empty();
        Ok(if has_more {
            News::More(rows)
        } else {
            News::None
        })
    }
}

pub(super) struct Window<T, Q> {
    query: Option<Q>,
    extent: Extent,
    row: PhantomData<fn() -> T>,
}

impl<T, Q: PagedQuery> Window<T, Q> {
    pub(super) fn new(page: usize) -> Self {
        Self {
            query: None,
            extent: Extent::of_first_page(page),
            row: PhantomData,
        }
    }

    pub(super) fn start(&mut self, query: Q) {
        if self.query.as_ref() == Some(&query) {
            return;
        }
        self.query = Some(query);
        self.extent = Extent {
            asked: self.extent.asked,
            answered: self.extent.answered,
            starts: self.extent.starts + 1,
            is_at_start: self.extent.is_at_start,
            ..Extent::of_first_page(self.extent.page)
        };
    }

    pub(super) fn ask_for_next(&mut self) {
        self.extent.wanted = self.extent.loaded.count + self.extent.page;
        self.extent.asked += 1;
    }

    pub(super) fn set_at_start(&mut self, is_at_start: bool) {
        self.extent.is_at_start = is_at_start;
    }
}

impl<T: DeserializeOwned + Send + 'static, Q: PagedQuery> Query for Window<T, Q> {
    type Answer = Loaded<T>;

    fn sql(&self) -> String {
        let query = self.query.as_ref();
        query.map_or_else(String::new, |query| query.first(None).0)
    }

    fn read(&mut self, store: &mut Store, has_changed: bool) -> Result<Option<Loaded<T>>, Error> {
        let Some(query) = &self.query else {
            return Ok(None);
        };
        self.extent.read(query, store, has_changed)
    }
}
