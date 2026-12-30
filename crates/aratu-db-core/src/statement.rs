use crate::condition::Condition;
use crate::query::write_condition;
use crate::quote::push_quoted;

const TYPICAL_LENGTH: usize = 160;

/// SQL with its parameters, in the order of their `?`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement<P> {
    pub sql: String,
    pub params: Vec<P>,
}

/// Writes an `UPDATE` of the rows that meet a condition. Deleted rows never change.
pub fn update<P>(
    table: &str,
    changes: Vec<(&'static str, P)>,
    condition: Option<Condition<P>>,
) -> Statement<P> {
    let mut sql = String::with_capacity(TYPICAL_LENGTH);
    let mut params = Vec::with_capacity(changes.len() + 1);
    sql.push_str("UPDATE ");
    push_quoted(&mut sql, table);
    for (index, (column, value)) in changes.into_iter().enumerate() {
        sql.push_str(if index == 0 { " SET " } else { ", " });
        push_quoted(&mut sql, column);
        sql.push_str(" = ?");
        params.push(value);
    }
    write_condition(condition, &mut sql, &mut params);
    Statement { sql, params }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::condition::Comparison;

    #[test]
    fn an_update_skips_deleted_rows() {
        let condition = Condition::Compare("id", Comparison::Equal, 3);
        let statement = update("tasks", vec![("title", 1), ("size", 2)], Some(condition));
        let expected = "UPDATE \"tasks\" SET \"title\" = ?, \"size\" = ? \
                        WHERE \"deleted_at\" IS NULL AND \"id\" = ?";
        assert_eq!(statement.sql, expected);
        assert_eq!(statement.params, [1, 2, 3]);
    }
}
