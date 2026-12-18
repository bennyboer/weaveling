use assets_contract::refused;
use fluent_bundle::FluentArgs;
use leptos::html::{Button, Input};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos::{IntoView, ev, html};
use time::OffsetDateTime;
use wasm_bindgen::JsCast;
use web_sys::{AbortController, AbortSignal, File, HtmlElement, HtmlInputElement};

use crate::accounts::{CurrentSession, SignInState};
use crate::act::{Act, Here};
use crate::assets::service;
use crate::assets::service::{AssetType, Holder, UploadsSorted, Use};
use crate::assets::uses;
use crate::blocks;
use crate::dialog;
use crate::http::ApiError;
use crate::icons;
use crate::icons::Icon;
use crate::members::roles::Roles;
use crate::moment;
use crate::paged::{Page, Paged};
use crate::problem;
use crate::problem::Refused;
use crate::scenes::model::SceneId;
use crate::speech::Speech;

/// The width the assets are fetched at to be offered as small tiles.
const OFFERED_WIDE: u32 = 384;

/// The image types that may be uploaded from the dialog.
const ACCEPTED: &str = "image/jpeg,image/png,image/gif,image/webp";

/// Whose assets the dialog offers: the project's, or everything the signed-in account uploaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Whose {
    Project,
    Mine,
}

/// Where an offered asset is kept, as far as this project is concerned.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Kept {
    Here,
    Own,
    Elsewhere(Option<String>),
}

/// An asset offered in the grid: its id, when it was uploaded, where it is kept,
/// and the project that holds it, if one does.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Offered {
    id: String,
    uploaded_at: OffsetDateTime,
    kept: Kept,
    project: Option<String>,
}

/// An asset that could not be deleted because it is in use, and what uses it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct InUse {
    id: String,
    project: Option<String>,
    uses: Vec<Use>,
}

/// A file uploaded from the dialog: its name, how far it got, and why it was refused, if it was.
#[derive(Clone, Copy)]
struct Sending {
    key: u32,
    name: StoredValue<String>,
    done: RwSignal<f64>,
    refused: Refused,
}

/// Aborts every upload of the dialog when the dialog goes, so nothing arrives unseen.
struct Halting(Option<AbortController>);

impl Halting {
    fn signal(&self) -> Option<AbortSignal> {
        self.0.as_ref().map(AbortController::signal)
    }
}

impl Drop for Halting {
    fn drop(&mut self) {
        if let Some(controller) = &self.0 {
            controller.abort();
        }
    }
}

/// The dialog for choosing an image of a project:
/// whose assets it offers, the offered assets a page at a time, the files being uploaded,
/// the asset being copied in or deleted, which tile asks about deleting, and an asset that is still in use.
/// Built once, it reads the first page of what it offers, and again whenever whose assets it offers changes.
#[derive(Clone, Copy)]
struct ImageChoice {
    project: StoredValue<String>,
    of_type: AssetType,
    whose: RwSignal<Whose>,
    offered: Paged<Offered>,
    failed: Refused,
    sending: RwSignal<Vec<Sending>>,
    counted: StoredValue<u32>,
    copying: Act<Offered>,
    /// The asset that could not be copied in, and why.
    copy_refused: RwSignal<Option<(String, ApiError)>>,
    /// The asset whose tile asks whether to delete it.
    asking: RwSignal<Option<String>>,
    deleting: Act<Offered>,
    in_use: RwSignal<Option<InUse>>,
    removal_failed: Refused,
    halting: StoredValue<Halting, LocalStorage>,
    picking: NodeRef<Input>,
    chosen: Callback<String>,
    closed: Callback<()>,
    followed: Callback<(SceneId, String)>,
    roles: Roles,
    signed_in: bool,
    speech: Speech,
}

