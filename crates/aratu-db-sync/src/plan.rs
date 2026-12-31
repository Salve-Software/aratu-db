//! The tables that sync, as the thread of the database needs them.

use aratu_db_core::{
    KeysOfTables, TableSchema, children_of, column_bit, queue_children, replace_key,
};
use aratu_db_engine::Value;

use crate::rule::Rule;

/// A table that syncs. `columns` are the positions of those that the server knows, without the key.
#[derive(Clone, Debug)]
pub struct TablePlan {
    pub schema: &'static TableSchema,
    pub columns: Vec<usize>,
    pub clock: Option<usize>,
    pub rule: Rule,
    pub sends_existing: bool,
    pub replaces_keys: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Parent {
    pub(crate) column: usize,
    pub(crate) table: usize,
}

#[derive(Debug)]
struct ForNewKey {
    replace: Vec<String>,
    queue_children: Vec<(String, i64)>,
}

#[derive(Debug)]
pub(crate) struct Plan {
    pub(crate) names_of_all: Vec<&'static str>,
    pub(crate) tables: Vec<TablePlan>,
    parents: Vec<Vec<Parent>>,
    for_new_key: Vec<ForNewKey>,
}

impl TablePlan {
    pub(crate) fn name(&self) -> &'static str {
        self.schema.name
    }

    pub(crate) fn column_names(&self) -> Vec<&'static str> {
        let columns = self.columns.iter();
        columns
            .map(|column| self.schema.columns[*column].name)
            .collect()
    }

    pub(crate) fn date_in<'a>(&self, values: &'a [(usize, Value)]) -> Option<&'a Value> {
        let clock = self.clock?;
        let mut values = values.iter();
        values.find_map(|(column, value)| (*column == clock).then_some(value))
    }

    pub(crate) fn key_column(&self) -> usize {
        let mut columns = self.schema.columns.iter();
        let key = columns.position(|column| column.name == self.schema.primary_key);
        key.unwrap_or_default()
    }

    pub(crate) fn bits_of(&self, columns: &[usize]) -> i64 {
        let places = self.columns.iter().enumerate();
        let known = places.filter(|(_, column)| columns.contains(column));
        known.fold(0, |bits, (place, _)| bits | column_bit(place))
    }

    pub(crate) fn columns_of(&self, bits: i64) -> Vec<usize> {
        let places = self.columns.iter().enumerate();
        let changed = places.filter(|(place, _)| bits & column_bit(*place) != 0);
        changed.map(|(_, column)| *column).collect()
    }
}

impl Plan {
    pub(crate) fn new(all: &[&'static TableSchema], tables: Vec<TablePlan>) -> Self {
        let for_new_key = tables
            .iter()
            .map(|table| for_new_key_of(all, &tables, table));
        let parents = tables.iter().map(|table| parents_of(&tables, table));
        Self {
            names_of_all: all.iter().map(|table| table.name).collect(),
            for_new_key: for_new_key.collect(),
            parents: parents.collect(),
            tables,
        }
    }

    pub(crate) fn keys_of_tables(&self, all: &[&'static TableSchema]) -> KeysOfTables {
        let tables = self.tables.iter().enumerate();
        let replaced = tables.filter(|(_, table)| table.replaces_keys);
        let replaced: Vec<_> = replaced
            .map(|(place, table)| (place, table.name()))
            .collect();
        KeysOfTables::new(all, &replaced)
    }

    pub(crate) fn parents(&self, table: usize) -> &[Parent] {
        &self.parents[table]
    }

    pub(crate) fn replace_key(&self, table: usize) -> &[String] {
        &self.for_new_key[table].replace
    }

    pub(crate) fn queue_children(&self, table: usize) -> &[(String, i64)] {
        &self.for_new_key[table].queue_children
    }

    pub(crate) fn position(&self, name: &str) -> Option<usize> {
        self.tables.iter().position(|table| table.name() == name)
    }
}

fn place_of(table: &TablePlan, column: &str) -> Option<usize> {
    let names = table.column_names();
    names.iter().position(|name| *name == column)
}

fn for_new_key_of(
    all: &[&'static TableSchema],
    synced: &[TablePlan],
    table: &TablePlan,
) -> ForNewKey {
    let children = children_of(all, table.schema).filter_map(|(child, relation)| {
        let child = synced.iter().find(|synced| synced.name() == child.name)?;
        let bit = column_bit(place_of(child, relation.column)?);
        Some((queue_children(child.schema, relation.column), bit))
    });
    ForNewKey {
        replace: replace_key(all, table.schema),
        queue_children: children.collect(),
    }
}

fn parents_of(synced: &[TablePlan], table: &TablePlan) -> Vec<Parent> {
    let relations = table.schema.relations.iter();
    let parents = relations.filter_map(|relation| {
        let mut columns = table.schema.columns.iter();
        let column = columns.position(|column| column.name == relation.column)?;
        let mut tables = synced.iter();
        let table = tables.position(|table| table.name() == relation.parent)?;
        Some(Parent { column, table })
    });
    parents.collect()
}
