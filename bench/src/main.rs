//! Measures the engine: `cargo run --release -p aratu-db-bench`.

mod engine;
mod samples;

use aratu::{Headless, column};

fn main() {
    let mut app = Headless::new(100.0, 100.0, 1.0, column);
    engine::run(&mut app);
}
