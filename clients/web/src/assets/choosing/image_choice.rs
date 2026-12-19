use assets_contract::refused;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::accounts::{CurrentSession, SignInState};
use crate::assets::choosing::model::{InUse, Kept, Offered, Whose};
use crate::assets::choosing::offered;
use crate::assets::choosing::tile;
use crate::assets::choosing::tile::Tile;
use crate::assets::choosing::uploads::{Halting, Sending, Uploads};
use crate::assets::model::{AssetId, AssetType};
use crate::assets::service;
use crate::assets::uses;
use crate::members::roles::Roles;
use crate::projects::model::ProjectId;
use crate::scenes::model::SceneId;
use crate::shared::components::blocks;
use crate::shared::components::dialog;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::shared::networking::act::{Act, Here};
use crate::shared::networking::http::ApiError;
use crate::shared::networking::paged::Paged;
use crate::shared::networking::problem::Refused;
use crate::speech::Speech;

/// What the dialog is opened for, and whom it tells:
/// the project and the type of asset it offers, who is told the asset chosen,
/// who is told that the dialog was left without choosing, and who is told of a scene followed from it.
pub struct Choosing<Chosen, Closed, Followed> {
    pub project: String,
    pub of_type: AssetType,
    pub chosen: Chosen,
    pub closed: Closed,
    pub followed: Followed,
}

/// The dialog for choosing an image of a project:
/// whose assets it offers, the offered assets a page at a time, the files being uploaded,
/// the asset being copied in or deleted, which tile asks about deleting, and an asset that is still in use.
/// Built once, it reads the first page of what it offers, and again whenever whose assets it offers changes.
#[derive(Clone, Copy)]
pub(super) struct ImageChoice {
    project: StoredValue<ProjectId>,
    of_type: AssetType,
    whose: RwSignal<Whose>,
    offered: Paged<Offered>,
    failed: Refused,
    uploads: Uploads,
    copying: Act<Offered>,
    /// The asset that could not be copied in, and why.
    copy_refused: RwSignal<Option<(AssetId, ApiError)>>,
    /// The asset whose tile asks whether to delete it.
    asking: RwSignal<Option<AssetId>>,
    deleting: Act<Offered>,
    in_use: RwSignal<Option<InUse>>,
    removal_failed: Refused,
    chosen: Callback<AssetId>,
    closed: Callback<()>,
    followed: Callback<(SceneId, AssetId)>,
    roles: Roles,
    signed_in: bool,
    pub(super) speech: Speech,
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
    choosing: Choosing<
        impl Fn(String) + Copy + Send + Sync + 'static,
        impl Fn() + Copy + Send + Sync + 'static,
        impl Fn(SceneId, String) + Copy + Send + Sync + 'static,
    >,
) -> impl IntoView {
    let Choosing {
        project,
        of_type,
        chosen,
        closed,
        followed,
    } = choosing;

    ImageChoice::in_project(Choosing {
        project,
        of_type,
        chosen: Callback::new(move |asset: AssetId| chosen(asset.to_string())),
        closed: Callback::new(move |()| closed()),
        followed: Callback::new(move |(scene, asset): (SceneId, AssetId)| {
            followed(scene, asset.to_string())
        }),
    })
    .view()
}

impl ImageChoice {
    /// Opens the dialog for a project, and reads the first page of what it offers.
    /// `chosen` is told the id of the project's asset that was chosen, a copy made here if it was kept elsewhere.
    fn in_project(
        choosing: Choosing<Callback<AssetId>, Callback<()>, Callback<(SceneId, AssetId)>>,
    ) -> Self {
        let halting = StoredValue::new_local(Halting::new());
        let project = StoredValue::new(ProjectId::from(choosing.project));
        let copy_refused = RwSignal::new(None);
        let offered = Paged::new();
        let in_use = RwSignal::new(None);
        let removal_failed = Refused::new();
        let speech = expect_context::<Speech>();
        let choice = Self {
            project,
            of_type: choosing.of_type,
            whose: RwSignal::new(Whose::Project),
            offered,
            failed: Refused::new(),
            uploads: Uploads::into_project(project, offered, halting, speech),
            copying: Self::copying(project, halting, choosing.chosen, copy_refused),
            copy_refused,
            asking: RwSignal::new(None),
            deleting: Self::deleting(offered, in_use, removal_failed),
            in_use,
            removal_failed,
            chosen: choosing.chosen,
            closed: choosing.closed,
            followed: choosing.followed,
            roles: expect_context::<Roles>(),
            signed_in: matches!(
                expect_context::<CurrentSession>().state(),
                SignInState::SignedIn(_)
            ),
            speech,
        };
        Effect::new(move || {
            choice.whose.track();
            choice.failed.clear();
            choice.load(None);
        });

        choice
    }

