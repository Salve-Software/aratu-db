//! The statements of an app that may have a key from before a server gave another one.

use std::sync::Arc;

use aratu_db_core::{KeysOfTable, KeysOfTables, ReplacedKeys};

use crate::Table;

#[derive(Clone, Debug, Default)]
pub(crate) struct Keys(Option<Arc<KeysOfTables>>);

impl PartialEq for Keys {
    fn eq(&self, other: &Self) -> bool {
        self.0.as_ref().map(Arc::as_ptr) == other.0.as_ref().map(Arc::as_ptr)
    }
}

impl Keys {
    #[cfg(feature = "sync")]
    pub(crate) fn new(all: &Arc<KeysOfTables>) -> Self {
        Self(Some(Arc::clone(all)))
    }

    fn of_table<T: Table>(&self) -> Option<&KeysOfTable> {
        self.0.as_ref()?.of(T::NAME)
    }

    pub(crate) fn of<T: Table>(&self) -> ReplacedKeys {
        let keys = self.of_table::<T>();
        keys.map(|keys| keys.keys().clone()).unwrap_or_default()
    }

    pub(crate) fn insert<T: Table>(&self) -> &str {
        let keys = self.of_table::<T>();
        keys.map_or(T::INSERT, |keys| keys.insert(T::INSERT))
    }

    pub(crate) fn upsert<T: Table>(&self) -> &str {
        let keys = self.of_table::<T>();
        keys.map_or(T::UPSERT, |keys| keys.upsert(T::UPSERT))
    }
}
