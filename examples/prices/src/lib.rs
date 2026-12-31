//! A price list that syncs with a server. `docs/GUIDE.md` builds it step by step.
//!
//! `cargo run -p prices` opens it in a window. Its server is the one of `react-native-salve-db`, in `packages/salve-db-server`
//! there: `npm run start:pglite`, with `REQUIRE_AUTH=true`.

mod editor;
mod list;
mod look;
mod product;
mod sign_in;
#[cfg(test)]
mod tests;

use std::time::Duration;

use aratu::prelude::*;
use aratu_db::{SignIn, sync_in_background};

use product::open_database;

aratu::main!(run);

pub fn run() -> Result<(), Error> {
    sync_in_background(Duration::from_hours(6), open_database);
    let config = Config {
        title: "Prices".into(),
        size: (420.0, 800.0),
        ..look::THEME.config()
    };
    aratu::run(config, app)
}

fn app() -> Element {
    set_theme(look::THEME);
    let db = open_database();
    let screen = move |state| match state {
        SignIn::SignedIn => list::screen(db),
        SignIn::SignedOut => sign_in::screen(db, "Sign in to see the prices."),
        SignIn::Expired => sign_in::screen(db, "Please sign in again."),
    };
    one_of(move || db.sign_in_state(), screen)
}
