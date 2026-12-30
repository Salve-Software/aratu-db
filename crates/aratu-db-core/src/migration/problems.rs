//! Finds the changes that cannot be migrated, and says how to solve each one.

use super::affinity::Affinity;
use super::existing::{ExistingColumn, ExistingTable};
use super::value_for_existing_rows;
use crate::schema::{ColumnSchema, TableSchema};

const RECREATE: &str =
    "or add `#[table(recreate)]` to delete its rows, if they can be fetched again";

pub(super) fn find(table: &TableSchema, existing: &ExistingTable<'_>) -> Vec<String> {
    let mut problems = Vec::new();
    problems.extend(primary_key_problem(table, existing));
    for declared in table.columns {
        let column = existing.column(declared.name);
        if let Some(column) = column {
            problems.extend(type_problem(table, declared, column));
        }
        let is_key = declared.name == table.primary_key;
        if !is_key && lacks_a_value(declared, column) {
            problems.push(format!(
                "table `{}`: the existing rows have no value for the required column `{}`. Add \
                 `#[column(default = …)]` or make it an `Option`",
                table.name, declared.name
            ));
        }
    }
    problems
}

fn primary_key_problem(table: &TableSchema, existing: &ExistingTable<'_>) -> Option<String> {
    let mut key = existing.columns.clone();
    key.retain(|column| column.key_position > 0);
    key.sort_by_key(|column| column.key_position);
    if let [column] = key[..]
        && column.name.eq_ignore_ascii_case(table.primary_key)
    {
        return None;
    }
    let names: Vec<_> = key
        .iter()
        .map(|column| format!("`{}`", column.name))
        .collect();
    let current = if names.is_empty() {
        "it has no primary key".to_owned()
    } else {
        format!("its primary key is {}", names.join(", "))
    };
    Some(format!(
        "table `{}`: {current}, but the app declares `{}`. A primary key cannot change: declare the old one, {RECREATE}",
        table.name, table.primary_key
    ))
}

fn type_problem(
    table: &TableSchema,
    declared: &ColumnSchema,
    column: &ExistingColumn,
) -> Option<String> {
    let sql_type = declared.kind.sql_type();
    if Affinity::of(&column.declared_type) == Affinity::of(sql_type) {
        return None;
    }
    let current = match column.declared_type.as_str() {
        "" => "has no type",
        declared_type => &format!("is {declared_type}"),
    };
    Some(format!(
        "table `{}`: the column `{}` {current}, but the app declares {sql_type}. A column cannot change its type: add one \
         with another name, {RECREATE}",
        table.name, declared.name
    ))
}

fn lacks_a_value(declared: &ColumnSchema, column: Option<&ExistingColumn>) -> bool {
    let may_be_null = column.is_none_or(|column| !column.is_required);
    may_be_null && !declared.is_nullable && value_for_existing_rows(declared).is_none()
}
