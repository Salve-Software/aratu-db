//! The derive macros of `aratu-db`, which re-exports and documents them.

#![forbid(unsafe_code)]

mod attributes;
mod column_enum;
mod row;
mod serde_attributes;
mod table;

use proc_macro::TokenStream;
use syn::{DeriveInput, Error, parse_macro_input};

type Expand = fn(&DeriveInput) -> Result<proc_macro2::TokenStream, Error>;

fn derive(input: &DeriveInput, expand: Expand) -> TokenStream {
    expand(input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// Turns a struct into a table.
#[proc_macro_derive(Table, attributes(table, column))]
pub fn derive_table(input: TokenStream) -> TokenStream {
    derive(&parse_macro_input!(input), table::expand)
}

/// Reads some columns of a table into a struct.
#[proc_macro_derive(Row, attributes(row))]
pub fn derive_row(input: TokenStream) -> TokenStream {
    derive(&parse_macro_input!(input), row::expand)
}

/// Stores an enum in a column, as the text that `serde` writes for it.
#[proc_macro_derive(ColumnEnum)]
pub fn derive_column_enum(input: TokenStream) -> TokenStream {
    derive(&parse_macro_input!(input), column_enum::expand)
}
