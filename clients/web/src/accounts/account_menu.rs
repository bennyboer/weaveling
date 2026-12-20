use leptos::prelude::*;
use leptos::{IntoView, ev, html, view};
use leptos_router::components::A;

use crate::accounts::{CurrentSession, SignInState, SignedInAccount};
use crate::assets::service as assets;
use crate::shared::browser::route;
use crate::shared::components::avatar;
use crate::shared::components::disclosure;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;
use crate::speech::Speech;

/// The width asked for the picture in the masthead, which shows it 32 pixels wide.
const MASTHEAD_PICTURE: u32 = 96;
pub fn account_in_masthead() -> impl IntoView {
    AccountMenu::in_the_masthead().view()
}

/// The signed-in account's button in the masthead, and the menu it opens.
/// A click elsewhere or Escape closes the menu; Escape inside it gives the focus back to the button.
#[derive(Clone, Copy)]
struct AccountMenu {
    session: CurrentSession,
    open: RwSignal<bool>,
    button: NodeRef<html::Button>,
}

impl AccountMenu {
    fn in_the_masthead() -> Self {
        let menu = Self {
            session: expect_context::<CurrentSession>(),
            open: RwSignal::new(false),
            button: NodeRef::new(),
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
        let labelled = move || speech.say_with("account-menu", &[("name", named.clone().into())]);
        let account = StoredValue::new(account);
        let (tint, pictured) = account.with_value(|account| {
            (
                avatar::tint_of(account.account.as_str()),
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
            .on(
                ev::keydown,
                disclosure::closed_on_escape(
                    move || self.open.get_untracked(),
                    move || self.open.set(false),
                    self.button,
                ),
            )
            .child((
                html::button()
                    .node_ref(self.button)
                    .r#type("button")
                    .class(format!("account-button {tint}"))
                    .attr("aria-label", labelled)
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

        html::div().class("menu").child((
            html::p().class("account-name").child(name),
            html::p().class("account-email").child(email),
            html::hr(),
            view! {
                <A href=route::ACCOUNT>
                    {icons::mark(Icon::Person)}
                    {speech::said("your-account-heading")}
                </A>
            },
            (session.totp_offered() || session.keys_offered() || second_factor).then(|| {
                view! {
                    <A href=route::SECURITY>
                        {icons::mark(Icon::Shield)}
                        {speech::said("security-heading")}
                    </A>
                }
            }),
            crate::accounts::account_menu::pages_of_your_own(),
            operator.then(|| {
                view! {
                    <A href=route::INSTANCE_ACCOUNTS>
                        {icons::mark(Icon::Cogwheel)}
                        {speech::said("account-menu-operator")}
                    </A>
                }
            }),
            html::button()
                .r#type("button")
                .on(ev::click, move |_| session.sign_out())
                .child((icons::mark(Icon::SignOut), speech::said("sign-out"))),
        ))
    }
}

/// The menu items every signed-in account has: its notifications, those it blocked, and its storage.
fn pages_of_your_own() -> impl IntoView {
    view! {
        <A href=route::NOTIFICATION_SETTINGS>
            {icons::mark(Icon::Bell)}
            {speech::said("notifications")}
        </A>
        <A href=route::BLOCKED>
            {icons::mark(Icon::Blocked)}
            {speech::said("blocked-heading")}
        </A>
        <A href=route::STORAGE>
            {icons::mark(Icon::Archive)}
            {speech::said("storage-heading")}
        </A>
    }
}
