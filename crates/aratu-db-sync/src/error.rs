use aratu_db_engine::Error;

/// Why a sync could not do its work.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SyncError {
    #[error("the server cannot be reached")]
    Unreachable,
    #[error("the server took too long to answer")]
    TimedOut,
    #[error("nobody is signed in")]
    SignedOut,
    #[error("the server answered {status}{}{message}", if message.is_empty() { "" } else { ": " })]
    Refused { status: u16, message: String },
    #[error("cannot read the answer of the server: {0}")]
    Answer(String),
    #[error("the request cannot be sent: {0}")]
    Request(String),
    #[error(transparent)]
    Database(#[from] Error),
}

impl SyncError {
    // A server answers 500 to all requests, or to one row that it has a problem with. All others are not about a row.
    pub(crate) fn ends_session(&self) -> bool {
        match self {
            Self::Refused { status: 401, .. } | Self::SignedOut | Self::Database(_) => true,
            error => error.is_for_now() && !error.may_be_about_one_row(),
        }
    }

    pub(crate) fn is_for_now(&self) -> bool {
        match self {
            Self::Unreachable | Self::TimedOut => true,
            Self::Refused { status, .. } => matches!(status, 408 | 425 | 429 | 500..=599),
            _ => false,
        }
    }

    pub(crate) fn may_be_about_one_row(&self) -> bool {
        let Self::Refused { status, .. } = self else {
            return false;
        };
        matches!(status, 500..=599) && !matches!(status, 502..=504)
    }

    pub(crate) fn status(&self) -> Option<u16> {
        match self {
            Self::Refused { status, .. } => Some(*status),
            _ => None,
        }
    }
}
