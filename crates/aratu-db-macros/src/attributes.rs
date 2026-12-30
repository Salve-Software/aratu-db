//! Parses `#[table(…)]` and `#[column(…)]`.

use syn::meta::ParseNestedMeta;
use syn::{Data, DeriveInput, Error, Expr, Field, Fields, LitStr, Result};

const UNKNOWN_IN_TABLE: &str = "expected `name`";
const UNKNOWN_IN_COLUMN: &str = "expected `primary_key` or `default`";

#[derive(Default)]
pub(crate) struct TableAttributes {
    pub(crate) name: Option<LitStr>,
}

#[derive(Default)]
pub(crate) struct ColumnAttributes {
    pub(crate) is_primary_key: bool,
    pub(crate) default: Option<Expr>,
}

impl TableAttributes {
    pub(crate) fn of(input: &DeriveInput) -> Result<Self> {
        let mut attributes = Self::default();
        for attribute in input
            .attrs
            .iter()
            .filter(|attribute| attribute.path().is_ident("table"))
        {
            attribute.parse_nested_meta(|meta| attributes.read(&meta))?;
        }
        Ok(attributes)
    }

    fn read(&mut self, meta: &ParseNestedMeta<'_>) -> Result<()> {
        if meta.path.is_ident("name") {
            self.name = Some(meta.value()?.parse()?);
        } else {
            return Err(meta.error(UNKNOWN_IN_TABLE));
        }
        Ok(())
    }
}

impl ColumnAttributes {
    pub(crate) fn of(field: &Field) -> Result<Self> {
        let mut attributes = Self::default();
        for attribute in field
            .attrs
            .iter()
            .filter(|attribute| attribute.path().is_ident("column"))
        {
            attribute.parse_nested_meta(|meta| attributes.read(&meta))?;
        }
        Ok(attributes)
    }

    fn read(&mut self, meta: &ParseNestedMeta<'_>) -> Result<()> {
        if meta.path.is_ident("primary_key") {
            self.is_primary_key = true;
        } else if meta.path.is_ident("default") {
            self.default = Some(meta.value()?.parse()?);
        } else {
            return Err(meta.error(UNKNOWN_IN_COLUMN));
        }
        Ok(())
    }
}

pub(crate) fn named_fields<'a>(
    input: &'a DeriveInput,
    what: &str,
) -> Result<impl Iterator<Item = &'a Field> + use<'a>> {
    if !input.generics.params.is_empty() {
        let message = format!("{what} cannot have generic parameters");
        return Err(Error::new_spanned(&input.generics, message));
    }
    if let Data::Struct(data) = &input.data
        && let Fields::Named(fields) = &data.fields
        && !fields.named.is_empty()
    {
        return Ok(fields.named.iter());
    }
    let message = format!("{what} has to be a struct with named fields");
    Err(Error::new_spanned(&input.ident, message))
}
