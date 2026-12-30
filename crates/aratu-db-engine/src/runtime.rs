//! What the engine asks of the running app. Aratu hides these functions from its documentation and can change them in any
//! version, so nothing else in this crate calls them.

// On Apple platforms SQLite is a library of the system, and all code in a process uses the same one.
pub(crate) const IS_SQLITE_IN_THE_APP: bool =
    cfg!(any(feature = "bundled", not(target_vendor = "apple")));

pub(crate) fn code_version() -> u32 {
    aratu::code_version()
}

pub(crate) fn is_recorded() -> bool {
    aratu::is_taped()
}

pub(crate) fn is_replayed() -> bool {
    aratu::is_played()
}

pub(crate) fn recorded_fact(name: &'static str, find: impl FnOnce() -> bool) -> bool {
    aratu::fact_of_now(name, find)
}

pub(crate) fn is_launching() -> bool {
    aratu::is_opening()
}

pub(crate) fn has_slow_disk() -> bool {
    aratu::has_slow_disk()
}

pub(crate) fn set_slow_disk(is_slow: bool) {
    aratu::set_slow_disk(is_slow);
}
