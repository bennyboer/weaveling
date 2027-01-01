use leptos::prelude::*;
use leptos::{IntoView, ev, html, view};
use leptos_router::components::A;
use leptos_router::hooks;

use crate::accounts::{CurrentSession, Screen};
use crate::projects::open_project::OpenProject;
use crate::shared::browser::route;
use crate::shared::components::disclosure::Disclosure;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::shell;
use crate::shell::Views;
use crate::speech;
use crate::writing::section_shown::ShownIn;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Label {
    Home,
    Said(&'static str),
    View(&'static str),
    Project(String),
    Idea(String),
    SectionShown(String, ShownIn),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Crumb {
    label: Label,
    leads_to: Option<String>,
}

/// The path from the user's projects to the page shown, read from the page's address.
/// Every step except the last is a link back; a project's view is a switch to its other views.
pub fn path_bar(views: Option<Views>) -> impl IntoView {
    let session = expect_context::<CurrentSession>();
    let screen = session.screen();
    let location = hooks::use_location();

    move || {
        (screen.get() == Screen::Work).then(|| {
            let crumbs = crumbs_of(&location.pathname.get());
            let last = crumbs.len().saturating_sub(1);
            let folded = crate::shell::path::folded_on_a_phone(&crumbs);

            html::nav()
                .class("path")
                .attr("aria-label", speech::said("path"))
                .child(
                    html::ol().child((
                        (folded > 0).then(|| fold(crumbs[..folded].to_vec())),
                        crumbs
                            .into_iter()
                            .enumerate()
                            .map(|(at, crumb)| step(crumb, at == last, at < folded, views.clone()))
                            .collect_view(),
                    )),
                )
        })
    }
}

/// The most steps a phone shows in full. A longer path shows its last two behind a fold.
const UNFOLDED_ON_A_PHONE: usize = 3;

/// How many steps from the start a phone folds away: none while the path is short,
/// and all but the last two once it is longer.
fn folded_on_a_phone(crumbs: &[Crumb]) -> usize {
    if crumbs.len() > UNFOLDED_ON_A_PHONE {
        crumbs.len() - 2
    } else {
        0
    }
}

/// The first step on a phone when the path is long: a button opening a list of the steps folded away.
/// Larger screens hide it and show every step.
fn fold(folded: Vec<Crumb>) -> impl IntoView {
    let disclosure = Disclosure::new();

    html::li().class("fold").child((
        disclosure.holder().class("fold-switch").child((
            disclosure
                .button()
                .class("fold-button")
                .attr("aria-label", speech::said("path-fold"))
                .attr("title", speech::said("path-fold"))
                .child(icons::mark(Icon::Ellipsis)),
            disclosure.shown(move || {
                html::nav()
                    .class("fold-list")
                    .attr("aria-label", speech::said("path-fold"))
                    .on(ev::click, move |_| disclosure.close())
                    .child(
                        folded
                            .iter()
                            .map(crate::shell::path::folded_step)
                            .collect_view(),
                    )
            }),
        )),
        html::span()
            .class("between")
            .attr("aria-hidden", "true")
            .child(icons::mark(Icon::Closed)),
    ))
}

/// A step folded away, in the fold's list: a link where it leads somewhere, its name otherwise.
fn folded_step(crumb: &Crumb) -> AnyView {
    let home = crumb.label == Label::Home;
    let named = (
        home.then(|| icons::mark(Icon::Home)),
        html::span().child(named(&crumb.label)),
    );

    match crumb.leads_to.clone() {
        Some(href) => view! { <A href=href exact=true>{named}</A> }.into_any(),
        None => html::span().class("passing").child(named).into_any(),
    }
}

fn step(crumb: Crumb, here: bool, folded: bool, views: Option<Views>) -> impl IntoView {
    let home = crumb.label == Label::Home;
    let switching = matches!(crumb.label, Label::View(_))
        .then_some(views)
        .flatten();
    let leads_to = crumb.leads_to.clone();
    let section_shown = match &crumb.label {
        Label::SectionShown(project, shown_in) => Some((project.clone(), *shown_in)),
        _ => None,
    };
    let named = move || {
        if home {
            (
                icons::mark(Icon::Home),
                html::span().class("unseen").child(named(&crumb.label)),
            )
                .into_any()
        } else {
            named(&crumb.label).into_any()
        }
    };

    let shown = match (section_shown, switching, leads_to, here) {
        (Some((project, shown_in)), _, _, _) => {
            crate::writing::section_shown::switch(project, shown_in).into_any()
        }
        (None, Some(views), _, _) => shell::views_switch(views, here).into_any(),
        (None, None, _, true) => html::span()
            .attr("aria-current", "page")
            .child(named)
            .into_any(),
        (None, None, Some(href), false) => view! { <A href=href exact=true>{named}</A> }.into_any(),
        (None, None, None, false) => html::span().class("passing").child(named).into_any(),
    };

    html::li()
        .class(("home", home))
        .class(("folded", folded))
        .child((
            shown,
            (!here).then(|| {
                html::span()
                    .class("between")
                    .attr("aria-hidden", "true")
                    .child(icons::mark(Icon::Closed))
            }),
        ))
}

fn named(label: &Label) -> String {
    match label {
        Label::Home => speech::say("path-home"),
        Label::Said(message) | Label::View(message) => speech::say(message),
        Label::Project(segment) => expect_context::<OpenProject>()
            .name()
            .unwrap_or_else(|| route::named(segment)),
        Label::Idea(segment) => route::named(segment),
        Label::SectionShown(..) => speech::say("section-shown"),
    }
}

fn crumbs_of(pathname: &str) -> Vec<Crumb> {
    let segments: Vec<&str> = pathname.split('/').filter(|s| !s.is_empty()).collect();
    let projects = Crumb {
        label: Label::Home,
        leads_to: Some(route::WORKSPACE.to_owned()),
    };
    let further = match segments.as_slice() {
        [] => vec![],
        ["trash"] => vec![Crumb::said("trash-heading", None)],
        ["invitation"] => vec![Crumb::said("path-invitation", None)],
        ["setup"] => vec![Crumb::said("set-up-heading", None)],
        ["people", _] => vec![Crumb::said("path-person", None)],
        ["shared-with-you"] => vec![Crumb::said("shared-with-you", None)],
        ["shared"] | ["shared-with-you", _, _] => vec![Crumb::said(
            "shared-with-you",
            Some(route::SHARED_WITH_YOU.to_owned()),
        )],
        ["account", rest @ ..] => crate::shell::path::in_the_account(rest),
        ["instance", rest @ ..] => crate::shell::path::in_the_instance(rest),
        ["projects", project, rest @ ..] => crate::shell::path::in_a_project(project, rest),
        _ => vec![Crumb::missing()],
    };

    std::iter::once(projects).chain(further).collect()
}

impl Crumb {
    /// A crumb that says a message, leading somewhere or not.
    fn said(message: &'static str, leads_to: Option<String>) -> Self {
        Self {
            label: Label::Said(message),
            leads_to,
        }
    }

    /// A crumb naming one of a project's views, leading to it or not.
    fn view(message: &'static str, leads_to: Option<String>) -> Self {
        Self {
            label: Label::View(message),
            leads_to,
        }
    }

    /// The crumb of a page the path does not know.
    fn missing() -> Self {
        Self::said("path-missing", None)
    }
}

/// The crumbs under the account: the account, and the page of it shown.
fn in_the_account(rest: &[&str]) -> Vec<Crumb> {
    let heading = match rest {
        [] => return vec![Crumb::said("path-account", None)],
        ["security"] => "security-heading",
        ["storage"] => "storage-heading",
        ["notifications"] => "notifications",
        ["blocked"] => "blocked-heading",
        _ => return vec![Crumb::missing()],
    };

    vec![
        Crumb::said("path-account", Some(route::ACCOUNT.to_owned())),
        Crumb::said(heading, None),
    ]
}

/// The crumbs under the instance: managing it, and the page of it shown.
fn in_the_instance(rest: &[&str]) -> Vec<Crumb> {
    let manage = Crumb::said("account-menu-operator", Some("/instance".to_owned()));
    match rest {
        [] | ["accounts"] => vec![manage, Crumb::said("instance-accounts-heading", None)],
        ["invitations"] => vec![manage, Crumb::said("instance-invitations-heading", None)],
        ["storage"] => vec![manage, Crumb::said("storage-heading", None)],
        _ => vec![Crumb::missing()],
    }
}

/// The crumbs under a project: the project, the view shown, and what in it is shown.
fn in_a_project(project: &str, rest: &[&str]) -> Vec<Crumb> {
    let named = Crumb {
        label: Label::Project(project.to_owned()),
        leads_to: Some(route::writing(project)),
    };
    let further = match rest {
        [] => vec![],
        ["write"] => vec![
            Crumb::view("view-write", Some(route::writing(project))),
            Crumb {
                label: Label::SectionShown(project.to_owned(), ShownIn::Writing),
                leads_to: None,
            },
        ],
        ["write", "loose"] => vec![
            Crumb::view("view-write", Some(route::writing(project))),
            Crumb::said("writing-side-loose", None),
        ],
        ["read"] => vec![Crumb::view("view-read", None)],
        ["read", _] => vec![
            Crumb::view("view-read", Some(route::reading(project))),
            Crumb::said("reading-copy", None),
        ],
        ["board"] => vec![Crumb::view("view-board", None)],
        ["outline"] => vec![Crumb::view("view-outline", None)],
        ["ideas"] => vec![Crumb::view("view-ideas", None)],
        ["comments"] => vec![
            Crumb::view("view-comments", Some(route::comments(project))),
            Crumb {
                label: Label::SectionShown(project.to_owned(), ShownIn::Comments),
                leads_to: None,
            },
        ],
        ["comments", _] => vec![
            Crumb::view("view-comments", Some(route::comments(project))),
            Crumb::said("comments-piece", None),
        ],
        ["ideas", idea] => vec![
            Crumb::view("view-ideas", Some(route::pool(project))),
            Crumb {
                label: Label::Idea((*idea).to_owned()),
                leads_to: None,
            },
        ],
        ["members"] => vec![Crumb::said("members-heading", None)],
        ["members", "invited"] => vec![
            Crumb::said("members-heading", Some(route::members(project))),
            Crumb::said("members-invited", None),
        ],
        ["trash"] => vec![Crumb::said("trash-heading", None)],
        _ => return vec![Crumb::missing()],
    };

    std::iter::once(named).chain(further).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(pathname: &str) -> Vec<Label> {
        crumbs_of(pathname)
            .into_iter()
            .map(|crumb| crumb.label)
            .collect()
    }

    #[test]
    fn a_comment_on_its_own_page_is_under_the_comments_view() {
        // given: a comment's own page
        let crumbs = crumbs_of("/projects/the-loom~project_1/comments/comment_1");

        // expect: the project, the comments view leading back to all of them, and the comment
        assert_eq!(
            crumbs
                .iter()
                .map(|crumb| crumb.label.clone())
                .collect::<Vec<_>>(),
            vec![
                Label::Home,
                Label::Project("the-loom~project_1".to_owned()),
                Label::View("view-comments"),
                Label::Said("comments-piece"),
            ]
        );
        assert_eq!(
            crumbs[2].leads_to.as_deref(),
            Some("/projects/the-loom~project_1/comments")
        );
    }

    #[test]
    fn every_path_begins_at_home() {
        // expect: home alone at the root
        assert_eq!(labels("/"), vec![Label::Home]);
        // and: first everywhere else
        for pathname in [
            "/trash",
            "/instance/accounts",
            "/projects/loom-project_1/board",
            "/nowhere",
        ] {
            assert_eq!(labels(pathname)[0], Label::Home, "{pathname}");
        }
    }

    #[test]
    fn a_projects_views_name_the_project_and_lead_back_to_its_writing() {
        // when: the board of a project is shown
        let crumbs = crumbs_of("/projects/the-loom-project_1/board");

        // then: the project leads to its writing, and the board is where one is
        assert_eq!(
            crumbs[1],
            Crumb {
                label: Label::Project("the-loom-project_1".to_owned()),
                leads_to: Some(route::writing("the-loom-project_1")),
            }
        );
        assert_eq!(
            crumbs[2],
            Crumb {
                label: Label::View("view-board"),
                leads_to: None,
            }
        );
    }

    #[test]
    fn the_reading_view_is_named_under_its_project() {
        // expect: the project, then the reading view as where one is
        assert_eq!(
            labels("/projects/the-loom-project_1/read"),
            vec![
                Label::Home,
                Label::Project("the-loom-project_1".to_owned()),
                Label::View("view-read"),
            ]
        );
    }

    #[test]
    fn a_reading_copy_lies_under_the_reading_view() {
        // expect: the reading view leads back to the live work, and the copy is where one is
        assert_eq!(
            crumbs_of("/projects/the-loom-project_1/read/copy_1")[2..],
            [
                Crumb {
                    label: Label::View("view-read"),
                    leads_to: Some("/projects/the-loom-project_1/read".to_owned()),
                },
                Crumb {
                    label: Label::Said("reading-copy"),
                    leads_to: None,
                },
            ]
        );
    }

    #[test]
    fn an_idea_lies_under_the_projects_ideas() {
        // expect: the ideas lead to the pool, and the idea is where one is
        assert_eq!(
            crumbs_of("/projects/loom-project_1/ideas/the-fairy-idea_2"),
            vec![
                Crumb {
                    label: Label::Home,
                    leads_to: Some("/".to_owned()),
                },
                Crumb {
                    label: Label::Project("loom-project_1".to_owned()),
                    leads_to: Some(route::writing("loom-project_1")),
                },
                Crumb {
                    label: Label::View("view-ideas"),
                    leads_to: Some(route::pool("loom-project_1")),
                },
                Crumb {
                    label: Label::Idea("the-fairy-idea_2".to_owned()),
                    leads_to: None,
                },
            ]
        );
    }

    #[test]
    fn the_instance_pages_lie_under_managing_the_instance() {
        // expect: accounts, invitations and storage under managing the instance
        assert_eq!(
            labels("/instance/invitations"),
            vec![
                Label::Home,
                Label::Said("account-menu-operator"),
                Label::Said("instance-invitations-heading"),
            ]
        );
        // and: the storage too
        assert_eq!(
            labels("/instance/storage"),
            vec![
                Label::Home,
                Label::Said("account-menu-operator"),
                Label::Said("storage-heading"),
            ]
        );
    }

    #[test]
    fn ones_account_is_found_and_security_lies_under_it() {
        // expect: one's account on its own
        assert_eq!(
            labels("/account"),
            vec![Label::Home, Label::Said("path-account")]
        );
        // and: security under it
        assert_eq!(
            labels("/account/security"),
            vec![
                Label::Home,
                Label::Said("path-account"),
                Label::Said("security-heading"),
            ]
        );
        // and: storage under it
        assert_eq!(
            labels("/account/storage"),
            vec![
                Label::Home,
                Label::Said("path-account"),
                Label::Said("storage-heading"),
            ]
        );
        // and: the notification settings under it
        assert_eq!(
            labels("/account/notifications"),
            vec![
                Label::Home,
                Label::Said("path-account"),
                Label::Said("notifications"),
            ]
        );
        // and: what is blocked under it
        assert_eq!(
            labels("/account/blocked"),
            vec![
                Label::Home,
                Label::Said("path-account"),
                Label::Said("blocked-heading"),
            ]
        );
    }

    #[test]
    fn what_is_shared_with_you_is_found_and_one_shared_lies_under_it() {
        // expect: what is shared with you on its own
        assert_eq!(
            labels("/shared-with-you"),
            vec![Label::Home, Label::Said("shared-with-you")]
        );
        // and: one shared leading back to it
        assert_eq!(
            labels("/shared-with-you/reading_copy/copy_1"),
            vec![Label::Home, Label::Said("shared-with-you")]
        );
        // and: a link to something shared leading there too
        assert_eq!(
            labels(route::SHARED),
            vec![Label::Home, Label::Said("shared-with-you")]
        );
    }

    #[test]
    fn the_trash_of_a_project_lies_under_it_and_the_trash_of_projects_under_them() {
        // expect: the trash of a project under that project
        assert_eq!(
            labels("/projects/loom-project_1/trash"),
            vec![
                Label::Home,
                Label::Project("loom-project_1".to_owned()),
                Label::Said("trash-heading"),
            ]
        );
        // and: the trash of the projects right under them
        assert_eq!(
            labels(route::TRASH),
            vec![Label::Home, Label::Said("trash-heading")]
        );
    }

    #[test]
    fn the_writing_view_ends_its_path_in_the_section_shown() {
        // expect: the writing view leads back to the whole work, and the section shown is where one is
        assert_eq!(
            crumbs_of("/projects/loom-project_1/write")[2..],
            [
                Crumb {
                    label: Label::View("view-write"),
                    leads_to: Some(route::writing("loom-project_1")),
                },
                Crumb {
                    label: Label::SectionShown("loom-project_1".to_owned(), ShownIn::Writing),
                    leads_to: None,
                },
            ]
        );
    }

    #[test]
    fn the_comments_view_ends_its_path_in_the_section_shown() {
        // expect: the comments view leads back to all of them, and the section shown is where one is
        assert_eq!(
            crumbs_of("/projects/loom-project_1/comments")[2..],
            [
                Crumb {
                    label: Label::View("view-comments"),
                    leads_to: Some(route::comments("loom-project_1")),
                },
                Crumb {
                    label: Label::SectionShown("loom-project_1".to_owned(), ShownIn::Comments),
                    leads_to: None,
                },
            ]
        );
    }

    #[test]
    fn a_phone_shows_a_path_of_three_steps_in_full() {
        // given: paths of one, two and three steps
        for pathname in ["/", "/trash", "/projects/loom-project_1/board"] {
            // expect: nothing folded
            assert_eq!(folded_on_a_phone(&crumbs_of(pathname)), 0, "{pathname}");
        }
    }

    #[test]
    fn a_phone_folds_a_longer_path_to_its_last_two_steps() {
        // given: a path of four steps
        let crumbs = crumbs_of("/projects/loom-project_1/ideas/the-fairy-idea_2");

        // when: it is folded for a phone
        let folded = folded_on_a_phone(&crumbs);

        // then: home and the project are folded away, the ideas and the idea stay
        assert_eq!(folded, 2);
        assert_eq!(
            crumbs[folded..]
                .iter()
                .map(|crumb| crumb.label.clone())
                .collect::<Vec<_>>(),
            vec![
                Label::View("view-ideas"),
                Label::Idea("the-fairy-idea_2".to_owned()),
            ]
        );
    }

    #[test]
    fn an_address_leading_nowhere_says_so() {
        // expect: nothing found, under one's projects
        assert_eq!(
            labels("/projects/loom-project_1/elsewhere"),
            vec![Label::Home, Label::Said("path-missing")]
        );
    }
}
