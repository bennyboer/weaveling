use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::guests::model::Joined;
use crate::guests::ways_in::Shared;
use crate::moment;
use crate::speech;

/// A link that lets someone in, as its page holds it: its token, what it shares, whether it asks a password,
/// the address it was made for, if any, and the guest once joined.
#[derive(Clone, Copy)]
pub(crate) struct FollowedLink {
    pub(crate) token: StoredValue<String>,
    pub(crate) shared: StoredValue<Shared>,
    pub(crate) asks_password: bool,
    /// The address the link was made for, if any.
    pub(crate) invited_as: StoredValue<Option<String>>,
    pub(crate) joined: RwSignal<Option<Joined>>,
}

impl FollowedLink {
    /// Who shares it and what, and until when it is open.
    pub(crate) fn shared(self) -> impl IntoView {
        self.shared.with_value(|held| {
            crate::guests::followed_link::shared(
                held.shared_by.clone(),
                held.subject_name.clone(),
                held.open_until,
            )
        })
    }
}

/// Who shares it and what, and until when it is open.
pub(crate) fn shared(
    shared_by: Option<String>,
    subject_name: String,
    open_until: Option<time::OffsetDateTime>,
) -> impl IntoView {
    let from = move || match &shared_by {
        Some(by) => {
            let mut told = FluentArgs::new();
            told.set("by", by.clone());
            speech::say_with_args("guest-shared-by", &told)
        }
        None => speech::say("guest-shared"),
    };
    let open = move || match open_until {
        Some(until) => {
            let mut told = FluentArgs::new();
            told.set("day", moment::human_day(until));
            speech::say_with_args("guest-open-until", &told)
        }
        None => speech::say("guest-open"),
    };

    html::div().class("shared").child((
        html::p().class("hint").child(from),
        html::h1().child(subject_name),
        html::p().class("chip open").child(open),
    ))
}
