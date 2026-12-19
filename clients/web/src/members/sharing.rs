use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, view};
use leptos_router::components::A;

use crate::accounts::{CurrentSession, SignInState};
use crate::dialog;
use crate::icons;
use crate::icons::Icon;
use crate::invitations::invited::Invited;
use crate::invitations::service::InvitedInto;
use crate::members::people;
use crate::members::people::People;
use crate::route;
use crate::speech;
use crate::speech::Speech;

pub fn share_in_masthead(
    project: String,
    named: Signal<String>,
    open: RwSignal<bool>,
    in_row: Signal<bool>,
) -> impl IntoView {
    let session = expect_context::<CurrentSession>();
    let signed_in = Memo::new(move |_| matches!(session.state(), SignInState::SignedIn(_)));
    let project = StoredValue::new(project);

    move || signed_in.get().then(|| share(project, named, open, in_row))
}

fn share(
    project: StoredValue<String>,
    named: Signal<String>,
    open: RwSignal<bool>,
    in_row: Signal<bool>,
) -> impl IntoView {
    let close = move || open.set(false);

    (
        move || in_row.get().then(|| share_button(open)),
        move || {
            open.get()
                .then(|| ProjectSharing::of(project.get_value(), named).view(close))
        },
    )
}

fn share_button(open: RwSignal<bool>) -> impl IntoView {
    html::button()
        .r#type("button")
        .class("share-button")
        .attr("aria-label", speech::said("share"))
        .attr("title", speech::said("share"))
        .attr("aria-haspopup", "dialog")
        .on(ev::click, move |_| open.set(true))
        .child((
            icons::mark(Icon::Share),
            html::span()
                .class("share-word")
                .attr("aria-hidden", "true")
                .child(speech::said("share")),
        ))
}

/// The dialog that shares a project: its people, and for an owner the invitations and the form that invites.
/// Built once it is opened, it reads the people, and the invitations once you are found to own the project.
#[derive(Clone, Copy)]
struct ProjectSharing {
    project: StoredValue<String>,
    named: Signal<String>,
    people: People,
    invited: Invited,
    owning: Memo<bool>,
}

impl ProjectSharing {
    fn of(project: String, named: Signal<String>) -> Self {
        let id = route::project_id(&project);
        let people = People::asked(id.clone());
        let invited = Invited::unasked(InvitedInto::Project(id.to_string()));
        let owning = Memo::new(move |_| people.owning());
        Effect::new(move |_| {
            if owning.get() {
                invited.load(None);
            }
        });

        Self {
            project: StoredValue::new(project),
            named,
            people,
            invited,
            owning,
        }
    }

    fn view(self, close: impl Fn() + Copy + Send + Sync + 'static) -> impl IntoView {
        let speech = expect_context::<Speech>();
        let named = self.named;
        let titled = Signal::derive(move || {
            let mut told = FluentArgs::new();
            told.set("project", named.get());
            speech.say_with_args("share-title", &told)
        });
        let (owning, invited) = (self.owning, self.invited);

        dialog::modal(
            titled,
            "share",
            close,
            html::div().class("sharing").child((
                move || owning.get().then(|| invited.form()),
                html::section().child((
                    html::h3().child(speech::said("share-people")),
                    people::people(self.people),
                )),
                move || {
                    owning.get().then(|| {
                        html::section().child((
                            html::h3().child(speech::said("share-invited")),
                            invited.list(),
                        ))
                    })
                },
                self.project.with_value(|project| {
                    view! {
                        <A href=route::members(project) attr:class="all-members">
                            {speech::said("share-all-members")}
                        </A>
                    }
                }),
            )),
        )
    }
}
