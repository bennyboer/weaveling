use js_sys::Array;
use leptos::IntoView;
use leptos::html;
use leptos::html::Div;
use leptos::prelude::*;
use wasm_bindgen::closure::Closure;

use crate::comments::pending::PendingHere;
use crate::projects::open_project::OpenProject;
use crate::scenes::model::SceneId;
use crate::scenes::prose::ProseEditor;
use crate::speech;
use crate::speech::Speech;
use crate::writing::choosing;
use crate::writing::desk::WritingDesk;
use crate::writing::formatting;
use crate::writing::history::Step;
use crate::writing::images;
use crate::writing::images::ImagesInto;
use crate::writing::side::Side;
use crate::writing::walk::{Stop, Towards};

const WORDS_A_LINE: usize = 11;

const AROUND_A_SCENE: &str = "4rem";

pub fn waiting_scene(scene: SceneId, desk: WritingDesk) -> impl IntoView {
    let height = match desk.viewport.kept_height(&scene) {
        Some(measured) => format!("{measured}px"),
        None => {
            let lines = untrack(|| desk.word_count.of_scene(&scene))
                .div_ceil(WORDS_A_LINE)
                .max(1);

            format!("calc({lines}lh + {AROUND_A_SCENE})")
        }
    };

    html::div()
        .class("scene waiting")
        .attr("data-scene", scene.to_string())
        .attr("aria-busy", "true")
        .style(("min-height", height))
}

/// A scene in the flow of the work or among the loose scenes, written in an editor of its own.
/// Built once, it makes the editor once its place is drawn, wires what the editor tells into the desk,
/// hands the editor its quotation marks and labels, and lets go of the scene once it is gone.
#[derive(Clone, Copy)]
pub struct SceneInFlow {
    scene: StoredValue<SceneId>,
    desk: WritingDesk,
    host: NodeRef<Div>,
    speaking: Speech,
    editors_made: RwSignal<u32>,
    listening: StoredValue<Option<Listening>, LocalStorage>,
}

/// What the desk listens to from a scene's editor, kept as long as the editor may call it.
struct Listening {
    connected: Closure<dyn Fn(bool)>,
    leaving: Closure<dyn Fn(String) -> bool>,
    selecting: Closure<dyn Fn(String) -> bool>,
    breaking: Closure<dyn Fn()>,
    changed: Closure<dyn Fn(String)>,
    saving: Closure<dyn Fn(bool)>,
    caret_moved: Closure<dyn Fn(u32)>,
    present: Closure<dyn Fn(String)>,
    selection_shown: Closure<dyn Fn(String)>,
    to_toolbar: Closure<dyn Fn()>,
    link_asked: Closure<dyn Fn()>,
    comment_asked: Closure<dyn Fn()>,
    comments_marked: Closure<dyn Fn(String)>,
    images_given: Closure<dyn Fn(Array, u32)>,
    figures_pasted: Closure<dyn Fn(Array)>,
    figures_copied: Closure<dyn Fn(Array)>,
    step_taken: Closure<dyn Fn()>,
}

impl SceneInFlow {
    pub fn of(scene: SceneId, desk: WritingDesk) -> Self {
        let in_flow = Self {
            scene: StoredValue::new(scene),
            desk,
            host: NodeRef::new(),
            speaking: expect_context::<Speech>(),
            editors_made: RwSignal::new(0),
            listening: StoredValue::new_local(None),
        };
        in_flow.watch_what_is_pending();
        in_flow.make_the_editor();
        in_flow.hand_the_editor_its_quotation_marks();
        in_flow.hand_the_editor_its_labels();
        in_flow.let_go_once_gone();

        in_flow
    }

    fn watch_what_is_pending(self) {
        if let Some(pending) = use_context::<PendingHere>() {
            pending.watch(self.scene.get_value());
            on_cleanup(move || self.scene.with_value(|scene| pending.let_go_of(scene)));
        }
    }

    /// Makes the scene's editor once its place is drawn, and wires what it tells into the desk.
    fn make_the_editor(self) {
        let account = self.desk.presence.own();

        Effect::new(move || {
            let Some(surface) = self.host.get() else {
                return;
            };
            let scene = self.scene.get_value();
            let listening = self.listening();
            let editor = self.desk.connection.with_value(|connection| {
                ProseEditor::new(
                    &surface,
                    scene.as_str(),
                    &account,
                    &listening.connected,
                    connection,
                )
            });
            listening.wire(&editor, self.desk.side);
            if let Some(carried) = self.desk.beginnings.carried(&scene) {
                ImagesInto {
                    scene: scene.clone(),
                    desk: self.desk,
                    speech: self.speaking,
                }
                .carried_in(&editor, carried);
            }
            self.desk.walk.editor_ready(&scene, &editor);
            self.desk.editors.arrived(scene, editor);
            self.editors_made.update(|made| *made += 1);
            self.listening.set_value(Some(listening));
        });
    }

