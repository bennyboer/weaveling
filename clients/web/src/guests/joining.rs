use leptos::prelude::*;
use leptos::{IntoView, html, task};

use crate::accounts::{CurrentSession, SignInState};
use crate::guests::followed_link::FollowedLink;
use crate::guests::model::{InvitedTo, Joined, Subject};
use crate::guests::reading;
use crate::guests::service;
use crate::guests::ways_in::{Shared, WaysIn};
use crate::projects::model::ProjectId;
use crate::shared::browser::route;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::problem;
use crate::shell;
use crate::speech;

/// What the page holds of the link: nothing yet, what it leads to, or that it leads nowhere.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Asked {
    Asking,
    Told(InvitedTo),
    Nowhere,
    Failed(ApiError),
}

/// The page a link to a reading copy leads to, signed in or not: what it leads to and who shares it,
/// joining as a guest, under a name, or as oneself; only as oneself where the link was made for an account;
/// or, where the link lets nobody in, only that.
pub fn invited_page(token: String) -> impl IntoView {
    InvitedPage::of_link(token).view()
}

/// The page a link leads to, as `invited_page` tells: what the link leads to, once asked, and the guest once joined.
#[derive(Clone, Copy)]
struct InvitedPage {
    token: StoredValue<String>,
    asked: RwSignal<Asked>,
    joined: RwSignal<Option<Joined>>,
}

impl InvitedPage {
    fn of_link(token: String) -> Self {
        let page = Self {
            token: StoredValue::new(token),
            asked: RwSignal::new(Asked::Asking),
            joined: RwSignal::new(None),
        };
        page.ask_where_it_leads();

        page
    }

    fn ask_where_it_leads(self) {
        let token = self.token.get_value();
        task::spawn_local(async move {
            _ = self.asked.try_set(match service::invited_to(&token).await {
                Ok(Some(told)) => Asked::Told(told),
                Ok(None) => Asked::Nowhere,
                Err(failure) => Asked::Failed(failure),
            });
        });
    }

    fn view(self) -> impl IntoView {
        (
            shell::masthead(None),
            html::main()
                .class("signing-in guest-page guest-invited")
                .child(move || match self.joined.get() {
                    Some(joined) => joined_card(joined).into_any(),
                    None => self.shown().into_any(),
                }),
        )
    }

    /// What the link leads to, as it was told.
    fn shown(self) -> AnyView {
        match self.asked.get() {
            Asked::Asking => ().into_any(),
            Asked::Failed(failure) => problem::problem(failure).into_any(),
            Asked::Nowhere => nobody_let_in("guest-nowhere-title", "guest-nowhere").into_any(),
            Asked::Told(InvitedTo::AlreadyMember { project, subject }) => {
                crate::guests::joining::into_own_project(&project, &subject);
                ().into_any()
            }
            Asked::Told(InvitedTo::Full) => {
                nobody_let_in("guest-full-title", "guest-full").into_any()
            }
            Asked::Told(InvitedTo::Closed) => {
                nobody_let_in("guest-closed-title", "guest-closed").into_any()
            }
            Asked::Told(InvitedTo::Open {
                shared_by,
                subject_name,
                open_until,
                asks_password,
                email,
                for_account,
            }) => {
                let shared = Shared {
                    shared_by,
                    subject_name,
                    open_until,
                };
                let link = FollowedLink {
                    token: self.token,
                    shared: StoredValue::new(shared),
                    asks_password,
                    invited_as: StoredValue::new(email.filter(|_| !for_account)),
                    joined: self.joined,
                };
                if for_account {
                    (link.shared(), for_an_account(link)).into_any()
                } else {
                    for_anyone(link).into_any()
                }
            }
        }
    }
}

/// A link made for anyone: signed out where accounts are kept, the ways in to choose from;
/// signed in, joining as oneself or as a guest; where no accounts are kept, joining as a guest.
fn for_anyone(link: FollowedLink) -> impl IntoView {
    let session = expect_context::<CurrentSession>();
    let signed_out = Memo::new(move |_| match session.state() {
        SignInState::Unknown => None,
        SignInState::SignedOut | SignInState::OwingSecondFactor(_) => Some(true),
        _ => Some(false),
    });

    move || match signed_out.get() {
        None => ().into_any(),
        Some(true) => untrack(|| WaysIn::for_link(link)).view().into_any(),
        Some(false) => (
            link.shared(),
            crate::guests::joining_form::joining_form(link, false),
            crate::guests::own_link_again::own_link_again(link.token.get_value()),
        )
            .into_any(),
    }
}

/// A link made for an account: joining as itself once signed in; signed out, only asked to sign in,
/// as the notice that brought the link waits in the account's notifications.
fn for_an_account(link: FollowedLink) -> impl IntoView {
    let session = expect_context::<CurrentSession>();

    move || match session.state() {
        SignInState::Unknown => ().into_any(),
        SignInState::SignedIn(_) => {
            crate::guests::joining_form::joining_form(link, true).into_any()
        }
        _ => (
            html::p()
                .class("hint")
                .child(speech::said("guest-for-account")),
            html::a()
                .class("button primary")
                .attr("href", route::WORKSPACE)
                .child(speech::said("guest-for-account-sign-in")),
        )
            .into_any(),
    }
}

/// Once a guest joined: their own link, to keep, and whether it was mailed too, and the way into what they read.
fn joined_card(joined: Joined) -> impl IntoView {
    let Some(token) = joined.personal_link else {
        return ().into_any();
    };
    let address = format!(
        "{}{}",
        window().location().origin().unwrap_or_default(),
        route::personal_link(&token)
    );

    (
        html::h1().child(speech::said("guest-own-link-title")),
        html::p()
            .class("hint")
            .child(speech::said("guest-own-link")),
        html::div().class("own-link").child((
            html::input()
                .r#type("text")
                .attr("readonly", "")
                .attr("aria-label", speech::said("guest-own-link-label"))
                .prop("value", address.clone()),
            crate::shared::components::copy_button::copy_button("guest-copy-own-link", address),
        )),
        joined.mailed.then(|| {
            html::p()
                .class("notice")
                .role("status")
                .child(speech::said("guest-own-link-mailed"))
        }),
        reading::into_reading("guest-start", None),
    )
        .into_any()
}

/// A member of the project reads the subject in it, so the link leads them there instead of to joining.
/// The page is loaded anew, as the link's page lies outside the router's routes.
fn into_own_project(project: &ProjectId, subject: &Subject) {
    let Subject::ReadingCopy(copy) = subject;
    _ = window()
        .location()
        .replace(&route::reading_copy(project.as_str(), copy.as_str()));
}

/// A link that lets nobody in, telling neither who shares it nor what, as a link may have been passed on.
fn nobody_let_in(title: &'static str, told: &'static str) -> impl IntoView {
    (
        html::h1().child(speech::said(title)),
        html::p().class("hint").child(speech::said(told)),
    )
}
