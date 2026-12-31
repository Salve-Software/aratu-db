//! Mistakes that must not compile. The first example is correct, so that it shows if the setup itself breaks.
//!
//! ```
//! # use aratu_db::{Moment, prelude::*}; use serde::{Deserialize, Serialize};
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "lists")] struct List { #[column(primary_key)] id: String }
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "tasks")] struct Task { #[column(primary_key)] id: String, title: String, notes: Option<String>, size: i64, at: Moment }
//! # fn queries(db: Db) {
//! db.select::<Task>().filter(Task::title.eq("Milk")).live();
//! db.select::<Task>().filter(Task::size.gt(3)).live();
//! db.select::<Task>().filter(Task::notes.is_null()).live();
//! db.select::<Task>().order_by(Task::title.asc()).pages(30);
//! db.pages_with(30, move || db.select::<Task>());
//! db.update::<Task>().set(Task::notes, "a").filter(Task::id.eq("a")).run();
//! db.delete::<Task>().filter(Task::id.eq("a")).run();
//! # }
//! ```
//!
//! A column that does not exist:
//! ```compile_fail,E0599
//! # use aratu_db::{Moment, prelude::*}; use serde::{Deserialize, Serialize};
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "tasks")] struct Task { #[column(primary_key)] id: String, title: String }
//! # fn queries(db: Db) {
//! db.select::<Task>().filter(Task::titel.eq("Milk")).live();
//! # }
//! ```
//!
//! Pages of a query that has a limit, as a page has a size of its own:
//! ```compile_fail,E0277
//! # use aratu_db::{Moment, prelude::*}; use serde::{Deserialize, Serialize};
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "tasks")] struct Task { #[column(primary_key)] id: String, title: String }
//! # fn queries(db: Db) {
//! db.select::<Task>().limit(100).pages(30);
//! # }
//! ```
//!
//! ```compile_fail,E0277
//! # use aratu_db::{Moment, prelude::*}; use serde::{Deserialize, Serialize};
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "tasks")] struct Task { #[column(primary_key)] id: String, title: String }
//! # fn queries(db: Db) {
//! db.pages_with(30, move || db.select::<Task>().limit(100));
//! # }
//! ```
//!
//! A value of another type:
//! ```compile_fail,E0277
//! # use aratu_db::{Moment, prelude::*}; use serde::{Deserialize, Serialize};
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "tasks")] struct Task { #[column(primary_key)] id: String, title: String }
//! # fn queries(db: Db) {
//! db.select::<Task>().filter(Task::title.eq(3)).live();
//! # }
//! ```
//!
//! A comparison with `NULL`, which SQL finds equal to nothing:
//! ```compile_fail,E0277
//! # use aratu_db::{Moment, prelude::*}; use serde::{Deserialize, Serialize};
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "tasks")] struct Task { #[column(primary_key)] id: String, notes: Option<String> }
//! # fn queries(db: Db) {
//! db.select::<Task>().filter(Task::notes.eq(None::<String>)).live();
//! # }
//! ```
//!
//! A column of another table:
//! ```compile_fail,E0308
//! # use aratu_db::{Moment, prelude::*}; use serde::{Deserialize, Serialize};
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "lists")] struct List { #[column(primary_key)] id: String }
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "tasks")] struct Task { #[column(primary_key)] id: String, title: String }
//! # fn queries(db: Db) {
//! db.select::<Task>().filter(List::id.eq("a")).live();
//! # }
//! ```
//!
//! An update or a deletion that does not say which rows it changes:
//! ```compile_fail,E0599
//! # use aratu_db::{Moment, prelude::*}; use serde::{Deserialize, Serialize};
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "tasks")] struct Task { #[column(primary_key)] id: String, title: String }
//! # fn queries(db: Db) {
//! db.update::<Task>().set(Task::title, "").run();
//! # }
//! ```
//!
//! ```compile_fail,E0599
//! # use aratu_db::{Moment, prelude::*}; use serde::{Deserialize, Serialize};
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "tasks")] struct Task { #[column(primary_key)] id: String, title: String }
//! # fn queries(db: Db) {
//! db.delete::<Task>().run();
//! # }
//! ```
//!
//! A reference with another type than the primary key:
//! ```compile_fail,E0277
//! # use aratu_db::{Moment, prelude::*}; use serde::{Deserialize, Serialize};
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "lists")] struct List { #[column(primary_key)] id: String }
//! #[derive(Clone, PartialEq, Deserialize, Table)]
//! #[table(name = "tasks")]
//! struct Task {
//!     #[column(primary_key)]
//!     id: String,
//!     #[column(references = List)]
//!     list_id: i64,
//! }
//! ```
//!
//! An optional primary key:
//! ```compile_fail,E0277
//! # use aratu_db::{Moment, prelude::*}; use serde::{Deserialize, Serialize};
//! #[derive(Clone, PartialEq, Deserialize, Table)]
//! #[table(name = "tasks")]
//! struct Task {
//!     #[column(primary_key)]
//!     id: Option<String>,
//! }
//! ```
//!
//! A default of another type:
//! ```compile_fail,E0277
//! # use aratu_db::{Moment, prelude::*}; use serde::{Deserialize, Serialize};
//! #[derive(Clone, PartialEq, Deserialize, Table)]
//! #[table(name = "tasks")]
//! struct Task {
//!     #[column(primary_key)]
//!     id: String,
//!     #[column(default = "no")]
//!     is_done: bool,
//! }
//! ```
//!
//! A row whose column has another type in the table:
//! ```compile_fail,E0308
//! # use aratu_db::{Moment, prelude::*}; use serde::{Deserialize, Serialize};
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "tasks")] struct Task { #[column(primary_key)] id: String, title: String }
//! #[derive(Deserialize, Row)]
//! #[row(of = Task)]
//! struct TaskTitle {
//!     title: i64,
//! }
//! ```
//!
//! Two tables with the same name:
//! ```compile_fail,E0080
//! # use aratu_db::{Moment, prelude::*}; use serde::{Deserialize, Serialize};
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "tasks")] struct List { #[column(primary_key)] id: String }
//! # #[derive(Clone, PartialEq, Deserialize, Table)] #[table(name = "tasks")] struct Task { #[column(primary_key)] id: String }
//! let tables = tables![List, Task];
//! ```
//!
//! The database on another thread:
//! ```compile_fail,E0277
//! # use aratu_db::prelude::*;
//! fn elsewhere(db: Db) {
//!     std::thread::spawn(move || db.database());
//! }
//! ```
