use std::collections::HashMap;

use leptos::prelude::*;
use web_sys::HtmlElement;

use crate::outline::model::{Outline, SectionId};
use crate::scenes::model::SceneId;
use crate::scenes::prose::ProseEditor;
use crate::writing::editors::Editors;
use crate::writing::loose_scenes::LooseScenes;
use crate::writing::section_shown::SectionShown;
use crate::writing::side::Side;
use crate::writing::structure::Structure;
use crate::writing::viewport::Viewport;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Towards {
    Before,
    After,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Stop {
    Heading(SectionId),
    Scene(SceneId),
    Opening(SectionId),
}

/// Where in a scene the caret lands: at a place in its text, or on the figure holding one of its assets, chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Spot {
    At(u32),
    Asset(String),
}

impl Spot {
    fn landed(&self, editor: &ProseEditor) {
        match self {
            Self::At(at) => editor.land_at(*at),
            Self::Asset(asset) => editor.land_on_asset(asset),
        }
    }
}

/// What the walk goes through: the work's structure, its loose scenes and the side shown,
/// the viewport the scenes are drawn in, and the editors of the scenes drawn.
#[derive(Clone, Copy)]
pub struct WalkedThrough {
    pub structure: Structure,
    pub viewport: Viewport,
    pub side: Side,
    pub loose: LooseScenes,
    pub editors: Editors,
}

#[derive(Clone, Copy)]
pub struct Walk {
    structure: Structure,
    shown: SectionShown,
    editors: Editors,
    lines: StoredValue<HashMap<Stop, HtmlElement>, LocalStorage>,
    awaited: StoredValue<Option<Stop>>,
    landing: StoredValue<Option<(SceneId, Spot)>>,
    arriving: StoredValue<Option<(SceneId, Towards)>>,
    viewport: Viewport,
    side: Side,
    loose: LooseScenes,
}

impl Walk {
    pub fn through(walked: WalkedThrough) -> Self {
        let WalkedThrough {
            structure,
            viewport,
            side,
            loose,
            editors,
        } = walked;

        Self {
            structure,
            shown: SectionShown::of(structure, side),
            side,
            loose,
            editors,
            lines: StoredValue::new_local(HashMap::new()),
            awaited: StoredValue::new(None),
            landing: StoredValue::new(None),
            arriving: StoredValue::new(None),
            viewport,
        }
    }

    /// The section the walk keeps to and the view shows alone.
    pub fn shown(self) -> SectionShown {
        self.shown
    }

    pub fn editor_ready(self, scene: &SceneId, editor: &ProseEditor) {
        let landing = self
            .landing
            .try_update_value(|landing| {
                landing
                    .take_if(|(awaited, _)| awaited == scene)
                    .map(|(_, spot)| spot)
            })
            .flatten();

        if let Some(spot) = landing {
            spot.landed(editor);
        }
        let arriving = self
            .arriving
            .try_update_value(|arriving| {
                arriving
                    .take_if(|(awaited, _)| awaited == scene)
                    .map(|(_, towards)| towards)
            })
            .flatten();
        if let Some(towards) = arriving {
            editor.arrive_when_synced(match towards {
                Towards::Before => "before",
                Towards::After => "after",
            });
        }
    }

    pub fn land_in(self, scene: SceneId, at: u32) {
        self.land(scene, Spot::At(at));
    }

    /// Lands on the figure holding one of a scene's assets, chosen, once the scene's editor is there.
    pub fn land_on_asset(self, scene: SceneId, asset: String) {
        self.land(scene, Spot::Asset(asset));
    }

    fn land(self, scene: SceneId, spot: Spot) {
        self.shown.make_room_for(&Stop::Scene(scene.clone()));
        if self
            .editors
            .with_editor(&scene, |editor| spot.landed(editor))
            .is_none()
        {
            self.landing.set_value(Some((scene, spot)));
        }
    }

