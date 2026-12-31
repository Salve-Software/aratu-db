//! A query on one table.

use std::fmt::Write;

use crate::condition::Condition;
use crate::ddl::DELETED_AT;
use crate::quote::push_quoted;
use crate::statement::Statement;
use crate::sync::replaced::ReplacedKeys;

const TYPICAL_LENGTH: usize = 160;

/// A column by which the rows are sorted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    pub column: &'static str,
    pub is_descending: bool,
}

/// A limit or an offset. A fixed one is written into the SQL, because SQLite prepares a statement again at every run if its
/// limit is a parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count<P> {
    Fixed(i64),
    Param(P),
}

impl<P> Count<P> {
    fn map<Q>(&self, change: &mut impl FnMut(&P) -> Q) -> Count<Q> {
        match self {
            Self::Fixed(count) => Count::Fixed(*count),
            Self::Param(param) => Count::Param(change(param)),
        }
    }

    fn write(self, sql: &mut String, params: &mut Vec<P>) {
        match self {
            Self::Fixed(count) => {
                let _ = write!(sql, "{count}");
            }
            Self::Param(param) => {
                sql.push('?');
                params.push(param);
            }
        }
    }
}

/// A query on one table, which skips the deleted rows.
#[derive(Clone, Debug, PartialEq)]
pub struct Query<P> {
    pub condition: Option<Condition<P>>,
    pub order: Vec<Order>,
    pub limit: Option<Count<P>>,
    pub offset: Option<Count<P>>,
    pub keys: ReplacedKeys,
}

impl<P> Default for Query<P> {
    fn default() -> Self {
        Self {
            condition: None,
            order: Vec::new(),
            limit: None,
            offset: None,
            keys: ReplacedKeys::default(),
        }
    }
}

impl<P> Query<P> {
    /// Adds a condition, which the rows have to meet besides those before.
    pub fn filter(&mut self, condition: Condition<P>) {
        self.condition = Some(match self.condition.take() {
            Some(before) => before.and(condition),
            None => condition,
        });
    }

    /// Ends the order with the primary key, in the direction of the column before it, so that no two rows are equal in it.
    pub fn end_order_with(&mut self, key: &'static str) {
        if self.order.iter().any(|order| order.column == key) {
            return;
        }
        let last = self.order.last();
        self.order.push(Order {
            column: key,
            is_descending: last.is_some_and(|last| last.is_descending),
        });
    }

    /// Returns the same query with the parameters that `change` returns.
    pub fn map<Q>(&self, change: &mut impl FnMut(&P) -> Q) -> Query<Q> {
        let condition = self.condition.as_ref();
        Query {
            condition: condition.map(|condition| condition.map(change)),
            order: self.order.clone(),
            limit: self.limit.as_ref().map(|limit| limit.map(change)),
            offset: self.offset.as_ref().map(|offset| offset.map(change)),
            keys: self.keys.clone(),
        }
    }

    /// Writes the query as SQL. `columns` is SQL too: a list of quoted names, or an expression.
    pub fn into_statement(self, table: &str, columns: &str) -> Statement<P> {
        let mut sql = String::with_capacity(columns.len() + TYPICAL_LENGTH);
        let mut params = Vec::new();
        sql.push_str("SELECT ");
        sql.push_str(columns);
        sql.push_str(" FROM ");
        push_quoted(&mut sql, table);
        write_condition(self.condition, &self.keys, &mut sql, &mut params);
        write_order(&self.order, &mut sql);
        match (self.limit, self.offset) {
            (None, None) => {}
            (limit, offset) => write_limit(limit, offset, &mut sql, &mut params),
        }
        Statement { sql, params }
    }
}

pub(crate) fn write_condition<P>(
    condition: Option<Condition<P>>,
    keys: &ReplacedKeys,
    sql: &mut String,
    params: &mut Vec<P>,
) {
    sql.push_str(" WHERE ");
    push_quoted(sql, DELETED_AT);
    sql.push_str(" IS NULL");
    if let Some(condition) = condition {
        sql.push_str(" AND ");
        condition.write(keys, sql, params);
    }
}

fn write_order(order: &[Order], sql: &mut String) {
    for (index, order) in order.iter().enumerate() {
        sql.push_str(if index == 0 { " ORDER BY " } else { ", " });
        push_quoted(sql, order.column);
        if order.is_descending {
            sql.push_str(" DESC");
        }
    }
}

// SQL has no `OFFSET` without a `LIMIT`, and a limit of -1 returns all rows.
fn write_limit<P>(
    limit: Option<Count<P>>,
    offset: Option<Count<P>>,
    sql: &mut String,
    params: &mut Vec<P>,
) {
    sql.push_str(" LIMIT ");
    limit.unwrap_or(Count::Fixed(-1)).write(sql, params);
    if let Some(offset) = offset {
        sql.push_str(" OFFSET ");
        offset.write(sql, params);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::condition::Comparison;

    #[test]
    fn parameters_have_the_order_of_their_placeholders() {
        let is_open = Condition::Compare("is_open", Comparison::Equal, 1);
        let query = Query {
            condition: Some(is_open),
            order: vec![
                Order {
                    column: "title",
                    is_descending: true,
                },
                Order {
                    column: "id",
                    is_descending: false,
                },
            ],
            limit: Some(Count::Param(2)),
            offset: Some(Count::Param(3)),
            keys: ReplacedKeys::default(),
        };
        let statement = query.into_statement("tasks", "\"id\"");
        let expected = "SELECT \"id\" FROM \"tasks\" WHERE \"deleted_at\" IS NULL AND \"is_open\" = ? \
                        ORDER BY \"title\" DESC, \"id\" LIMIT ? OFFSET ?";
        assert_eq!(statement.sql, expected);
        assert_eq!(statement.params, [1, 2, 3]);
    }

    #[test]
    fn an_order_ends_with_the_key_once() {
        let order = |column, is_descending| Order {
            column,
            is_descending,
        };
        let cases = [
            (vec![], vec![order("id", false)]),
            (
                vec![order("size", true)],
                vec![order("size", true), order("id", true)],
            ),
            (
                vec![order("id", false), order("size", true)],
                vec![order("id", false), order("size", true)],
            ),
        ];
        for (before, expected) in cases {
            let mut query = Query::<i32> {
                order: before,
                ..Query::default()
            };
            query.end_order_with("id");
            assert_eq!(query.order, expected);
        }
    }

    #[test]
    fn a_query_with_other_parameters_is_written_the_same() {
        let mut query = Query {
            limit: Some(Count::Param(2)),
            offset: Some(Count::Fixed(3)),
            ..Query::default()
        };
        query.filter(Condition::Compare("size", Comparison::Greater, 1));
        query.end_order_with("id");
        let other = query.map(&mut |param| param.to_string());
        let (one, other) = (
            query.into_statement("tasks", "1"),
            other.into_statement("tasks", "1"),
        );
        assert_eq!(one.sql, other.sql);
        assert_eq!(other.params, ["1", "2"]);
    }

    #[test]
    fn fixed_limits_are_written_into_the_sql() {
        let sql = |limit, offset| {
            let query = Query::<i32> {
                limit,
                offset,
                ..Query::default()
            };
            query.into_statement("tasks", "1").sql
        };
        assert!(sql(Some(Count::Fixed(5)), None).ends_with("IS NULL LIMIT 5"));
        assert!(sql(None, Some(Count::Fixed(5))).ends_with("IS NULL LIMIT -1 OFFSET 5"));
        assert!(sql(None, None).ends_with("IS NULL"));
    }
}
