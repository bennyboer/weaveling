use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, view};
use leptos_router::components::A;

use crate::accounts::{CurrentSession, SignInState, SignedInAccount};
use crate::assets::service as assets;
use crate::avatar;
use crate::icons;
use crate::icons::Icon;
use crate::route;
use crate::speech;
use crate::speech::Speech;

/// The width asked for the picture in the masthead, which shows it 32 pixels wide.
const MASTHEAD_PICTURE: u32 = 96;
pub fn account_in_masthead() -> impl IntoView {
    AccountMenu::in_the_masthead().view()
}

/// The signed-in account's button in the masthead, and the menu it opens.
/// A click elsewhere or Escape closes the menu.
#[derive(Clone, Copy)]
struct AccountMenu {
    session: CurrentSession,
    open: RwSignal<bool>,
}

impl AccountMenu {
    fn in_the_masthead() -> Self {
        let menu = Self {
            session: expect_context::<CurrentSession>(),
            open: RwSignal::new(false),
        };
        menu.close_when_away();

        menu
    }

    fn close_when_away(self) {
        let open = self.open;
        let clicking_away = window_event_listener(ev::click, move |_| open.set(false));
        let escaping = window_event_listener(ev::keydown, move |event| {
            if event.key() == "Escape" {
                open.set(false);
            }
        });
        on_cleanup(move || {
            clicking_away.remove();
            escaping.remove();
        });
    }

    fn toggle(self) {
        self.open.update(|open| *open = !*open);
    }

    fn view(self) -> impl IntoView {
        move || match self.session.state.get() {
            SignInState::SignedIn(account) => Some(self.signed_in(account)),
            _ => None,
        }
    }

    fn signed_in(self, account: SignedInAccount) -> impl IntoView {
        let speech = expect_context::<Speech>();
        let named = account.name.clone();
        let labelled = move || {
            let mut args = FluentArgs::new();
            args.set("name", named.clone());
            speech.say_with("account-menu", &args)
        };
        let account = StoredValue::new(account);
        let (tint, pictured) = account.with_value(|account| {
            (
                avatar::tint_of(&account.account),
                match &account.picture {
                    Some(picture) => html::img()
                        .class("picture")
                        .src(assets::content(picture, MASTHEAD_PICTURE))
                        .alt("")
                        .into_any(),
                    None => avatar::initial_of(&account.name).into_any(),
                },
            )
        });

        html::div()
            .class("account")
            .on(ev::click, |event| event.stop_propagation())
            .child((
                html::button()
                    .r#type("button")
                    .class(format!("account-button {tint}"))
                    .attr("aria-label", labelled)
                    .attr("aria-haspopup", "menu")
                    .attr("aria-expanded", move || self.open.get().to_string())
                    .on(ev::click, move |_| self.toggle())
                    .child(pictured),
                move || self.open.get().then(|| self.menu(account)),
            ))
    }

    fn menu(self, account: StoredValue<SignedInAccount>) -> impl IntoView {
        let session = self.session;
        let (name, email, second_factor, operator) = account.with_value(|account| {
            (
                account.name.clone(),
                account.email.clone(),
                account.second_factor.is_some(),
                account.operator,
            )
        });

        html::div().class("menu").role("menu").child((
            html::p().class("account-name").child(name),
            html::p().class("account-email").child(email),
            html::hr(),
            view! {
                <A href=route::ACCOUNT attr:role="menuitem">
                    {icons::mark(Icon::Person)}
                    {speech::said("your-account-heading")}
                </A>
            },
            (session.totp_offered() || session.keys_offered() || second_factor).then(|| {
                view! {
                    <A href=route::SECURITY attr:role="menuitem">
                        {icons::mark(Icon::Shield)}
                        {speech::said("security-heading")}
                    </A>
                }
            }),
            crate::accounts::account_menu::pages_of_your_own(),
            operator.then(|| {
                view! {
                    <A href=route::INSTANCE_ACCOUNTS attr:role="menuitem">
                        {icons::mark(Icon::Cogwheel)}
                        {speech::said("account-menu-operator")}
                    </A>
                }
            }),
            html::button()
                .r#type("button")
                .role("menuitem")
                .on(ev::click, move |_| session.sign_out())
                .child((icons::mark(Icon::SignOut), speech::said("sign-out"))),
        ))
    }
}

/// The menu items every signed-in account has: its notifications, those it blocked, and its storage.
fn pages_of_your_own() -> impl IntoView {
    view! {
        <A href=route::NOTIFICATION_SETTINGS attr:role="menuitem">
            {icons::mark(Icon::Bell)}
            {speech::said("notifications")}
        </A>
        <A href=route::BLOCKED attr:role="menuitem">
            {icons::mark(Icon::Blocked)}
            {speech::said("blocked-heading")}
        </A>
        <A href=route::STORAGE attr:role="menuitem">
            {icons::mark(Icon::Archive)}
            {speech::said("storage-heading")}
        </A>
    }
}
