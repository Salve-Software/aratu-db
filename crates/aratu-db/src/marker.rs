//! Tells apart the implementations of `IntoOperand`, `IntoList` and `IntoValue`, and the queries with a limit. The compiler infers
//! them.

#[derive(Debug)]
pub struct ByValue;
#[derive(Debug)]
pub struct ByReference;
#[derive(Debug)]
pub struct ByInnerValue;
#[derive(Debug)]
pub struct BySignal;
#[derive(Debug)]
pub struct ByMemo;
#[derive(Debug)]
pub struct ByClosure;
#[cfg(feature = "sync")]
#[derive(Debug)]
pub struct ByUser;

/// A query without a `limit` and an `offset`.
#[derive(Debug)]
pub struct Unlimited;

/// A query with a `limit` or an `offset`.
#[derive(Debug)]
pub struct Limited;

/// A query that can be read page by page.
#[diagnostic::on_unimplemented(
    message = "a query with a `limit` or an `offset` cannot be read page by page",
    label = "this query has a `limit` or an `offset`",
    note = "a page has a size of its own: `db.select::<Task>().order_by(Task::title.asc()).pages(30)`"
)]
pub trait WithoutLimit {}

impl WithoutLimit for Unlimited {}
