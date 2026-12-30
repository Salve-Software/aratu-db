//! Keyset pagination: finds the rows after a given one by its values, and not by counting rows.

use crate::condition::{Comparison, Condition};

/// The value of a row in a column of the order. `None` is `NULL`, which SQLite sorts before all values.
#[derive(Clone, Debug)]
pub struct Position<P> {
    pub column: &'static str,
    pub is_descending: bool,
    pub is_nullable: bool,
    pub value: Option<P>,
}

/// Returns the conditions for the rows after `position`, whose last column is the primary key. Each one is a range of an
/// index. Read them in order, and stop when there are enough rows.
pub fn ranges_after<P: Clone>(position: &[Position<P>]) -> Vec<Condition<P>> {
    if let Some(range) = tuple_after(position) {
        return vec![range];
    }
    let Some((first, others)) = position.split_first() else {
        return Vec::new();
    };
    let mut ranges = vec![range_from(first, others)];
    match (&first.value, first.is_descending) {
        (Some(_), true) if first.is_nullable => ranges.push(Condition::IsNull(first.column)),
        (None, false) => ranges.push(Condition::IsNotNull(first.column)),
        _ => {}
    }
    ranges
}

// SQLite seeks a tuple in one step, even if many rows have the same first value.
fn tuple_after<P: Clone>(position: &[Position<P>]) -> Option<Condition<P>> {
    let is_descending = position.first()?.is_descending;
    let fits = |one: &Position<P>| !one.is_nullable && one.is_descending == is_descending;
    if !position.iter().all(fits) {
        return None;
    }
    let columns = position.iter().map(|one| one.column).collect();
    let values: Option<_> = position.iter().map(|one| one.value.clone()).collect();
    let comparison = position.first()?.beyond();
    Some(Condition::CompareTuple(columns, comparison, values?))
}

// SQLite only seeks the first condition, so it has to be a plain comparison of the first column.
fn range_from<P: Clone>(first: &Position<P>, others: &[Position<P>]) -> Condition<P> {
    let mut further = Vec::new();
    let bound = match &first.value {
        Some(value) => {
            let beyond = Condition::Compare(first.column, first.beyond(), value.clone());
            further.push(beyond);
            Condition::Compare(first.column, first.at_or_beyond(), value.clone())
        }
        None => Condition::IsNull(first.column),
    };
    let after_others = after(others);
    further.extend(after_others.map(|after| first.is_same().and(after)));
    bound.and(Condition::Any(further))
}

fn after<P: Clone>(position: &[Position<P>]) -> Option<Condition<P>> {
    let (first, others) = position.split_first()?;
    let further = after(others).map(|after| first.is_same().and(after));
    match (first.is_beyond(), further) {
        (Some(beyond), Some(further)) => Some(beyond.or(further)),
        (beyond, further) => beyond.or(further),
    }
}

impl<P: Clone> Position<P> {
    fn beyond(&self) -> Comparison {
        if self.is_descending {
            Comparison::Less
        } else {
            Comparison::Greater
        }
    }

    fn at_or_beyond(&self) -> Comparison {
        if self.is_descending {
            Comparison::LessOrEqual
        } else {
            Comparison::GreaterOrEqual
        }
    }

    fn is_same(&self) -> Condition<P> {
        match &self.value {
            Some(value) => Condition::Compare(self.column, Comparison::Equal, value.clone()),
            None => Condition::IsNull(self.column),
        }
    }

    fn is_beyond(&self) -> Option<Condition<P>> {
        let Some(value) = &self.value else {
            return (!self.is_descending).then_some(Condition::IsNotNull(self.column));
        };
        let condition = Condition::Compare(self.column, self.beyond(), value.clone());
        Some(if self.is_descending && self.is_nullable {
            condition.or(Condition::IsNull(self.column))
        } else {
            condition
        })
    }
}
