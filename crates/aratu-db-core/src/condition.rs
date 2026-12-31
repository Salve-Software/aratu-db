//! The conditions of a query, and how they are written as SQL.

use crate::quote::push_quoted;
use crate::sync::replaced::ReplacedKeys;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparison {
    Equal,
    NotEqual,
    Greater,
    GreaterOrEqual,
    Less,
    LessOrEqual,
    Like,
}

impl Comparison {
    fn operator(self) -> &'static str {
        match self {
            Self::Equal => " = ",
            Self::NotEqual => " <> ",
            Self::Greater => " > ",
            Self::GreaterOrEqual => " >= ",
            Self::Less => " < ",
            Self::LessOrEqual => " <= ",
            Self::Like => " LIKE ",
        }
    }
}

/// A condition on the rows of a table, with parameters of type `P`. The text of `Contains` has to escape `%`, `_` and `\`
/// with a `\`, and the list of `IsIn` is a JSON array.
#[derive(Clone, Debug, PartialEq)]
pub enum Condition<P> {
    Compare(&'static str, Comparison, P),
    CompareTuple(Vec<&'static str>, Comparison, Vec<P>),
    Contains(&'static str, P),
    IsIn(&'static str, P),
    IsNull(&'static str),
    IsNotNull(&'static str),
    All(Vec<Condition<P>>),
    Any(Vec<Condition<P>>),
    Not(Box<Condition<P>>),
}

impl<P> Condition<P> {
    pub fn and(self, other: Self) -> Self {
        match self {
            Self::All(mut conditions) => {
                conditions.push(other);
                Self::All(conditions)
            }
            first => Self::All(vec![first, other]),
        }
    }

    pub fn or(self, other: Self) -> Self {
        match self {
            Self::Any(mut conditions) => {
                conditions.push(other);
                Self::Any(conditions)
            }
            first => Self::Any(vec![first, other]),
        }
    }

    /// Returns the same condition with the parameters that `change` returns.
    pub fn map<Q>(&self, change: &mut impl FnMut(&P) -> Q) -> Condition<Q> {
        let mut all = |conditions: &[Self]| {
            let conditions = conditions.iter();
            conditions.map(|condition| condition.map(change)).collect()
        };
        match self {
            Self::All(conditions) => Condition::All(all(conditions)),
            Self::Any(conditions) => Condition::Any(all(conditions)),
            Self::Not(condition) => Condition::Not(Box::new(condition.map(change))),
            Self::Compare(column, comparison, param) => {
                Condition::Compare(column, *comparison, change(param))
            }
            Self::CompareTuple(columns, comparison, params) => {
                let params = params.iter().map(change).collect();
                Condition::CompareTuple(columns.clone(), *comparison, params)
            }
            Self::Contains(column, param) => Condition::Contains(column, change(param)),
            Self::IsIn(column, param) => Condition::IsIn(column, change(param)),
            Self::IsNull(column) => Condition::IsNull(column),
            Self::IsNotNull(column) => Condition::IsNotNull(column),
        }
    }

    /// Returns the columns in which a text is looked for. An index cannot find it, and can only be read as a whole.
    pub fn searched_columns(&self) -> Vec<&'static str> {
        match self {
            Self::Contains(column, _) | Self::Compare(column, Comparison::Like, _) => vec![column],
            Self::All(conditions) | Self::Any(conditions) => {
                let conditions = conditions.iter();
                conditions.flat_map(Self::searched_columns).collect()
            }
            Self::Not(condition) => condition.searched_columns(),
            _ => Vec::new(),
        }
    }

    // A list is a single parameter, so lists of any length share one prepared statement.
    pub(crate) fn write(self, keys: &ReplacedKeys, sql: &mut String, params: &mut Vec<P>) {
        match self {
            Self::Compare(column, comparison, param) => {
                push_quoted(sql, column);
                sql.push_str(comparison.operator());
                keys.push_value(sql, column);
                params.push(param);
            }
            Self::CompareTuple(columns, comparison, values) => {
                push_tuple(sql, &columns, push_quoted);
                sql.push_str(comparison.operator());
                push_tuple(sql, &columns, |sql, _| sql.push('?'));
                params.extend(values);
            }
            Self::Contains(column, param) => {
                push_quoted(sql, column);
                sql.push_str(" LIKE '%' || ? || '%' ESCAPE '\\'");
                params.push(param);
            }
            Self::IsIn(column, param) => {
                push_quoted(sql, column);
                sql.push_str(" IN ");
                keys.push_values_of_list(sql, column);
                params.push(param);
            }
            Self::IsNull(column) => {
                push_quoted(sql, column);
                sql.push_str(" IS NULL");
            }
            Self::IsNotNull(column) => {
                push_quoted(sql, column);
                sql.push_str(" IS NOT NULL");
            }
            Self::All(conditions) => {
                write_joined(conditions, [" AND ", "1"], keys, sql, params);
            }
            Self::Any(conditions) => {
                write_joined(conditions, [" OR ", "0"], keys, sql, params);
            }
            Self::Not(condition) => {
                sql.push_str("NOT (");
                condition.write(keys, sql, params);
                sql.push(')');
            }
        }
    }
}

fn push_tuple(sql: &mut String, columns: &[&str], push: impl Fn(&mut String, &str)) {
    sql.push('(');
    for (index, column) in columns.iter().enumerate() {
        if index > 0 {
            sql.push_str(", ");
        }
        push(sql, column);
    }
    sql.push(')');
}

fn write_joined<P>(
    conditions: Vec<Condition<P>>,
    [operator, if_empty]: [&str; 2],
    keys: &ReplacedKeys,
    sql: &mut String,
    params: &mut Vec<P>,
) {
    if conditions.is_empty() {
        sql.push_str(if_empty);
        return;
    }
    sql.push('(');
    for (index, condition) in conditions.into_iter().enumerate() {
        if index > 0 {
            sql.push_str(operator);
        }
        condition.write(keys, sql, params);
    }
    sql.push(')');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(condition: Condition<i32>) -> (String, Vec<i32>) {
        let (mut sql, mut params) = (String::new(), Vec::new());
        condition.write(&ReplacedKeys::default(), &mut sql, &mut params);
        (sql, params)
    }

    fn is(column: &'static str, value: i32) -> Condition<i32> {
        Condition::Compare(column, Comparison::Equal, value)
    }

    #[test]
    fn nested_conditions_are_in_parentheses() {
        let condition = is("a", 1).and(is("b", 2).or(is("c", 3))).and(is("d", 4));
        let (sql, params) = written(condition);
        assert_eq!(
            sql,
            "(\"a\" = ? AND (\"b\" = ? OR \"c\" = ?) AND \"d\" = ?)"
        );
        assert_eq!(params, [1, 2, 3, 4]);
    }

    #[test]
    fn empty_lists_match_every_row_or_none() {
        assert_eq!(written(Condition::All(Vec::new())).0, "1");
        assert_eq!(written(Condition::Any(Vec::new())).0, "0");
    }

    #[test]
    fn a_condition_with_other_parameters_is_written_the_same() {
        let tuple = Condition::CompareTuple(vec!["a", "b"], Comparison::Less, vec![1, 2]);
        let list = Condition::IsIn("c", 3).or(Condition::Contains("d", 4));
        let null = Condition::IsNull("e").or(Condition::IsNotNull("f"));
        let all = tuple
            .and(Condition::Not(Box::new(list)))
            .and(null)
            .and(is("g", 5));
        let (sql, params) = written(all.map(&mut |param| param * 10));
        assert_eq!(sql, written(all).0);
        assert_eq!(params, [10, 20, 30, 40, 50]);
    }

    #[test]
    fn a_tuple_has_a_parameter_for_each_column() {
        let tuple = Condition::CompareTuple(vec!["a", "b"], Comparison::Less, vec![1, 2]);
        assert_eq!(
            written(tuple),
            ("(\"a\", \"b\") < (?, ?)".into(), vec![1, 2])
        );
    }
}