/// The dialog for choosing an asset of a project, or uploading new ones into it.
/// It offers the project's assets of the given type, or with an account the account's own uploads too,
/// the newest first. Uploads show in the grid with how far they got, and once uploaded can be chosen.
/// An asset kept elsewhere, the account's own or another project's, is copied into the project when chosen,
/// its tile saying so meanwhile, or saying why it could not be.
/// An asset may be deleted from its tile where the account may delete it, after asking.
/// One still in use is not deleted, and the dialog names where it is used, to be removed there first.
/// `chosen` is told the id of the project's asset that was chosen, `closed` that the dialog was left without choosing,
/// and `followed` that a scene of this project using an asset was followed from the dialog, with that asset.
pub fn dialog(
    project: String,
    of_type: AssetType,
    chosen: impl Fn(String) + Copy + Send + Sync + 'static,
    closed: impl Fn() + Copy + Send + Sync + 'static,
    followed: impl Fn(SceneId, String) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    ImageChoice::in_project(
        project,
        of_type,
        Callback::new(chosen),
        Callback::new(move |()| closed()),
        Callback::new(move |(scene, asset)| followed(scene, asset)),
    )
    .view()
}

impl ImageChoice {
    /// Opens the dialog for a project, and reads the first page of what it offers.
    /// `chosen` is told the id of the project's asset that was chosen, a copy made here if it was kept elsewhere.
    fn in_project(
        project: String,
        of_type: AssetType,
        chosen: Callback<String>,
        closed: Callback<()>,
        followed: Callback<(SceneId, String)>,
    ) -> Self {
        let halting = StoredValue::new_local(Halting(AbortController::new().ok()));
        let project = StoredValue::new(project);
        let copy_refused = RwSignal::new(None);
        let offered = Paged::new();
        let in_use = RwSignal::new(None);
        let removal_failed = Refused::new();
        let choice = Self {
            project,
            of_type,
            whose: RwSignal::new(Whose::Project),
            offered,
            failed: Refused::new(),
            sending: RwSignal::new(Vec::new()),
            counted: StoredValue::new(0),
            copying: Self::copying(project, halting, chosen, copy_refused),
            copy_refused,
            asking: RwSignal::new(None),
            deleting: Self::deleting(offered, in_use, removal_failed),
            in_use,
            removal_failed,
            halting,
            picking: NodeRef::new(),
            chosen,
            closed,
            followed,
            roles: expect_context::<Roles>(),
            signed_in: matches!(
                expect_context::<CurrentSession>().state(),
                SignInState::SignedIn(_)
            ),
            speech: expect_context::<Speech>(),
        };
        Effect::new(move || {
            choice.whose.track();
            choice.failed.clear();
            choice.load(None);
        });

        choice
    }

    fn copying(
        project: StoredValue<String>,
        halting: StoredValue<Halting, LocalStorage>,
        chosen: Callback<String>,
        copy_refused: RwSignal<Option<(String, ApiError)>>,
    ) -> Act<Offered> {
        Act::new(move |offered: Offered, here: Here| async move {
            let Some(halted) = halting.try_with_value(Halting::signal).flatten() else {
                return;
            };
            let copied = service::copy_into(&offered.id, &project.get_value(), Some(&halted)).await;
            if halted.aborted() || !here.still() {
                return;
            }
            match copied {
                Ok(asset) => chosen.run(asset),
                Err(failure) => copy_refused.set(Some((offered.id, failure))),
            }
        })
    }

