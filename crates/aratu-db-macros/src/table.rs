//! `#[derive(Table)]`: a constant for each column, the schema, and the statements that write a row.

mod column;
mod index;
#[cfg(test)]
mod tests;

use proc_macro2::TokenStream;
use quote::quote;
use syn::{DeriveInput, Error, LitStr, Result};

use crate::attributes::{ColumnAttributes, TableAttributes, named_fields};
use crate::serde_attributes::refuse_other_names;
use column::Column;

const DELETED_AT: &str = "deleted_at";
const RESERVED_PREFIXES: [&str; 2] = ["sqlite_", "_aratu_db"];

struct Table<'a> {
    input: &'a DeriveInput,
    name: String,
    attributes: TableAttributes,
    columns: Vec<Column<'a>>,
}

pub(crate) fn expand(input: &DeriveInput) -> Result<TokenStream> {
    let table = Table::read(input)?;
    let constants = table.constants();
    let checks = table.columns.iter().filter_map(Column::reference_check);
    let row = table.row();
    let implementation = table.implementation()?;
    Ok(quote!(#constants #(#checks)* #row #implementation))
}

impl<'a> Table<'a> {
    fn read(input: &'a DeriveInput) -> Result<Self> {
        refuse_other_names(&input.attrs)?;
        let attributes = TableAttributes::of(input)?;
        let fields = named_fields(input, "a table")?;
        let columns = fields.map(Column::read).collect::<Result<_>>()?;
        let name = attributes.name.as_ref().ok_or_else(|| {
            let message = "a table needs a name: `#[table(name = \"tasks\")]`";
            Error::new_spanned(&input.ident, message)
        })?;
        Ok(Self {
            input,
            name: checked_name(name)?,
            attributes,
            columns,
        })
    }

    fn only(
        &self,
        what: &str,
        has_it: impl Fn(&ColumnAttributes) -> bool,
    ) -> Result<Option<&Column<'a>>> {
        let mut columns = self
            .columns
            .iter()
            .filter(|column| has_it(&column.attributes));
        let first = columns.next();
        match columns.next() {
            Some(second) => {
                let message = format!("a table can only have one `{what}`");
                Err(Error::new_spanned(second.ident, message))
            }
            None => Ok(first),
        }
    }

    fn primary_key(&self) -> Result<&Column<'a>> {
        let key = self.only("primary_key", |attributes| attributes.is_primary_key)?;
        let message = "a table needs a primary key: `#[column(primary_key)]`";
        key.ok_or_else(|| Error::new_spanned(&self.input.ident, message))
    }

    fn constants(&self) -> TokenStream {
        let (ident, visibility) = (&self.input.ident, &self.input.vis);
        let docs = self.columns.iter();
        let docs = docs.map(|column| format!("The column `{}`.", column.name));
        let constants = self.columns.iter().map(Column::constant);
        quote! {
            #[allow(non_upper_case_globals, dead_code)]
            impl #ident { #(#[doc = #docs] #visibility #constants)* }
        }
    }

    fn row(&self) -> TokenStream {
        let ident = &self.input.ident;
        let columns = self.column_list();
        quote! {
            impl ::aratu_db::Row for #ident {
                type Table = Self;
                const COLUMNS: &'static str = #columns;
            }
        }
    }

    fn implementation(&self) -> Result<TokenStream> {
        let (ident, name) = (&self.input.ident, &self.name);
        let key = self.primary_key()?;
        let (key_ident, key_kind) = (key.ident, key.kind);
        let fields: Vec<_> = self.columns.iter().map(|column| column.ident).collect();
        let positions = 0..fields.len();
        let schema = self.schema(key)?;
        let insert = self.insert();
        let upsert = format!("{insert} {}", self.on_conflict(key));
        let written_at = self
            .only("updated_at", |attributes| attributes.is_updated_at)?
            .map_or_else(|| quote!(::core::option::Option::None), Column::written_at);
        Ok(quote! {
            impl ::aratu_db::Table for #ident {
                type Key = #key_kind;
                const NAME: &'static str = #name;
                const KEY: ::aratu_db::Column<Self, Self::Key> = Self::#key_ident;
                const SCHEMA: &'static ::aratu_db::macros::TableSchema = &#schema;
                const INSERT: &'static str = #insert;
                const UPSERT: &'static str = #upsert;

                fn into_values(self) -> ::std::vec::Vec<::aratu_db::Value> {
                    ::std::vec![#(::aratu_db::Field::into_value(self.#fields)),*]
                }

                fn value_of(&self, column: usize) -> ::aratu_db::Value {
                    match column {
                        #(#positions => ::aratu_db::Field::into_value(::core::clone::Clone::clone(&self.#fields)),)*
                        _ => ::aratu_db::Value::Null,
                    }
                }

                fn written_at(now: ::aratu_db::Moment) -> ::core::option::Option<(&'static str, ::aratu_db::Value)> {
                    let _ = now;
                    #written_at
                }
            }
        })
    }

    fn schema(&self, key: &Column<'_>) -> Result<TokenStream> {
        let (name, key) = (&self.name, &key.name);
        let columns = self.columns.iter().map(Column::schema);
        let indexes = index::schemas(self)?;
        let relations = self.columns.iter().filter_map(Column::relation);
        let can_recreate = self.attributes.can_recreate;
        let clock = self.only("updated_at", |attributes| attributes.is_updated_at)?;
        let clock = clock.map_or_else(
            || quote!(::core::option::Option::None),
            |Column { name, .. }| quote!(::core::option::Option::Some(#name)),
        );
        Ok(quote! {
            ::aratu_db::macros::TableSchema {
                name: #name,
                primary_key: #key,
                columns: &[#(#columns),*],
                indexes: &[#(#indexes),*],
                relations: &[#(#relations),*],
                clock: #clock,
                can_recreate: #can_recreate,
            }
        })
    }

    fn column_list(&self) -> String {
        quoted_list(self.columns.iter().map(|column| column.name.as_str()))
    }

    fn insert(&self) -> String {
        let places = vec!["?"; self.columns.len()].join(", ");
        let columns = self.column_list();
        format!(
            "INSERT INTO \"{}\" ({columns}) VALUES ({places})",
            self.name
        )
    }

    // Writing a deleted row again restores it.
    fn on_conflict(&self, key: &Column<'_>) -> String {
        let others = self.columns.iter().filter(|column| column.name != key.name);
        let mut changes: Vec<_> = others
            .map(|Column { name, .. }| format!("\"{name}\" = excluded.\"{name}\""))
            .collect();
        changes.push(format!("\"{DELETED_AT}\" = NULL"));
        let changes = changes.join(", ");
        format!("ON CONFLICT (\"{}\") DO UPDATE SET {changes}", key.name)
    }
}

fn checked_name(name: &LitStr) -> Result<String> {
    let text = name.value();
    let is_valid = |letter: char| letter.is_ascii_alphanumeric() || letter == '_';
    let starts_with_digit = text.starts_with(|first: char| first.is_ascii_digit());
    if text.is_empty() || starts_with_digit || !text.chars().all(is_valid) {
        let message =
            "a table name can only have letters, digits and `_`, and cannot start with a digit";
        return Err(Error::new_spanned(name, message));
    }
    let lowercase = text.to_lowercase();
    let mut prefixes = RESERVED_PREFIXES.iter();
    if let Some(prefix) = prefixes.find(|prefix| lowercase.starts_with(*prefix)) {
        let message = format!("table names that start with `{prefix}` are reserved");
        return Err(Error::new_spanned(name, message));
    }
    Ok(text)
}

pub(crate) fn quoted_list<'a>(names: impl Iterator<Item = &'a str>) -> String {
    let names: Vec<_> = names.map(|name| format!("\"{name}\"")).collect();
    names.join(", ")
}
