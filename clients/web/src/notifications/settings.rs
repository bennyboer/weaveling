use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::task;
use leptos::{IntoView, component, ev, html};

use crate::accounts::{CurrentSession, SignInState};
use crate::act::{Act, Here};
use crate::blocks;
use crate::blocks::{ListCard, PageFrame, Row};
use crate::notifications::service;
use crate::problem::Refused;
use crate::quiet_note::QuietNote;
use crate::shell;
use crate::speech;

/// A kind of notice someone chooses how to hear of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Mentioned,
    FeedbackGiven,
    Replied,
    SharedWithYou,
    InvitedToProject,
    RoleChanged,
}

/// How someone hears of a kind of notice as the dropdown offers it: the channels it reaches them by, put together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Bell,
    Mail,
    BellAndMail,
    Nothing,
}

/// The way chosen for each kind of notice the client knows, in the order the server tells them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings(pub Vec<(Kind, Way)>);

impl Kind {
    pub const ALL: [Kind; 6] = [
        Kind::Mentioned,
        Kind::FeedbackGiven,
        Kind::Replied,
        Kind::SharedWithYou,
        Kind::InvitedToProject,
        Kind::RoleChanged,
    ];

    /// The kind as the server names it.
    pub fn named(self) -> &'static str {
        match self {
            Self::Mentioned => "mentioned",
            Self::FeedbackGiven => "feedback-given",
            Self::Replied => "replied",
            Self::SharedWithYou => "shared-with-you",
            Self::InvitedToProject => "invited-to-project",
            Self::RoleChanged => "role-changed",
        }
    }

    /// The kind the server names so, if the client knows it.
    pub fn of(named: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.named() == named)
    }

    fn title(self) -> &'static str {
        match self {
            Self::Mentioned => "notification-settings-mentioned",
            Self::FeedbackGiven => "notification-settings-feedback",
            Self::Replied => "notification-settings-replied",
            Self::SharedWithYou => "notification-settings-shared",
            Self::InvitedToProject => "notification-settings-invited",
            Self::RoleChanged => "notification-settings-role",
        }
    }

    fn hint(self) -> &'static str {
        match self {
            Self::Mentioned => "notification-settings-mentioned-hint",
            Self::FeedbackGiven => "notification-settings-feedback-hint",
            Self::Replied => "notification-settings-replied-hint",
            Self::SharedWithYou => "notification-settings-shared-hint",
            Self::InvitedToProject => "notification-settings-invited-hint",
            Self::RoleChanged => "notification-settings-role-hint",
        }
    }

    /// The ways the dropdown offers for the kind.
    /// An invitation always waits in the bell to be answered, so it can only be mailed or not.
    fn ways(self) -> &'static [Way] {
        match self {
            Self::InvitedToProject => &[Way::Mail, Way::Nothing],
            Self::Mentioned
            | Self::FeedbackGiven
            | Self::Replied
            | Self::SharedWithYou
            | Self::RoleChanged => &Way::ALL,
        }
    }
}

impl Way {
    pub const ALL: [Way; 4] = [Way::Bell, Way::Mail, Way::BellAndMail, Way::Nothing];

    /// The way as an option of the choice names it.
    fn named(self) -> &'static str {
        match self {
            Self::Bell => "bell",
            Self::Mail => "mail",
            Self::BellAndMail => "bell-and-mail",
            Self::Nothing => "nothing",
        }
    }

    fn of(named: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|way| way.named() == named)
    }

    fn message(self) -> &'static str {
        match self {
            Self::Bell => "notification-way-bell",
            Self::Mail => "notification-way-mail",
            Self::BellAndMail => "notification-way-both",
            Self::Nothing => "notification-way-nothing",
        }
    }
}

impl Settings {
    fn chosen(&mut self, kind: Kind, way: Way) {
        for (held, held_way) in &mut self.0 {
            if *held == kind {
                *held_way = way;
            }
        }
    }
}

/// The page where someone chooses, for each kind of notice, whether it comes by the bell, by mail, both or not at all.
#[component]
pub fn NotificationSettingsPage() -> impl IntoView {
    let session = expect_context::<CurrentSession>();

    (
        shell::masthead(None),
        blocks::page(PageFrame {
            style_class: "notification-settings",
            heading: speech::said("notifications"),
            lead: Some("notification-settings-lead"),
            tabs: (),
            content: move || match session.state() {
                SignInState::SignedIn(account) => {
                    Some(NotificationChoices::of_account(account.email).view())
                }
                _ => None,
            },
        }),
    )
}