    /// Deletes an asset; one still in use stays, and what uses it is read to be named.
    fn deleting(
        offered: Paged<Offered>,
        in_use: RwSignal<Option<InUse>>,
        removal_failed: Refused,
    ) -> Act<Offered> {
        Act::new(move |asset: Offered, here: Here| async move {
            let at = offered.listed.with_untracked(|listed: &Vec<Offered>| {
                listed.iter().position(|other| other.id == asset.id)
            });
            let deleted = service::delete(&asset.id).await;
            if !here.still() {
                return;
            }
            match deleted {
                Ok(()) => {
                    offered
                        .listed
                        .update(|listed| listed.retain(|other| other.id != asset.id));
                    crate::assets::choosing::focus_tile_at(at.unwrap_or(0));
                }
                Err(failure) => {
                    if !crate::http::refused_as(&failure, refused::IN_USE) {
                        removal_failed.tell(failure);
                        return;
                    }

                    match service::asset(&asset.id).await {
                        Ok(told) => in_use.set(Some(InUse {
                            id: asset.id,
                            project: asset.project,
                            uses: told.uses,
                        })),
                        Err(failure) => removal_failed.tell(failure),
                    }
                }
            }
        })
    }

    /// Loads a page of what the dialog offers.
    /// Without a cursor it replaces what is shown, so switching whose assets are offered shows the new ones at once.
    fn load(self, after: Option<String>) {
        let whose = self.whose.get_untracked();
        let of_type = self.of_type;
        let project = self.project.get_value();
        let offered = self.offered;
        let failed = self.failed;
        let fresh = after.is_none();
        self.offered.load(
            after,
            move |failure| {
                if fresh {
                    offered.listed.set(Vec::new());
                    offered.next.set(None);
                }
                failed.tell(failure);
            },
            move |after| async move {
                crate::assets::choosing::page_of(whose, of_type, &project, after.as_deref()).await
            },
        );
    }

    /// Uploads files into the project, each shown first in the grid with how far it got.
    /// An uploaded file is offered like any other asset of the project; a refused one says why until dismissed.
    fn take(self, files: Vec<File>) {
        let tiles: Vec<Sending> = files
            .iter()
            .map(|file| {
                self.counted.update_value(|counted| *counted += 1);
                Sending {
                    key: self.counted.get_value(),
                    name: StoredValue::new(file.name()),
                    done: RwSignal::new(0.0),
                    refused: Refused::new(),
                }
            })
            .collect();
        self.sending
            .update(|sending| _ = sending.splice(0..0, tiles.iter().copied()));
        let Some(halted) = self.halting.with_value(Halting::signal) else {
            return;
        };
        let project = self.project.get_value();
        let progressing = tiles.clone();
        spawn_local(async move {
            service::upload_each_into(
                &project,
                files,
                Some(halted),
                move |nth, fraction| {
                    progressing[nth].done.try_set(fraction);
                },
                |nth, told| match told {
                    Ok(id) => self.uploaded(tiles[nth].key, id),
                    Err(failure) => {
                        tiles[nth].refused.tell(failure);
                    }
                },
            )
            .await;
        });
    }

    /// Offers a file uploaded first, in place of its tile showing how far it got.
    fn uploaded(self, key: u32, id: String) {
        self.dismiss(key);
        self.offered.listed.update(|offered| {
            offered.insert(
                0,
                Offered {
                    id,
                    uploaded_at: OffsetDateTime::now_utc(),
                    kept: Kept::Here,
                    project: Some(self.project.get_value()),
                },
            );
        });
    }

    fn dismiss(self, key: u32) {
        self.sending
            .update(|sending| sending.retain(|other| other.key != key));
    }

    /// Chooses an offered asset: one of the project's at once, any other once it is copied in.
    fn choose(self, offered: Offered) {
        match offered.kept {
            Kept::Here => self.chosen.run(offered.id),
            Kept::Own | Kept::Elsewhere(_) => {
                self.copy_refused.set(None);
                self.copying.start(offered);
            }
        }
    }

    fn may_delete(self, asset: &Offered) -> bool {
        match &asset.project {
            Some(project) => self.roles.may_write(project),
            None => asset.kept == Kept::Own,
        }
    }

    fn asks_about_deleting(self, asset: &str) -> bool {
        self.asking.with(|asking| asking.as_deref() == Some(asset))
    }

    fn ask_about_deleting(self, asset: String) {
        self.asking.set(Some(asset));
    }

