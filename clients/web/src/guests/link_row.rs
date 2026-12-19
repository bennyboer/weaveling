use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use time::OffsetDateTime;

use crate::guests::invitations::{Invitations, Question};
use crate::guests::model::GuestInvitation;
use crate::guests::row_menu;
use crate::moment;
use crate::route;
use crate::speech;

/// One link: what it is for, or the address it was made for, how many joined,
/// whether it asks a password and when it was made; while it works, its address copied and its withdrawal,
/// asked about first.
#[derive(Clone, Copy)]
pub(crate) struct LinkRow {
    invitation: StoredValue<GuestInvitation>,
    /// What the link is called: what it is for, the address it was made for, or that its account is gone.
    named: StoredValue<String>,
    invitations: Invitations,
    asked: Memo<Option<Question>>,
}

impl LinkRow {
    pub(crate) fn of(invitation: GuestInvitation, invitations: Invitations) -> Self {
        let named = invitation
            .meant
            .named()
            .map(str::to_owned)
            .unwrap_or_else(|| speech::say("joined-former-account"));
        let id = StoredValue::new(invitation.id.clone());

        Self {
            invitation: StoredValue::new(invitation),
            named: StoredValue::new(named),
            invitations,
            asked: Memo::new(move |_| id.with_value(|id| invitations.asked_of(id))),
        }
    }

    fn id(self) -> String {
        self.invitation
            .with_value(|invitation| invitation.id.clone())
    }

    fn ask(self, question: Question) {
        self.invitations.ask(self.id(), question);
    }

    /// Whether it was made for an address nobody joined from yet, so it may be mailed again.
    fn may_be_mailed_again(self) -> bool {
        self.invitation
            .with_value(GuestInvitation::awaits_its_person)
    }

    /// The address to follow, while the link works.
    fn address(self) -> Option<String> {
        self.invitation.with_value(|invitation| {
            invitation.token.as_ref().map(|token| {
                format!(
                    "{}{}",
                    window().location().origin().unwrap_or_default(),
                    route::shared_link(token)
                )
            })
        })
    }

    pub(crate) fn view(self) -> impl IntoView {
        let address = self.address();
        let works = address.is_some();
        let copied = address.filter(|_| {
            self.invitation
                .with_value(|invitation| !invitation.meant.is_told_by_a_notice())
        });
        let copied = StoredValue::new(copied);
        let stands = self.invitation.with_value(GuestInvitation::stands);

        html::li()
            .class("link")
            .class(("withdrawn", !stands))
            .child((
                self.what(),
                works.then_some(move || match self.asked.get() {
                    None => self.acts(copied.get_value()).into_any(),
                    Some(Question::Withdraw) => self.withdrawal_asked().into_any(),
                    Some(Question::MailAgain) => self.mailing_again_asked().into_any(),
                }),
            ))
    }

    /// What it is called, and the facts about it.
    fn what(self) -> impl IntoView {
        self.invitation.with_value(|invitation| {
            html::div().class("what").child((
                html::b().child(self.named.get_value()),
                html::div().class("facts").child((
                    html::span()
                        .class("chip")
                        .class(("full", invitation.is_full()))
                        .child(crate::guests::link_row::joined_through(invitation)),
                    invitation.meant.is_for_a_known_guest().then(|| {
                        html::span()
                            .class("chip")
                            .child(speech::said("links-known"))
                    }),
                    invitation.meant.is_told_by_a_notice().then(|| {
                        html::span()
                            .class("chip")
                            .child(speech::said("links-told-by-notice"))
                    }),
                    invitation.asks_password.then(|| {
                        html::span()
                            .class("chip")
                            .child(speech::said("links-password"))
                    }),
                    match invitation.withdrawn_at {
                        Some(at) => html::span()
                            .class("chip gone")
                            .child(crate::guests::link_row::day("links-withdrawn-on", at)),
                        None => html::span()
                            .class("chip")
                            .child(crate::guests::link_row::day(
                                "links-made",
                                invitation.issued_at,
                            )),
                    },
                )),
            ))
        })
    }

