use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos::{IntoView, ev, html};
use wasm_bindgen::JsCast;
use web_sys::{HtmlInputElement, ImageBitmap};

use crate::accounts::model::AccountId;
use crate::accounts::{CurrentSession, SignedInAccount, service};
use crate::assets::service as assets;
use crate::assets::squaring::Square;
use crate::assets::{framing, squaring};
use crate::shared::components::avatar;
use crate::shared::components::blocks;
use crate::shared::components::dialog;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::http::ApiError;
use crate::shared::networking::problem::Refused;
use crate::speech;

/// The width asked for the picture on the account page, which shows it 192 pixels wide.
const SHOWN: u32 = 384;

/// The image types a picture may be chosen from.
const ACCEPTED: &str = "image/jpeg,image/png,image/gif,image/webp";

/// What the picture section is asking the account.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Asking {
    Nothing,
    /// A new picture is uploaded. Should the one shown before be kept as a file, or deleted?
    Replacing {
        picture: String,
    },
    /// Should the picture be kept as a file once it is no longer shown, or deleted?
    Removing,
}

/// What the picture section sends to the server.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Change {
    Show {
        picture: String,
        drop_previous: bool,
    },
    Remove {
        drop: bool,
    },
}

/// The profile card on the account's own page: its picture, name and address.
/// The picture is shown, chosen, framed, replaced and removed here.
#[derive(Clone, Copy)]
pub struct ProfileCard {
    account: StoredValue<SignedInAccount>,
    shown: RwSignal<Option<String>>,
    asking: RwSignal<Asking>,
    refused: Refused,
    unreadable: RwSignal<bool>,
    uploading: RwSignal<bool>,
    /// The image chosen, while it is being framed.
    framing: RwSignal<Option<ImageBitmap>, LocalStorage>,
    changing: Act<Change>,
    removing: Act,
}

impl ProfileCard {
    pub fn of(session: CurrentSession, account: SignedInAccount) -> Self {
        let shown = RwSignal::new(account.picture.clone());
        let asking = RwSignal::new(Asking::Nothing);
        let refused = Refused::new();
        let account = StoredValue::new(account);
        let changing = Act::new(move |change: Change, _: Here| async move {
            let done = match &change {
                Change::Show {
                    picture,
                    drop_previous,
                } => service::change_picture(picture, *drop_previous).await,
                Change::Remove { drop } => service::remove_picture(*drop).await,
            };
            match done {
                Ok(()) => {
                    let now = crate::accounts::profile_card::shown_after(change);
                    shown.set(now.clone());
                    session.picture_shown(now);
                    asking.set(Asking::Nothing);
                }
                Err(failed) => refused.tell(failed),
            }
        });
        let removing = Act::new(move |(), _: Here| {
            let me = account.with_value(|account| account.account.clone());
            async move {
                refused.clear();
                let Some(picture) = shown.get_untracked() else {
                    return;
                };
                if assets::asset(&picture)
                    .await
                    .is_ok_and(|asset| asset.only_as_picture_of(&me))
                {
                    asking.set(Asking::Removing);
                } else {
                    changing.start(Change::Remove { drop: false });
                }
            }
        });

        Self {
            account,
            shown,
            asking,
            refused,
            unreadable: RwSignal::new(false),
            uploading: RwSignal::new(false),
            framing: RwSignal::new_local(None),
            changing,
            removing,
        }
    }

    /// Reads the image chosen in the file field, to be framed.
    fn chosen(self, input: HtmlInputElement) {
        self.refused.clear();
        self.unreadable.set(false);
        let Some(file) = input.files().and_then(|files| files.get(0)) else {
            return;
        };
        input.set_value("");
        self.uploading.set(true);
        spawn_local(async move {
            let image = squaring::decoded(&file).await;
            self.uploading.set(false);
            match image {
                Ok(image) => self.framing.set(Some(image)),
                Err(_) => self.unreadable.set(true),
            }
        });
    }