    fn keep(self) {
        self.asking.set(None);
    }

    fn delete(self, asset: Offered) {
        self.asking.set(None);
        self.in_use.set(None);
        self.removal_failed.clear();
        self.deleting.start(asset);
    }

    /// Whether the asset is being copied in or deleted.
    fn busy_on(self, asset: &Offered) -> &'static str {
        self.copying
            .busy_on(asset)
            .or_else(|| self.deleting.busy_on(asset))
            .unwrap_or("false")
    }

    fn copying_in(self, asset: &Offered) -> bool {
        self.copying.busy_on(asset).is_some()
    }

    /// Why the asset could not be copied in, if it could not.
    fn copy_refused_for(self, asset: &str) -> Option<ApiError> {
        self.copy_refused
            .get()
            .filter(|(refused, _)| refused == asset)
            .map(|(_, failure)| failure)
    }

    /// Whether there is nothing at all to show: nothing offered, failed or being uploaded.
    fn nothing(self) -> bool {
        self.offered.nothing() && !self.failed.any() && self.sending.with(Vec::is_empty)
    }

    fn view(self) -> impl IntoView {
        let speech = self.speech;

        dialog::modal(
            Signal::derive(move || speech.say("image-choice-title")),
            "image-choice",
            move || self.closed.run(()),
            (
                self.signed_in.then(|| self.filter()),
                self.failed.shown(),
                self.removal_failed.shown(),
                move || self.in_use.get().map(|asset| self.in_use_shown(asset)),
                self.picker(),
                self.grid(),
                move || {
                    self.nothing().then(|| {
                        html::p()
                            .class("hint")
                            .child(move || speech.say("image-choice-none"))
                    })
                },
                move || {
                    self.offered.next.get().is_some().then(|| {
                        blocks::more(
                            "image-choice-more",
                            move || self.offered.loading.get(),
                            move |_| self.load(self.offered.next.get_untracked()),
                        )
                    })
                },
                html::div().class("dialog-actions").child(
                    html::button()
                        .r#type("button")
                        .on(ev::click, move |_| self.closed.run(()))
                        .child(move || speech.say("image-choice-cancel")),
                ),
            ),
        )
    }

    fn filter(self) -> impl IntoView {
        let (whose, speech) = (self.whose, self.speech);
        let choice = move |shown: Whose, label: &'static str| {
            crate::button_group::group_button(
                Signal::derive(move || whose.get() == shown),
                move || whose.set(shown),
                move || speech.say(label),
                None,
            )
        };

        html::div()
            .class("image-filter")
            .child(crate::button_group::button_group(
                move || speech.say("image-choice-whose"),
                (
                    choice(Whose::Project, "image-choice-project"),
                    choice(Whose::Mine, "image-choice-mine"),
                ),
            ))
    }

    /// An asset that could not be deleted, and where it is used, to be removed there first.
    fn in_use_shown(self, asset: InUse) -> impl IntoView {
        let speech = self.speech;
        let followed = self.followed;
        let in_this_project = self
            .project
            .with_value(|here| asset.project.as_deref() == Some(here.as_str()));
        let follow = in_this_project.then(|| {
            Callback::new(move |scene: SceneId| {
                if let Some(asset) = self.in_use.get_untracked() {
                    followed.run((scene, asset.id));
                }
            })
        });
        let in_a_reading_copy = crate::assets::choosing::used_in_a_reading_copy(&asset.uses);

        html::div().class("in-use").role("alert").child((
            html::p().child(move || speech.say("image-choice-in-use")),
            uses::listed(asset.id, asset.project, asset.uses, follow),
            html::p()
                .class("hint")
                .child(move || speech.say("image-choice-in-use-hint")),
            in_a_reading_copy.then(|| {
                html::p()
                    .class("hint")
                    .child(move || speech.say("image-choice-in-copy-hint"))
            }),
            html::button()
                .r#type("button")
                .class("dismiss")
                .attr("aria-label", move || speech.say("problem-dismiss"))
                .on(ev::click, move |_| self.in_use.set(None))
                .child("×"),
        ))
    }

    /// The hidden field that picks the files to upload.
    fn picker(self) -> impl IntoView {
        html::input()
            .node_ref(self.picking)
            .r#type("file")
            .class("visually-hidden")
            .attr("accept", ACCEPTED)
            .attr("multiple", true)
            .attr("tabindex", "-1")
            .attr("aria-hidden", "true")
            .on(ev::change, move |event| {
                let Some(input) = event
                    .target()
                    .and_then(|target| target.dyn_into::<HtmlInputElement>().ok())
                else {
                    return;
                };
                let files: Vec<File> = input
                    .files()
                    .map(|files| {
                        (0..files.length())
                            .filter_map(|nth| files.get(nth))
                            .collect()
                    })
                    .unwrap_or_default();
                input.set_value("");
                self.take(files);
            })
    }

    /// The grid: what uploads a new image, the files being uploaded, and the assets offered.
    fn grid(self) -> impl IntoView {
        let speech = self.speech;

        html::ul().class("image-grid").child((
            html::li().child(
                html::button()
                    .r#type("button")
                    .class("upload-new")
                    .on(ev::click, move |_| {
                        if let Some(input) = self.picking.get_untracked() {
                            input.click();
                        }
                    })
                    .child((
                        icons::mark(Icon::Plus),
                        html::span().child(move || speech.say("image-choice-upload")),
                    )),
            ),
            For(ForProps::builder()
                .each(move || self.sending.get())
                .key(|shown: &Sending| shown.key)
                .children(move |shown| self.sending_tile(shown))
                .build()),
            For(ForProps::builder()
                .each(move || self.offered.listed.get())
                .key(|image: &Offered| (image.id.clone(), image.kept.clone()))
                .children(move |image| Tile::of(image, self).view())
                .build()),
        ))
    }

    fn sending_tile(self, shown: Sending) -> impl IntoView {
        let speech = self.speech;
        let name = shown.name.get_value();
        let uploading = {
            let mut args = FluentArgs::new();
            args.set("name", name.clone());
            speech.say_with("image-uploading", &args)
        };

        html::li().child(
            html::div()
                .class("image-sending")
                .class(("refused", move || shown.refused.any()))
                .child((
                    html::span().class("sending-name").child(name),
                    move || match shown.refused.failure() {
                        None => html::div()
                            .class("sending-bar")
                            .role("progressbar")
                            .attr("aria-label", uploading.clone())
                            .attr("aria-valuemin", "0")
                            .attr("aria-valuemax", "100")
                            .attr("aria-valuenow", move || {
                                (shown.done.get() * 100.0).round().to_string()
                            })
                            .style(("--done", move || format!("{}%", shown.done.get() * 100.0)))
                            .into_any(),
                        Some(failure) => (
                            html::span()
                                .class("sending-refused")
                                .role("alert")
                                .child(problem::worded(&failure, speech)),
                            html::button()
                                .r#type("button")
                                .class("dismiss")
                                .attr("aria-label", move || speech.say("problem-dismiss"))
                                .on(ev::click, move |_| self.dismiss(shown.key))
                                .child("×"),
                        )
                            .into_any(),
                    },
                )),
        )
    }
}

