//! Keys for new rows.

use std::hash::{BuildHasher, RandomState};

use aratu::{Moment, from_outside};
use aratu_db_core::{new_number_key, new_text_key};

use crate::Key;

/// A key that `new_key` makes.
#[diagnostic::on_unimplemented(
    message = "`new_key` does not make a `{Self}`",
    label = "not a `String` or an `i64`",
    note = "use a `String`, or an `i64` if the keys of the server are numbers"
)]
pub trait NewKey: Key {
    #[doc(hidden)]
    fn made_of(now: Moment, random: [u64; 2]) -> Self;
}

impl NewKey for String {
    fn made_of(now: Moment, random: [u64; 2]) -> Self {
        new_text_key(now.unix_millis(), random)
    }
}

impl NewKey for i64 {
    fn made_of(_: Moment, random: [u64; 2]) -> Self {
        new_number_key(random)
    }
}

/// Returns a key for a new row, which no other phone makes. For a `String` it is a UUID, and later ones are higher. For an
/// `i64` it is below zero, so that a server can give another one that no row has.
///
/// ```no_run
/// # use aratu_db::prelude::*;
/// # use serde::Deserialize;
/// # #[derive(Clone, PartialEq, Deserialize, Table)]
/// # #[table(name = "tasks")]
/// # struct Task { #[column(primary_key)] id: String, title: String }
/// # fn example(db: Db) {
/// db.insert(Task { id: new_key(), title: "Milk".into() });
/// # }
/// ```
pub fn new_key<K: NewKey>() -> K {
    let random = from_outside(|| [0, 1].map(|half: u8| RandomState::new().hash_one(half)));
    K::made_of(Moment::now(), random)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn no_key_comes_twice() {
        let texts: BTreeSet<String> = (0..10_000).map(|_| new_key()).collect();
        let numbers: BTreeSet<i64> = (0..10_000).map(|_| new_key()).collect();
        assert_eq!((texts.len(), numbers.len()), (10_000, 10_000));
    }
}
