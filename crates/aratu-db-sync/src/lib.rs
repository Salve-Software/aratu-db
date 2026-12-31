//! Sends what an app wrote to a server, and fetches what changed there. `aratu-db` has the typed API on top of it.

#![forbid(unsafe_code)]

mod account;
mod answer;
mod base64;
mod client;
mod discarded;
mod engine;
mod error;
mod give_up;
mod inbox;
mod json;
mod meeting;
mod merge;
mod outbox;
mod plan;
mod queue;
mod remote;
mod rest;
mod row;
mod rule;
mod server;
mod session;
mod setup;
mod state;
mod table;
mod test_server;
mod together;
mod when;

pub use account::{OAuth2, SignIn, Tokens};
pub use client::{Call, Client};
pub use discarded::{DISCARDED, as_json};
pub use engine::Ended;
pub use error::SyncError;
pub use json::Dates;
pub use plan::TablePlan;
pub use remote::{Answer, Current, Remote};
pub use rest::{Rest, is_date};
pub use row::{Change, Fetched, Outgoing, Page, ServerRow};
pub use rule::{Rule, Side};
pub use server::{Preparation, Server, SyncedTable, Syncing};
pub use session::Report;
pub use setup::BEFORE;
pub use test_server::TestServer;
pub use when::When;

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}
