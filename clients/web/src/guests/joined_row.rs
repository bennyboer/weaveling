use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::guests::model::{JoinedGuest, Reached, Through};
use crate::guests::row_menu;
use crate::guests::who_joined::{Question, WhoJoined};
use crate::moment;
use crate::speech;

/// One who joined, with what may be done about them.
#[derive(Clone, Copy)]
pub(crate) struct JoinedRow {
    guest: StoredValue<JoinedGuest>,
    /// The name they are shown with, or that their account is gone.
    name: StoredValue<String>,
    joined: WhoJoined,
    mails: Signal<bool>,
    asked: Memo<Option<Question>>,
}

impl JoinedRow {
    pub(crate) fn of(guest: JoinedGuest, joined: WhoJoined, mails: Signal<bool>) -> Self {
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

        speech::say_with_args(key, &asked_about)
    }

    pub(crate) fn view(self) -> impl IntoView {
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
                        .child(crate::guests::joined_row::day("joined-on", guest.joined_at)),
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
                            .child(crate::guests::joined_row::day("joined-shut-out-on", at))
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

    speech::say_with_args(key, &told)
}

/// The link someone came through: the purpose or address it was made for, or a notice to their account.
fn through(through: &Through) -> String {
    match through {
        Through::Purpose(named) | Through::Address(named) => {
            let mut told = FluentArgs::new();
            told.set("purpose", named.clone());
            speech::say_with_args("joined-through", &told)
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
    use super::*;

    #[test]
    fn each_way_of_reaching_someone_has_its_own_message() {
        // expect: an account, an address and no way at all are told apart
        assert_eq!(reached(Reached::WithAccount), "joined-with-account");
        assert_eq!(reached(Reached::ByEmail), "joined-by-email");
        assert_eq!(reached(Reached::NoWay), "joined-no-email");
    }
}
