//! Uses the public API as an app does: on real files, in an app without a window.

mod app;
mod compatibility;
mod first_rows;
mod first_write;
mod live;
mod on_change;
mod opening;
mod pages;
mod reload;
mod replaced;
mod rows;
mod statements;
#[cfg(target_vendor = "apple")]
mod taped;
