use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use aratu_db_engine::{Error, Pending};

/// The result of `first` or `count`, to be awaited.
#[derive(Debug)]
pub struct Answer<R, A> {
    rows: Pending<Vec<R>>,
    pick: fn(Vec<R>) -> A,
}

impl<R, A> Answer<R, A> {
    pub(super) fn new(rows: Pending<Vec<R>>, pick: fn(Vec<R>) -> A) -> Self {
        Self { rows, pick }
    }
}

impl<R, A> Future for Answer<R, A> {
    type Output = Result<A, Error>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let rows = Pin::new(&mut self.rows).poll(context);
        rows.map(|rows| rows.map(self.pick))
    }
}
