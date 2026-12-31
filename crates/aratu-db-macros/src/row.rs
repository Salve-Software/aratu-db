use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{DeriveInput, Error, Path, Result};

use crate::attributes::named_fields;
use crate::serde_attributes::refuse_other_names;
use crate::table::quoted_list;

pub(crate) fn expand(input: &DeriveInput) -> Result<TokenStream> {
    refuse_other_names(&input.attrs)?;
    let table = table_of(input)?;
    let mut names = Vec::new();
    let mut checks = Vec::new();
    for field in named_fields(input, "a row")? {
        refuse_other_names(&field.attrs)?;
        let (Some(ident), kind) = (&field.ident, &field.ty) else {
            continue;
        };
        names.push(ident.unraw().to_string());
        checks.push(quote_spanned! {kind.span()=>
            const _: ::aratu_db::Column<#table, #kind> = #table::#ident;
        });
    }
    let ident = &input.ident;
    let columns = quoted_list(names.iter().map(String::as_str));
    Ok(quote! {
        #(#checks)*

        impl ::aratu_db::Row for #ident {
            type Table = #table;
            const COLUMNS: &'static str = #columns;
        }
    })
}

fn table_of(input: &DeriveInput) -> Result<Path> {
    let mut table = None;
    for attribute in input
        .attrs
        .iter()
        .filter(|attribute| attribute.path().is_ident("row"))
    {
        attribute.parse_nested_meta(|meta| {
            if !meta.path.is_ident("of") {
                return Err(meta.error("expected `of`, the table of the row: `#[row(of = Task)]`"));
            }
            table = Some(meta.value()?.parse()?);
            Ok(())
        })?;
    }
    let message = "a row needs its table: `#[row(of = Task)]`";
    table.ok_or_else(|| Error::new_spanned(&input.ident, message))
}
