//! The tables that a database already has.

/// An existing column. `key_position` is its position in the primary key, from 1, or 0 if it is not part of it.
#[derive(Clone, Debug)]
pub struct ExistingColumn {
    pub table: String,
    pub name: String,
    pub declared_type: String,
    pub is_required: bool,
    pub default: Option<String>,
    pub key_position: i64,
}

/// All existing columns.
#[derive(Clone, Debug, Default)]
pub struct Existing {
    pub columns: Vec<ExistingColumn>,
}

impl Existing {
    /// A query for the columns of all tables, in the order of the fields of `ExistingColumn`.
    pub const COLUMNS: &str = "SELECT t.name, c.name, c.type, c.\"notnull\", c.dflt_value, c.pk \
        FROM sqlite_master t JOIN pragma_table_info(t.name) c WHERE t.type = 'table'";

    pub(super) fn table(&self, name: &str) -> ExistingTable<'_> {
        let columns = self.columns.iter();
        ExistingTable {
            columns: columns
                .filter(|column| column.table.eq_ignore_ascii_case(name))
                .collect(),
        }
    }
}

pub(super) struct ExistingTable<'a> {
    pub(super) columns: Vec<&'a ExistingColumn>,
}

impl<'a> ExistingTable<'a> {
    pub(super) fn column(&self, name: &str) -> Option<&'a ExistingColumn> {
        let mut columns = self.columns.iter().copied();
        columns.find(|column| column.name.eq_ignore_ascii_case(name))
    }
}
