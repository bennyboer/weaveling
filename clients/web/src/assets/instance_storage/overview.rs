use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos::{IntoView, ev, html};

use crate::assets::instance_storage::limit_dialog::LimitDialog;
use crate::assets::instance_storage::searched::Searched;
use crate::assets::model::{AccountStorage, ProjectOwner, ProjectStorage, Usage};
use crate::assets::service;
use crate::assets::storage_page;
use crate::shared::components::avatar;
use crate::shared::components::blocks;
use crate::shared::components::blocks::{ListCard, Row};
use crate::shared::networking::problem::Refused;
use crate::shared::size;
use crate::speech;
use crate::speech::Speech;

/// The operator's overview of the storage: what the instance uses, the accounts and projects that use any,
/// each list searched and read a page at a time, and the account whose limit is being changed.
/// Built once, it reads what the instance uses and the first page of each list.
#[derive(Clone, Copy)]
pub(super) struct StorageOverview {
    instance: RwSignal<Option<Usage>>,
    accounts: Searched<AccountStorage>,
    projects: Searched<ProjectStorage>,
    pub(super) refused: Refused,
    limiting: RwSignal<Option<AccountStorage>>,
    speech: Speech,
}

/// The operator's overview of the storage: what the instance uses, and each account and project that uses any.
pub fn storage_overview() -> impl IntoView {
    StorageOverview::of_the_instance().view()
}

impl StorageOverview {
    fn of_the_instance() -> Self {
        let overview = Self {
            instance: RwSignal::new(None),
            accounts: Searched::new(),
            projects: Searched::new(),
            refused: Refused::new(),
            limiting: RwSignal::new(None),
            speech: expect_context::<Speech>(),
        };
        overview.load_accounts(None);
        overview.load_projects(None);
        spawn_local(async move {
            match service::instance().await {
                Ok(usage) => overview.instance.set(Some(usage)),
                Err(failed) => overview.refused.tell(failed),
            }
        });

        overview
    }

    fn load_accounts(self, after: Option<String>) {
        self.accounts
            .load(after, self.refused, |search, after| async move {
                service::accounts(&search, after.as_deref()).await
            });
    }

    fn load_projects(self, after: Option<String>) {
        self.projects
            .load(after, self.refused, |search, after| async move {
                service::projects(&search, after.as_deref()).await
            });
    }

    /// Opens the dialog that changes the limit of an account.
    fn change_limit_of(self, account: AccountStorage) {
        self.refused.clear();
        self.limiting.set(Some(account));
    }

    pub(super) fn stop_limiting(self) {
        self.refused.clear();
        self.limiting.set(None);
    }

    /// Closes the limit dialog once the limit is changed, and reads the accounts anew.
    pub(super) fn limited(self) {
        self.limiting.set(None);
        self.load_accounts(None);
    }

    fn view(self) -> impl IntoView {
        let speech = self.speech;

        (
            move || {
                self.instance.get().map(|usage| {
                    blocks::usage_card(
                        storage_page::used(usage, speech),
                        speech::said("instance-storage-hint"),
                    )
                })
            },
            move || {
                self.limiting
                    .with(Option::is_none)
                    .then(|| self.refused.shown())
            },
            blocks::cards((self.accounts_card(), self.projects_card())),
            move || {
                self.limiting
                    .get()
                    .map(|account| LimitDialog::for_account(account, self).view())
            },
        )
    }

    fn accounts_card(self) -> impl IntoView {
        blocks::list_card(ListCard {
            style_class: "storage-accounts",
            heading: speech::said("instance-storage-accounts"),
            tools: self.accounts.finding(
                "instance-storage-find",
                "instance-storage-find-hint",
                move || self.load_accounts(None),
            ),
            body: (
                self.accounts
                    .empty("instance-storage-no-match", "instance-storage-none"),
                blocks::rows(move || {
                    self.accounts
                        .listed
                        .get()
                        .into_iter()
                        .map(|account| self.account_listed(account))
                        .collect_view()
                }),
            ),
            foot: self
                .accounts
                .more(move |next| self.load_accounts(Some(next))),
        })
    }

    fn projects_card(self) -> impl IntoView {
        let speech = self.speech;

        blocks::list_card(ListCard {
            style_class: "storage-projects",
            heading: speech::said("instance-storage-projects"),
            tools: self.projects.finding(
                "instance-storage-find-project",
                "instance-storage-find-project-hint",
                move || self.load_projects(None),
            ),
            body: (
                self.projects.empty(
                    "instance-storage-no-project-match",
                    "instance-storage-no-projects",
                ),
                blocks::rows(move || {
                    self.projects
                        .listed
                        .get()
                        .into_iter()
                        .map(|project| {
                            crate::assets::instance_storage::overview::project_listed(
                                project, speech,
                            )
                        })
                        .collect_view()
                }),
            ),
            foot: self
                .projects
                .more(move |next| self.load_projects(Some(next))),
        })
    }