    fn listening(self) -> Listening {
        let (scene, desk, speaking) = (self.scene, self.desk, self.speaking);

        Listening {
            connected: Closure::new(|_: bool| {}),
            leaving: Closure::new(move |towards: String| {
                desk.walk
                    .leave(&Stop::Scene(scene.get_value()), way_left(&towards))
            }),
            selecting: Closure::new(move |taking: String| {
                chosen(&taking, scene.get_value(), desk);

                true
            }),
            breaking: Closure::new(move || {
                scene.with_value(|scene| desk.beginnings.start_pending_scene_after(scene));
            }),
            changed: Closure::new(move |text: String| {
                desk.word_count
                    .scene_has(scene.get_value(), words::words_in(&text));
                desk.labels.opening_is(scene.get_value(), text);
            }),
            saving: Closure::new(move |saving: bool| {
                desk.saving.scene_is_saving(scene.get_value(), saving);
                if !saving {
                    scene.with_value(|scene| desk.viewport.saved(scene));
                }
            }),
            caret_moved: Closure::new(move |at: u32| {
                scene.with_value(|scene| desk.left_off.remember(scene, at));
            }),
            present: Closure::new(move |told: String| {
                let accounts: Vec<String> = serde_json::from_str(&told).unwrap_or_default();
                scene.with_value(|scene| desk.presence.take_in_cursors(scene, accounts));
            }),
            selection_shown: Closure::new(move |told: String| {
                scene.with_value(|scene| desk.formatting.take_in_selection(scene, &told));
            }),
            to_toolbar: Closure::new(move || scene.with_value(formatting::reached)),
            link_asked: Closure::new(move || {
                scene.with_value(|scene| desk.formatting.link_asked(scene));
            }),
            comment_asked: Closure::new(move || {
                crate::writing::commenting::begin_on_the_passage(&scene.get_value(), desk);
            }),
            comments_marked: Closure::new(move |told: String| {
                crate::writing::commenting::see_what_is_marked(scene.get_value(), desk, &told);
            }),
            images_given: Closure::new(move |files: Array, ticket: u32| {
                ImagesInto {
                    scene: scene.get_value(),
                    desk,
                    speech: speaking,
                }
                .given_by_editor(files, ticket);
            }),
            figures_pasted: Closure::new(move |pasted: Array| {
                images::figures_pasted(scene.get_value(), desk, pasted);
            }),
            figures_copied: Closure::new(move |copied: Array| images::figures_copied(desk, copied)),
            step_taken: Closure::new(move || desk.history.took(Step::Text(scene.get_value()))),
        }
    }

    fn hand_the_editor_its_quotation_marks(self) {
        let open_project = expect_context::<OpenProject>();
        let marks = Memo::new(move |_| open_project.quotation_marks());

        Effect::new(move || {
            let marks = marks.get();
            if self.editors_made.get() > 0 {
                self.scene.with_value(|scene| {
                    self.desk.editors.with_editor(scene, |editor| {
                        editor.set_quotation_marks(marks.opening(), marks.closing())
                    });
                });
            }
        });
    }

    fn hand_the_editor_its_labels(self) {
        Effect::new(move || {
            let labels = serde_json::json!({
                "missing": speech::say("figure-missing"),
                "caption": speech::say("figure-caption"),
                "dismiss": speech::say("problem-dismiss"),
            })
            .to_string();
            if self.editors_made.get() > 0 {
                self.scene.with_value(|scene| {
                    self.desk
                        .editors
                        .with_editor(scene, |editor| editor.set_labels(&labels));
                });
            }
        });
    }

    fn let_go_once_gone(self) {
        let scene = self.scene.get_value();
        let desk = self.desk;
        let listening = self.listening;

        on_cleanup(move || {
            if let Some(editor) = desk.editors.gone(&scene) {
                editor.destroy();
            }
            desk.saving.let_go_of(&scene);
            desk.word_count.let_go_of(&scene);
            desk.labels.let_go_of(&scene);
            desk.presence.let_go_of(&scene);
            desk.formatting.let_go_of(&scene);
            listening.set_value(None);
        });
    }

    pub fn view(self) -> impl IntoView {
        html::div()
            .class("scene")
            .attr("data-scene", self.scene.get_value().to_string())
            .attr("data-label", speech::said("scene-text"))
            .node_ref(self.host)
    }
}

impl Listening {
    /// Hands the editor what it calls; breaking a scene in two only in the work.
    fn wire(&self, editor: &ProseEditor, side: Side) {
        editor.on_leaving(&self.leaving);
        editor.on_selecting(&self.selecting);
        if side == Side::Work {
            editor.on_breaking(&self.breaking);
        }
        editor.on_changed(&self.changed);
        editor.on_saving(&self.saving);
        editor.on_caret_moved(&self.caret_moved);
        editor.on_present(&self.present);
        editor.on_selection_shown(&self.selection_shown);
        editor.on_to_toolbar(&self.to_toolbar);
        editor.on_link_asked(&self.link_asked);
        editor.on_comment_asked(&self.comment_asked);
        editor.on_comments_marked(&self.comments_marked);
        editor.on_images_given(&self.images_given);
        editor.on_figures_pasted(&self.figures_pasted);
        editor.on_figures_copied(&self.figures_copied);
        editor.on_step_taken(&self.step_taken);
    }
}

/// The way the editor is left, as it tells it.
fn way_left(told: &str) -> Towards {
    match told {
        "before" => Towards::Before,
        _ => Towards::After,
    }
}

/// Choosing begun from the editor: everything, from the scene, or from the scene on to the one beside it,
/// and the keys handed to the work.
fn chosen(taking: &str, scene: SceneId, desk: WritingDesk) {
    let choosing = desk.choosing;
    match taking {
        "all" => choosing.take_in_everything(),
        "before" | "after" => choosing.begin_at(Stop::Scene(scene)),
        "beyond-before" => {
            choosing.begin_at(Stop::Scene(scene));
            choosing.reach(Towards::Before);
        }
        _ => {
            choosing.begin_at(Stop::Scene(scene));
            choosing.reach(Towards::After);
        }
    }
    choosing::hand_the_keys_to_the_work();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_editor_is_left_before_only_when_it_says_so() {
        // expect: before is before
        assert!(way_left("before") == Towards::Before);
        // and: anything else is after
        assert!(way_left("after") == Towards::After);
        assert!(way_left("elsewhere") == Towards::After);
    }
}
