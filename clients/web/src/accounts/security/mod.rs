/// The key dialogs the page opens, and the change each one makes.
mod key_change;
/// The Security page as it first shows.
mod overview;
/// The change asked right in the page, after the password.
mod password_asking;
/// The recovery codes shown once to be kept.
mod recovery_codes;
/// The cards about the second step and the recovery codes left.
mod second_step;
/// Setting up an authenticator app.
mod setting_up_app;
/// The rows and buttons of the card that lists the ways to sign in.
mod ways;

use accounts_contract::SettingUpTotpDTO;
use leptos::prelude::*;
use leptos::{IntoView, component, html};

use crate::accounts::CurrentSession;
use crate::accounts::security::overview::Overview;
use crate::accounts::security::setting_up_app::SettingUpApp;
use crate::shared::components::blocks;
use crate::shared::components::blocks::PageFrame;
use crate::shell;
use crate::speech;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    Overview,
    SettingUp(SettingUpTotpDTO),
    Keeping {
        codes: Vec<String>,
        notice: &'static str,
    },
}

#[component]
pub fn SecurityPage() -> impl IntoView {
    let session = expect_context::<CurrentSession>();
    let step = RwSignal::new(Step::Overview);
    let turned_off = RwSignal::new(false);

    (shell::masthead(None), move || match step.get() {
        Step::Overview => blocks::page(PageFrame {
            style_class: "security",
            heading: speech::said("security-heading"),
            lead: Some("security-hint"),
            tabs: (),
            content: Overview::of(session, step, turned_off).view(),
        })
        .into_any(),
        Step::SettingUp(setting_up) => html::main()
            .class("operating security")
            .child(SettingUpApp::with(session, setting_up, step).view())
            .into_any(),
        Step::Keeping { codes, notice } => html::main()
            .class("operating security")
            .child(recovery_codes::keeping(codes, notice, step))
            .into_any(),
    })
}
