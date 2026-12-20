use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use leptos_router::hooks;

use crate::outline::model::Section;
use crate::scenes::model::SceneId;
use crate::shared::browser::route;
use crate::shared::components::dialog;
use crate::speech;
use crate::writing::desk::WritingDesk;

pub fn placing(desk: WritingDesk, project: String) -> impl IntoView {
    let project = StoredValue::new(project);

    move || {
        desk.margin
            .placing()
            .map(|scene| section_chooser(scene, project, desk))
    }
}

fn section_chooser(
    scene: SceneId,
    project: StoredValue<String>,
    desk: WritingDesk,
) -> impl IntoView {
    let named = untrack(|| desk.labels.of_scene(&scene)).shown;
    let told = match named.trim() {
        "" => speech::say("placing-told-unnamed"),
        named => speech::say_with("placing-told", &[("scene", named.into())]),
    };

    dialog::modal(
        Signal::derive(speech::said("placing")),
        "placing",
        move || desk.margin.return_to_writing(),
        (
            html::p().child(told),
            html::ul()
                .class("sections")
                .attr("aria-label", speech::said("placing-sections"))
                .child(
                    untrack(|| desk.structure.sections())
                        .into_iter()
                        .map(|(depth, section)| {
                            SectionChoice {
                                depth,
                                section,
                                scene: scene.clone(),
                                project,
                            }
                            .view(desk)
                        })
                        .collect::<Vec<_>>(),
                ),
            html::div().class("dialog-actions").child(
                html::button()
                    .on(ev::click, move |_| desk.margin.return_to_writing())
                    .child(speech::said("cancel")),
            ),
        ),
    )
}

/// A section the scene may be brought back into, at its depth in the book.
struct SectionChoice {
    depth: usize,
    section: Section,
    scene: SceneId,
    project: StoredValue<String>,
}

impl SectionChoice {
    fn view(self, desk: WritingDesk) -> impl IntoView {
        let Self {
            depth,
            section,
            scene,
            project,
        } = self;
        let navigate = hooks::use_navigate();
        let titled = match section.title.trim() {
            "" => speech::say("heading-untitled"),
            title => title.to_owned(),
        };
        let to = section.section.clone();

        html::li().style(("--depth", depth.to_string())).child(
            html::button()
                .r#type("button")
                .on(ev::click, move |_| {
                    let after = untrack(|| desk.structure.scenes_of(&to)).last().cloned();
                    let at = project.with_value(|project| route::writing_at(project, &scene));
                    let navigate = navigate.clone();

                    desk.margin.return_to_writing();
                    desk.structure
                        .bring_back_then(scene.clone(), to.clone(), after, move || {
                            navigate(&at, Default::default())
                        });
                })
                .child(titled),
        )
    }
}
