//! Who is signed in.

use aratu_db_core::ColumnKind;
use aratu_db_sync::{SignIn, Tokens};

use crate::marker::ByUser;
use crate::sync::on_database::no_server;
use crate::{Db, Error, Field, IntoOperand, Operand, Value};

/// Who is signed in, to compare a column with: `Task::user_id.eq(db.user())`. No row is found while nobody is.
#[derive(Clone, Copy, Debug)]
pub struct CurrentUser(Db);

impl<V: Field> IntoOperand<V, ByUser> for CurrentUser {
    fn into_operand(self) -> Operand {
        Operand::read(move || match (V::KIND, self.0.user_id()) {
            (_, None) => Value::Null,
            (ColumnKind::Integer, Some(user)) => {
                user.parse::<i64>().map_or(Value::Null, Value::from)
            }
            (_, Some(user)) => user.into(),
        })
    }
}

impl Db {
    /// Keeps the tokens of a user who signed in, in the keychain or the key store of the phone, and syncs.
    pub fn sign_in(self, tokens: Tokens) {
        if let Some(syncing) = self.syncing() {
            syncing.sign_in(&tokens);
        }
    }

    /// Forgets the tokens. The rows stay, and so do the changes that wait: call `reset` if somebody else may sign in next.
    pub fn sign_out(self) {
        if let Some(syncing) = self.syncing() {
            syncing.sign_out();
        }
    }

    /// Returns whether somebody is signed in, or has to sign in again as the server no longer takes the tokens. Reactive.
    pub fn sign_in_state(self) -> SignIn {
        self.syncing()
            .map_or(SignIn::SignedOut, |syncing| syncing.sign_in_state())
    }

    /// Returns who is signed in, for a condition. A live query follows it.
    pub fn user(self) -> CurrentUser {
        CurrentUser(self)
    }

    /// Returns the name or the number of who is signed in, as `Tokens::user` got it. Reactive.
    pub fn user_id(self) -> Option<String> {
        self.syncing()?.user()
    }

    /// Deletes all rows of the app, the changes that wait and the tokens. The next session fetches everything again.
    pub async fn reset(self) -> Result<(), Error> {
        let syncing = self.syncing().ok_or_else(no_server)?;
        syncing.reset().await
    }
}
