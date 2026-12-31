//! The tokens of a user: where they are kept, how they are sent, and how they are renewed.

mod renewal;
mod shared;
mod tokens;

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

use aratu::system::secret;
use aratu::{Reply, ReplySender, Signal, from_outside, reply, signal};

pub use renewal::OAuth2;
pub use tokens::Tokens;

use crate::SyncError;
use crate::client::Client;
use shared::{Shared, Stored};

type Waiting = Vec<ReplySender<Result<(), SyncError>>>;

/// Whether somebody is signed in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SignIn {
    #[default]
    SignedOut,
    SignedIn,
    /// The server no longer takes the tokens, so the user has to sign in again.
    Expired,
}

#[derive(Clone)]
pub(crate) struct Account(Rc<Kept>);

#[derive(Clone, Debug)]
pub(crate) struct Token {
    pub(crate) text: String,
    pub(crate) version: u64,
}

struct Kept {
    oauth: OAuth2,
    shared: Shared,
    known: Cell<u64>,
    stored: Signal<Option<String>>,
    user: Signal<Option<String>>,
    has_expired: Signal<bool>,
    waiting: RefCell<Option<Waiting>>,
}

// Whoever waits for a token goes on, also if the renewal ends with the session that began it.
struct Renewing<'a>(&'a Kept);

impl Drop for Renewing<'_> {
    fn drop(&mut self) {
        self.0.waiting.take();
    }
}

impl Account {
    pub(crate) fn new(name: &str, file: &Path, oauth: OAuth2) -> Self {
        let stored = secret(&format!("aratu_db.tokens.{name}"));
        let shared = Shared::of(file, stored.get_untracked());
        let Stored { version, tokens } = shared.get();
        let user = from_outside(|| {
            tokens
                .as_deref()
                .and_then(|tokens| Tokens::read(tokens).user)
        });
        Self(Rc::new(Kept {
            oauth,
            shared,
            known: Cell::new(version),
            stored,
            user: signal(user),
            has_expired: signal(false),
            waiting: RefCell::new(None),
        }))
    }

    fn tokens(&self) -> Option<Tokens> {
        let Stored { version, tokens } = self.0.shared.get();
        let read = tokens.as_deref().map(Tokens::read);
        if self.0.known.replace(version) != version {
            self.0.stored.set(tokens);
            self.0
                .user
                .set(read.as_ref().and_then(|tokens| tokens.user.clone()));
        }
        read
    }

    fn keep(&self, tokens: Option<&Tokens>) {
        let written = tokens.map(Tokens::write);
        self.0.known.set(self.0.shared.set(written.clone()));
        self.0.stored.set(written);
        self.0
            .user
            .set(tokens.and_then(|tokens| tokens.user.clone()));
    }

    pub(crate) fn token(&self) -> Option<Token> {
        let text = self.tokens()?.access;
        let version = self.0.known.get();
        Some(Token { text, version })
    }

    pub(crate) fn header(&self, token: &str) -> (String, String) {
        self.0.oauth.header_with(token)
    }

    pub(crate) fn sign_in(&self, tokens: &Tokens) {
        self.0.has_expired.set(false);
        self.keep(Some(tokens));
    }

    pub(crate) fn sign_out(&self) {
        self.0.has_expired.set(false);
        self.keep(None);
    }

    pub(crate) fn state(&self) -> SignIn {
        let has_tokens = self.0.stored.with(Option::is_some);
        match (self.0.has_expired.get(), has_tokens) {
            (true, _) => SignIn::Expired,
            (false, true) => SignIn::SignedIn,
            (false, false) => SignIn::SignedOut,
        }
    }

    pub(crate) fn user(&self) -> Option<String> {
        self.0.user.get()
    }

    pub(crate) async fn renew(&self, client: &Client, used: &Token) -> Result<(), SyncError> {
        let Some(token) = self.token() else {
            return Err(SyncError::SignedOut);
        };
        if token.version != used.version {
            return Ok(());
        }
        if let Some(renewed) = self.wait_for_another() {
            return renewed.await.unwrap_or(Err(SyncError::Unreachable));
        }
        self.0.waiting.replace(Some(Vec::new()));
        let guard = Renewing(&self.0);
        let result = self.ask_for_tokens(client).await;
        let waiting = self.0.waiting.take().unwrap_or_default();
        drop(guard);
        for sender in waiting {
            sender.send(result.clone());
        }
        result
    }

    fn wait_for_another(&self) -> Option<Reply<Result<(), SyncError>>> {
        let mut waiting = self.0.waiting.borrow_mut();
        let waiting = waiting.as_mut()?;
        let (sender, renewed) = reply();
        waiting.push(sender);
        Some(renewed)
    }

    async fn ask_for_tokens(&self, client: &Client) -> Result<(), SyncError> {
        let Some(known) = self.tokens() else {
            return Err(SyncError::SignedOut);
        };
        match self.0.oauth.renew(client, &known).await {
            Ok(tokens) => {
                self.keep(Some(&tokens));
                Ok(())
            }
            Err(error) if matches!(error.status(), Some(400 | 401 | 403)) => {
                self.keep(None);
                self.0.has_expired.set(true);
                Err(SyncError::SignedOut)
            }
            Err(error) => Err(error),
        }
    }

    pub(crate) fn without_tokens(&self, text: &str) -> String {
        let Some(tokens) = self.tokens() else {
            return text.to_owned();
        };
        let secrets = [Some(tokens.access), tokens.refresh];
        let secrets = secrets.iter().flatten().filter(|secret| !secret.is_empty());
        secrets.fold(text.to_owned(), |text, secret| {
            text.replace(secret.as_str(), "…")
        })
    }
}