/// An asset offered in the grid: chosen by a click, and deleted from it after asking,
/// where the account may delete it.
#[derive(Clone, Copy)]
struct Tile {
    image: StoredValue<Offered>,
    choice: ImageChoice,
    may_delete: bool,
    offered: NodeRef<Button>,
}

impl Tile {
    fn of(image: Offered, choice: ImageChoice) -> Self {
        Self {
            may_delete: choice.may_delete(&image),
            image: StoredValue::new(image),
            choice,
            offered: NodeRef::new(),
        }
    }

    fn id(self) -> String {
        self.image.with_value(|image| image.id.clone())
    }

    fn view(self) -> impl IntoView {
        let (choice, speech) = (self.choice, self.choice.speech);

        html::li().class("offered").child((
            self.chosen_by_a_click(),
            self.may_delete.then(|| {
                html::button()
                    .r#type("button")
                    .class("tile-remove")
                    .attr("aria-label", move || speech.say("image-choice-delete"))
                    .on(ev::click, move |_| choice.ask_about_deleting(self.id()))
                    .child("×")
            }),
            move || {
                self.image
                    .with_value(|image| choice.asks_about_deleting(&image.id))
                    .then(|| self.asking())
            },
        ))
    }

    /// The image itself, chosen by a click, with a note while it is copied in or why it could not be.
    fn chosen_by_a_click(self) -> impl IntoView {
        let (choice, speech) = (self.choice, self.choice.speech);
        let (label, source) = self.image.with_value(|image| {
            (
                crate::assets::choosing::described(image, speech),
                service::content(&image.id, OFFERED_WIDE),
            )
        });

        html::button()
            .node_ref(self.offered)
            .r#type("button")
            .class("image-offered")
            .attr("aria-label", label.clone())
            .attr("title", label)
            .attr("aria-busy", move || {
                self.image.with_value(|image| choice.busy_on(image))
            })
            .on(ev::click, move |_| choice.choose(self.image.get_value()))
            .child((
                html::img().src(source).alt("").attr("loading", "lazy"),
                move || {
                    self.image
                        .with_value(|image| choice.copying_in(image))
                        .then(|| {
                            html::span()
                                .class("tile-note")
                                .child(move || speech.say("image-copying"))
                        })
                },
                move || {
                    self.image
                        .with_value(|image| choice.copy_refused_for(&image.id))
                        .map(|failure| {
                            html::span()
                                .class("tile-note refused")
                                .role("alert")
                                .child(problem::worded(&failure, speech))
                        })
                },
            ))
    }

