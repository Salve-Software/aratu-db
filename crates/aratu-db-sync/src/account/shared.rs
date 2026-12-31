//! The tokens as the whole process has them. A phone may open an app while its work in the background still runs, on another
//! thread with signals of its own, and a server takes each refresh token once.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

static ALL: Mutex<BTreeMap<PathBuf, Weak<Mutex<Stored>>>> = Mutex::new(BTreeMap::new());

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Stored {
    pub(super) version: u64,
    pub(super) tokens: Option<String>,
}

pub(super) struct Shared(Arc<Mutex<Stored>>);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    pub(super) fn of(file: &Path, kept: Option<String>) -> Self {
        let mut all = lock(&ALL);
        if let Some(shared) = all.get(file).and_then(Weak::upgrade) {
            return Self(shared);
        }
        let shared = Arc::new(Mutex::new(Stored {
            version: 0,
            tokens: kept,
        }));
        all.insert(file.to_owned(), Arc::downgrade(&shared));
        Self(shared)
    }

    pub(super) fn get(&self) -> Stored {
        lock(&self.0).clone()
    }

    pub(super) fn set(&self, tokens: Option<String>) -> u64 {
        let mut stored = lock(&self.0);
        stored.version += 1;
        stored.tokens = tokens;
        stored.version
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_has_the_same_tokens_everywhere_until_nobody_uses_them() {
        let file = Path::new("/a/tasks.db");
        let (app, work) = (Shared::of(file, Some("old".into())), Shared::of(file, None));
        assert_eq!(work.get().tokens.as_deref(), Some("old"));
        assert_eq!(work.set(Some("new".into())), 1);
        assert_eq!(app.get().tokens.as_deref(), Some("new"));
        let other = Shared::of(Path::new("/b/tasks.db"), None);
        assert_eq!(other.get().tokens, None);
        drop((app, work));
        assert_eq!(Shared::of(file, None).get().tokens, None);
    }
}
