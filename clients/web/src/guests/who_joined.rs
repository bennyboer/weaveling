use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::act::{Act, Here};
use crate::guests::model::{JoinedGuest, Reached, Through};
use crate::guests::row_menu;
use crate::guests::service;
use crate::moment;
use crate::problem::Refused;
use crate::readings::reading_copies::ReadingCopyId;
use crate::speech;

/// What a guest's row asks before it is done: whether to shut them out, or to send them a new link.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Question {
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
    sending_again: Act<String>,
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
    fn turn_menu(self, guest: &str) {
        self.menu.update(|menu| {
            *menu = (menu.as_deref() != Some(guest)).then(|| guest.to_owned());
        });
    }

    fn menu_open_for(self, guest: &str) -> bool {
        self.menu.with(|menu| menu.as_deref() == Some(guest))
    }

    /// Shuts someone out, or lets them back in, and marks it so in the list held here,
    /// as the server's list catches up only a moment later.
    fn shut_out(self, guest: String, shut: bool) {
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

    fn ask(self, guest: &str, question: Question) {
        self.asking.set(Some(Asked {
            guest: guest.to_owned(),
            question,
        }));
    }

    /// Asks nothing more of anyone.
    fn stop_asking(self) {
        self.asking.set(None);
    }

    /// What a guest's row asks, if anything.
    fn asked_of(self, guest: &str) -> Option<Question> {
        self.asking.with(|asking| {
            asking
                .as_ref()
                .filter(|asked| asked.guest == guest)
                .map(|asked| asked.question)
        })
    }

    /// Sends a guest a new link, once that was asked.
    fn send_again(self, guest: String) {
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

/// One who joined, with what may be done about them.
#[derive(Clone, Copy)]
struct JoinedRow {
    guest: StoredValue<JoinedGuest>,
    /// The name they are shown with, or that their account is gone.
    name: StoredValue<String>,
    joined: WhoJoined,
    mails: Signal<bool>,
    asked: Memo<Option<Question>>,
}

impl JoinedRow {
    fn of(guest: JoinedGuest, joined: WhoJoined, mails: Signal<bool>) -> Self {
        let name = guest
            .name
            .clone()
            .unwrap_or_else(|| speech::say("joined-former-account"));
        let id = StoredValue::new(guest.guest.clone());

        Self {
            guest: StoredValue::new(guest),
            name: StoredValue::new(name),
            joined,
            mails,
            asked: Memo::new(move |_| id.with_value(|id| joined.asked_of(id))),
        }
    }

    fn id(self) -> String {
        self.guest.with_value(|guest| guest.guest.clone())
    }

    fn shut_out(self) -> bool {
        self.guest.with_value(JoinedGuest::is_shut_out)
    }

    /// Whether they may be sent a new link: they left an address, and guests are mailed.
    fn may_be_sent_again(self) -> bool {
        self.guest.with_value(JoinedGuest::may_be_sent_link_again) && self.mails.get()
    }

    /// What is asked about them, said with their name.
    fn asked_said(self, key: &'static str) -> String {
        let mut asked_about = FluentArgs::new();
        asked_about.set("name", self.name.get_value());

        speech::say_with(key, &asked_about)
    }

    fn view(self) -> impl IntoView {
        let shut_out = self.guest.with_value(|guest| guest.shut_out_at.is_some());

        html::li()
            .class("link")
            .class(("shut-out", self.shut_out()))
            .child((self.what(), move || match (shut_out, self.asked.get()) {
                (true, _) => self.letting_back_in().into_any(),
                (false, None) => self.acts().into_any(),
                (false, Some(Question::ShutOut)) => self.shutting_out_asked().into_any(),
                (false, Some(Question::SendLinkAgain)) => self.sending_again_asked().into_any(),
            }))
    }

    /// Their name, the link they came through, when they joined, how they are reached,
    /// whether a new link reached them, and when they were shut out.
    fn what(self) -> impl IntoView {
        self.guest.with_value(|guest| {
            html::div().class("what").child((
                html::b().child(self.name.get_value()),
                html::div().class("facts").child((
                    html::span().class("chip").child(through(&guest.through)),
                    html::span()
                        .class("chip")
                        .child(crate::guests::who_joined::day("joined-on", guest.joined_at)),
                    html::span()
                        .class("chip")
                        .child(speech::say(reached(guest.reached))),
                    guest.sent_again.map(|sent| {
                        html::span()
                            .class("chip")
                            .class(("mailed", sent))
                            .class(("unmailed", !sent))
                            .child(match sent {
                                true => speech::say("joined-sent-again"),
                                false => speech::say("joined-not-sent-again"),
                            })
                    }),
                    guest.shut_out_at.map(|at| {
                        html::span()
                            .class("chip gone")
                            .child(crate::guests::who_joined::day("joined-shut-out-on", at))
                    }),
                )),
            ))
        })
    }

    fn letting_back_in(self) -> impl IntoView {
        html::div().class("acts").child(
            html::button()
                .r#type("button")
                .on(ev::click, move |_| self.joined.shut_out(self.id(), false))
                .child(speech::said("joined-let-back-in")),
        )
    }

    /// Sending them a new link and shutting them out, each asked first; on a narrow screen in a menu of their own.
    fn acts(self) -> impl IntoView {
        let open = Memo::new(move |_| self.joined.menu_open_for(&self.id()));
        let labelled = self
            .name
            .with_value(|name| speech::say_about("links-more", "link", name));

        html::div()
            .class("acts")
            .on(ev::click, |event| event.stop_propagation())
            .child((
                self.may_be_sent_again().then(|| {
                    html::button()
                        .r#type("button")
                        .class("wide")
                        .attr("aria-busy", move || {
                            self.joined.sending_again.busy_on(&self.id())
                        })
                        .on(ev::click, move |_| {
                            self.joined.ask(&self.id(), Question::SendLinkAgain)
                        })
                        .child(speech::said("joined-send-again"))
                }),
                html::button()
                    .r#type("button")
                    .class("quiet wide")
                    .on(ev::click, move |_| {
                        self.joined.ask(&self.id(), Question::ShutOut)
                    })
                    .child(speech::said("joined-shut-out")),
                row_menu::row_menu(
                    labelled,
                    open,
                    move || self.joined.turn_menu(&self.id()),
                    move || self.menu_items(),
                ),
            ))
    }

    fn menu_items(self) -> impl IntoView {
        let item = move |label, danger, question| {
            row_menu::row_menu_item(label, danger, move || {
                self.joined.close_menu();
                self.joined.ask(&self.id(), question);
            })
        };

        (
            untrack(|| self.may_be_sent_again())
                .then(|| item("joined-send-again", false, Question::SendLinkAgain)),
            item("joined-shut-out", true, Question::ShutOut),
        )
    }

    fn shutting_out_asked(self) -> impl IntoView {
        html::div().class("acts asked").child((
            html::p().child(self.asked_said("joined-shut-out-asked")),
            html::button()
                .r#type("button")
                .on(ev::click, move |_| self.joined.stop_asking())
                .child(speech::said("joined-keep")),
            html::button()
                .r#type("button")
                .class("danger")
                .on(ev::click, move |_| self.joined.shut_out(self.id(), true))
                .child(speech::said("joined-shut-out-confirm")),
        ))
    }

    fn sending_again_asked(self) -> impl IntoView {
        html::div().class("acts asked").child((
            html::p().child(self.asked_said("joined-send-again-asked")),
            html::button()
                .r#type("button")
                .on(ev::click, move |_| self.joined.stop_asking())
                .child(speech::said("share-cancel")),
            html::button()
                .r#type("button")
                .class("primary")
                .on(ev::click, move |_| self.joined.send_again(self.id()))
                .child(speech::said("joined-send-again-confirm")),
        ))
    }
}

fn day(key: &'static str, at: time::OffsetDateTime) -> String {
    let mut told = FluentArgs::new();
    told.set("day", moment::human_day(at));

    speech::say_with(key, &told)
}

/// The link someone came through: the purpose or address it was made for, or a notice to their account.
fn through(through: &Through) -> String {
    match through {
        Through::Purpose(named) | Through::Address(named) => {
            let mut told = FluentArgs::new();
            told.set("purpose", named.clone());
            speech::say_with("joined-through", &told)
        }
        Through::Account => speech::say("links-told-by-notice"),
    }
}

/// The message telling how someone is reached.
fn reached(reached: Reached) -> &'static str {
    match reached {
        Reached::WithAccount => "joined-with-account",
        Reached::ByEmail => "joined-by-email",
        Reached::NoWay => "joined-no-email",
    }
}

#[cfg(test)]
mod tests {
    use time::OffsetDateTime;

    use super::*;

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

    #[test]
    fn each_way_of_reaching_someone_has_its_own_message() {
        // expect: an account, an address and no way at all are told apart
        assert_eq!(reached(Reached::WithAccount), "joined-with-account");
        assert_eq!(reached(Reached::ByEmail), "joined-by-email");
        assert_eq!(reached(Reached::NoWay), "joined-no-email");
    }
}
