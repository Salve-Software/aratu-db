use proc_macro2::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Error, Fields, Result};

pub(crate) fn expand(input: &DeriveInput) -> Result<TokenStream> {
    let ident = &input.ident;
    let Data::Enum(data) = &input.data else {
        return Err(Error::new_spanned(
            ident,
            "`ColumnEnum` can only be derived for an enum",
        ));
    };
    let with_fields = data
        .variants
        .iter()
        .find(|variant| !matches!(variant.fields, Fields::Unit));
    if let Some(variant) = with_fields {
        let message = "a column can only store variants without fields";
        return Err(Error::new_spanned(variant, message));
    }
    Ok(quote! {
        impl ::aratu_db::Field for #ident {
            type Base = Self;
            const KIND: ::aratu_db::macros::ColumnKind = ::aratu_db::macros::ColumnKind::Text;

            fn into_value(self) -> ::aratu_db::Value {
                ::aratu_db::macros::text_of_variant(&self)
            }
        }

        impl ::aratu_db::Listed for #ident {}
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_enums_without_fields_are_accepted() {
        let is_accepted = |source: &str| {
            let input = syn::parse_str(source).expect(source);
            expand(&input).is_ok()
        };
        assert!(is_accepted("enum A { B, C }"));
        assert!(!is_accepted("enum A { B(i64) }"));
        assert!(!is_accepted("enum A { B, C { d: i64 } }"));
        assert!(!is_accepted("struct A { b: i64 }"));
    }
}
