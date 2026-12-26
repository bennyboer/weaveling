use leptos::prelude::*;
use leptos::{IntoView, html, view};
use leptos_router::components::A;

use crate::accounts::{CurrentSession, SignInState};
use crate::notifications::invited;
use crate::notifications::invited::Invited;
use crate::notifications::notice::{Group, Notice};
use crate::notifications::notice_row;
use crate::notifications::noticed::Noticed;
use crate::shared::browser::route;
use crate::shared::components::disclosure::Disclosure;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;
use crate::speech::Speech;

pub fn bell_in_masthead() -> impl IntoView {
    let session = expect_context::<CurrentSession>();
    let signed_in = Memo::new(move |_| matches!(session.state(), SignInState::SignedIn(_)));

    move || signed_in.get().then(|| Bell::of_the_account().view())
}

/// The bell in the masthead: how many notices wait, and, opened, the invitations and the notices
/// in one list.
#[derive(Clone, Copy)]
struct Bell {
    disclosure: Disclosure,
    invited: Invited,
    noticed: Noticed,
    notices: Memo<Vec<Notice>>,
}

impl Bell {
    fn of_the_account() -> Self {
        let invited = Invited::following();
        let noticed = Noticed::following();
        Self {
            disclosure: Disclosure::new(),
            invited,
            noticed,
            notices: Memo::new(move |_| {
                let mut all = invited.notices();
                all.extend(noticed.notices());
                all
            }),
        }
    }

    fn close(self) {
        self.disclosure.close();
    }

    /// How many notices wait: those held, and those the bell does not hold yet.
    fn waiting(self) -> u64 {
        u64::try_from(self.notices.with(Vec::len)).unwrap_or(u64::MAX) + self.noticed.more()
    }

    fn view(self) -> impl IntoView {
        self.disclosure
            .holder()
            .class("bell")
            .child((self.button(), self.disclosure.shown(move || self.menu())))
    }

    /// The bell itself, which opens and closes it, with how many notices wait.
    fn button(self) -> impl IntoView {
        let speech = expect_context::<Speech>();
        let labelled = move || match self.waiting() {
            0 => speech.say("notifications"),
            waiting => speech.say_with("notifications-waiting", &[("count", waiting.into())]),
        };

        self.disclosure
            .button()
            .class("bell-button")
            .attr("aria-label", labelled)
            .attr("title", labelled)
            .attr("aria-haspopup", "dialog")
            .child((icons::mark(Icon::Bell), move || {
                let waiting = self.waiting();
                (waiting > 0).then(|| {
                    html::span()
                        .class("count")
                        .attr("aria-hidden", "true")
                        .child(waiting.to_string())
                })
            }))
    }

    /// The bell opened: its head, what was refused, and the notices, or that there are none.
    fn menu(self) -> impl IntoView {
        html::div()
            .class("menu bell-menu")
            .role("dialog")
            .attr("aria-label", speech::said("notifications"))
            .child((
                self.head(),
                self.invited.refused(),
                self.noticed.refused(),
                move || {
                    let held = self.notices.get();
                    (
                        held.is_empty().then(|| {
                            html::p()
                                .class("none")
                                .child(speech::said("notifications-none"))
                        }),
                        (!held.is_empty()).then(|| self.listed(held)),
                        self.more_waiting(),
                    )
                },
            ))
    }

    /// How many more notices wait than the bell holds, where any do.
    fn more_waiting(self) -> impl IntoView {
        let more = self.noticed.more();

        (more > 0).then(|| {
            html::p().class("more").child(speech::say_with(
                "notifications-more",
                &[("count", more.into())],
            ))
        })
    }

    fn head(self) -> impl IntoView {
        html::div().class("bell-head").child((
            html::h2().child(speech::said("notifications")),
            view! {
                <A
                    href=route::NOTIFICATION_SETTINGS
                    attr:class="settings"
                    attr:aria-label=speech::said("notification-settings-heading")
                    attr:title=speech::said("notification-settings-heading")
                    on:click=move |_| self.close()
                >
                    {icons::mark(Icon::Cogwheel)}
                </A>
            },
        ))
    }

    /// The notices in one list, what asks to be done first: what could not be delivered,
    /// then invitations, then what was shared, mentions and roles.
    fn listed(self, mut held: Vec<Notice>) -> impl IntoView + use<> {
        held.sort_by_key(|notice| Group::ALL.iter().position(|group| *group == notice.group()));

        html::ul().class("notices").child(
            held.into_iter()
                .map(|notice| match notice {
                    Notice::Invitation(invitation) => {
                        invited::row(self.invited, invitation).into_any()
                    }
                    Notice::News(news) => {
                        notice_row::row(self.noticed, news, move || self.close()).into_any()
                    }
                })
                .collect::<Vec<_>>(),
        )
    }
}
