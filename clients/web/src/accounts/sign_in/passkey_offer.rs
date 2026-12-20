use leptos::prelude::*;
use leptos::{IntoView, ev, html, task};

use crate::accounts::authenticator::{self, NoKey};
use crate::accounts::sign_in::form_pieces;
use crate::accounts::{CurrentSession, SignInState, service};
use crate::shared::components::icons::{self, Icon};
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::http::ApiError;
use crate::shared::networking::problem::Refused;
use crate::speech;

/// Signs in with a passkey alone.
/// It is offered when both this Weaveling instance and the browser support keys.
/// The browser shows all passkeys it holds for this site.
#[derive(Clone, Copy)]
pub(super) struct PasskeyOffer {
    session: CurrentSession,
    refused: Refused,
    said: RwSignal<Option<&'static str>>,
    signing_in: Act,
}

impl PasskeyOffer {
    pub(super) fn to(session: CurrentSession) -> Self {
        let refused = Refused::new();
        let said = RwSignal::new(None::<&'static str>);
        let signing_in = Act::new(move |(), _: Here| {
            said.set(None);
            let attempt = form_pieces::asked(
                refused,
                crate::accounts::sign_in::passkey_offer::passkey_touched(session, said),
            );

            async move {
                attempt.await;
                if !matches!(untrack(|| session.state()), SignInState::SignedIn(_)) {
                    crate::accounts::sign_in::passkey_offer::offering_in_the_address(
                        session, refused,
                    );
                }
            }
        });
        let offer = Self {
            session,
            refused,
            said,
            signing_in,
        };
        offer.offer_in_the_address_once_keys_are_offered();
        on_cleanup(authenticator::stop_offering);

        offer
    }

    fn offered(self) -> bool {
        self.session.keys_offered() && authenticator::supported()
    }

    fn offer_in_the_address_once_keys_are_offered(self) {
        let offered = StoredValue::new(false);
        Effect::new(move || {
            if self.offered() && !offered.get_value() {
                offered.set_value(true);
                crate::accounts::sign_in::passkey_offer::offering_in_the_address(
                    self.session,
                    self.refused,
                );
            }
        });
    }

    pub(super) fn view(self) -> impl IntoView {
        move || {
            self.offered().then(|| {
                html::section().class("passkey-offered").child((
                    html::button()
                        .r#type("button")
                        .class("passkey")
                        .attr("aria-busy", move || self.signing_in.busy())
                        .on(ev::click, move |_| self.signing_in.start(()))
                        .child((
                            icons::mark(Icon::Key),
                            html::span().child(speech::said("passkey-sign-in")),
                        )),
                    form_pieces::said_hint(self.said),
                    self.refused.shown(),
                    html::p()
                        .class("divider")
                        .child(speech::said("passkey-or-password")),
                ))
            })
        }
    }
}

/// Asks the browser for a passkey and signs in with the one touched; one not touched is said.
async fn passkey_touched(
    session: CurrentSession,
    said: RwSignal<Option<&'static str>>,
) -> Result<(), ApiError> {
    let (signing_in, asked) = service::begin_signing_in_with_passkey().await?;
    let touch = match authenticator::touched(&asked).await {
        Ok(touch) => touch,
        Err(NoKey::Cancelled | NoKey::HeldAlready) => {
            said.set(Some("passkey-not-touched"));
            return Ok(());
        }
        Err(NoKey::Failed) => {
            said.set(Some("passkey-failed"));
            return Ok(());
        }
    };
    let account = service::sign_in_with_passkey(signing_in, touch).await?;
    session.signed_in(account);

    Ok(())
}

/// Offers the browser's passkeys for this site among the suggestions for the address field.
/// Signs in as soon as one is picked.
/// A browser that holds no passkeys shows nothing.
fn offering_in_the_address(session: CurrentSession, refused: Refused) {
    task::spawn_local(async move {
        if !authenticator::offerable().await {
            return;
        }
        let Ok((signing_in, asked)) = service::begin_signing_in_with_passkey().await else {
            return;
        };
        let Ok(touch) = authenticator::offered(&asked).await else {
            return;
        };
        match service::sign_in_with_passkey(signing_in, touch).await {
            Ok(account) => session.signed_in(account),
            Err(failed) => refused.tell(failed),
        }
    });
}
