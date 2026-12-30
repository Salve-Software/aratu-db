use proc_macro2::TokenStream;
use quote::{ToTokens, quote, quote_spanned};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Error, Field, Ident, Result, Type};

use super::DELETED_AT;
use crate::attributes::ColumnAttributes;
use crate::serde_attributes::refuse_other_names;

// SQLite resolves these names to the internal number of a row.
const ROWID_NAMES: [&str; 3] = ["rowid", "oid", "_rowid_"];

pub(super) struct Column<'a> {
    pub(super) ident: &'a Ident,
    pub(super) name: String,
    pub(super) kind: &'a Type,
    pub(super) attributes: ColumnAttributes,
}

impl<'a> Column<'a> {
    pub(super) fn read(field: &'a Field) -> Result<Self> {
        refuse_other_names(&field.attrs)?;
        let ident = field.ident.as_ref();
        let ident = ident.ok_or_else(|| Error::new_spanned(field, "a column needs a name"))?;
        Ok(Self {
            ident,
            name: checked_name(ident)?,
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

    // Its span is the type of the field, so that the compiler points there.
    pub(super) fn reference_check(&self) -> Option<TokenStream> {
        let kind = self.kind;
        let parent = self.attributes.references.as_ref()?;
        Some(quote_spanned! {kind.span()=>
            const _: () = ::aratu_db::macros::holds_the_key_of::<#parent, #kind>();
        })
    }

    pub(super) fn schema(&self) -> TokenStream {
        let Self { name, kind, .. } = self;
        let default = self.default();
        quote_spanned! {kind.span()=>
            ::aratu_db::macros::ColumnSchema {
                name: #name,
                kind: <#kind as ::aratu_db::Field>::KIND,
                is_nullable: <#kind as ::aratu_db::Field>::IS_NULLABLE,
                default: #default,
                zero: <#kind as ::aratu_db::Field>::ZERO,
            }
        }
    }

    fn default(&self) -> TokenStream {
        let Some(default) = &self.attributes.default else {
            return quote!(::core::option::Option::None);
        };
        let kind = self.kind;
        let source = default.to_token_stream().to_string();
        quote_spanned! {default.span()=>
            ::core::option::Option::Some(::aratu_db::macros::DefaultValue {
                source: #source,
                literal: || ::aratu_db::macros::literal::<#kind, _>(#default),
            })
        }
    }

    pub(super) fn relation(&self) -> Option<TokenStream> {
        let name = &self.name;
        let parent = self.attributes.references.as_ref()?;
        Some(quote!(::aratu_db::macros::RelationSchema {
            column: #name,
            parent: <#parent as ::aratu_db::Table>::NAME,
        }))
    }

    pub(super) fn written_at(&self) -> TokenStream {
        let Self { name, kind, .. } = self;
        quote_spanned! {kind.span()=>
            ::core::option::Option::Some((#name, <#kind as ::aratu_db::Clock>::read(now)))
        }
    }
}

fn checked_name(ident: &Ident) -> Result<String> {
    let name = ident.unraw().to_string();
    if name == DELETED_AT {
        let message = "`deleted_at` is reserved: every table already has it";
        return Err(Error::new_spanned(ident, message));
    }
    if ROWID_NAMES.contains(&name.as_str()) {
        let message = format!("`{name}` is reserved by SQLite");
        return Err(Error::new_spanned(ident, message));
    }
    Ok(name)
}