    /// Lets go of the image being framed, uploading nothing.
    fn let_go(self) {
        if let Some(image) = self.framing.try_update(Option::take).flatten() {
            image.close();
        }
    }

    /// Uploads the square framed, then shows it or asks about the picture shown before.
    fn framed(self, square: Square) {
        let Some(image) = self.framing.try_update(Option::take).flatten() else {
            return;
        };
        let me = self.account.with_value(|account| account.account.clone());
        self.uploading.set(true);
        spawn_local(async move {
            let next = uploaded(&image, square, self.shown.get_untracked(), &me).await;
            image.close();
            self.uploading.set(false);
            match next {
                Ok(Next::Ask(picture)) => self.asking.set(Asking::Replacing { picture }),
                Ok(Next::Show(picture)) => self.changing.start(Change::Show {
                    picture,
                    drop_previous: false,
                }),
                Err(Failed::Unreadable) => self.unreadable.set(true),
                Err(Failed::Refused(failed)) => self.refused.tell(failed),
            }
        });
    }

    /// Stops asking, what failed forgotten.
    fn stop_asking(self) {
        self.refused.clear();
        self.asking.set(Asking::Nothing);
    }

    pub fn view(self) -> impl IntoView {
        let (heading, email) = self
            .account
            .with_value(|account| (account.name.clone(), account.email.clone()));

        blocks::card(
            "profile",
            (
                self.picture(),
                html::h2().child(heading),
                html::p().class("email").child(email),
                html::div()
                    .class("picture-actions")
                    .child((self.choosing(), self.removing())),
                html::p()
                    .class("hint")
                    .child(speech::said("your-account-picture-hint")),
                move || {
                    self.unreadable.get().then(|| {
                        html::p()
                            .class("problem")
                            .role("alert")
                            .child(speech::said("your-account-picture-unreadable"))
                    })
                },
                move || {
                    self.asking
                        .with(|asking| *asking == Asking::Nothing)
                        .then(|| self.refused.shown())
                },
                move || match self.asking.get() {
                    Asking::Nothing => None,
                    Asking::Replacing { picture } => Some(self.replacing(picture).into_any()),
                    Asking::Removing => Some(self.removing_dialog().into_any()),
                },
                move || {
                    self.framing.get().map(|image| {
                        framing::framing_dialog(
                            image,
                            move |square| self.framed(square),
                            move || self.let_go(),
                        )
                    })
                },
            ),
        )
    }

    fn picture(self) -> impl IntoView {
        let (name, tint) = self.account.with_value(|account| {
            (
                account.name.clone(),
                avatar::tint_of(account.account.as_str()),
            )
        });

        move || match self.shown.get() {
            Some(picture) => html::img()
                .class("account-picture")
                .src(assets::content(&picture, SHOWN))
                .alt("")
                .into_any(),
            None => html::span()
                .class(format!("account-picture initial {tint}"))
                .attr("aria-hidden", "true")
                .child(avatar::initial_of(&name))
                .into_any(),
        }
    }

    /// The file field that chooses a picture, as a button.
    fn choosing(self) -> impl IntoView {
        html::label()
            .class("button")
            .attr("aria-busy", move || {
                (self.uploading.get() || self.changing.running()).then_some("true")
            })
            .child((
                move || {
                    if self.shown.with(Option::is_some) {
                        speech::say("your-account-picture-change")
                    } else {
                        speech::say("your-account-picture-choose")
                    }
                },
                html::input()
                    .r#type("file")
                    .class("visually-hidden")
                    .attr("accept", ACCEPTED)
                    .on(ev::change, move |event| {
                        if let Some(input) = event
                            .target()
                            .and_then(|target| target.dyn_into::<HtmlInputElement>().ok())
                        {
                            self.chosen(input);
                        }
                    }),
            ))
    }

    fn removing(self) -> impl IntoView {
        move || {
            self.shown.with(Option::is_some).then(|| {
                html::button()
                    .r#type("button")
                    .attr("aria-busy", move || self.removing.busy())
                    .on(ev::click, move |_| self.removing.start(()))
                    .child(speech::said("your-account-picture-remove"))
            })
        }
    }

