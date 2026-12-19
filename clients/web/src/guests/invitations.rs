use leptos::prelude::*;
use leptos::task;

use crate::guests::model::GuestInvitation;
use crate::guests::service;
use crate::readings::reading_copies::ReadingCopyId;
use crate::shared::browser::moment;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::problem::Refused;

/// How many working links are listed before "Show all" unfolds the rest.
const SHOWN_AT_FIRST: usize = 4;

/// What a link's row asks before it is done: whether to withdraw it, or to mail it again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Question {
    Withdraw,
    MailAgain,
}

/// The link whose row asks something, and what.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Asked {
    invitation: String,
    question: Question,
}

/// What the dialog shows in place of the lists: nothing, a new link being made, or guests being invited by email.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Making {
    Nothing,
    Link,
    ByEmail,
}

/// How many invitations by email were made last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Invited {
    pub(crate) count: usize,
}

/// A copy's links as the dialog holds them: listed once asked for, the rest unfolded or not,
/// what is being made, whether guests may be invited by email and how the last invitations went,
/// which one is asked about before it is withdrawn, and what last failed.
#[derive(Clone, Copy)]
pub(crate) struct Invitations {
    pub(crate) copy: StoredValue<ReadingCopyId>,
    pub(crate) listed: RwSignal<Option<Vec<GuestInvitation>>>,
    pub(crate) showing_all: RwSignal<bool>,
    pub(crate) making: RwSignal<Making>,
    pub(crate) mails: RwSignal<bool>,
    pub(crate) invited: RwSignal<Option<Invited>>,
    asking: RwSignal<Option<Asked>>,
    /// The link whose row menu is open, if any.
    menu: RwSignal<Option<String>>,
    pub(crate) mailing_again: Act<String>,
    pub(crate) failed: Refused,
}

impl Invitations {
    pub(crate) fn of(copy: ReadingCopyId) -> Self {
        let listed = RwSignal::new(None);
        let failed = Refused::new();
        let invitations = Self {
            copy: StoredValue::new(copy),
            listed,
            showing_all: RwSignal::new(false),
            making: RwSignal::new(Making::Nothing),
            mails: RwSignal::new(false),
            invited: RwSignal::new(None),
            asking: RwSignal::new(None),
            menu: RwSignal::new(None),
            mailing_again: Act::new(move |invitation: String, _: Here| async move {
                if let Err(failure) = service::mail_again(&invitation).await {
                    failed.tell(failure);
                }
            }),
            failed,
        };
        invitations.asked();

        invitations
    }

    fn asked(self) {
        let copy = self.copy.get_value();
        task::spawn_local(async move {
            match service::invitations_to(&copy).await {
                Ok(listed) => _ = self.listed.try_set(Some(listed)),
                Err(failure) => self.failed.tell(failure),
            }
        });
        task::spawn_local(async move {
            if let Ok(mails) = service::mails_guests().await {
                _ = self.mails.try_set(mails);
            }
        });
    }

    /// The links shown: the newest few that work, or all of them once unfolded.
    pub(crate) fn shown(self) -> Vec<GuestInvitation> {
        let all = self.listed.get().unwrap_or_default();
        if self.showing_all.get() {
            return all;
        }

        all.into_iter()
            .filter(GuestInvitation::stands)
            .take(SHOWN_AT_FIRST)
            .collect()
    }

    /// How many there are in all, and how many of them are withdrawn, where some are not shown.
    pub(crate) fn folded(self) -> Option<(usize, usize)> {
        if self.showing_all.get() {
            return None;
        }
        let all = self.listed.get().unwrap_or_default();
        let withdrawn = all.iter().filter(|invitation| !invitation.stands()).count();

        (all.len() > self.shown().len()).then_some((all.len(), withdrawn))
    }

    /// Puts a link just made on top of the list held here, as the server's list catches up only a moment later.
    pub(crate) fn made(self, invitation: GuestInvitation) {
        self.listed
            .update(|listed| listed.get_or_insert_with(Vec::new).insert(0, invitation));
        self.invited.set(None);
        self.making.set(Making::Nothing);
    }

    /// Puts the links just made for addresses on top of the list held here, in the order they were given,
    /// and tells they are on their way.
    pub(crate) fn invited(self, made: Vec<GuestInvitation>) {
        self.invited.set(Some(Invited { count: made.len() }));
        self.added(made);
        self.making.set(Making::Nothing);
    }

    /// Puts links just made on top of the list held here, in the order they were given.
    pub(crate) fn added(self, made: Vec<GuestInvitation>) {
        self.listed.update(|listed| {
            let listed = listed.get_or_insert_with(Vec::new);
            listed.splice(0..0, made);
        });
    }

    /// Closes any row menu.
    pub(crate) fn close_menu(self) {
        self.menu.set(None);
    }

    /// Opens a link's row menu, or closes it where it is open.
    pub(crate) fn turn_menu(self, invitation: &str) {
        self.menu.update(|menu| {
            *menu = (menu.as_deref() != Some(invitation)).then(|| invitation.to_owned());
        });
    }

    pub(crate) fn menu_open_for(self, invitation: &str) -> bool {
        self.menu.with(|menu| menu.as_deref() == Some(invitation))
    }

    pub(crate) fn ask(self, invitation: String, question: Question) {
        self.asking.set(Some(Asked {
            invitation,
            question,
        }));
    }

    /// Asks nothing more about any link.
    pub(crate) fn stop_asking(self) {
        self.asking.set(None);
    }

    /// What a link's row asks, if anything.
    pub(crate) fn asked_of(self, invitation: &str) -> Option<Question> {
        self.asking.with(|asking| {
            asking
                .as_ref()
                .filter(|asked| asked.invitation == invitation)
                .map(|asked| asked.question)
        })
    }

    /// Mails a link again, once that was asked.
    pub(crate) fn mail_again(self, invitation: String) {
        self.asking.set(None);
        self.mailing_again.start(invitation);
    }

    /// Withdraws a link, and marks it so in the list held here, as the server's list catches up only a moment later.
    pub(crate) fn withdraw(self, invitation: String) {
        self.failed.clear();
        task::spawn_local(async move {
            match service::withdraw(&invitation).await {
                Ok(()) => {
                    _ = self.asking.try_set(None);
                    _ = self.listed.try_update(|listed| {
                        if let Some(withdrawn) = listed
                            .iter_mut()
                            .flatten()
                            .find(|held| held.id == invitation)
                        {
                            withdrawn.withdrawn_at = Some(moment::now());
                            withdrawn.token = None;
                        }
                        if let Some(listed) = listed {
                            listed.sort_by_key(|held| !held.stands());
                        }
                    });
                }
                Err(failure) => self.failed.tell(failure),
            }
        });
    }
}
