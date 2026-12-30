use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Error, Field, Ident, Result, Type};

use crate::attributes::ColumnAttributes;

pub(super) struct Column<'a> {
    pub(super) ident: &'a Ident,
    pub(super) name: String,
    pub(super) kind: &'a Type,
    pub(super) attributes: ColumnAttributes,
}

impl<'a> Column<'a> {
    pub(super) fn read(field: &'a Field) -> Result<Self> {
        let ident = field.ident.as_ref();
        let ident = ident.ok_or_else(|| Error::new_spanned(field, "a column needs a name"))?;
        Ok(Self {
            ident,
            name: ident.unraw().to_string(),
            kind: &field.ty,
            attributes: ColumnAttributes::of(field)?,
        })
    }

    pub(super) fn constant(&self) -> TokenStream {
        let Self {
            ident, name, kind, ..
        } = self;
        quote!(const #ident: ::aratu_db::Column<Self, #kind> = ::aratu_db::Column::new(#name);)
    }

    pub(super) fn schema(&self) -> TokenStream {
        let Self { name, kind, .. } = self;
        quote_spanned! {kind.span()=>
            ::aratu_db::macros::ColumnSchema {
                name: #name,
                kind: <#kind as ::aratu_db::Field>::KIND,
                is_nullable: <#kind as ::aratu_db::Field>::IS_NULLABLE,
                default: ::core::option::Option::None,
                zero: <#kind as ::aratu_db::Field>::ZERO,
            }
        }
    }
}