    /// Asks whether the picture shown before is kept as a file once the new one shows, or deleted.
    fn replacing(self, picture: String) -> impl IntoView {
        let close = move || self.stop_asking();
        let picture = StoredValue::new(picture);
        let changing = self.changing;
        let show = move |drop_previous: bool| {
            changing.start(Change::Show {
                picture: picture.get_value(),
                drop_previous,
            })
        };

        dialog::modal(
            Signal::derive(|| speech::say("picture-replaced-heading")),
            "replacing-picture",
            close,
            (
                html::p().child(speech::said("picture-replaced-hint")),
                self.refused.shown(),
                dialog::actions(
                    close,
                    (
                        html::button()
                            .r#type("button")
                            .attr("aria-busy", move || changing.busy())
                            .on(ev::click, move |_| show(false))
                            .child(speech::said("picture-keep")),
                        html::button()
                            .r#type("button")
                            .class("danger")
                            .attr("aria-busy", move || changing.busy())
                            .on(ev::click, move |_| show(true))
                            .child(speech::said("picture-delete")),
                    ),
                ),
            ),
        )
    }

    /// Asks whether the picture is kept as a file once it is no longer shown, or deleted.
    fn removing_dialog(self) -> impl IntoView {
        let close = move || self.stop_asking();
        let changing = self.changing;

        dialog::modal(
            Signal::derive(|| speech::say("picture-removed-heading")),
            "removing-picture",
            close,
            (
                html::p().child(speech::said("picture-removed-hint")),
                self.refused.shown(),
                dialog::actions(
                    close,
                    (
                        html::button()
                            .r#type("button")
                            .attr("aria-busy", move || changing.busy())
                            .on(ev::click, move |_| {
                                changing.start(Change::Remove { drop: false })
                            })
                            .child(speech::said("picture-remove-keep")),
                        html::button()
                            .r#type("button")
                            .class("danger")
                            .attr("aria-busy", move || changing.busy())
                            .on(ev::click, move |_| {
                                changing.start(Change::Remove { drop: true })
                            })
                            .child(speech::said("picture-remove-delete")),
                    ),
                ),
            ),
        )
    }
}

/// The picture shown once a change is made: the new one, or none once removed.
fn shown_after(change: Change) -> Option<String> {
    match change {
        Change::Show { picture, .. } => Some(picture),
        Change::Remove { .. } => None,
    }
}

/// What follows an upload: asking whether to keep the picture shown before, or showing the new one at once.
enum Next {
    Ask(String),
    Show(String),
}

enum Failed {
    Unreadable,
    Refused(ApiError),
}

/// Cuts the chosen square from the image, uploads it, and decides what follows.
/// The account is asked about the picture shown before only if nothing but its picture uses it.
async fn uploaded(
    image: &ImageBitmap,
    square: Square,
    previous: Option<String>,
    me: &AccountId,
) -> Result<Next, Failed> {
    let bytes = squaring::cut(image, square)
        .await
        .map_err(|_| Failed::Unreadable)?;
    let picture = assets::upload_own(&bytes).await.map_err(Failed::Refused)?;
    let ask = match previous {
        Some(previous) => assets::asset(&previous)
            .await
            .is_ok_and(|asset| asset.only_as_picture_of(me)),
        None => false,
    };

    Ok(if ask {
        Next::Ask(picture)
    } else {
        Next::Show(picture)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_shown_or_removed_is_what_shows_after() {
        // given: a picture shown in place of another, and a picture removed
        let showing = Change::Show {
            picture: "asset_1".to_owned(),
            drop_previous: true,
        };
        let removing = Change::Remove { drop: false };

        // expect: the new picture shows after the one
        assert_eq!(shown_after(showing), Some("asset_1".to_owned()));
        // and: none after the other
        assert_eq!(shown_after(removing), None);
    }
}