/// Each kind of notice with the way chosen for it, a new choice kept at once.
#[derive(Clone, Copy)]
struct NotificationChoices {
    email: StoredValue<String>,
    held: RwSignal<Option<Settings>>,
    refused: Refused,
    choosing: Act<(Kind, Way)>,
}

impl NotificationChoices {
    fn of_account(email: String) -> Self {
        let note = expect_context::<QuietNote>();
        let held = RwSignal::new(None::<Settings>);
        let refused = Refused::new();
        let choices = Self {
            email: StoredValue::new(email),
            held,
            refused,
            choosing: Act::new(move |(kind, way): (Kind, Way), _: Here| {
                refused.clear();

                async move {
                    match service::choose_way(kind, way).await {
                        Ok(()) => {
                            _ = held.try_update(|held| {
                                if let Some(settings) = held {
                                    settings.chosen(kind, way);
                                }
                            });
                            note.tell(speech::say("notification-settings-saved"));
                        }
                        Err(failure) => {
                            refused.tell(failure);
                            _ = held.try_update(|_| ());
                        }
                    }
                }
            }),
        };
        choices.ask();

        choices
    }

    fn ask(self) {
        task::spawn_local(async move {
            match service::settings().await {
                Ok(settings) => _ = self.held.try_set(Some(settings)),
                Err(failure) => self.refused.tell(failure),
            }
        });
    }

    fn view(self) -> impl IntoView {
        let mut mail_to = FluentArgs::new();
        mail_to.set("email", self.email.get_value());

        (
            self.refused.shown(),
            blocks::list_card(ListCard {
                style_class: "notification-kinds",
                heading: speech::said("notification-settings-kinds"),
                tools: (),
                body: (
                    html::p().class("hint").child(speech::say_with_args(
                        "notification-settings-mail-to",
                        &mail_to,
                    )),
                    blocks::rows(move || {
                        self.held.get().map(|settings| {
                            settings
                                .0
                                .into_iter()
                                .map(|(kind, way)| choice(kind, way, self.choosing))
                                .collect_view()
                        })
                    }),
                ),
                foot: (),
            }),
        )
    }
}

/// One kind of notice, named and told, with the way chosen for it.
fn choice(kind: Kind, way: Way, choosing: Act<(Kind, Way)>) -> impl IntoView {
    let id = format!("way-{}", kind.named());

    blocks::row(Row {
        leading: (),
        name: html::label()
            .attr("for", id.clone())
            .child(speech::said(kind.title())),
        detail: speech::said(kind.hint()),
        marks: (),
        actions: html::select()
            .id(id)
            .on(ev::change, move |event| {
                if let Some(chosen) = Way::of(&event_target_value(&event)) {
                    choosing.start((kind, chosen));
                }
            })
            .child(
                kind.ways()
                    .iter()
                    .copied()
                    .map(|option| {
                        html::option()
                            .value(option.named())
                            .prop("selected", option == way)
                            .child(speech::said(option.message()))
                    })
                    .collect_view(),
            ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_reads_back_from_the_name_its_option_gives_it() {
        // expect: each way is found again by its option's name, and nothing else is
        for way in Way::ALL {
            assert_eq!(Way::of(way.named()), Some(way));
        }
        assert_eq!(Way::of("smoke-signals"), None);
    }

    #[test]
    fn every_kind_reads_back_from_its_name_and_one_unknown_does_not() {
        // expect: each kind is found again by the name the server gives it, a kind not known yet is not
        for kind in Kind::ALL {
            assert_eq!(Kind::of(kind.named()), Some(kind));
        }
        assert_eq!(Kind::of("deadline-near"), None);
    }

    #[test]
    fn an_invitation_is_offered_only_mail_or_nothing_and_every_other_kind_all_four_ways() {
        // expect: an invitation waits in the bell anyway, every other kind may come by any way
        assert_eq!(Kind::InvitedToProject.ways(), &[Way::Mail, Way::Nothing]);
        assert_eq!(Kind::Mentioned.ways(), &Way::ALL);
    }

    #[test]
    fn a_way_chosen_for_one_kind_leaves_the_others_as_they_were() {
        // given: the ways a new account starts with
        let mut settings = Settings(vec![
            (Kind::Mentioned, Way::BellAndMail),
            (Kind::SharedWithYou, Way::BellAndMail),
            (Kind::RoleChanged, Way::Bell),
        ]);

        // when: changed roles are to come by mail
        settings.chosen(Kind::RoleChanged, Way::Mail);

        // then: that kind alone changed
        assert_eq!(
            settings.0,
            vec![
                (Kind::Mentioned, Way::BellAndMail),
                (Kind::SharedWithYou, Way::BellAndMail),
                (Kind::RoleChanged, Way::Mail),
            ]
        );
    }
}
