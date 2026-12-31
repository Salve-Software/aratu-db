//! Rows that are loaded page by page, for a list without an end.

mod window;

use std::fmt;
use std::ops::Deref;

use aratu::{FromSignal, IntoItems, Items, Signal, batch, effect, signal, spawn};
use serde::de::DeserializeOwned;

use self::window::{Loaded, News, Window};
use crate::follow::{Follow, follow};
use crate::position::SortedBy;
use crate::{Database, Error, Live, Params, Value};

/// A query in an order in which no two rows are equal, as it ends with a key. `Database::pages` reads it.
pub trait PagedQuery: PartialEq + Send + 'static {
    /// Returns the columns of the order. They can be behind those that the type of a row takes.
    fn order(&self) -> &[SortedBy];

    /// Returns the statement for the first rows, or for all of them.
    fn first(&self, limit: Option<usize>) -> (String, Params);

    /// Returns the statements for the rows after the one with these values in the columns of the order. They are read one after
    /// the other until there are enough.
    fn after(&self, end: &[Value], limit: usize) -> Vec<(String, Params)>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct State {
    has_next: bool,
    answered: u32,
    starts: u32,
}

/// The rows of a query that are loaded so far, as a signal that `list_of` accepts. It has all that a `Live` has, follows the
/// writes like one, and loads the next page when it is asked to.
pub struct Pages<T: 'static> {
    rows: Live<T>,
    state: Signal<State>,
    asked: Signal<u32>,
    is_near_end: Signal<bool>,
    is_at_start: Signal<bool>,
}

impl<T> Pages<T> {
    fn new() -> Self {
        Self {
            rows: Live::new(),
            state: signal(State::default()),
            asked: signal(0),
            is_near_end: signal(false),
            is_at_start: signal(true),
        }
    }

    /// Returns whether there are more rows than those that are loaded. Reactive.
    pub fn has_next_page(self) -> bool {
        self.state.get().has_next
    }

    /// Returns whether the next page is on its way, for a spinner at the end of the list. Reactive.
    pub fn is_fetching_next_page(self) -> bool {
        self.state.get().answered != self.asked.get()
    }

    /// Loads the next page. It does nothing if there is none, or if it is on its way.
    pub fn fetch_next_page(self) {
        let is_asked = self.asked.get_untracked() != self.state.get_untracked().answered;
        if self.state.get_untracked().has_next && !is_asked {
            self.asked.update(|asked| *asked += 1);
        }
    }

    /// Returns how many queries the rows were of so far. A list that scrolls to its start when this changes shows the first rows
    /// of another query, as after another word was searched. Reactive.
    pub fn starts(self) -> u32 {
        self.state.get().starts
    }

    /// Returns the signal for `near_end` of a list: `near_end(600.0, tasks.near_end())`. While it is `true`, the next page is
    /// loaded.
    pub fn near_end(self) -> Signal<bool> {
        self.is_near_end
    }

    /// Returns the signal for `near_start` of a list: `near_start(0.0, tasks.at_start())`. While it is `false`, no loaded row
    /// makes room for a new one.
    pub fn at_start(self) -> Signal<bool> {
        self.is_at_start
    }

    // A list also tells that its end is near before it has placed the rows that came. The task runs after that, and ends with
    // the effect if the end is far by then.
    fn fetch_near_end(self) {
        let can_fetch = self.has_next_page() && self.error().is_none();
        if self.is_near_end.get() && can_fetch {
            spawn(async move { self.fetch_next_page() });
        }
    }

    // The list tells anew whether its end is near once it has its new rows. Until then nobody knows.
    fn take(self, answer: Result<Loaded<T>, Error>) -> Vec<T> {
        let mut old = Vec::new();
        batch(|| match answer {
            Ok(loaded) => {
                let Loaded {
                    rows,
                    has_next,
                    answered,
                    starts,
                } = loaded;
                if !matches!(rows, News::None) {
                    self.is_near_end.set(false);
                }
                match rows {
                    News::None => self.rows.confirm(),
                    News::More(rows) => self.rows.append(rows),
                    News::All(rows) => old = self.rows.replace(rows),
                }
                self.state.set(State {
                    has_next,
                    answered,
                    starts,
                });
            }
            Err(error) => {
                self.rows.fail(error);
                let answered = self.asked.get_untracked();
                self.state.update(|state| state.answered = answered);
            }
        });
        old
    }
}

impl<T> Clone for Pages<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Pages<T> {}

impl<T> fmt::Debug for Pages<T> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_struct("Pages").finish_non_exhaustive()
    }
}

impl<T> Deref for Pages<T> {
    type Target = Live<T>;

    fn deref(&self) -> &Self::Target {
        &self.rows
    }
}

impl<T: Clone + 'static> IntoItems<T, FromSignal> for Pages<T> {
    fn into_items(self) -> Items<T> {
        self.rows.into_items()
    }

    fn into_item_reader(self) -> impl Fn() -> Vec<T> + 'static {
        self.rows.into_item_reader()
    }
}

fn update_when_changed<V, Q>(
    follow: &Follow<Q>,
    value: Signal<V>,
    update: impl Fn(&mut Q, V) + Copy + Send + 'static,
) where
    V: Copy + PartialEq + Send + 'static,
    Q: crate::follow::Query,
{
    let follow = follow.clone();
    let mut known = value.get_untracked();
    effect(move || {
        let new = value.get();
        if new != known {
            known = new;
            follow.update(move |query| update(query, new));
        }
    });
}

pub(crate) fn pages<T, Q>(
    database: &Database,
    page: usize,
    query: impl Fn() -> Q + 'static,
) -> Pages<T>
where
    T: DeserializeOwned + Send + 'static,
    Q: PagedQuery,
{
    let pages = Pages::new();
    let taker = database.clone();
    let take = move |answer| taker.drop_rows(pages.take(answer));
    follow(database, Window::new(page), take, |follow| {
        update_when_changed(&follow, pages.asked, |window, _| window.ask_for_next());
        update_when_changed(&follow, pages.is_at_start, Window::set_at_start);
        effect(move || pages.fetch_near_end());
        effect(move || {
            let query = query();
            follow.update(move |window| window.start(query));
        });
    });
    pages
}
