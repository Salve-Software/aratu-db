//! Parses `#[table(…)]` and `#[column(…)]`.

use syn::meta::ParseNestedMeta;
use syn::punctuated::Punctuated;
use syn::{
    Data, DeriveInput, Error, Expr, Field, Fields, Ident, LitStr, Result, Token, Type, bracketed,
};

const UNKNOWN_IN_TABLE: &str = "expected `name`, `index = […]`, `unique = […]` or `recreate`";
const UNKNOWN_IN_COLUMN: &str =
    "expected `primary_key`, `unique`, `index`, `default`, `references` or `updated_at`";

#[derive(Default)]
pub(crate) struct TableAttributes {
    pub(crate) name: Option<LitStr>,
    pub(crate) indexes: Vec<IndexAttribute>,
    pub(crate) can_recreate: bool,
}

pub(crate) struct IndexAttribute {
    pub(crate) columns: Vec<Ident>,
    pub(crate) is_unique: bool,
}

#[derive(Default)]
pub(crate) struct ColumnAttributes {
    pub(crate) is_primary_key: bool,
    pub(crate) is_unique: bool,
    pub(crate) is_indexed: bool,
    pub(crate) is_updated_at: bool,
    pub(crate) default: Option<Expr>,
    pub(crate) references: Option<Type>,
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
        } else if meta.path.is_ident("index") {
            self.indexes.push(IndexAttribute::read(meta, false)?);
        } else if meta.path.is_ident("unique") {
            self.indexes.push(IndexAttribute::read(meta, true)?);
        } else if meta.path.is_ident("recreate") {
            self.can_recreate = true;
        } else {
            return Err(meta.error(UNKNOWN_IN_TABLE));
        }
        Ok(())
    }
}

impl IndexAttribute {
    fn read(meta: &ParseNestedMeta<'_>, is_unique: bool) -> Result<Self> {
        let list;
        let value = meta.value()?;
        bracketed!(list in value);
        let columns = Punctuated::<Ident, Token![,]>::parse_terminated(&list)?;
        if columns.is_empty() {
            return Err(meta.error("an index needs at least one column"));
        }
        Ok(Self {
            columns: columns.into_iter().collect(),
            is_unique,
        })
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
        } else if meta.path.is_ident("unique") {
            self.is_unique = true;
        } else if meta.path.is_ident("index") {
            self.is_indexed = true;
        } else if meta.path.is_ident("updated_at") {
            self.is_updated_at = true;
        } else if meta.path.is_ident("default") {
            self.default = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("references") {
            self.references = Some(meta.value()?.parse()?);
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
