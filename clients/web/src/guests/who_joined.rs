use leptos::prelude::*;
use leptos::{IntoView, html, task};

use crate::guests::joined_row::JoinedRow;
use crate::guests::model::JoinedGuest;
use crate::guests::service;
use crate::readings::reading_copies::ReadingCopyId;
use crate::shared::browser::moment;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::problem::Refused;
use crate::speech;

/// What a guest's row asks before it is done: whether to shut them out, or to send them a new link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Question {
    ShutOut,
    SendLinkAgain,
}

/// The guest whose row asks something, and what.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Asked {
    guest: String,
    question: Question,
}

/// Who joined a copy as the links dialog holds them: listed once asked for, whose row asks something,
/// whom a new link is being sent, and what last failed.
#[derive(Clone, Copy)]
pub(crate) struct WhoJoined {
    listed: RwSignal<Option<Vec<JoinedGuest>>>,
    asking: RwSignal<Option<Asked>>,
    /// The guest whose row menu is open, if any.
    menu: RwSignal<Option<String>>,
    pub(crate) sending_again: Act<String>,
    pub(crate) failed: Refused,
}

impl WhoJoined {
    pub(crate) fn of(copy: ReadingCopyId) -> Self {
        let listed = RwSignal::new(None);
        let failed = Refused::new();
        let joined = Self {
            listed,
            asking: RwSignal::new(None),
            menu: RwSignal::new(None),
            sending_again: Act::new(move |guest: String, _: Here| async move {
                match service::send_link_again(&guest).await {
                    Ok(sent) => _ = listed.try_update(|listed| sent_again(listed, &guest, sent)),
                    Err(failure) => failed.tell(failure),
                }
            }),
            failed,
        };
        task::spawn_local(async move {
            match service::guests_on(&copy).await {
                Ok(listed) => _ = joined.listed.try_set(Some(listed)),
                Err(failure) => joined.failed.tell(failure),
            }
        });

        joined
    }

    /// How many joined, once it is known.
    pub(crate) fn count(self) -> Option<usize> {
        self.listed.with(|listed| listed.as_ref().map(Vec::len))
    }

    /// Closes any row menu.
    pub(crate) fn close_menu(self) {
        self.menu.set(None);
    }

    /// Opens a guest's row menu, or closes it where it is open.
    pub(crate) fn turn_menu(self, guest: &str) {
        self.menu.update(|menu| {
            *menu = (menu.as_deref() != Some(guest)).then(|| guest.to_owned());
        });
    }

    pub(crate) fn menu_open_for(self, guest: &str) -> bool {
        self.menu.with(|menu| menu.as_deref() == Some(guest))
    }

    /// Shuts someone out, or lets them back in, and marks it so in the list held here,
    /// as the server's list catches up only a moment later.
    pub(crate) fn shut_out(self, guest: String, shut: bool) {
        self.failed.clear();
        task::spawn_local(async move {
            let done = match shut {
                true => service::shut_out(&guest).await,
                false => service::let_back_in(&guest).await,
            };
            match done {
                Ok(()) => {
                    _ = self.asking.try_set(None);
                    _ = self.listed.try_update(|listed| {
                        if let Some(changed) =
                            listed.iter_mut().flatten().find(|held| held.guest == guest)
                        {
                            changed.shut_out_at = shut.then(moment::now);
                        }
                    });
                }
                Err(failure) => self.failed.tell(failure),
            }
        });
    }

    pub(crate) fn ask(self, guest: &str, question: Question) {
        self.asking.set(Some(Asked {
            guest: guest.to_owned(),
            question,
        }));
    }

    /// Asks nothing more of anyone.
    pub(crate) fn stop_asking(self) {
        self.asking.set(None);
    }

    /// What a guest's row asks, if anything.
    pub(crate) fn asked_of(self, guest: &str) -> Option<Question> {
        self.asking.with(|asking| {
            asking
                .as_ref()
                .filter(|asked| asked.guest == guest)
                .map(|asked| asked.question)
        })
    }

    /// Sends a guest a new link, once that was asked.
    pub(crate) fn send_again(self, guest: String) {
        self.asking.set(None);
        self.sending_again.start(guest);
    }
}

/// Marks a guest in the list held here as sent a new link, or not, as the server's list does not tell it.
fn sent_again(listed: &mut Option<Vec<JoinedGuest>>, guest: &str, sent: bool) {
    if let Some(held) = listed.iter_mut().flatten().find(|held| held.guest == guest) {
        held.sent_again = Some(sent);
    }
}

/// Who joined the copy: each one's name, the link they came through, when they joined and how they are reached;
/// sending one who left an address a new link, where guests are mailed, and shutting them out, each asked first,
/// or letting them back in.
pub(crate) fn who_joined(joined: WhoJoined, mails: Signal<bool>) -> impl IntoView {
    move || match joined.listed.get() {
        None => ().into_any(),
        Some(listed) => {
            if listed.is_empty() {
                return html::p()
                    .class("nothing-yet")
                    .child(speech::said("joined-none"))
                    .into_any();
            }

            html::ul()
                .class("links joined")
                .child(
                    listed
                        .into_iter()
                        .map(|guest| JoinedRow::of(guest, joined, mails).view())
                        .collect::<Vec<_>>(),
                )
                .into_any()
        }
    }
}

#[cfg(test)]
mod tests {
    use time::OffsetDateTime;

    use super::*;
    use crate::guests::model::{Reached, Through};

    fn a_guest(guest: &str) -> JoinedGuest {
        JoinedGuest {
            guest: guest.to_owned(),
            name: Some(guest.to_uppercase()),
            through: Through::Account,
            joined_at: OffsetDateTime::UNIX_EPOCH,
            reached: Reached::WithAccount,
            shut_out_at: None,
            sent_again: None,
        }
    }

    #[test]
    fn a_guest_sent_a_new_link_is_marked_so_and_the_others_are_left_alone() {
        // given: lena and priya listed
        let mut listed = Some(vec![a_guest("lena"), a_guest("priya")]);

        // when: priya was sent a new link that did not go out
        sent_again(&mut listed, "priya", false);

        // then: priya is marked as not sent again, and lena as before
        let sent: Vec<Option<bool>> = listed
            .unwrap_or_default()
            .iter()
            .map(|held| held.sent_again)
            .collect();
        assert_eq!(sent, [None, Some(false)]);
    }
}