    /// What may be done with a link that works: its address copied, unless only the account it was made for
    /// may follow it, mailed again where it was made for an address nobody joined from yet, and withdrawn, asked first.
    /// On a narrow screen, all but the copying go into a menu of their own.
    fn acts(self, address: Option<String>) -> impl IntoView {
        let open = Memo::new(move |_| self.invitations.menu_open_for(&self.id()));
        let mut told = FluentArgs::new();
        told.set("link", self.named.get_value());
        let labelled = speech::say_with_args("links-more", &told);

        html::div()
            .class("acts")
            .on(ev::click, |event| event.stop_propagation())
            .child((
                address.map(|address| crate::copy_button::copy_button("links-copy", address)),
                self.may_be_mailed_again().then(|| {
                    html::button()
                        .r#type("button")
                        .class("wide")
                        .attr("aria-busy", move || {
                            self.invitations.mailing_again.busy_on(&self.id())
                        })
                        .on(ev::click, move |_| self.ask(Question::MailAgain))
                        .child(speech::said("links-mail-again"))
                }),
                html::button()
                    .r#type("button")
                    .class("quiet wide")
                    .on(ev::click, move |_| self.ask(Question::Withdraw))
                    .child(speech::said("links-withdraw")),
                row_menu::row_menu(
                    labelled,
                    open,
                    move || self.invitations.turn_menu(&self.id()),
                    move || self.menu_items(),
                ),
            ))
    }

    fn menu_items(self) -> impl IntoView {
        let item = move |label: &'static str, danger: bool, question: Question| {
            row_menu::row_menu_item(label, danger, move || {
                self.invitations.close_menu();
                self.ask(question);
            })
        };

        (
            self.may_be_mailed_again()
                .then(|| item("links-mail-again", false, Question::MailAgain)),
            item("links-withdraw", true, Question::Withdraw),
        )
    }

    fn withdrawal_asked(self) -> impl IntoView {
        html::div().class("acts asked").child((
            html::p().child(speech::said("links-withdraw-asked")),
            html::button()
                .r#type("button")
                .on(ev::click, move |_| self.invitations.stop_asking())
                .child(speech::said("links-keep")),
            html::button()
                .r#type("button")
                .class("danger")
                .on(ev::click, move |_| self.invitations.withdraw(self.id()))
                .child(speech::said("links-withdraw-confirm")),
        ))
    }

    fn mailing_again_asked(self) -> impl IntoView {
        let mut told = FluentArgs::new();
        told.set("address", self.named.get_value());

        html::div().class("acts asked").child((
            html::p().child(speech::say_with_args("links-mail-again-asked", &told)),
            html::button()
                .r#type("button")
                .on(ev::click, move |_| self.invitations.stop_asking())
                .child(speech::said("share-cancel")),
            html::button()
                .r#type("button")
                .class("primary")
                .on(ev::click, move |_| self.invitations.mail_again(self.id()))
                .child(speech::said("links-mail-again-confirm")),
        ))
    }
}

fn day(key: &'static str, at: OffsetDateTime) -> String {
    let mut told = FluentArgs::new();
    told.set("day", moment::human_day(at));

    speech::say_with_args(key, &told)
}

/// How many joined through a link, and how many may; or, for a link made for one person, that it is.
fn joined_through(invitation: &GuestInvitation) -> String {
    let mut told = FluentArgs::new();
    told.set("joined", invitation.joined);
    if invitation.awaits_its_person() {
        return speech::say("links-for-one");
    }
    match invitation.meant.at_most() {
        Some(at_most) => {
            told.set("at_most", at_most);
            speech::say_with_args("links-joined-of", &told)
        }
        None => speech::say_with_args("links-joined", &told),
    }
}
