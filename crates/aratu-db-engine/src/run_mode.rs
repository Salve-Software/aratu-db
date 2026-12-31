//! How the app runs, which decides what SQLite does with its file.

use aratu::Headless;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RunMode {
    Shipped,
    Development,
    Test,
}

impl RunMode {
    pub(crate) fn current() -> Self {
        if !cfg!(debug_assertions) {
            Self::Shipped
        } else if Headless::is_running() {
            Self::Test
        } else {
            Self::Development
        }
    }

    // `aratu run` has two copies of SQLite in one process. The first one to close would delete the `-wal` of the other.
    pub(crate) fn journal(self) -> &'static str {
        match self {
            Self::Development => "DELETE",
            Self::Shipped | Self::Test => "WAL",
        }
    }

    // A file for which nothing waits is only damaged if the power fails.
    pub(crate) fn synchronous(self) -> &'static str {
        match self {
            Self::Shipped => "NORMAL",
            Self::Development | Self::Test => "OFF",
        }
    }
}
