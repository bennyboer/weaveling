use leptos::prelude::*;
use leptos::{IntoView, ev, html, view};
use leptos_router::components::A;

use crate::accounts::{CurrentSession, SignInState};
use crate::shared::browser::route;
use crate::shared::browser::theme;
use crate::shared::components::disclosure;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;
use crate::speech::picker;

pub fn more_menu(project: Option<String>, sharing: RwSignal<bool>) -> impl IntoView {
    let open = RwSignal::new(false);
    let button: NodeRef<html::Button> = NodeRef::new();
    let session = expect_context::<CurrentSession>();
    let signed_in = Memo::new(move |_| matches!(session.state(), SignInState::SignedIn(_)));

    let clicking_away = window_event_listener(ev::click, move |_| open.set(false));
    let escaping = window_event_listener(ev::keydown, move |event| {
        if event.key() == "Escape" {
            open.set(false);
        }
    });
    on_cleanup(move || {
        clicking_away.remove();
        escaping.remove();
    });

    html::div()
        .class("more")
        .on(ev::click, crate::shared::components::clicks::kept_inside)
        .on(
            ev::keydown,
            disclosure::closed_on_escape(
                move || open.get_untracked(),
                move || open.set(false),
                button,
            ),
        )
        .child((
            html::button()
                .node_ref(button)
                .r#type("button")
                .class("more-button")
                .attr("aria-label", speech::said("masthead-more"))
                .attr("title", speech::said("masthead-more"))
                .attr("aria-haspopup", "dialog")
                .attr("aria-expanded", move || open.get().to_string())
                .on(ev::click, move |_| open.update(|open| *open = !*open))
                .child(icons::mark(Icon::More)),
            move || {
                open.get().then(|| {
                    html::div()
                        .class("menu more-menu")
                        .role("dialog")
                        .attr("aria-label", speech::said("masthead-more"))
                        .child((
                            signed_in
                                .get()
                                .then(|| project.clone())
                                .flatten()
                                .map(|project| this_project(project, open, sharing, button)),
                            html::section()
                                .child((html::h2().child(speech::said("theme")), theme::picker())),
                            html::section().child((
                                html::h2().child(speech::said("language")),
                                picker::picker(),
                            )),
                        ))
                })
            },
        ))
}

fn this_project(
    project: String,
    open: RwSignal<bool>,
    sharing: RwSignal<bool>,
    button: NodeRef<html::Button>,
) -> impl IntoView {
    html::section().class("this-project").child((
        html::h2().child(speech::said("masthead-this-project")),
        html::div().class("actions").child((
            view! {
                <A href=route::members(&project) on:click=move |_| open.set(false)>
                    {icons::mark(Icon::People)}
                    <span>{speech::said("members-link")}</span>
                </A>
            },
            html::button()
                .r#type("button")
                .on(ev::click, move |_| {
                    open.set(false);
                    disclosure::focus_given_back(button);
                    sharing.set(true);
                })
                .child((
                    icons::mark(Icon::Share),
                    html::span().child(speech::said("share")),
                )),
        )),
    ))
}
