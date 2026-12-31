//! The indexes of a table, from the attributes of its columns and of the struct.

use proc_macro2::TokenStream;
use quote::quote;
use syn::ext::IdentExt;
use syn::{Error, Ident, Result};

use super::{DELETED_AT, Table};

#[derive(PartialEq)]
struct Index {
    columns: Vec<String>,
    is_unique: bool,
}

pub(super) fn schemas(table: &Table<'_>) -> Result<Vec<TokenStream>> {
    let mut indexes = of_columns(table);
    for declared in &table.attributes.indexes {
        let names = declared.columns.iter();
        let index = Index {
            columns: names
                .map(|ident| checked(table, ident))
                .collect::<Result<_>>()?,
            is_unique: declared.is_unique,
        };
        if indexes.contains(&index) {
            let message = "this index is declared twice";
            return Err(Error::new_spanned(&declared.columns[0], message));
        }
        indexes.push(index);
    }
    Ok(indexes.iter().map(Index::schema).collect())
}

fn of_columns(table: &Table<'_>) -> Vec<Index> {
    let mut indexes = Vec::new();
    for column in &table.columns {
        let index = |is_unique| Index {
            columns: vec![column.name.clone()],
            is_unique,
        };
        if column.attributes.is_indexed {
            indexes.push(index(false));
        }
        if column.attributes.is_unique {
            indexes.push(index(true));
        }
    }
    indexes
}

fn checked(table: &Table<'_>, ident: &Ident) -> Result<String> {
    let name = ident.unraw().to_string();
    let is_declared = table.columns.iter().any(|column| column.name == name);
    if is_declared || name == DELETED_AT {
        return Ok(name);
    }
    let message = format!("`{}` has no column `{name}`", table.input.ident);
    Err(Error::new_spanned(ident, message))
}

impl Index {
    fn schema(&self) -> TokenStream {
        let Self { columns, is_unique } = self;
        quote!(::aratu_db::macros::IndexSchema { columns: &[#(#columns),*], is_unique: #is_unique })
    }
}