    /// What asks whether to delete the asset, its confirming button taking the focus.
    fn asking(self) -> impl IntoView {
        let (choice, speech) = (self.choice, self.choice.speech);
        let confirm: NodeRef<Button> = NodeRef::new();
        Effect::new(move || {
            if let Some(confirm) = confirm.get() {
                let _ = confirm.focus();
            }
        });

        html::div()
            .class("tile-asking")
            .role("group")
            .attr("aria-label", move || {
                speech.say("image-choice-delete-asking")
            })
            .child((
                html::span().child(move || speech.say("image-choice-delete-asking")),
                html::button()
                    .node_ref(confirm)
                    .r#type("button")
                    .class("danger")
                    .on(ev::click, move |_| choice.delete(self.image.get_value()))
                    .child(move || speech.say("image-choice-delete-confirm")),
                html::button()
                    .r#type("button")
                    .on(ev::click, move |_| {
                        choice.keep();
                        if let Some(offered) = self.offered.get_untracked() {
                            let _ = offered.focus();
                        }
                    })
                    .child(move || speech.say("image-choice-delete-keep")),
            ))
    }
}

/// Moves the focus to the tile now at a place in the grid, or the last one, or to uploading a new image.
fn focus_tile_at(at: usize) {
    _ = request_animation_frame(move || {
        let tiles = document()
            .query_selector_all(".dialog.image-choice .image-offered")
            .ok();
        let tile = tiles.and_then(|tiles| match tiles.length() {
            0 => None,
            many => tiles.get((at as u32).min(many - 1)),
        });
        let focused = tile.or_else(|| {
            document()
                .query_selector(".dialog.image-choice .upload-new")
                .ok()
                .flatten()
                .map(Into::into)
        });
        if let Some(focused) = focused.and_then(|focused| focused.dyn_into::<HtmlElement>().ok()) {
            let _ = focused.focus();
        }
    });
}

