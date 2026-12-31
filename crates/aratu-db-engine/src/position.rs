//! Where a row is in the order of its query. Values are compared as SQLite sorts them.

use std::cmp::Ordering;

use rusqlite::Row;
use rusqlite::types::ValueRef;

use crate::{Error, Value};

/// A column by which a query is sorted, by its place in the row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SortedBy {
    pub column: usize,
    pub is_descending: bool,
}

// The bytes of a text are only looked at as such once the position becomes a parameter.
#[derive(Clone, Debug, Default, PartialEq)]
enum Noted {
    #[default]
    Null,
    Integer(i64),
    Real(f64),
    Text(Vec<u8>),
    Blob(Vec<u8>),
}

impl Noted {
    fn as_ref(&self) -> ValueRef<'_> {
        match self {
            Self::Null => ValueRef::Null,
            Self::Integer(number) => ValueRef::Integer(*number),
            Self::Real(number) => ValueRef::Real(*number),
            Self::Text(bytes) => ValueRef::Text(bytes),
            Self::Blob(bytes) => ValueRef::Blob(bytes),
        }
    }

    fn set(&mut self, value: ValueRef<'_>) {
        match (value, self) {
            (ValueRef::Text(bytes), Self::Text(known))
            | (ValueRef::Blob(bytes), Self::Blob(known)) => {
                known.clear();
                known.extend_from_slice(bytes);
            }
            (ValueRef::Null, noted) => *noted = Self::Null,
            (ValueRef::Integer(number), noted) => *noted = Self::Integer(number),
            (ValueRef::Real(number), noted) => *noted = Self::Real(number),
            (ValueRef::Text(bytes), noted) => *noted = Self::Text(bytes.to_vec()),
            (ValueRef::Blob(bytes), noted) => *noted = Self::Blob(bytes.to_vec()),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Position(Vec<Noted>);

impl Position {
    pub(crate) fn in_order(order: &[SortedBy]) -> Self {
        Self(vec![Noted::Null; order.len()])
    }

    pub(crate) fn note(&mut self, row: &Row<'_>, order: &[SortedBy]) -> Result<(), Error> {
        for (sorted, noted) in order.iter().zip(&mut self.0) {
            noted.set(row.get_ref(sorted.column)?);
        }
        Ok(())
    }

    pub(crate) fn is_before(&self, row: &Row<'_>, order: &[SortedBy]) -> Result<bool, Error> {
        for (sorted, noted) in order.iter().zip(&self.0) {
            let ordering = compare(row.get_ref(sorted.column)?, noted.as_ref());
            if ordering.is_ne() {
                return Ok(ordering.is_gt() != sorted.is_descending);
            }
        }
        Ok(false)
    }

    pub(crate) fn values(&self) -> Vec<Value> {
        let value = |noted: &Noted| match noted {
            Noted::Null => Value::Null,
            Noted::Integer(number) => Value::Integer(*number),
            Noted::Real(number) => Value::Real(*number),
            Noted::Text(bytes) => Value::Text(String::from_utf8_lossy(bytes).into_owned()),
            Noted::Blob(bytes) => Value::Blob(bytes.clone()),
        };
        self.0.iter().map(value).collect()
    }
}

fn compare(one: ValueRef<'_>, other: ValueRef<'_>) -> Ordering {
    let numbers = |one: f64, other: f64| one.partial_cmp(&other).unwrap_or(Ordering::Equal);
    match (one, other) {
        (ValueRef::Integer(one), ValueRef::Integer(other)) => one.cmp(&other),
        (ValueRef::Integer(one), ValueRef::Real(other)) => numbers(one as f64, other),
        (ValueRef::Real(one), ValueRef::Integer(other)) => numbers(one, other as f64),
        (ValueRef::Real(one), ValueRef::Real(other)) => numbers(one, other),
        (ValueRef::Text(one), ValueRef::Text(other))
        | (ValueRef::Blob(one), ValueRef::Blob(other)) => one.cmp(other),
        (one, other) => rank(one).cmp(&rank(other)),
    }
}

fn rank(value: ValueRef<'_>) -> u8 {
    match value {
        ValueRef::Null => 0,
        ValueRef::Integer(_) | ValueRef::Real(_) => 1,
        ValueRef::Text(_) => 2,
        ValueRef::Blob(_) => 3,
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::{Connection, params_from_iter};

    use super::*;

    const ONE_COLUMN: SortedBy = SortedBy {
        column: 0,
        is_descending: false,
    };

    fn values() -> Vec<Value> {
        let numbers = [-3_i64, 0, 2, 10].map(Value::from);
        let fractions = [-0.0, 1.5, 2.0, 9.75, f64::MAX].map(Value::from);
        let texts = ["", "10", "9", "A", "a", "a ", "Ā", "\u{10FFFF}"].map(Value::from);
        let blobs = [vec![], vec![0_u8], vec![0, 1], vec![255]].map(Value::from);
        let all = [Value::Null].into_iter().chain(numbers).chain(fractions);
        all.chain(texts).chain(blobs).collect()
    }

    fn position_of(values: &[Value], order: &[SortedBy]) -> Position {
        let connection = Connection::open_in_memory().expect("a database");
        let places = vec!["?"; values.len()].join(", ");
        let mut statement = connection
            .prepare(&format!("SELECT {places}"))
            .expect("a query");
        let mut rows = statement.query(params_from_iter(values)).expect("rows");
        let mut position = Position::in_order(order);
        let row = rows.next().expect("a row").expect("a row");
        position.note(row, order).expect("values");
        position
    }

    #[test]
    fn values_are_compared_as_sqlite_sorts_them() {
        let connection = Connection::open_in_memory().expect("a database");
        let place = "(SELECT dense FROM (SELECT v, dense_rank() OVER (ORDER BY v) AS dense \
            FROM (SELECT ?1 AS v UNION ALL SELECT ?2)) WHERE v IS ?1 LIMIT 1)";
        let mut statement = connection
            .prepare(&format!("SELECT ?1, {place} > 1"))
            .expect("a query");
        for one in &values() {
            for other in &values() {
                let mut rows = statement.query([one, other]).expect("rows");
                let row = rows.next().expect("a row").expect("a row");
                let is_after_other: bool = row.get(1).expect("a number");
                let other = position_of(std::slice::from_ref(other), &[ONE_COLUMN]);
                let found = other.is_before(row, &[ONE_COLUMN]);
                assert_eq!(found, Ok(is_after_other), "{one:?} and {other:?}");
            }
        }
    }

    #[test]
    fn the_first_column_that_differs_decides() {
        let descending = SortedBy {
            column: 2,
            is_descending: true,
        };
        let order = [ONE_COLUMN, descending];
        let connection = Connection::open_in_memory().expect("a database");
        let mut statement = connection.prepare("SELECT 'b', 7, 2").expect("a query");
        let mut rows = statement.query([]).expect("rows");
        let row = rows.next().expect("a row").expect("a row");
        let is_before = |text: &str, number: i64| {
            let position = position_of(&[text.into(), Value::Null, number.into()], &order);
            position.is_before(row, &order)
        };
        assert_eq!(is_before("a", 1), Ok(true));
        assert_eq!(is_before("c", 3), Ok(false));
        assert_eq!(is_before("b", 3), Ok(true));
        assert_eq!(is_before("b", 1), Ok(false));
        assert_eq!(is_before("b", 2), Ok(false));
    }

    #[test]
    fn a_position_has_the_values_of_the_last_row() {
        let connection = Connection::open_in_memory().expect("a database");
        let mut statement = connection.prepare("SELECT 0, ?1, ?2").expect("a query");
        let order = [2, 1].map(|column| SortedBy {
            column,
            ..ONE_COLUMN
        });
        let mut position = Position::in_order(&order);
        for one in &values() {
            for other in &values() {
                let mut rows = statement.query([one, other]).expect("rows");
                let row = rows.next().expect("a row").expect("a row");
                position.note(row, &order).expect("values");
                assert_eq!(position.values(), [other.clone(), one.clone()]);
            }
        }
    }
}
