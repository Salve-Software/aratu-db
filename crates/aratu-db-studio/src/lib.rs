//! The Studio shows the database of an app in the browser, while the app is developed. The page asks and the app answers, and both
//! are connected to this program.

#![forbid(unsafe_code)]

mod page;
mod relay;
mod request;
mod socket;
mod studio;
mod wire;

pub use studio::{PORT, Reach, Studio};
