use leptos::IntoView;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

use leptos_router::NavigateOptions;
use leptos_router::hooks;

use crate::assets::choosing;
use crate::assets::choosing::Choosing;
use crate::assets::service::AssetType;
use crate::outline::model::SectionId;
use crate::scenes::model::SceneId;
use crate::shared::browser::route;
use crate::writing::beginnings::CarriedImage;
use crate::writing::desk::WritingDesk;
use crate::writing::side::Side;

/// Where an image was asked for: at a place in a scene's text, which the ticket stands for,
/// or on the line a new scene begins on, in a section after a scene or first in it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Asked {
    InScene(SceneId, u32),
    Beginning(SectionId, Option<SceneId>),
}

/// Where an image was asked for. While it is set, the dialog for choosing an image is open.
#[derive(Clone, Copy)]
pub struct ImageChoice {
    asked: RwSignal<Option<Asked>>,
}

impl ImageChoice {
    pub fn nothing() -> Self {
        Self {
            asked: RwSignal::new(None),
        }
    }

    /// Opens the dialog for an image to go to the place the ticket stands for.
    pub fn ask(self, scene: SceneId, ticket: u32) {
        self.asked.set(Some(Asked::InScene(scene, ticket)));
    }

    /// Opens the dialog for an image to begin a new scene with, on the line that begins it.
    pub fn ask_for_beginning(self, section: SectionId, after: Option<SceneId>) {
        self.asked.set(Some(Asked::Beginning(section, after)));
    }

    fn closed(self) {
        self.asked.set(None);
    }
}

/// The dialog for choosing an image to put into a scene, shown while a scene asks for one.
/// The image chosen is the project's own, copied into it by the dialog if it was kept elsewhere.
pub fn dialog(desk: WritingDesk) -> impl IntoView {
    move || {
        desk.image_choice.asked.get().map(|asked| match asked {
            Asked::InScene(scene, ticket) => chooser(scene, ticket, desk).into_any(),
            Asked::Beginning(section, after) => beginning(section, after, desk).into_any(),
        })
    }
}

fn chooser(scene: SceneId, ticket: u32, desk: WritingDesk) -> impl IntoView {
    let scene = StoredValue::new(scene);

    let closed = move || {
        desk.image_choice.closed();
        desk.editors.with_editor(&scene.get_value(), |editor| {
            editor.forget_waiting(ticket);
            editor.focus();
        });
    };
    let chosen = move |asset: String| {
        desk.image_choice.closed();
        desk.editors.with_editor(&scene.get_value(), |editor| {
            editor.insert_chosen(&asset, ticket);
            editor.focus();
        });
    };

    let navigate = StoredValue::new_local(hooks::use_navigate());
    let followed = move |used_in: SceneId, asset: String| {
        desk.editors
            .with_editor(&scene.get_value(), |editor| editor.forget_waiting(ticket));
        follow(desk, navigate, used_in, asset);
    };

    choosing::dialog(Choosing {
        project: desk.structure.project().to_string(),
        of_type: AssetType::Image,
        chosen,
        closed,
        followed,
    })
}

/// The dialog for an image asked for on the line a new scene begins on.
/// The image chosen begins the scene, as typing there would, and goes into it once its editor is there.
fn beginning(section: SectionId, after: Option<SceneId>, desk: WritingDesk) -> impl IntoView {
    let begun = StoredValue::new((section, after));

    let closed = move || desk.image_choice.closed();
    let chosen = move |asset: String| {
        desk.image_choice.closed();
        let (section, after) = begun.get_value();
        desk.beginnings
            .opening_image_given(section.clone(), CarriedImage::Asset(asset));
        desk.beginnings.begin_scene(section, after);
    };
    let navigate = StoredValue::new_local(hooks::use_navigate());
    let followed = move |used_in: SceneId, asset: String| follow(desk, navigate, used_in, asset);

    choosing::dialog(Choosing {
        project: desk.structure.project().to_string(),
        of_type: AssetType::Image,
        chosen,
        closed,
        followed,
    })
}

/// Leaves the dialog for a scene that uses an asset, with that asset chosen in it.
/// A scene this view shows is landed in where it is. Any other is opened on the other side, in the book or among the loose scenes.
fn follow(
    desk: WritingDesk,
    navigate: StoredValue<impl Fn(&str, NavigateOptions) + 'static, LocalStorage>,
    used_in: SceneId,
    asset: String,
) {
    desk.image_choice.closed();
    let shown_here = match desk.side {
        Side::Book => untrack(|| desk.structure.holds(&used_in)),
        Side::Loose => desk.loose.in_order_untracked().contains(&used_in),
    };
    if shown_here {
        if let Some(followed) = document()
            .active_element()
            .and_then(|focused| focused.dyn_into::<HtmlElement>().ok())
        {
            _ = followed.blur();
        }
        desk.left_off.land(Some(used_in), Some(asset));
    } else {
        let project = desk.structure.project().to_string();
        let elsewhere = match desk.side {
            Side::Book => route::loose_scene_at_asset(&project, &used_in, &asset),
            Side::Loose => route::writing_at_asset(&project, &used_in, &asset),
        };
        navigate.with_value(|navigate| navigate(&elsewhere, NavigateOptions::default()));
    }
}
