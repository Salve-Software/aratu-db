//! Keys for new rows.

use std::hash::{BuildHasher, RandomState};

use aratu::{Moment, from_outside};

use crate::Key;

const HIGHEST_OF_JSON: u128 = 1 << 53;

/// A key that `new_key` makes.
#[diagnostic::on_unimplemented(
    message = "`new_key` does not make a `{Self}`",
    label = "not a `String` or an `i64`",
    note = "use a `String`, or an `i64` if the keys of the server are numbers"
)]
pub trait NewKey: Key {
    #[doc(hidden)]
    fn made_of(now: Moment, random: u128) -> Self;
}

impl NewKey for String {
    fn made_of(now: Moment, random: u128) -> Self {
        let time = u128::from(now.unix_millis().max(0).unsigned_abs()) << 80;
        let (version, variant) = (0x7 << 76, 0b10 << 62);
        let random = random & !(u128::MAX << 76 | 0b11 << 62);
        let hex = format!("{:032x}", time | version | variant | random);
        let parts = [
            &hex[..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..],
        ];
        parts.join("-")
    }
}

impl NewKey for i64 {
    fn made_of(_: Moment, random: u128) -> Self {
        -1 - (random % HIGHEST_OF_JSON) as Self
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
    let halves = from_outside(|| [0, 1].map(|half: u8| RandomState::new().hash_one(half)));
    let random = u128::from(halves[0]) << 64 | u128::from(halves[1]);
    K::made_of(Moment::now(), random)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn a_text_is_a_uuid_of_the_seventh_version() {
        let now = Moment::from_unix_millis(0x017f_22e2_79b0);
        let random = 0xffff_ffff_ffff_fcc3_98c4_dc0c_0c07_398f;
        let key = String::made_of(now, random);
        assert_eq!(key, "017f22e2-79b0-7cc3-98c4-dc0c0c07398f");
    }

    #[test]
    fn later_keys_are_higher() {
        let key =
            |millis: i64, random: u128| String::made_of(Moment::from_unix_millis(millis), random);
        assert!(key(1_798_711_200_000, u128::MAX) < key(1_798_711_200_001, 0));
    }

    #[test]
    fn a_number_is_below_zero_and_exact_in_json() {
        let now = Moment::from_unix_millis(0);
        assert_eq!(i64::made_of(now, 0), -1);
        assert_eq!(i64::made_of(now, u128::MAX), -(1 << 53));
    }

    #[test]
    fn no_key_comes_twice() {
        let texts: BTreeSet<String> = (0..10_000).map(|_| new_key()).collect();
        let numbers: BTreeSet<i64> = (0..10_000).map(|_| new_key()).collect();
        assert_eq!((texts.len(), numbers.len()), (10_000, 10_000));
    }
}
