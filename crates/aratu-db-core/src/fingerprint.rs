//! Hashes the declared tables with FNV-1a, at compile time.

use crate::schema::{ColumnKind, ColumnSchema, IndexSchema, RelationSchema, TableSchema};

// Increase it when the same declaration has to produce other SQL. Every database is then migrated again.
const ENGINE_REVISION: u8 = 2;

const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const PRIME: u64 = 0x0100_0000_01b3;

pub(crate) struct Fingerprint(u64);

impl Fingerprint {
    pub(crate) const fn new() -> Self {
        Self(OFFSET).byte(ENGINE_REVISION)
    }

    pub(crate) const fn finish(self) -> u64 {
        self.0
    }

    pub(crate) const fn table(self, table: &TableSchema) -> Self {
        self.text(table.name)
            .text(table.primary_key)
            .byte(table.can_recreate as u8)
            .columns(table.columns)
            .indexes(table.indexes)
            .relations(table.relations)
    }

    const fn columns(self, columns: &[ColumnSchema]) -> Self {
        let mut hash = self;
        let mut at = 0;
        while at < columns.len() {
            hash = hash.column(&columns[at]);
            at += 1;
        }
        hash.end()
    }

    const fn column(self, column: &ColumnSchema) -> Self {
        let kind = match column.kind {
            ColumnKind::Text => 1,
            ColumnKind::Integer => 2,
            ColumnKind::Real => 3,
            ColumnKind::Boolean => 4,
            ColumnKind::Blob => 5,
            ColumnKind::DateTime => 6,
        };
        let named = self.text(column.name).byte(kind);
        let hash = named.byte(column.is_nullable as u8);
        match &column.default {
            Some(default) => hash.text(default.source),
            None => hash.end(),
        }
    }

    const fn indexes(self, indexes: &[IndexSchema]) -> Self {
        let mut hash = self;
        let mut at = 0;
        while at < indexes.len() {
            hash = hash.texts(indexes[at].columns);
            hash = hash.byte(indexes[at].is_unique as u8);
            at += 1;
        }
        hash.end()
    }

    const fn relations(self, relations: &[RelationSchema]) -> Self {
        let mut hash = self;
        let mut at = 0;
        while at < relations.len() {
            hash = hash.text(relations[at].column).text(relations[at].parent);
            at += 1;
        }
        hash.end()
    }

    const fn texts(self, texts: &[&str]) -> Self {
        let mut hash = self;
        let mut at = 0;
        while at < texts.len() {
            hash = hash.text(texts[at]);
            at += 1;
        }
        hash.end()
    }

    const fn text(self, text: &str) -> Self {
        let bytes = text.as_bytes();
        let mut hash = self;
        let mut at = 0;
        while at < bytes.len() {
            hash = hash.byte(bytes[at]);
            at += 1;
        }
        hash.end()
    }

    // UTF-8 never contains 0xff, so `ab`, `c` and `a`, `bc` have different hashes.
    const fn end(self) -> Self {
        self.byte(0xff)
    }

    const fn byte(self, byte: u8) -> Self {
        Self((self.0 ^ byte as u64).wrapping_mul(PRIME))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::DefaultValue;

    const ID: ColumnSchema = ColumnSchema {
        name: "id",
        kind: ColumnKind::Text,
        is_nullable: false,
        default: None,
        zero: Some("''"),
    };
    const NOTES: TableSchema = TableSchema {
        name: "notes",
        primary_key: "id",
        columns: &[ID],
        indexes: &[],
        relations: &[],
        clock: None,
        can_recreate: false,
    };

    fn of(table: TableSchema) -> u64 {
        Fingerprint::new().table(&table).finish()
    }

    fn of_column(column: ColumnSchema) -> u64 {
        let columns = Box::leak(Box::new([column]));
        of(TableSchema { columns, ..NOTES })
    }

    fn of_index(columns: &'static [&'static str], is_unique: bool) -> u64 {
        let indexes = Box::leak(Box::new([IndexSchema { columns, is_unique }]));
        of(TableSchema { indexes, ..NOTES })
    }

    #[test]
    fn every_part_of_a_table_changes_the_hash() {
        let kind = ColumnKind::Integer;
        let default = Some(DefaultValue {
            source: "\"a\"",
            literal: String::new,
        });
        let relations = &[RelationSchema {
            column: "id",
            parent: "books",
        }];
        let name = "title";
        let all = [
            of(NOTES),
            of(TableSchema {
                name: "note",
                ..NOTES
            }),
            of(TableSchema {
                columns: &[ID, ID],
                ..NOTES
            }),
            of_column(ColumnSchema { name, ..ID }),
            of_column(ColumnSchema { kind, ..ID }),
            of_column(ColumnSchema { default, ..ID }),
            of_column(ColumnSchema {
                is_nullable: true,
                ..ID
            }),
            of_index(&["id"], false),
            of_index(&["id"], true),
            of_index(&["i", "d"], false),
            of(TableSchema { relations, ..NOTES }),
            of(TableSchema {
                can_recreate: true,
                ..NOTES
            }),
        ];
        for (index, one) in all.iter().enumerate() {
            let is_unique = !all[index + 1..].contains(one);
            assert!(is_unique, "table {index} has the hash of a later one");
        }
    }

    #[test]
    fn equal_tables_have_equal_hashes() {
        assert_eq!(of(NOTES), of(NOTES));
    }
}