    fn copying(
        project: StoredValue<ProjectId>,
        halting: StoredValue<Halting, LocalStorage>,
        chosen: Callback<AssetId>,
        copy_refused: RwSignal<Option<(AssetId, ApiError)>>,
    ) -> Act<Offered> {
        Act::new(move |offered: Offered, here: Here| async move {
            let Some(halted) = halting.try_with_value(Halting::signal).flatten() else {
                return;
            };
            let copied = service::copy_into(
                offered.id.as_str(),
                project.get_value().as_str(),
                Some(&halted),
            )
            .await;
            if halted.aborted() || !here.still() {
                return;
            }
            match copied {
                Ok(asset) => chosen.run(AssetId::from(asset)),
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
                    tile::focus_tile_at(at.unwrap_or(0));
                }
                Err(failure) => {
                    if !crate::shared::networking::http::refused_as(&failure, refused::IN_USE) {
                        removal_failed.tell(failure);
                        return;
                    }

                    match service::asset(asset.id.as_str()).await {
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
                offered::page_of(whose, of_type, &project, after.as_deref()).await
            },
        );
    }

    /// Chooses an offered asset: one of the project's at once, any other once it is copied in.
    pub(super) fn choose(self, offered: Offered) {
        match offered.kept {
            Kept::Here => self.chosen.run(offered.id),
            Kept::Own | Kept::Elsewhere(_) => {
                self.copy_refused.set(None);
                self.copying.start(offered);
            }
        }
    }

    pub(super) fn may_delete(self, asset: &Offered) -> bool {
        match &asset.project {
            Some(project) => self.roles.may_write(project.as_str()),
            None => asset.kept == Kept::Own,
        }
    }

    pub(super) fn asks_about_deleting(self, asset: &AssetId) -> bool {
        self.asking.with(|asking| asking.as_ref() == Some(asset))
    }

    pub(super) fn ask_about_deleting(self, asset: AssetId) {
        self.asking.set(Some(asset));
    }

    pub(super) fn keep(self) {
        self.asking.set(None);
    }

    pub(super) fn delete(self, asset: Offered) {
        self.asking.set(None);
        self.in_use.set(None);
        self.removal_failed.clear();
        self.deleting.start(asset);
    }

    /// Whether the asset is being copied in or deleted.
    pub(super) fn busy_on(self, asset: &Offered) -> &'static str {
        self.copying
            .busy_on(asset)
            .or_else(|| self.deleting.busy_on(asset))
            .unwrap_or("false")
    }

    pub(super) fn copying_in(self, asset: &Offered) -> bool {
        self.copying.busy_on(asset).is_some()
    }

    /// Why the asset could not be copied in, if it could not.
    pub(super) fn copy_refused_for(self, asset: &AssetId) -> Option<ApiError> {
        self.copy_refused
            .get()
            .filter(|(refused, _)| refused == asset)
            .map(|(_, failure)| failure)
    }

    /// Whether there is nothing at all to show: nothing offered, failed or being uploaded.
    fn nothing(self) -> bool {
        self.offered.nothing() && !self.failed.any() && self.uploads.sending.with(Vec::is_empty)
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
                self.uploads.picker(),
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
            crate::shared::components::button_group::group_button(
                Signal::derive(move || whose.get() == shown),
                move || whose.set(shown),
                move || speech.say(label),
                None,
            )
        };

        html::div().class("image-filter").child(
            crate::shared::components::button_group::button_group(
                move || speech.say("image-choice-whose"),
                (
                    choice(Whose::Project, "image-choice-project"),
                    choice(Whose::Mine, "image-choice-mine"),
                ),
            ),
        )
    }

    /// An asset that could not be deleted, and where it is used, to be removed there first.
    fn in_use_shown(self, asset: InUse) -> impl IntoView {
        let speech = self.speech;
        let followed = self.followed;
        let in_this_project = self
            .project
            .with_value(|here| asset.project.as_ref() == Some(here));
        let follow = in_this_project.then(|| {
            Callback::new(move |scene: SceneId| {
                if let Some(asset) = self.in_use.get_untracked() {
                    followed.run((scene, asset.id));
                }
            })
        });
        let in_a_reading_copy = offered::used_in_a_reading_copy(&asset.uses);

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

    /// The grid: what uploads a new image, the files being uploaded, and the assets offered.
    fn grid(self) -> impl IntoView {
        let speech = self.speech;
        let uploads = self.uploads;

        html::ul().class("image-grid").child((
            html::li().child(
                html::button()
                    .r#type("button")
                    .class("upload-new")
                    .on(ev::click, move |_| uploads.pick())
                    .child((
                        icons::mark(Icon::Plus),
                        html::span().child(move || speech.say("image-choice-upload")),
                    )),
            ),
            For(ForProps::builder()
                .each(move || uploads.sending.get())
                .key(|shown: &Sending| shown.key)
                .children(move |shown| uploads.tile(shown))
                .build()),
            For(ForProps::builder()
                .each(move || self.offered.listed.get())
                .key(|image: &Offered| (image.id.clone(), image.kept.clone()))
                .children(move |image| Tile::of(image, self).view())
                .build()),
        ))
    }
}
