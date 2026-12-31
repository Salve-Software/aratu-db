//! Lets the Studio look into the database of an app while the app is developed. A release build has nothing of this crate.

#![forbid(unsafe_code)]
#![cfg(debug_assertions)]

mod agent;
mod columns;
mod command;
mod shown;
mod typed;

pub use agent::start;
