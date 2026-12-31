//! Sends what an app wrote to a server, and fetches what changed there. `aratu-db` has the typed API on top of it.

#![forbid(unsafe_code)]

mod account;
mod base64;
mod client;
mod error;
mod json;
mod merge;
mod plan;
mod rule;

pub use account::{OAuth2, SignIn, Tokens};
pub use client::{Call, Client};
pub use error::SyncError;
pub use json::Dates;
pub use plan::TablePlan;
pub use rule::{Rule, Side};

fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}
