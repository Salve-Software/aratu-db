use rusqlite::ErrorCode;

/// Why the database refused something.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("cannot open the database: {0}")]
    Open(String),
    #[error("{0}")]
    Sql(String),
    #[error("{0}")]
    Constraint(String),
    #[error("cannot read a row: {0}")]
    Row(String),
    #[error("{0}")]
    Cancelled(String),
    #[error("what was run on the thread of the database panicked")]
    Panicked,
    #[error("the database is closed")]
    Closed,
}

impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        let message = error.to_string();
        match error.sqlite_error_code() {
            Some(ErrorCode::ConstraintViolation) => Self::Constraint(message),
            _ => Self::Sql(message),
        }
    }
}
