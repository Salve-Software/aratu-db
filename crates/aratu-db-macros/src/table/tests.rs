use super::expand;

const KEY: &str = "#[column(primary_key)] id: i64";

fn error_of(source: &str) -> String {
    let input = syn::parse_str(source).expect("a struct or an enum");
    expand(&input).expect_err(source).to_string()
}

fn assert_refused(cases: &[(&str, &str)]) {
    for (source, expected) in cases {
        let error = error_of(&source.replace("KEY", KEY));
        assert!(error.contains(expected), "`{source}` gives `{error}`");
    }
}

#[test]
fn a_table_has_to_be_a_plain_struct() {
    assert_refused(&[
        (r#"#[table(name = "a")] struct A(i64);"#, "named fields"),
        (r#"#[table(name = "a")] struct A {}"#, "named fields"),
        (r#"#[table(name = "a")] enum A { B }"#, "named fields"),
        (
            r#"#[table(name = "a")] struct A<T> { KEY, b: T }"#,
            "cannot have generic parameters",
        ),
    ]);
}

#[test]
fn a_table_needs_a_valid_name() {
    let letters = "can only have letters";
    assert_refused(&[
        ("struct A { KEY }", "a table needs a name"),
        (r#"#[table(name = "")] struct A { KEY }"#, letters),
        (r#"#[table(name = "a b")] struct A { KEY }"#, letters),
        (r#"#[table(name = "1a")] struct A { KEY }"#, letters),
        (
            r#"#[table(name = "SQLite_a")] struct A { KEY }"#,
            "are reserved",
        ),
        (
            r#"#[table(name = "_aratu_db_a")] struct A { KEY }"#,
            "are reserved",
        ),
    ]);
}

#[test]
fn a_table_has_exactly_one_primary_key() {
    assert_refused(&[
        (
            r#"#[table(name = "a")] struct A { id: i64 }"#,
            "a table needs a primary key",
        ),
        (
            r#"#[table(name = "a")] struct A { KEY, #[column(primary_key)] b: i64 }"#,
            "can only have one `primary_key`",
        ),
    ]);
}

#[test]
fn a_table_has_at_most_one_updated_at() {
    assert_refused(&[(
        r#"#[table(name = "a")] struct A { KEY, #[column(updated_at)] b: i64, #[column(updated_at)] c: i64 }"#,
        "can only have one `updated_at`",
    )]);
}

#[test]
fn an_index_lists_existing_columns_and_is_declared_once() {
    assert_refused(&[
        (
            r#"#[table(name = "a", index = [b])] struct A { KEY }"#,
            "`A` has no column `b`",
        ),
        (
            r#"#[table(name = "a", index = [])] struct A { KEY }"#,
            "at least one column",
        ),
        (
            r#"#[table(name = "a", index = [id], index = [id])] struct A { KEY }"#,
            "declared twice",
        ),
        (
            r#"#[table(name = "a", unique = [b])] struct A { KEY, #[column(unique)] b: i64 }"#,
            "declared twice",
        ),
    ]);
}

#[test]
fn reserved_column_names_are_refused() {
    assert_refused(&[
        (
            r#"#[table(name = "a")] struct A { KEY, deleted_at: i64 }"#,
            "every table already has it",
        ),
        (
            r#"#[table(name = "a")] struct A { KEY, rowid: i64 }"#,
            "reserved by SQLite",
        ),
    ]);
}

#[test]
fn serde_cannot_rename_a_column() {
    let field = "the name of its field";
    assert_refused(&[
        (
            r#"#[table(name = "a")] struct A { KEY, #[serde(rename = "c")] b: i64 }"#,
            field,
        ),
        (
            r#"#[table(name = "a")] #[serde(rename_all = "camelCase")] struct A { KEY }"#,
            field,
        ),
        (
            r#"#[table(name = "a")] struct A { KEY, #[serde(flatten)] b: B }"#,
            field,
        ),
    ]);
}

#[test]
fn an_unknown_attribute_lists_the_valid_ones() {
    assert_refused(&[
        (
            r#"#[table(nome = "a")] struct A { KEY }"#,
            "expected `name`",
        ),
        (
            r#"#[table(name = "a")] struct A { KEY, #[column(key)] b: i64 }"#,
            "expected `primary_key`",
        ),
    ]);
}
