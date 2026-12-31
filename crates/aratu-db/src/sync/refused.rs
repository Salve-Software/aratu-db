//! Mistakes in the declaration of a server that must not compile. The first example is correct.
//!
//! ```
//! # use aratu_db::{Moment, prelude::*}; use serde::Deserialize;
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "tasks")] struct Task { #[column(primary_key)] id: String, title: String, at: Moment }
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "lists")] struct List { #[column(primary_key)] id: i64, title: String }
//! let tasks = Rest::<Task>::at("/tasks").page_size(50).last_write_wins(Task::at);
//! let lists = Rest::<List>::at("/lists").server_wins().page_size(50);
//! let server = Server::at("https://api.example.com").table(tasks).table(lists);
//! let (task, list): (String, i64) = (new_key(), new_key());
//! ```
//!
//! A table that does not say who wins:
//! ```compile_fail,E0277
//! # use aratu_db::prelude::*; use serde::Deserialize;
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "tasks")] struct Task { #[column(primary_key)] id: String, title: String }
//! let server = Server::at("https://api.example.com").table(Rest::<Task>::at("/tasks"));
//! ```
//!
//! The later write by a column that is no date:
//! ```compile_fail,E0277
//! # use aratu_db::prelude::*; use serde::Deserialize;
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "tasks")] struct Task { #[column(primary_key)] id: String, title: String }
//! let tasks = Rest::<Task>::at("/tasks").last_write_wins(Task::title);
//! ```
//!
//! The later write by a column of another table:
//! ```compile_fail,E0308
//! # use aratu_db::{Moment, prelude::*}; use serde::Deserialize;
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "tasks")] struct Task { #[column(primary_key)] id: String, at: Moment }
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "lists")] struct List { #[column(primary_key)] id: String, at: Moment }
//! let tasks = Rest::<Task>::at("/tasks").last_write_wins(List::at);
//! ```
//!
//! A key that is neither a text nor a number:
//! ```compile_fail,E0277
//! # use aratu_db::prelude::*;
//! let key: bool = new_key();
//! ```
