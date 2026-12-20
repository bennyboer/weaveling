use leptos::prelude::*;
use serde::Deserialize;
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

use crate::scenes::model::SceneId;

/// Where a selection is and how it is formatted, as the editor tells it.
/// The places are in pixels, measured from the scene's row: the top of the selection, its bottom, and its middle across.
/// `link` is the address the whole selection links to, if it is all one link.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Selected {
    pub(super) above: f64,
    pub(super) below: f64,
    pub(super) across: f64,
    pub(super) bold: bool,
    pub(super) italic: bool,
    pub(super) link: Option<String>,
    #[serde(default)]
    pub(super) figure: Option<String>,
    #[serde(default)]
    pub(super) empty_line: bool,
}

/// Which scene has text selected, and how, so its row can show the formatting toolbar.
/// While a link is being set, the toolbar shows a field for its address instead of its buttons.
#[derive(Clone, Copy)]
pub struct Formatting {
    shown: RwSignal<Option<(SceneId, Selected)>>,
    linking: RwSignal<bool>,
    refused: RwSignal<bool>,
}

impl Formatting {
    pub fn nothing() -> Self {
        Self {
            shown: RwSignal::new(None),
            linking: RwSignal::new(false),
            refused: RwSignal::new(false),
        }
    }

    /// Takes in what a scene's editor tells about its selection.
    /// Nothing told, or nothing readable, means no text is selected any more.
    pub fn take_in_selection(self, scene: &SceneId, json: &str) {
        match serde_json::from_str::<Selected>(json) {
            Ok(selected) => self.shown.set(Some((scene.clone(), selected))),
            Err(_) => self.let_go_of(scene),
        }
    }

    /// Hides the toolbar if it is shown for the given scene.
    pub fn let_go_of(self, scene: &SceneId) {
        if self
            .shown
            .with_untracked(|shown| shown.as_ref().is_some_and(|(at, _)| at == scene))
        {
            self.shown.set(None);
            self.linking.set(false);
            self.refused.set(false);
        }
    }

    /// Shows the field for a link's address, as Ctrl+K asks in the text.
    pub fn link_asked(self, scene: &SceneId) {
        if self.in_scene_untracked(scene) {
            self.refused.set(false);
            self.linking.set(true);
        }
    }

    fn in_scene_untracked(self, scene: &SceneId) -> bool {
        self.shown
            .with_untracked(|shown| shown.as_ref().is_some_and(|(at, _)| at == scene))
    }

    pub(super) fn in_scene(self, scene: &SceneId) -> Option<Selected> {
        self.shown.with(|shown| {
            shown
                .as_ref()
                .filter(|(at, _)| at == scene)
                .map(|(_, selected)| selected.clone())
        })
    }

    pub(super) fn is_linking(self) -> bool {
        self.linking.get()
    }

    /// Shows the field for a link's address, as the toolbar's button asks.
    pub(super) fn ask_for_a_link(self) {
        self.refused.set(false);
        self.linking.set(true);
    }

    /// The address typed is not one a link may lead to; the field says so.
    pub(super) fn refuse_the_link(self) {
        self.refused.set(true);
    }

    pub(super) fn link_refused(self) -> bool {
        self.refused.get()
    }

    pub(super) fn done_linking(self) {
        self.linking.set(false);
        self.refused.set(false);
    }
}

/// Moves the keyboard into the toolbar of the scene, on its first button.
pub fn reached(scene: &SceneId) {
    if let Some(first) = document()
        .query_selector(&format!(
            "[data-scene-row=\"{scene}\"] :is(.formatting, .adding) button"
        ))
        .ok()
        .flatten()
        .and_then(|found| found.dyn_into::<HtmlElement>().ok())
    {
        let _ = first.focus();
    }
}
