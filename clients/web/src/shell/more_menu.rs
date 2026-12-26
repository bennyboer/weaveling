use leptos::prelude::*;
use leptos::{IntoView, ev, html, view};
use leptos_router::components::A;

use crate::accounts::{CurrentSession, SignInState};
use crate::shared::browser::route;
use crate::shared::browser::theme;
use crate::shared::components::disclosure::Disclosure;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;
use crate::speech::picker;

pub fn more_menu(project: Option<String>, sharing: RwSignal<bool>) -> impl IntoView {
    let disclosure = Disclosure::new();
    let session = expect_context::<CurrentSession>();
    let signed_in = Memo::new(move |_| matches!(session.state(), SignInState::SignedIn(_)));

    disclosure.holder().class("more").child((
        disclosure
            .button()
            .class("more-button")
            .attr("aria-label", speech::said("masthead-more"))
            .attr("title", speech::said("masthead-more"))
            .attr("aria-haspopup", "dialog")
            .child(icons::mark(Icon::More)),
        disclosure.shown(move || {
            html::div()
                .class("menu more-menu")
                .role("dialog")
                .attr("aria-label", speech::said("masthead-more"))
                .child((
                    signed_in
                        .get()
                        .then(|| project.clone())
                        .flatten()
                        .map(|project| this_project(project, disclosure, sharing)),
                    html::section()
                        .child((html::h2().child(speech::said("theme")), theme::picker())),
                    html::section()
                        .child((html::h2().child(speech::said("language")), picker::picker())),
                ))
        }),
    ))
}

fn this_project(project: String, disclosure: Disclosure, sharing: RwSignal<bool>) -> impl IntoView {
    html::section().class("this-project").child((
        html::h2().child(speech::said("masthead-this-project")),
        html::div().class("actions").child((
            view! {
                <A href=route::members(&project) on:click=move |_| disclosure.close()>
                    {icons::mark(Icon::People)}
                    <span>{speech::said("members-link")}</span>
                </A>
            },
            html::button()
                .r#type("button")
                .on(ev::click, move |_| {
                    disclosure.close();
                    disclosure.give_focus_back();
                    sharing.set(true);
                })
                .child((
                    icons::mark(Icon::Share),
                    html::span().child(speech::said("share")),
                )),
        )),
    ))
}
