//! `serde` reads the rows, so its attributes must not separate a field from its column.

use syn::punctuated::Punctuated;
use syn::{Attribute, Error, Meta, Result, Token};

const SEPARATING: [&str; 5] = [
    "rename",
    "rename_all",
    "flatten",
    "skip",
    "skip_deserializing",
];

pub(crate) fn refuse_other_names(attributes: &[Attribute]) -> Result<()> {
    for attribute in attributes
        .iter()
        .filter(|attribute| attribute.path().is_ident("serde"))
    {
        let options = attribute.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
        for option in options {
            if SEPARATING.iter().any(|name| option.path().is_ident(name)) {
                let message = "a column always has the name of its field. Use another struct for data with other names";
                return Err(Error::new_spanned(option, message));
            }
        }
    }
    Ok(())
}
