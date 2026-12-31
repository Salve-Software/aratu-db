//! Shows the database of an app in the Studio of `react-native-salve-db`, a page in the browser, while the app is developed. A
//! release build has nothing of this crate.

#![forbid(unsafe_code)]
#![cfg(debug_assertions)]

mod agent;
mod command;
mod shown;
mod typed;

pub use agent::start;