    fn account_listed(self, account: AccountStorage) -> impl IntoView {
        let speech = self.speech;
        let usage = Usage {
            used: account.used,
            most: account.most,
        };
        let limitable = account.most.is_some();
        let name = crate::assets::instance_storage::overview::named(&account);
        let avatar = avatar::avatar(account.account.as_str(), account.name.as_deref(), None);
        let email = account
            .email
            .clone()
            .map(|email| html::span().class("email").child(email));
        let own_limit = account.own_limit;
        let asked = StoredValue::new(account);

        blocks::row(Row {
            leading: avatar,
            name,
            detail: (
                email,
                crate::assets::instance_storage::overview::gauge(usage, speech),
            ),
            marks: own_limit.then(|| blocks::mark(speech::said("instance-storage-own-limit"))),
            actions: limitable.then(|| {
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| self.change_limit_of(asked.get_value()))
                    .child(speech::said("instance-storage-change-limit"))
            }),
        })
    }
}

/// How much a row uses, as a small bar with the words beside it.
/// Without a limit there is no bar, only the words.
fn gauge(usage: Usage, speech: Speech) -> impl IntoView {
    html::span().class("gauge").child((
        usage.most.map(|most| {
            html::meter()
                .attr("min", 0)
                .attr("max", most as f64)
                .attr("value", usage.used as f64)
                .attr("aria-hidden", "true")
        }),
        html::span()
            .class("used")
            .child(crate::assets::instance_storage::overview::usage_told(
                usage, speech,
            )),
    ))
}

/// How much is used of a limit, for example "2 MB of 1 GB used", or only "2 MB used" without a limit.
fn usage_told(usage: Usage, speech: Speech) -> impl Fn() -> String + Send + Sync + 'static {
    move || {
        let used = size::worded(usage.used, speech.language());
        match usage.most {
            Some(most) => speech.say_with(
                "storage-used",
                &[
                    ("used", used.into()),
                    ("most", size::worded(most, speech.language()).into()),
                ],
            ),
            None => speech.say_with("storage-used-unbounded", &[("used", used.into())]),
        }
    }
}

/// The owners of a project as a row names them: by name and email, by name, or else by account.
fn owners_named(owners: &[ProjectOwner]) -> String {
    owners
        .iter()
        .map(|owner| match (&owner.name, &owner.email) {
            (Some(name), Some(email)) => format!("{name} ({email})"),
            (Some(name), None) => name.clone(),
            _ => owner.account.to_string(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn project_listed(project: ProjectStorage, speech: Speech) -> impl IntoView {
    let owners = crate::assets::instance_storage::overview::owners_named(&project.owners);
    let has_owners = !project.owners.is_empty();
    let name = project
        .name
        .clone()
        .unwrap_or_else(|| project.project.to_string());

    blocks::row(Row {
        leading: avatar::avatar(project.project.as_str(), Some(&name), None),
        name: name.clone(),
        detail: (
            has_owners.then(|| {
                html::span().class("owners").child(move || {
                    speech.say_with(
                        "instance-storage-owners",
                        &[("names", owners.as_str().into())],
                    )
                })
            }),
            crate::assets::instance_storage::overview::gauge(
                Usage {
                    used: project.used,
                    most: project.most,
                },
                speech,
            ),
        ),
        marks: (),
        actions: (),
    })
}

/// The name an account is shown by: its name, or else its id.
pub(super) fn named(account: &AccountStorage) -> String {
    account
        .name
        .clone()
        .unwrap_or_else(|| account.account.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::model::AccountId;

    #[test]
    fn owners_are_named_by_name_and_email_by_name_or_else_by_account() {
        // given:
        let owners = [
            ProjectOwner {
                account: AccountId::from("account_1".to_owned()),
                name: Some("Ada".to_owned()),
                email: Some("ada@example.org".to_owned()),
            },
            ProjectOwner {
                account: AccountId::from("account_2".to_owned()),
                name: Some("Ben".to_owned()),
                email: None,
            },
            ProjectOwner {
                account: AccountId::from("account_3".to_owned()),
                name: None,
                email: Some("cy@example.org".to_owned()),
            },
        ];

        // when:
        let named = crate::assets::instance_storage::overview::owners_named(&owners);

        // then:
        assert_eq!(named, "Ada (ada@example.org), Ben, account_3");
    }
}
