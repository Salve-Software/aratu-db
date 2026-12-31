//! The SQL of a sync: the queue of what the server does not know yet, and the rows that come from it.

pub(crate) mod keys;
pub(crate) mod keys_of_tables;
pub(crate) mod queue;
pub(crate) mod replaced;
pub(crate) mod triggers;
pub(crate) mod upsert;