    pub fn line_at(self, stop: Stop, shown: HtmlElement) {
        let awaited = self
            .awaited
            .with_value(|awaited| awaited.as_ref() == Some(&stop));

        if awaited {
            self.awaited.set_value(None);
            caret_in(&shown, Towards::Before);
        }
        self.lines
            .update_value(|lines| _ = lines.insert(stop, shown));
    }

    pub fn arrive_when_drawn(self, stop: Stop) {
        self.shown.make_room_for(&stop);
        self.awaited.set_value(Some(stop));
    }

    pub fn line_gone(self, stop: &Stop) {
        self.lines.update_value(|lines| _ = lines.remove(stop));
    }

    /// The stops the walk goes through, in reading order: those of the section shown, or of the
    /// whole work, or the loose scenes.
    pub fn reading_order(self) -> Vec<Stop> {
        match self.side {
            Side::Work => untrack(|| {
                let shown = self.shown.section();

                self.structure
                    .read(|work| crate::writing::walk::stops_shown(work, shown.as_ref()))
            })
            .unwrap_or_default(),
            Side::Loose => self
                .loose
                .in_order_untracked()
                .into_iter()
                .map(Stop::Scene)
                .collect(),
        }
    }

    pub fn leave(self, from: &Stop, towards: Towards) -> bool {
        let read = self.reading_order();

        neighbour(&read, from, towards).is_some_and(|next| self.arrive(&next, towards))
    }

    pub fn arrive(self, at: &Stop, towards: Towards) -> bool {
        self.shown.make_room_for(at);
        match at {
            Stop::Scene(scene) => {
                let mounted = self
                    .editors
                    .with_editor(scene, |editor| match towards {
                        Towards::Before => editor.focus_end(),
                        Towards::After => editor.focus_start(),
                    })
                    .is_some();

                if !mounted {
                    self.arriving.set_value(Some((scene.clone(), towards)));
                    self.viewport.hold_for_landing(scene.clone());
                }

                true
            }
            line => self.lines.with_value(|lines| match lines.get(line) {
                Some(shown) => {
                    caret_in(shown, towards);

                    true
                }
                None => false,
            }),
        }
    }

    pub fn last_stop_in(self, section: &SectionId) -> Option<Stop> {
        let read = untrack(|| self.structure.read(stops_in_reading_order)).unwrap_or_default();
        let start = read
            .iter()
            .position(|stop| stop == &Stop::Heading(section.clone()))?;

        read[start..]
            .iter()
            .enumerate()
            .take_while(|(nth, stop)| *nth == 0 || !matches!(stop, Stop::Heading(_)))
            .last()
            .map(|(_, stop)| stop.clone())
    }
}

fn caret_in(shown: &HtmlElement, towards: Towards) {
    let _ = shown.focus();

    if let Some(chosen) = window().get_selection().ok().flatten() {
        let _ = chosen.select_all_children(shown);
        let _ = match towards {
            Towards::Before => chosen.collapse_to_end(),
            Towards::After => chosen.collapse_to_start(),
        };
    }
}

pub fn stops_in_reading_order(outline: &Outline) -> Vec<Stop> {
    outline
        .sections
        .reading_order()
        .into_iter()
        .flat_map(|(_, section)| crate::writing::walk::stops_of(outline, section))
        .collect()
}

/// The stops of the section shown and of every section inside it, in reading order;
/// every stop while the whole work is shown.
fn stops_shown(outline: &Outline, shown: Option<&SectionId>) -> Vec<Stop> {
    match shown {
        None => crate::writing::walk::stops_in_reading_order(outline),
        Some(shown) => outline
            .sections
            .within(shown)
            .into_iter()
            .flat_map(|section| crate::writing::walk::stops_of(outline, section))
            .collect(),
    }
}

fn stops_of(outline: &Outline, section: &SectionId) -> Vec<Stop> {
    let scenes = outline.scenes_of(section);
    let opening = scenes.is_empty().then(|| Stop::Opening(section.clone()));

    std::iter::once(Stop::Heading(section.clone()))
        .chain(scenes.into_iter().map(Stop::Scene))
        .chain(opening)
        .collect()
}

