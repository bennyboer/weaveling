use std::future::Future;
use std::ops::Deref;
use std::time::Duration;

use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::shared::components::blocks;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::paged::{Page, Paged};
use crate::shared::networking::problem::Refused;
use crate::speech;

/// How long typing in a search field must pause before the list is asked for.
const SEARCH_AFTER: Duration = Duration::from_millis(300);

/// A list the operator can search and page through.
/// It reads as the list itself, and adds the term searched for.
pub(super) struct Searched<T: Send + Sync + 'static> {
    search: RwSignal<String>,
    list: Paged<T>,
}

impl<T: Send + Sync + 'static> Clone for Searched<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: Send + Sync + 'static> Copy for Searched<T> {}

impl<T: Send + Sync + 'static> Deref for Searched<T> {
    type Target = Paged<T>;

    fn deref(&self) -> &Paged<T> {
        &self.list
    }
}

impl<T: Clone + Send + Sync + 'static> Searched<T> {
    pub(super) fn new() -> Self {
        Self {
            search: RwSignal::new(String::new()),
            list: Paged::new(),
        }
    }

    /// Loads a page with `fetch`, which is given the search term and the cursor.
    /// Without a cursor the page replaces the list, with one it is added to it.
    pub(super) fn load<Fu>(
        self,
        after: Option<String>,
        refused: Refused,
        fetch: impl FnOnce(String, Option<String>) -> Fu + 'static,
    ) where
        Fu: Future<Output = Result<Page<T>, ApiError>> + 'static,
    {
        let search = self.search.get_untracked();
        self.list.load(
            after,
            move |failed| refused.tell(failed),
            move |after| fetch(search, after),
        );
    }

    fn searching(self) -> bool {
        !self.search.with(|term| term.trim().is_empty())
    }

    /// The search field in the head of the list.
    /// Its label is only read out; the hint inside the field shows what to type.
    /// The list is asked for only once typing has paused for `SEARCH_AFTER`, not at every key.
    pub(super) fn finding(
        self,
        label: &'static str,
        hint: &'static str,
        load: impl Fn() + Copy + 'static,
    ) -> impl IntoView {
        let waiting = StoredValue::new(None::<TimeoutHandle>);
        on_cleanup(move || {
            if let Some(handle) = waiting.get_value() {
                handle.clear();
            }
        });

        html::label().class("finding").child((
            html::span()
                .class("visually-hidden")
                .child(speech::said(label)),
            html::input()
                .r#type("search")
                .attr("placeholder", move || speech::say(hint))
                .prop("value", move || self.search.get())
                .on(ev::input, move |event| {
                    self.search.set(event_target_value(&event));
                    if let Some(handle) = waiting.get_value() {
                        handle.clear();
                    }
                    waiting.set_value(
                        set_timeout(
                            move || {
                                waiting.set_value(None);
                                load();
                            },
                            SEARCH_AFTER,
                        )
                        .ok(),
                    );
                }),
        ))
    }

    /// What is said when the list is empty: that nothing matches the search, or that there is nothing at all.
    pub(super) fn empty(self, no_match: &'static str, none: &'static str) -> impl IntoView {
        move || {
            self.nothing().then(|| {
                html::p()
                    .class("hint")
                    .child(speech::said(if self.searching() { no_match } else { none }))
            })
        }
    }

    /// The button that loads the next page of the list, if there is one.
    pub(super) fn more(
        self,
        load: impl Fn(String) + Clone + Send + Sync + 'static,
    ) -> impl IntoView {
        move || {
            let load = load.clone();
            self.next.get().map(|next| {
                blocks::more(
                    "storage-more",
                    move || self.loading.get(),
                    move |_| load(next.clone()),
                )
            })
        }
    }
}
