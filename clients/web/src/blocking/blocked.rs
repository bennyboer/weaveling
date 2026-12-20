use leptos::prelude::*;
use leptos::{IntoView, component, ev, html, task};

use crate::accounts::{CurrentSession, SignInState};
use crate::blocking::service;
use crate::blocking::service::{Blocked, BlockedProject};
use crate::shared::components::blocks;
use crate::shared::components::blocks::{ListCard, PageFrame, Row};
use crate::shared::components::quiet_note::QuietNote;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::problem::Refused;
use crate::shell;
use crate::speech;

/// Whose blocks are listed: the account's signed in, or an address's,
/// by the token of the link mailed to it, `nowhere` telling once that link leads nowhere.
#[derive(Clone, Copy)]
pub(crate) enum Whose {
    Account,
    Address {
        token: StoredValue<String>,
        nowhere: RwSignal<bool>,
    },
}

/// The page where someone sees what they keep from reaching them, and allows it again.
/// For now that is the projects kept from inviting them.
#[component]
pub fn BlockedPage() -> impl IntoView {
    let session = expect_context::<CurrentSession>();

    (
        shell::masthead(None),
        blocks::page(PageFrame {
            style_class: "blocked",
            heading: speech::said("blocked-heading"),
            lead: Some("blocked-lead"),
            tabs: (),
            content: move || {
                matches!(session.state(), SignInState::SignedIn(_))
                    .then(|| BlockedList::of(Whose::Account).view())
            },
        }),
    )
}

/// What the account or the address blocks: the projects kept from inviting, each with Allow again,
/// and mail from the instance, where it is blocked, with Mail me again.
#[derive(Clone, Copy)]
pub(crate) struct BlockedList {
    whose: Whose,
    held: RwSignal<Option<Blocked>>,
    refused: Refused,
    note: QuietNote,
}

impl BlockedList {
    pub(crate) fn of(whose: Whose) -> Self {
        let list = Self {
            whose,
            held: RwSignal::new(None),
            refused: Refused::new(),
            note: expect_context::<QuietNote>(),
        };
        list.ask();

        list
    }

    fn ask(self) {
        task::spawn_local(async move {
            let found = match self.whose {
                Whose::Account => service::blocked().await,
                Whose::Address { token, .. } => {
                    service::blocked_for_address(&token.get_value()).await
                }
            };
            match (found, self.whose) {
                (Ok(blocked), _) => _ = self.held.try_set(Some(blocked)),
                (Err(ApiError::NotFound(_)), Whose::Address { nowhere, .. }) => {
                    _ = nowhere.try_set(true);
                }
                (Err(failure), _) => self.refused.tell(failure),
            }
        });
    }

    /// Lets the project invite again; once it may, it leaves the list.
    fn allow_project(self, id: StoredValue<String>) {
        self.refused.clear();
        task::spawn_local(async move {
            match crate::blocking::blocked::allowed_again(self.whose, &id.get_value()).await {
                Ok(()) => {
                    _ = self.held.try_update(|held| {
                        if let Some(held) = held {
                            id.with_value(|id| held.projects.retain(|blocked| &blocked.id != id));
                        }
                    });
                    self.note.tell(speech::say("blocked-projects-allowed"));
                }
                Err(failure) => self.refused.tell(failure),
            }
        });
    }

    /// Lets the instance mail again.
    fn allow_mail(self, block: StoredValue<String>) {
        self.refused.clear();
        task::spawn_local(async move {
            match crate::blocking::blocked::allowed_again(self.whose, &block.get_value()).await {
                Ok(()) => {
                    _ = self.held.try_update(|held| {
                        if let Some(held) = held {
                            held.mail = None;
                        }
                    });
                    self.note.tell(speech::say("blocked-mail-allowed"));
                }
                Err(failure) => self.refused.tell(failure),
            }
        });
    }

    pub(crate) fn view(self) -> impl IntoView {
        (
            blocks::list_card(ListCard {
                style_class: "blocked-projects",
                heading: speech::said("blocked-projects"),
                tools: (),
                body: (self.refused.shown(), move || self.projects()),
                foot: (),
            }),
            move || {
                self.held
                    .get()
                    .and_then(|blocked| blocked.mail)
                    .map(|block| self.mail(block))
            },
        )
    }

    fn projects(self) -> AnyView {
        let none = match self.whose {
            Whose::Account => "blocked-projects-none",
            Whose::Address { .. } => "blocked-address-projects-none",
        };

        match self.held.get().map(|blocked| blocked.projects) {
            None => ().into_any(),
            Some(projects) => {
                if projects.is_empty() {
                    return html::p().class("hint").child(speech::said(none)).into_any();
                }
                blocks::rows(
                    projects
                        .into_iter()
                        .map(|project| self.project(project))
                        .collect_view(),
                )
                .into_any()
            }
        }
    }

    /// One project kept from inviting, named where it is known, with Allow again.
    fn project(self, project: BlockedProject) -> impl IntoView {
        let id = StoredValue::new(project.id);
        let name = project
            .name
            .unwrap_or_else(|| speech::say("notice-unnamed-project"));

        blocks::row(Row {
            leading: (),
            name,
            detail: speech::said("blocked-projects-hint"),
            marks: (),
            actions: html::button()
                .r#type("button")
                .on(ev::click, move |_| self.allow_project(id))
                .child(speech::said("blocked-projects-allow")),
        })
    }

    /// Mail from the instance, blocked, with Mail me again.
    fn mail(self, block: String) -> impl IntoView {
        let block = StoredValue::new(block);
        let instance = window().location().host().unwrap_or_default();

        blocks::list_card(ListCard {
            style_class: "blocked-mail",
            heading: speech::said("blocked-mail"),
            tools: (),
            body: blocks::rows(blocks::row(Row {
                leading: (),
                name: speech::say_with(
                    "blocked-mail-stopped",
                    &[("instance", instance.as_str().into())],
                ),
                detail: speech::said("blocked-mail-hint"),
                marks: (),
                actions: html::button()
                    .r#type("button")
                    .on(ev::click, move |_| self.allow_mail(block))
                    .child(speech::said("blocked-mail-allow")),
            })),
            foot: (),
        })
    }
}

/// Lifts a block of the account, or of the address through its link.
async fn allowed_again(whose: Whose, block: &str) -> Result<(), ApiError> {
    match whose {
        Whose::Account => service::allow_again(block).await,
        Whose::Address { token, .. } => {
            service::allow_again_for_address(&token.get_value(), block).await
        }
    }
}
