//! A query on one table.

use crate::condition::Condition;
use crate::ddl::DELETED_AT;
use crate::quote::push_quoted;
use crate::statement::Statement;

const TYPICAL_LENGTH: usize = 160;

/// A column by which the rows are sorted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    pub column: &'static str,
    pub is_descending: bool,
}

/// A query on one table, which skips the deleted rows.
#[derive(Clone, Debug, PartialEq)]
pub struct Query<P> {
    pub condition: Option<Condition<P>>,
    pub order: Vec<Order>,
}

impl<P> Default for Query<P> {
    fn default() -> Self {
        Self {
            condition: None,
            order: Vec::new(),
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

    /// Writes the query as SQL. `columns` is SQL too: a list of quoted names, or an expression.
    pub fn into_statement(self, table: &str, columns: &str) -> Statement<P> {
        let mut sql = String::with_capacity(columns.len() + TYPICAL_LENGTH);
        let mut params = Vec::new();
        sql.push_str("SELECT ");
        sql.push_str(columns);
        sql.push_str(" FROM ");
        push_quoted(&mut sql, table);
        write_condition(self.condition, &mut sql, &mut params);
        write_order(&self.order, &mut sql);
        Statement { sql, params }
    }
}

fn write_condition<P>(condition: Option<Condition<P>>, sql: &mut String, params: &mut Vec<P>) {
    sql.push_str(" WHERE ");
    push_quoted(sql, DELETED_AT);
    sql.push_str(" IS NULL");
    if let Some(condition) = condition {
        sql.push_str(" AND ");
        condition.write(sql, params);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::condition::Comparison;

    #[test]
    fn a_query_filters_and_sorts() {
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
        };
        let statement = query.into_statement("tasks", "\"id\"");
        let expected = "SELECT \"id\" FROM \"tasks\" WHERE \"deleted_at\" IS NULL AND \"is_open\" = ? \
                        ORDER BY \"title\" DESC, \"id\"";
        assert_eq!(statement.sql, expected);
        assert_eq!(statement.params, [1]);
    }
}
