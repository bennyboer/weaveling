use accounts_contract::SettingUpTotpDTO;
use leptos::prelude::*;
use leptos::{IntoView, ev, html, view};
use qrcodegen::{QrCode, QrCodeEcc};

use crate::accounts::security::Step;
use crate::accounts::sign_in::code_boxes;
use crate::accounts::{CurrentSession, service};
use crate::shared::components::copy_button::copy_button;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::problem::Refused;
use crate::speech;

const QUIET_ZONE: i32 = 2;

/// Setting up an authenticator app: the code to scan or type, and the form that confirms it with a code
/// the app shows; a whole code is confirmed at once.
#[derive(Clone, Copy)]
pub(super) struct SettingUpApp {
    setting_up: StoredValue<SettingUpTotpDTO>,
    step: RwSignal<Step>,
    code: RwSignal<String>,
    refused: Refused,
    finishing: Act,
}

impl SettingUpApp {
    pub(super) fn with(
        session: CurrentSession,
        setting_up: SettingUpTotpDTO,
        step: RwSignal<Step>,
    ) -> Self {
        let code = RwSignal::new(String::new());
        let refused = Refused::new();
        let finishing = Act::new(move |(), _: Here| {
            refused.clear();
            let typed = code.get_untracked();

            async move {
                match service::finish_setting_up_totp(&typed).await {
                    Ok(codes) => {
                        session.look_again();
                        step.set(Step::Keeping {
                            codes,
                            notice: "two-step-on-now",
                        });
                    }
                    Err(failed) => {
                        code.set(String::new());
                        refused.tell(failed);
                    }
                }
            }
        });
        Effect::new(move |_| {
            if code_boxes::is_whole(&code.get()) {
                finishing.start(());
            }
        });

        Self {
            setting_up: StoredValue::new(setting_up),
            step,
            code,
            refused,
            finishing,
        }
    }

    pub(super) fn view(self) -> impl IntoView {
        (
            html::h1().child(speech::said("two-step-set-up-heading")),
            html::p()
                .class("hint")
                .child(speech::said("two-step-set-up-hint")),
            html::div()
                .class("steps")
                .child((self.scanning(), self.confirming())),
        )
    }

    fn scanning(self) -> impl IntoView {
        let (uri, secret) = self
            .setting_up
            .with_value(|setting_up| (setting_up.otpauth_uri.clone(), setting_up.secret.clone()));

        html::section().class("scanning").child((
            html::h2().child(speech::said("two-step-scan")),
            html::div().class("scan").child((
                qr_code(&uri),
                html::div().class("typing").child((
                    html::p()
                        .class("hint")
                        .child(speech::said("two-step-cannot-scan")),
                    html::code().class("key").child(grouped(&secret)),
                    copy_button("two-step-copy-key", secret),
                )),
            )),
        ))
    }

    fn confirming(self) -> impl IntoView {
        html::section().class("confirming").child((
            html::h2().child(speech::said("two-step-code")),
            html::form()
                .on(ev::submit, move |event| {
                    event.prevent_default();
                    self.finishing.start(());
                })
                .child((
                    code_boxes::field(speech::said("code-field"), self.code),
                    self.refused.shown(),
                    html::div().class("buttons").child((
                        html::button()
                            .r#type("button")
                            .on(ev::click, move |_| self.step.set(Step::Overview))
                            .child(speech::said("two-step-cancel")),
                        html::button()
                            .r#type("submit")
                            .class("primary")
                            .attr("aria-busy", move || self.finishing.busy())
                            .child(speech::said("two-step-confirm")),
                    )),
                    html::p()
                        .class("hint")
                        .child(speech::said("two-step-nothing-yet")),
                )),
        ))
    }
}

fn qr_code(text: &str) -> Option<impl IntoView + use<>> {
    let drawn = QrCode::encode_text(text, QrCodeEcc::Medium).ok()?;
    let size = drawn.size();
    let side = size + 2 * QUIET_ZONE;
    let dark: String = (0..size)
        .flat_map(|y| (0..size).map(move |x| (x, y)))
        .filter(|&(x, y)| drawn.get_module(x, y))
        .map(|(x, y)| format!("M{} {}h1v1h-1z", x + QUIET_ZONE, y + QUIET_ZONE))
        .collect();

    Some(view! {
        <svg
            class="qr-code"
            viewBox=format!("0 0 {side} {side}")
            role="img"
            aria-label=speech::said("two-step-qr")
        >
            <path d=dark />
        </svg>
    })
}

fn grouped(secret: &str) -> String {
    secret
        .as_bytes()
        .chunks(4)
        .map(|group| String::from_utf8_lossy(group).into_owned())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_to_type_is_shown_in_groups_of_four() {
        // expect: 32 characters read as eight groups
        assert_eq!(
            grouped("JBSWY3DPEHPK3PXPKZ4M2QHTJBSWY3DP"),
            "JBSW Y3DP EHPK 3PXP KZ4M 2QHT JBSW Y3DP"
        );
    }
}
