use leptos::prelude::*;
use leptos::{IntoView, component, html};
use leptos_router::hooks;

use crate::accounts::service as accounts;
use crate::avatar;
use crate::blocks;
use crate::blocks::PageFrame;
use crate::shell;
use crate::speech;

/// Someone as others who know them see them: the name they signed up with, and the picture they show if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub account: String,
    pub name: String,
    pub picture: Option<String>,
}

/// What the page holds of the person: nothing yet, them, or word that they are not there for whoever looks.
#[derive(Clone, PartialEq)]
enum Held {
    Asking,
    Shown(Profile),
    NotThere,
}

/// Someone's own page, reached from a mention: who they are, for whoever shares a project with them.
/// It holds little yet, and says so.
#[component]
pub fn PersonPage() -> impl IntoView {
    Person::at_the_address().view()
}

/// The person the address names, as their page holds them.
/// Built once, it asks for them again whenever the address names someone else.
#[derive(Clone, Copy)]
struct Person {
    held: RwSignal<Held>,
}

impl Person {
    fn at_the_address() -> Self {
        let params = hooks::use_params_map();
        let held = RwSignal::new(Held::Asking);
        Effect::new(move |_| {
            let Some(account) = params.read().get("account") else {
                return;
            };
            held.set(Held::Asking);
            leptos::task::spawn_local(async move {
                _ = held.try_set(match accounts::profile(&account).await {
                    Ok(profile) => Held::Shown(profile),
                    Err(_) => Held::NotThere,
                });
            });
        });

        Self { held }
    }

    fn view(self) -> impl IntoView {
        let held = self.held;

        (
            shell::masthead(None),
            blocks::page(PageFrame {
                style_class: "person",
                heading: move || match held.get() {
                    Held::Shown(profile) => profile.name,
                    Held::Asking => String::new(),
                    Held::NotThere => speech::say("person-not-there-heading"),
                },
                lead: None,
                tabs: (),
                content: move || match held.get() {
                    Held::Asking => ().into_any(),
                    Held::NotThere => html::p()
                        .class("lead")
                        .child(speech::said("person-not-there"))
                        .into_any(),
                    Held::Shown(profile) => crate::members::person::card(profile).into_any(),
                },
            }),
        )
    }
}

fn card(profile: Profile) -> impl IntoView {
    html::div().class("person-card").child((
        html::div().class("person-picture").child(avatar::avatar(
            &profile.account,
            Some(&profile.name),
            profile.picture.as_deref(),
        )),
        html::p()
            .class("person-more-later")
            .child(speech::said("person-more-later")),
    ))
}
