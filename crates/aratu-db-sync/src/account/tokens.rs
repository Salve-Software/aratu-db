use std::fmt;

use serde::{Deserialize, Serialize};

/// What a server gives to a user who signs in. It is kept in the keychain or the key store of the phone.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tokens {
    pub(crate) access: String,
    pub(crate) refresh: Option<String>,
    pub(crate) user: Option<String>,
}

impl fmt::Debug for Tokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tokens")
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

impl Tokens {
    pub fn new(access: impl Into<String>) -> Self {
        Self {
            access: access.into(),
            refresh: None,
            user: None,
        }
    }

    /// The token that gets another one, once the first no longer counts.
    pub fn refresh(mut self, refresh: impl Into<String>) -> Self {
        self.refresh = Some(refresh.into());
        self
    }

    /// Who the tokens belong to, for `db.user()`.
    pub fn user(mut self, user: impl ToString) -> Self {
        self.user = Some(user.to_string());
        self
    }

    pub(crate) fn read(stored: &str) -> Self {
        serde_json::from_str(stored).unwrap_or_else(|_| Self::new(stored))
    }

    pub(crate) fn write(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_not_printed() {
        let tokens = Tokens::new("secret-a").refresh("secret-b").user(7);
        let printed = format!("{tokens:?} {tokens:#?}");
        assert!(!printed.contains("secret"), "{printed}");
        assert!(printed.contains('7'));
    }

    #[test]
    fn tokens_come_back_as_they_were_kept() {
        let tokens = Tokens::new("a").refresh("b").user("ana");
        assert_eq!(Tokens::read(&tokens.write()), tokens);
        assert_eq!(Tokens::read("private"), Tokens::new("private"));
    }
}
