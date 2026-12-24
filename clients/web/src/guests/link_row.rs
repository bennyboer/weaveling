use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::guests::invitations::{Invitations, Question};
use crate::guests::model::{GuestInvitation, GuestInvitationId};
use crate::guests::row_menu;
use crate::shared::browser::moment;
use crate::shared::browser::route;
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

    fn id(self) -> GuestInvitationId {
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
                        Some(at) => html::span().class("chip gone").child(speech::say_with(
                            "links-withdrawn-on",
                            &[("day", moment::human_day(at).into())],
                        )),
                        None => html::span().class("chip").child(speech::say_with(
                            "links-made",
                            &[("day", moment::human_day(invitation.issued_at).into())],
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
        let open = Memo::new(move |_| self.invitations.menu.is_open(&self.id()));
        let labelled = speech::say_with("links-more", &[("link", self.named.get_value().into())]);

        html::div()
            .class("acts")
            .on(ev::click, crate::shared::components::clicks::kept_inside)
            .child((
                address.map(|address| {
                    crate::shared::components::copy_button::copy_button("links-copy", address)
                }),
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
                    move || self.invitations.menu.toggle(&self.id()),
                    move || self.menu_items(),
                ),
            ))
    }

    fn menu_items(self) -> impl IntoView {
        let item = move |label: &'static str, danger: bool, question: Question| {
            row_menu::row_menu_item(label, danger, move || {
                self.invitations.menu.close();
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
        html::div().class("acts asked").child((
            html::p().child(speech::say_with(
                "links-mail-again-asked",
                &[("address", self.named.get_value().into())],
            )),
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

/// How many joined through a link, and how many may; or, for a link made for one person, that it is.
fn joined_through(invitation: &GuestInvitation) -> String {
    if invitation.awaits_its_person() {
        return speech::say("links-for-one");
    }
    match invitation.meant.at_most() {
        Some(at_most) => speech::say_with(
            "links-joined-of",
            &[
                ("joined", invitation.joined.into()),
                ("at_most", at_most.into()),
            ],
        ),
        None => speech::say_with("links-joined", &[("joined", invitation.joined.into())]),
    }
}
