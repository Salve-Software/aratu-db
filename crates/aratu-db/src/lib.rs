//! Typed SQLite tables, live queries and a sync with a server, for apps made with Aratu.
//!
//! `Db::open` opens the tables of an app. With the feature `sync` there is also `Db::open_synced`, with `background` it syncs while
//! the app is closed, and with `studio` a browser shows the tables while the app is developed. All three are off at first.

#![forbid(unsafe_code)]

mod advice;
mod assigned;
mod column;
mod columns;
mod condition;
mod db;
mod delete;
mod field;
mod filtered;
mod infinite_list;
mod keys;
#[doc(hidden)]
pub mod macros;
mod marker;
mod new_key;
mod open;
mod operand;
mod order;
mod select;
#[cfg(feature = "sync")]
mod sync;
mod table;
mod transaction;
mod update;

#[cfg(doctest)]
#[doc = include_str!("../../../README.md")]
mod readme {}
#[cfg(doctest)]
mod refused;

pub use aratu::Moment;
pub use aratu_db_core::{Schema, Statement};
/// SQL by hand, with migrations: what `aratu::database` was, with the same names.
pub use aratu_db_engine as database;
pub use aratu_db_engine::{
    Changes, Database, Error, Live, LiveParams, Pages, Params, Pending, Value,
};
pub use aratu_db_macros::{ColumnEnum, Row, Table};
#[cfg(feature = "sync")]
pub use aratu_db_sync::{
    Call, Client, OAuth2, Report, SignIn, SyncError, TestServer, Tokens, When,
};
pub use assigned::IntoValue;
pub use column::Column;
pub use columns::Columns;
pub use condition::{Condition, and, or};
pub use db::Db;
pub use delete::UnfilteredDelete;
pub use field::{Clock, Field, Key, Listed};
pub use filtered::Filtered;
pub use infinite_list::infinite_list;
pub use marker::{Limited, Unlimited, WithoutLimit};
pub use new_key::{NewKey, new_key};
pub use operand::list::IntoList;
pub use operand::{IntoOperand, Operand};
pub use order::Order;
pub use select::Select;
pub use select::after::After;
pub use select::answer::Answer;
#[cfg(feature = "sync")]
pub use sync::Server;
#[cfg(feature = "sync")]
pub use sync::account::CurrentUser;
#[cfg(feature = "sync")]
pub use sync::adapter::{Adapter, Pulled, Pushed};
#[cfg(feature = "background")]
pub use sync::background::sync_in_background;
#[cfg(feature = "sync")]
pub use sync::discarded::{Discarded, Unreadable, Winner};
#[cfg(feature = "sync")]
pub use sync::on_database::Session;
#[cfg(feature = "sync")]
pub use sync::rest::Rest;
#[cfg(feature = "sync")]
pub use sync::synced::{IntoSynced, Synced};
#[cfg(feature = "sync")]
pub use sync::unsent::{ChangeKind, Unsent};
pub use table::{Row, Table};
pub use transaction::Transaction;
pub use update::{UnfilteredUpdate, Update};

/// What most files of an app import.
pub mod prelude {
    #[cfg(feature = "sync")]
    pub use crate::{Adapter, OAuth2, Rest, Server};
    pub use crate::{ColumnEnum, Db, Row, Table, infinite_list, new_key, tables};
}

/// Lists the tables of an app, for `Db::open`: `tables![Project, Task]`.
#[macro_export]
macro_rules! tables {
    ($($table:ty),+ $(,)?) => {
        const { $crate::Schema::new(&[$(<$table as $crate::Table>::SCHEMA),+]) }
    };
}
