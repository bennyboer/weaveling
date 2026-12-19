use leptos::prelude::*;
use leptos::{IntoView, component, html, view};
use leptos_router::components::A;
use leptos_router::hooks;

use crate::app::project_page;
use crate::invitations::listing;
use crate::invitations::service::InvitedInto;
use crate::members::people;
use crate::members::people::People;
use crate::shared::browser::route;
use crate::shared::components::blocks;
use crate::shared::components::blocks::{ListCard, PageFrame};
use crate::shell;
use crate::shell::Inside;
use crate::speech;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    People,
    Invited,
}

#[component]
pub fn MembersPage() -> impl IntoView {
    members_page(Section::People)
}

#[component]
pub fn MembersInvitedPage() -> impl IntoView {
    members_page(Section::Invited)
}

fn members_page(section: Section) -> impl IntoView {
    let params = hooks::use_params_map();

    move || {
        params.read().get("project").map(|project| {
            let people = People::asked(route::project_id(&project));
            let held = StoredValue::new(project.clone());

            project_page::unless_gone(&project, move || {
                crate::app::members::members(section, held.get_value(), people)
            })
        })
    }
}

/// The members of a project under its masthead, on the section asked for: the people, or those invited.
fn members(section: Section, project: String, people: People) -> impl IntoView {
    (
        shell::masthead(Some(Inside::of(&project, None))),
        blocks::page(PageFrame {
            style_class: "members-page",
            heading: speech::said("members-heading"),
            lead: Some("members-hint"),
            tabs: sections(project.clone(), people),
            content: match section {
                Section::People => (
                    blocks::list_card(ListCard {
                        style_class: "people",
                        heading: speech::said("members-people"),
                        tools: inviting(project, people),
                        body: people::people(people),
                        foot: (),
                    }),
                    roles(),
                )
                    .into_any(),
                Section::Invited => listing::invitations_listing(InvitedInto::Project(
                    route::project_id(&project).to_string(),
                ))
                .into_any(),
            },
        }),
    )
}

fn sections(project: String, people: People) -> impl IntoView {
    let invited = route::members_invited(&project);

    blocks::tabs(
        "members-sections",
        (
            view! {
                <A href=route::members(&project) exact=true>
                    {speech::said("members-people")}
                </A>
            },
            move || {
                people.owning().then(|| {
                    view! { <A href=invited.clone()>{speech::said("members-invited")}</A> }
                })
            },
        ),
    )
}

/// The link in the head of the people list that leads to inviting someone.
/// Only owners may invite, so only they see it.
fn inviting(project: String, people: People) -> impl IntoView {
    let invited = route::members_invited(&project);

    move || {
        people.owning().then(|| {
            view! {
                <A href=invited.clone() attr:class="button invite-someone">
                    {speech::said("members-invite-someone")}
                </A>
            }
        })
    }
}

/// What each role may do, as one small card per role.
fn roles() -> impl IntoView {
    html::div().class("roles").child(blocks::cards(
        [
            ("members-role-owner", "members-role-owner-may"),
            ("members-role-author", "members-role-author-may"),
            ("members-role-reader", "members-role-reader-may"),
        ]
        .into_iter()
        .map(|(role, may)| {
            blocks::card(
                "role",
                (
                    html::h3().child(speech::said(role)),
                    html::p().class("hint").child(speech::said(may)),
                ),
            )
        })
        .collect_view(),
    ))
}
