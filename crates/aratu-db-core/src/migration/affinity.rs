//! The affinity that SQLite gives a declared type.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Affinity {
    Integer,
    Text,
    Blob,
    Real,
    Numeric,
}

impl Affinity {
    // The order matters: https://www.sqlite.org/datatype3.html#determination_of_column_affinity
    pub(super) fn of(declared_type: &str) -> Self {
        let name = declared_type.to_ascii_uppercase();
        let has = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
        if has(&["INT"]) {
            Self::Integer
        } else if has(&["CHAR", "CLOB", "TEXT"]) {
            Self::Text
        } else if name.is_empty() || has(&["BLOB"]) {
            Self::Blob
        } else if has(&["REAL", "FLOA", "DOUB"]) {
            Self::Real
        } else {
            Self::Numeric
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn types_have_the_affinity_that_sqlite_documents() {
        let cases = [
            ("BIGINT", Affinity::Integer),
            ("varchar(36)", Affinity::Text),
            ("", Affinity::Blob),
            ("DOUBLE PRECISION", Affinity::Real),
            ("BOOLEAN", Affinity::Numeric),
            ("FLOATING POINT", Affinity::Integer),
        ];
        for (declared, expected) in cases {
            assert_eq!(Affinity::of(declared), expected, "{declared}");
        }
    }
}
