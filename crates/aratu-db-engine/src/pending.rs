use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use aratu::{MayBeIgnored, Reply};

use crate::Error;

/// The result of a statement, for who awaits it. A handler may end with it: the statement runs all the
/// same.
#[derive(Debug)]
pub struct Pending<T>(Reply<Result<T, Error>>);

impl<T> Pending<T> {
    pub(crate) fn new(reply: Reply<Result<T, Error>>) -> Self {
        Self(reply)
    }
}

impl<T> MayBeIgnored for Pending<T> {}

impl<T> Future for Pending<T> {
    type Output = Result<T, Error>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let result = Pin::new(&mut self.0).poll(context);
        result.map(|result| result.unwrap_or(Err(Error::Closed)))
    }
}
