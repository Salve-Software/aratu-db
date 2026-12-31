//! Compares `aratu-db` with SQL by hand, and measures the engine below both.
//!
//! `cargo run --release -p aratu-db-bench` measures times, and with the name of a part, as `queries`, only those of this part.
//! With `cases` it lists the cases that `scripts/cost.py` counts, and with the name of one and a number it does this one as
//! often.

mod cases;
mod engine;
mod imports;
mod indexes;
mod opening;
mod pages;
mod queries;
mod samples;
mod sizes;
mod sync;
mod tasks;

use std::env;

use aratu::{Headless, column};

const PARTS: [Part; 8] = [
    Part("engine", engine::run),
    Part("queries", |_| queries::run()),
    Part("pages", pages::run),
    Part("imports", imports::run),
    Part("opening", |_| opening::run()),
    Part("sizes", sizes::run),
    Part("indexes", indexes::run),
    Part("sync", sync::run),
];

struct Part(&'static str, fn(&mut Headless));

fn main() {
    let mut app = Headless::new(100.0, 100.0, 1.0, column);
    let arguments: Vec<String> = env::args().skip(1).collect();
    match &arguments[..] {
        [] => measure_times(&mut app, ""),
        [list] if list == "cases" => cases::print_all(),
        [part] => measure_times(&mut app, part),
        [case, rounds, ..] => cases::run(&mut app, case, rounds.parse().expect("a number")),
    }
}

fn measure_times(app: &mut Headless, wanted: &str) {
    println!("{:44} {:>12} {:>12}", "median", "by hand", "aratu-db");
    let parts = PARTS.iter().filter(|Part(name, _)| name.contains(wanted));
    parts.for_each(|Part(_, measure)| measure(app));
}
