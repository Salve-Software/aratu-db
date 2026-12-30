//! Compares `aratu-db` with SQL by hand, and measures the engine below both.
//!
//! `cargo run --release -p aratu-db-bench` measures times. With `cases` it lists the cases that `scripts/cost.py` counts,
//! and with the name of one and a number it does this one as often.

mod cases;
mod engine;
mod opening;
mod queries;
mod samples;
mod tasks;

use std::env;

use aratu::{Headless, column};

fn main() {
    let mut app = Headless::new(100.0, 100.0, 1.0, column);
    let arguments: Vec<String> = env::args().skip(1).collect();
    match &arguments[..] {
        [] => measure_times(&mut app),
        [case, rounds] => cases::run(&mut app, case, rounds.parse().expect("a number")),
        _ => cases::print_all(),
    }
}

fn measure_times(app: &mut Headless) {
    println!("{:44} {:>12} {:>12}", "median", "by hand", "aratu-db");
    engine::run(app);
    queries::run();
    opening::run();
}
