use fluent_bundle::FluentArgs;
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos::{IntoView, ev, html, view};
use leptos_router::components::A;

use crate::assets::service::{Holder, Purpose, Use};
use crate::moment;
use crate::projects::model::ProjectId;
use crate::readings::reading_copies::ListedReadingCopy;
use crate::readings::service as readings;
use crate::route;
use crate::scenes::model::{SceneId, SceneSummary};
use crate::scenes::service as scenes;
use crate::speech;

/// Lists what uses an asset, each a link to where it is used.
/// A scene is named by its title, a reading copy by its name and when it is deleted,
/// each asked for only when the list is shown.
/// One that cannot be read, or is not found, is named without a link.
/// Given `followed`, a scene's link is followed by it rather than by the browser,
/// so a view that shows the scene already can go there itself.
pub fn listed(
    id: String,
    project: Option<String>,
    uses: Vec<Use>,
    followed: Option<Callback<SceneId>>,
) -> impl IntoView {
    let asset_uses = AssetUses::of(id, project, &uses, followed);

    html::ul().class("uses").child(
        uses.into_iter()
            .map(|used| html::li().child(asset_uses.use_shown(used)))
            .collect::<Vec<_>>(),
    )
}

/// What uses an asset: the asset and its project, and the project's scenes and reading copies,
/// once they are found, to name where it is used.
/// Built once for the uses, it asks only for the scenes or reading copies that use the asset.
#[derive(Clone, Copy)]
struct AssetUses {
    asset: StoredValue<String>,
    project: StoredValue<Option<String>>,
    scenes: RwSignal<Option<Vec<SceneSummary>>>,
    reading_copies: RwSignal<Option<Vec<ListedReadingCopy>>>,
    followed: Option<Callback<SceneId>>,
}

impl AssetUses {
    fn of(
        asset: String,
        project: Option<String>,
        uses: &[Use],
        followed: Option<Callback<SceneId>>,
    ) -> Self {
        let asset_uses = Self {
            asset: StoredValue::new(asset),
            project: StoredValue::new(project),
            scenes: RwSignal::new(None),
            reading_copies: RwSignal::new(None),
            followed,
        };
        if uses.iter().any(|used| matches!(used.by, Holder::Scene(_))) {
            asset_uses.find_the_scenes();
        }
        if uses
            .iter()
            .any(|used| matches!(used.by, Holder::ReadingCopy(_)))
        {
            asset_uses.find_the_reading_copies();
        }

        asset_uses
    }

    fn find_the_scenes(self) {
        let Some(project) = self.project.get_value() else {
            return;
        };
        spawn_local(async move {
            let known = scenes::in_project(&ProjectId::from(project))
                .await
                .unwrap_or_default();
            self.scenes.try_set(Some(known));
        });
    }

    fn find_the_reading_copies(self) {
        let Some(project) = self.project.get_value() else {
            return;
        };
        spawn_local(async move {
            let known = readings::copies(&ProjectId::from(project))
                .await
                .unwrap_or_default();
            self.reading_copies.try_set(Some(known));
        });
    }

    fn use_shown(self, used: Use) -> AnyView {
        match used.by {
            Holder::Account(_) => {
                if used.purpose != Purpose::AccountPicture {
                    return html::span()
                        .child(speech::said("storage-use-other"))
                        .into_any();
                }

                view! { <A href=route::ACCOUNT>{speech::said("storage-use-picture")}</A> }
                    .into_any()
            }
            Holder::Scene(scene) => (move || self.scene_used(&scene)).into_any(),
            Holder::ReadingCopy(reading_copy) => {
                (move || self.reading_copy_used(&reading_copy)).into_any()
            }
        }
    }

    /// A reading copy named, with when it is deleted, as that is when it lets go of the asset.
    fn reading_copy_used(self, reading_copy: &str) -> AnyView {
        let Some(known) = self.reading_copies.get() else {
            return html::span()
                .class("hint")
                .child(speech::said("storage-use-finding-copy"))
                .into_any();
        };
        let listed = known
            .iter()
            .find(|listed| listed.id.to_string() == reading_copy);

        match (listed, self.project.get_value()) {
            (Some(listed), Some(project)) => {
                let named = crate::assets::uses::reading_copy_named(listed);
                let at = route::reading_copy(&project, reading_copy);

                view! { <A href=at>{named}</A> }.into_any()
            }
            _ => html::span()
                .child(speech::said("storage-use-reading-copy-closed"))
                .into_any(),
        }
    }

    fn scene_used(self, scene: &SceneId) -> AnyView {
        let Some(known) = self.scenes.get() else {
            return html::span()
                .class("hint")
                .child(speech::said("storage-use-finding"))
                .into_any();
        };
        let named = known
            .iter()
            .find(|summary| &summary.id == scene)
            .map(SceneSummary::shown_as);
        let at = self.project.with_value(|project| {
            project.as_deref().map(|project| {
                self.asset
                    .with_value(|asset| route::writing_at_asset(project, scene, asset))
            })
        });

        match (named, at, self.followed) {
            (Some(named), Some(at), Some(followed)) => {
                let scene = scene.clone();
                html::a()
                    .href(at)
                    .on(ev::click, move |event| {
                        event.prevent_default();
                        followed.run(scene.clone());
                    })
                    .child(named)
                    .into_any()
            }
            (Some(named), Some(at), None) => view! { <A href=at>{named}</A> }.into_any(),
            _ => html::span()
                .child(speech::said("storage-use-scene-closed"))
                .into_any(),
        }
    }
}

/// A reading copy named, and when it is deleted where it is.
fn reading_copy_named(listed: &ListedReadingCopy) -> String {
    let mut told = FluentArgs::new();
    told.set("name", listed.name.clone());
    match listed.deleted_on {
        Some(day) => {
            told.set("day", moment::human_day(day));
            speech::say_with_args("storage-use-reading-copy-until", &told)
        }
        None => speech::say_with_args("storage-use-reading-copy", &told),
    }
}