fn neighbour(read: &[Stop], from: &Stop, towards: Towards) -> Option<Stop> {
    let here = read.iter().position(|held| held == from)?;

    match towards {
        Towards::Before => here.checked_sub(1).and_then(|back| read.get(back)),
        Towards::After => read.get(here + 1),
    }
    .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outline::model::{Attachment, OutlineId, Section, Sections};

    fn a_section(id: &str, parent: Option<&str>, scenes: &[&str]) -> Section {
        Section {
            section: SectionId::from(id.to_owned()),
            parent: parent.map(|parent| SectionId::from(parent.to_owned())),
            title: id.to_owned(),
            attachments: scenes
                .iter()
                .map(|scene| Attachment::Scene(SceneId::from((*scene).to_owned())))
                .collect(),
        }
    }

    fn a_work() -> Outline {
        Outline {
            id: OutlineId::from("outline_1".to_owned()),
            version: 1,
            sections: Sections::of([
                a_section("part_1", None, &["scene_1"]),
                a_section("part_2", None, &[]),
                a_section("chapter_1", Some("part_1"), &["scene_2", "scene_3"]),
            ]),
        }
    }

    fn heading(id: &str) -> Stop {
        Stop::Heading(SectionId::from(id.to_owned()))
    }

    fn opening(id: &str) -> Stop {
        Stop::Opening(SectionId::from(id.to_owned()))
    }

    fn scene(id: &str) -> Stop {
        Stop::Scene(SceneId::from(id.to_owned()))
    }

    #[test]
    fn the_cursor_walks_each_heading_before_the_scenes_under_it() {
        // expect: each heading, then its scenes or else a line to begin one, then the sections inside it
        assert_eq!(
            stops_in_reading_order(&a_work()),
            vec![
                heading("part_1"),
                scene("scene_1"),
                heading("chapter_1"),
                scene("scene_2"),
                scene("scene_3"),
                heading("part_2"),
                opening("part_2"),
            ]
        );
    }

    #[test]
    fn a_section_with_no_scenes_offers_a_line_to_begin_one() {
        // given: the stops of a work with an empty section
        let read = stops_in_reading_order(&a_work());

        // then: the empty section's heading follows the scene before it
        assert_eq!(
            neighbour(&read, &scene("scene_3"), Towards::After),
            Some(heading("part_2"))
        );
        // and: its line to begin a scene follows its heading
        assert_eq!(
            neighbour(&read, &heading("part_2"), Towards::After),
            Some(opening("part_2")),
            "an empty section is where a scene is begun, so the cursor has to reach it"
        );
        // and: walking back from a heading reaches the scene before it
        assert_eq!(
            neighbour(&read, &heading("chapter_1"), Towards::Before),
            Some(scene("scene_1"))
        );
        // and: nothing lies before the first stop or after the last
        assert_eq!(neighbour(&read, &heading("part_1"), Towards::Before), None);
        assert_eq!(neighbour(&read, &opening("part_2"), Towards::After), None);
    }

    #[test]
    fn the_cursor_walks_only_within_the_section_shown() {
        // given: the stops while the first part is shown
        let part = SectionId::from("part_1".to_owned());
        let read = stops_shown(&a_work(), Some(&part));

        // then: the part and the chapter inside it are walked, and not the part after it
        assert_eq!(
            read,
            vec![
                heading("part_1"),
                scene("scene_1"),
                heading("chapter_1"),
                scene("scene_2"),
                scene("scene_3"),
            ]
        );
        // and: nothing lies after the part's last scene
        assert_eq!(neighbour(&read, &scene("scene_3"), Towards::After), None);
        // and: the whole work is walked while no section is shown
        assert_eq!(
            stops_shown(&a_work(), None),
            stops_in_reading_order(&a_work())
        );
    }
}
