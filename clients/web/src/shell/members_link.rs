use fluent_bundle::FluentArgs;
use leptos::either::Either;
use leptos::prelude::*;
use leptos::{IntoView, view};
use leptos::{html, task};
use leptos_router::components::A;

use crate::accounts::{CurrentSession, SignInState};
use crate::avatar;
use crate::icons;
use crate::icons::Icon;
use crate::members::listed::Member;
use crate::members::service as members;
use crate::route;
use crate::speech::Speech;

pub(super) const AVATARS_SHOWN: usize = 3;

pub(super) fn members_link(project: String) -> impl IntoView {
    let session = expect_context::<CurrentSession>();
    let signed_in = Memo::new(move |_| matches!(session.state(), SignInState::SignedIn(_)));
    let project = StoredValue::new(project);

    move || {
        signed_in
            .get()
            .then(|| project.with_value(|project| MembersLink::of(project).view()))
    }
}

/// The link to a project's members in the masthead, showing the first few of them.
/// Built once, it asks who the members are.
#[derive(Clone, Copy)]
pub(super) struct MembersLink {
    project: StoredValue<String>,
    known: RwSignal<Vec<Member>>,
}

impl MembersLink {
    fn of(project: &str) -> Self {
        let known = RwSignal::new(Vec::<Member>::new());
        let id = route::project_id(project).to_string();
        task::spawn_local(async move {
            if let Ok(found) = members::members_of(&id).await {
                _ = known.try_set(found.people);
            }
        });

        Self {
            project: StoredValue::new(project.to_owned()),
            known,
        }
    }

    /// What the link is named: the members by name, or the members as such while none are known.
    fn labelled(self, speech: Speech) -> String {
        let held = self.known.get();
        if held.is_empty() {
            return speech.say("members-link");
        }
        let mut told = FluentArgs::new();
        told.set(
            "names",
            held.iter()
                .map(|member| {
                    member
                        .name
                        .clone()
                        .unwrap_or_else(|| speech.say("members-unnamed"))
                })
                .collect::<Vec<_>>()
                .join(", "),
        );
        speech.say_with_args("members-link-of", &told)
    }

    fn view(self) -> impl IntoView {
        let speech = expect_context::<Speech>();
        let labelled = move || self.labelled(speech);
        let known = self.known;

        view! {
            <A
                href=self.project.with_value(|project| route::members(project))
                attr:class="members-link"
                attr:aria-label=labelled
                attr:title=labelled
            >
                {move || {
                    let held = known.get();
                    if held.is_empty() {
                        Either::Left(icons::mark(Icon::People))
                    } else {
                        Either::Right(stacked(held))
                    }
                }}
            </A>
        }
    }
}

pub(super) fn stacked(held: Vec<Member>) -> impl IntoView {
    let more = |shown: usize| {
        let beyond = held.len().saturating_sub(shown);
        (beyond > 0).then(|| format!("+{beyond}"))
    };
    let beyond = more(AVATARS_SHOWN);

    html::span().class("stack").child((
        held.iter()
            .take(AVATARS_SHOWN)
            .map(|member| {
                avatar::avatar(
                    &member.account,
                    member.name.as_deref(),
                    member.picture.as_deref(),
                )
            })
            .collect::<Vec<_>>(),
        beyond.map(|beyond| {
            html::span()
                .class("avatar more")
                .attr("aria-hidden", "true")
                .child(beyond)
        }),
    ))
}