fn used_in_a_reading_copy(uses: &[Use]) -> bool {
    uses.iter()
        .any(|used| matches!(used.by, Holder::ReadingCopy(_)))
}

fn described(image: &Offered, speech: Speech) -> String {
    let mut args = FluentArgs::new();
    args.set("when", moment::human_day(image.uploaded_at));
    match &image.kept {
        Kept::Here => speech.say_with("image-choice-here", &args),
        Kept::Own => speech.say_with("image-choice-own", &args),
        Kept::Elsewhere(Some(name)) => {
            args.set("project", name.clone());
            speech.say_with("image-choice-elsewhere", &args)
        }
        Kept::Elsewhere(None) => speech.say_with("image-choice-elsewhere-unnamed", &args),
    }
}

/// Where an upload of the account is kept, as seen from the project the dialog is opened in.
fn kept_of(kept: Option<&str>, kept_name: Option<String>, here: &str) -> Kept {
    match kept {
        None => Kept::Own,
        Some(kept) if kept == here => Kept::Here,
        Some(_) => Kept::Elsewhere(kept_name),
    }
}

async fn page_of(
    whose: Whose,
    of_type: AssetType,
    project: &str,
    after: Option<&str>,
) -> Result<Page<Offered>, ApiError> {
    match whose {
        Whose::Project => {
            let page = service::assets_in(project, Some(of_type), after).await?;
            let offered = page
                .items
                .into_iter()
                .map(|asset| Offered {
                    id: asset.id,
                    uploaded_at: asset.uploaded_at,
                    kept: Kept::Here,
                    project: Some(project.to_owned()),
                })
                .collect();

            Ok(Page {
                items: offered,
                next: page.next,
            })
        }
        Whose::Mine => {
            let page = service::uploads(UploadsSorted::Newest, Some(of_type), after).await?;
            let offered = page
                .items
                .into_iter()
                .map(|upload| Offered {
                    kept: crate::assets::choosing::kept_of(
                        upload.project.as_deref(),
                        upload.project_name,
                        project,
                    ),
                    project: upload.project,
                    id: upload.id,
                    uploaded_at: upload.uploaded_at,
                })
                .collect();

            Ok(Page {
                items: offered,
                next: page.next,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::service::Purpose;

    #[test]
    fn an_upload_without_a_project_is_the_account_own() {
        // expect:
        assert_eq!(
            crate::assets::choosing::kept_of(None, None, "project_1"),
            Kept::Own
        );
    }

    #[test]
    fn an_upload_of_the_project_open_is_kept_here() {
        // expect:
        assert_eq!(
            crate::assets::choosing::kept_of(
                Some("project_1"),
                Some("Book".to_owned()),
                "project_1"
            ),
            Kept::Here
        );
    }

    #[test]
    fn an_upload_of_another_project_is_kept_elsewhere_under_its_name() {
        // when:
        let kept = crate::assets::choosing::kept_of(
            Some("project_2"),
            Some("Other book".to_owned()),
            "project_1",
        );

        // then:
        assert_eq!(kept, Kept::Elsewhere(Some("Other book".to_owned())));
    }

    #[test]
    fn only_a_use_by_a_reading_copy_counts_as_one_in_a_reading_copy() {
        // given:
        let by_a_scene = Use {
            purpose: Purpose::SceneImage,
            by: Holder::Scene(SceneId::from("scene_1".to_owned())),
        };
        let by_a_reading_copy = Use {
            purpose: Purpose::SceneImage,
            by: Holder::ReadingCopy("copy_1".to_owned()),
        };

        // expect:
        assert!(!crate::assets::choosing::used_in_a_reading_copy(
            std::slice::from_ref(&by_a_scene)
        ));
        // and:
        assert!(crate::assets::choosing::used_in_a_reading_copy(&[
            by_a_scene,
            by_a_reading_copy
        ]));
    }
}
