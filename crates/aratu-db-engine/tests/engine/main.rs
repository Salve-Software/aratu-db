//! Uses the public API as an app does: on real files, in an app without a window.

mod app;
mod compatibility;
mod first_rows;
mod live;
mod on_change;
mod opening;
#[cfg(any(feature = "bundled", not(target_vendor = "apple")))]
mod reload;
mod rows;
mod statements;
#[cfg(target_vendor = "apple")]
mod taped;
