//! The tables that an app declares. They are constants, so mistakes in them fail at compile time.

use crate::fingerprint::Fingerprint;

/// The type of a column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnKind {
    Text,
    Integer,
    Real,
    Boolean,
    Blob,
    DateTime,
}

impl ColumnKind {
    pub const fn sql_type(self) -> &'static str {
        match self {
            Self::Text | Self::DateTime => "TEXT",
            Self::Integer | Self::Boolean => "INTEGER",
            Self::Real => "REAL",
            Self::Blob => "BLOB",
        }
    }
}

/// The default of a column. `source` is its Rust code, and `literal` returns its value as SQL.
#[derive(Clone, Copy, Debug)]
pub struct DefaultValue {
    pub source: &'static str,
    pub literal: fn() -> String,
}

/// A column. `zero` is the SQL value that existing rows get when it is added as required and has no default.
#[derive(Clone, Copy, Debug)]
pub struct ColumnSchema {
    pub name: &'static str,
    pub kind: ColumnKind,
    pub is_nullable: bool,
    pub default: Option<DefaultValue>,
    pub zero: Option<&'static str>,
}

/// An index of one or more columns.
#[derive(Clone, Copy, Debug)]
pub struct IndexSchema {
    pub columns: &'static [&'static str],
    pub is_unique: bool,
}

/// A column that references the primary key of the table `parent`.
#[derive(Clone, Copy, Debug)]
pub struct RelationSchema {
    pub column: &'static str,
    pub parent: &'static str,
}

/// A table. `clock` is the column with the date of the last write. If `can_recreate`, a change that cannot be migrated drops the
/// table and creates it again.
#[derive(Clone, Copy, Debug)]
pub struct TableSchema {
    pub name: &'static str,
    pub primary_key: &'static str,
    pub columns: &'static [ColumnSchema],
    pub indexes: &'static [IndexSchema],
    pub relations: &'static [RelationSchema],
    pub clock: Option<&'static str>,
    pub can_recreate: bool,
}

/// All tables of an app, with a hash that changes when any of them does.
#[derive(Clone, Copy, Debug)]
pub struct Schema {
    pub tables: &'static [&'static TableSchema],
    pub fingerprint: u64,
}

impl Schema {
    pub const fn new(tables: &'static [&'static TableSchema]) -> Self {
        let mut fingerprint = Fingerprint::new();
        let mut index = 0;
        while index < tables.len() {
            assert_unique_name(tables, index);
            fingerprint = fingerprint.table(tables[index]);
            index += 1;
        }
        Self {
            tables,
            fingerprint: fingerprint.finish(),
        }
    }
}

const fn assert_unique_name(tables: &[&TableSchema], index: usize) {
    let mut other = 0;
    while other < index {
        let is_duplicate = tables[other].name.eq_ignore_ascii_case(tables[index].name);
        assert!(!is_duplicate, "two tables have the same name");
        other += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "two tables have the same name")]
    fn table_names_are_unique_regardless_of_case() {
        const NOTES: TableSchema = TableSchema {
            name: "notes",
            primary_key: "id",
            columns: &[],
            indexes: &[],
            relations: &[],
            clock: None,
            can_recreate: false,
        };
        const OTHER: TableSchema = TableSchema {
            name: "Notes",
            ..NOTES
        };
        Schema::new(&[&NOTES, &OTHER]);
    }
}
