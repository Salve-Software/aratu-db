//! Compares `aratu-db` with SQL by hand, and measures the engine below both: `cargo run --release -p aratu-db-bench`.

mod engine;
mod opening;
mod queries;
mod samples;

use aratu::{Headless, column};

fn main() {
    let mut app = Headless::new(100.0, 100.0, 1.0, column);
    println!("{:44} {:>12} {:>12}", "median", "by hand", "aratu-db");
    engine::run(&mut app);
    queries::run();
    opening::run();
}
