use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlElement;

use crate::projects::model::ProjectId;
use crate::scenes::model::SceneId;
use crate::shared::browser::kept;
use crate::writing::loose_scenes::LooseScenes;
use crate::writing::side::Side;
use crate::writing::structure::Structure;
use crate::writing::viewport::Viewport;
use crate::writing::walk;
use crate::writing::walk::{Stop, Towards, Walk};

/// The project a writer left off in, and the parts of the desk that take them back there.
pub struct LeftOffIn {
    pub project: ProjectId,
    pub side: Side,
    pub structure: Structure,
    pub loose: LooseScenes,
    pub walk: Walk,
    pub viewport: Viewport,
}

#[derive(Clone, Copy)]
pub struct LeftOff {
    project: StoredValue<ProjectId>,
    structure: Structure,
    walk: Walk,
    viewport: Viewport,
    side: Side,
    loose: LooseScenes,
    offered: RwSignal<Option<(SceneId, u32)>>,
}

impl LeftOff {
    pub fn in_project(left_off_in: LeftOffIn) -> Self {
        let LeftOffIn {
            project,
            side,
            structure,
            loose,
            walk,
            viewport,
        } = left_off_in;

        Self {
            project: StoredValue::new(project),
            structure,
            walk,
            viewport,
            side,
            loose,
            offered: RwSignal::new(None),
        }
    }

    pub fn offered(self) -> Option<SceneId> {
        self.offered
            .with(|offered| offered.as_ref().map(|(scene, _)| scene.clone()))
    }

    pub fn offered_untracked(self) -> Option<SceneId> {
        self.offered
            .with_untracked(|offered| offered.as_ref().map(|(scene, _)| scene.clone()))
    }

    pub fn go_back(self) {
        if let Some((scene, at)) = self.offered.get_untracked() {
            self.offered.set(None);
            if let Some(chosen) = document()
                .active_element()
                .and_then(|focused| focused.dyn_into::<HtmlElement>().ok())
            {
                _ = chosen.blur();
            }
            self.land_in(scene, at);
        }
    }

    pub fn let_go_of_the_offer(self) {
        if self.offered.with_untracked(Option::is_some) {
            self.offered.set(None);
        }
    }

    fn land_in(self, scene: SceneId, at: u32) {
        self.viewport.hold_for_landing(scene.clone());
        self.walk.land_in(scene, at);
    }

    fn land_on_asset(self, scene: SceneId, asset: String) {
        self.viewport.hold_for_landing(scene.clone());
        self.walk.land_on_asset(scene, asset);
    }

    pub fn remember(self, scene: &SceneId, at: u32) {
        kept::keep(&self.key(), &format!("{scene} {at}"));
    }

    /// Lands where the view was asked to open: on the figure holding an asset of the followed scene, in that scene,
    /// or else where the author left off.
    pub fn land(self, following: Option<SceneId>, asset: Option<String>) {
        let recalled = self.recalled();

        if let (Some(scene), Some(asset)) = (following.clone(), asset) {
            self.land_on_asset(scene, asset);
            return;
        }
        if let Some(scene) = following {
            let at = recalled
                .filter(|(left_in, _)| left_in == &scene)
                .map_or(0, |(_, at)| at);
            self.land_in(scene, at);
            return;
        }

        let recalled = recalled.filter(|(scene, _)| match self.side {
            Side::Book => self.structure.holds(scene),
            Side::Loose => self.loose.in_order_untracked().contains(scene),
        });

        let read = match self.side {
            Side::Book => self
                .structure
                .read_untracked(walk::stops_in_reading_order)
                .unwrap_or_default(),
            Side::Loose => self
                .loose
                .in_order_untracked()
                .into_iter()
                .map(Stop::Scene)
                .collect(),
        };
        let first_scene = read.iter().find_map(|stop| match stop {
            Stop::Scene(scene) => Some(scene.clone()),
            _ => None,
        });

        if recalled.is_some() {
            self.offered.set(recalled);
            return;
        }

        match first_scene {
            Some(scene) => self.land_in(scene, 0),
            None => {
                if let Some(opening) = read
                    .into_iter()
                    .find(|stop| matches!(stop, Stop::Opening(_)))
                    && !self.walk.arrive(&opening, Towards::After)
                {
                    self.walk.arrive_when_drawn(opening);
                }
            }
        }
    }

    fn recalled(self) -> Option<(SceneId, u32)> {
        let kept = kept::recall(&self.key())?;
        let (scene, at) = kept.split_once(' ')?;

        Some((SceneId::from(scene.to_owned()), at.parse().ok()?))
    }

    fn key(self) -> String {
        match self.side {
            Side::Book => format!("weaveling.left-off.{}", self.project.get_value()),
            Side::Loose => format!("weaveling.left-off.{}.loose", self.project.get_value()),
        }
    }
}
