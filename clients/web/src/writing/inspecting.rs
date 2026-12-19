use leptos::html::{self, Input};
use leptos::prelude::*;
use leptos::{IntoView, ev, view};
use leptos_router::components::A;

use crate::feedback;
use crate::ideas::model::IdeaId;
use crate::outline::model::SectionId;
use crate::scenes::link_dialog;
use crate::scenes::link_dialog::{LINKING, Wording};
use crate::scenes::model::SceneId;
use crate::shared::browser::route;
use crate::shared::components::drawer;
use crate::shared::components::drawer::{Edge, Inside};
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;
use crate::writing::desk::WritingDesk;
use crate::writing::inspector::Inspected;
use crate::writing::labels::Label;

pub const INSPECTOR: &str = "inspector";

pub fn inspecting(desk: WritingDesk, project: String) -> impl IntoView {
    let inspector = desk.inspector;
    let project = StoredValue::new(project);

    Effect::new(move || {
        if !inspector.drawer().is_open() {
            return;
        }
        match inspector.inspected() {
            Some(Inspected::Scene(scene)) => desk.scene_ideas.look_up(scene),
            Some(Inspected::Section(_)) => desk.scene_ideas.know_the_ideas(),
            None => {}
        }
    });
    let named = move || match inspector.inspected() {
        Some(Inspected::Section(_)) => speech::say("this-section"),
        _ => speech::say("this-scene"),
    };

    drawer::drawer(
        inspector.drawer(),
        Edge::Right,
        named,
        Inside {
            id: INSPECTOR,
            named: named.into(),
            called: "tray",
            head: html::p().class("tally").child(named),
            body: move || match inspector.inspected() {
                None => html::p()
                    .class("nothing-yet")
                    .child(speech::said("inspector-nothing-yet"))
                    .into_any(),
                Some(Inspected::Scene(scene)) => inspected_scene(scene, project, desk).into_any(),
                Some(Inspected::Section(section)) => {
                    inspected_section(section, project, desk).into_any()
                }
            },
        },
    )
}

/// A scene in the inspector: its title, the ideas it is drawn from, and its feedback.
fn inspected_scene(
    scene: SceneId,
    project: StoredValue<String>,
    desk: WritingDesk,
) -> impl IntoView {
    (
        title_field(scene.clone(), desk),
        drawn_from(scene.clone(), project, desk),
        feedback::inspected::on_scene(scene, project.get_value()),
    )
}

/// A section in the inspector: its name, the ideas pinned to it, and its feedback, until it is removed.
fn inspected_section(
    section: SectionId,
    project: StoredValue<String>,
    desk: WritingDesk,
) -> impl IntoView {
    let section = StoredValue::new(section);
    let still_there = Memo::new(move |_| {
        section.with_value(|section| desk.structure.title_of(section).is_some())
    });

    move || match still_there.get() {
        false => html::p()
            .class("nothing-yet")
            .child(speech::said("inspector-section-removed"))
            .into_any(),
        true => (
            html::p()
                .class("section-name")
                .child(move || section_name(section, desk)),
            pinned(section.get_value(), project, desk),
            feedback::inspected::on_section(section.get_value(), project.get_value()),
        )
            .into_any(),
    }
}

fn section_name(section: StoredValue<SectionId>, desk: WritingDesk) -> String {
    match section
        .with_value(|section| desk.structure.title_of(section))
        .filter(|title| !title.trim().is_empty())
    {
        Some(title) => title,
        None => speech::say("heading-untitled"),
    }
}

fn pinned(section: SectionId, project: StoredValue<String>, desk: WritingDesk) -> impl IntoView {
    html::section().class("drawn-from").child((
        html::h3()
            .class("tally")
            .child(speech::said("pinned-ideas")),
        move || {
            let ideas = desk.structure.ideas_of(&section);
            match ideas.is_empty() {
                true => html::p()
                    .class("empty")
                    .child(speech::said("pinned-none"))
                    .into_any(),
                false => html::ul()
                    .attr("aria-label", speech::said("pinned-ideas"))
                    .child(
                        ideas
                            .into_iter()
                            .map(|idea| pinned_idea(idea, project, desk))
                            .collect::<Vec<_>>(),
                    )
                    .into_any(),
            }
        },
        html::button()
            .r#type("button")
            .class("link-an-idea")
            .on(ev::click, move |_| desk.scene_ideas.start_picking())
            .child((icons::mark(Icon::Plus), speech::said("pin-an-idea"))),
    ))
}

fn pinned_idea(idea: IdeaId, project: StoredValue<String>, desk: WritingDesk) -> impl IntoView {
    let idea = StoredValue::new(idea);

    move || {
        let named = idea.with_value(|idea| desk.scene_ideas.named(idea));
        let at = project
            .with_value(|project| idea.with_value(|idea| route::idea(project, idea, &named)));
        let unpin = speech::say_with("section-unpin", &[("idea", named.as_str().into())]);

        html::li().child((
            icons::mark(Icon::Idea),
            view! {
                <A href=at attr:class="name">
                    {named}
                </A>
            },
            html::button()
                .r#type("button")
                .attr("aria-label", unpin.clone())
                .attr("title", unpin)
                .on(ev::click, move |_| desk.structure.unpin(idea.get_value()))
                .child(icons::mark(Icon::Remove)),
        ))
    }
}

fn title_field(scene: SceneId, desk: WritingDesk) -> impl IntoView {
    let field: NodeRef<Input> = NodeRef::new();
    let scene = StoredValue::new(scene);
    let label = Memo::new(move |_| scene.with_value(|scene| desk.labels.of_scene(scene)));
    let titled = move || label.with(|label| label.titled.then(|| label.shown.clone()));
    let rename = move || {
        if let Some(typed) = field.get_untracked() {
            desk.labels
                .rename(scene.get_value(), typed.value().trim().to_owned());
        }
    };

    html::input()
        .r#type("text")
        .class("scene-name")
        .attr("aria-label", speech::said("scene-title"))
        .attr("placeholder", move || label.with(placeholder_of))
        .prop("value", move || titled().unwrap_or_default())
        .node_ref(field)
        .on(ev::change, move |_| rename())
        .on(ev::keydown, move |event| match event.key().as_str() {
            "Enter" => {
                event.prevent_default();
                rename();
                back_to_the_scene(scene.get_value(), desk);
            }
            "Escape" => {
                event.prevent_default();
                event.stop_propagation();
                if let Some(typed) = field.get_untracked() {
                    typed.set_value(&titled().unwrap_or_default());
                }
                back_to_the_scene(scene.get_value(), desk);
            }
            _ => {}
        })
}

/// What the title field shows while empty: nothing for a titled scene, else its opening words.
fn placeholder_of(label: &Label) -> String {
    if label.shown.is_empty() {
        return speech::say("scene-an-empty-one");
    }
    match label.titled {
        true => String::new(),
        false => label.shown.clone(),
    }
}

fn back_to_the_scene(scene: SceneId, desk: WritingDesk) {
    if !desk.editors.back_into(&scene) {
        desk.left_off.land(Some(scene), None);
    }
}

fn drawn_from(scene: SceneId, project: StoredValue<String>, desk: WritingDesk) -> impl IntoView {
    html::section().class("drawn-from").child((
        html::h3().class("tally").child(speech::said("drawn-from")),
        move || match desk.scene_ideas.linked_to(&scene) {
            None => ().into_any(),
            Some(linked) => {
                if linked.is_empty() {
                    return html::p()
                        .class("empty")
                        .child(speech::said("drawn-from-none"))
                        .into_any();
                }

                html::ul()
                    .attr("aria-label", speech::said("drawn-from"))
                    .child(
                        linked
                            .into_iter()
                            .map(|idea| linked_idea(scene.clone(), idea, project, desk))
                            .collect::<Vec<_>>(),
                    )
                    .into_any()
            }
        },
        html::button()
            .r#type("button")
            .class("link-an-idea")
            .on(ev::click, move |_| desk.scene_ideas.start_picking())
            .child((icons::mark(Icon::Plus), speech::said("link-an-idea"))),
    ))
}

fn linked_idea(
    scene: SceneId,
    idea: IdeaId,
    project: StoredValue<String>,
    desk: WritingDesk,
) -> impl IntoView {
    let named = desk.scene_ideas.named(&idea);
    let at = project.with_value(|project| route::idea(project, &idea, &named));
    let unlink = speech::say_with("unlink-idea", &[("idea", named.as_str().into())]);
    let linked = StoredValue::new((scene, idea));

    html::li().child((
        icons::mark(Icon::Idea),
        view! {
            <A href=at attr:class="name">
                {named}
            </A>
        },
        html::button()
            .r#type("button")
            .attr("aria-label", unlink.clone())
            .attr("title", unlink)
            .on(ev::click, move |_| {
                let (scene, idea) = linked.get_value();
                desk.scene_ideas.unlink(scene, idea);
            })
            .child(icons::mark(Icon::Remove)),
    ))
}

const PINNING: Wording = Wording {
    title: "pin-ideas",
    listed: "ideas-to-pin",
    every_one_taken: "every-idea-pinned",
    confirmed: "pin-ideas-confirm",
};

pub fn ideas_to_choose(desk: WritingDesk) -> impl IntoView {
    let inspector = desk.inspector;
    let ideas = desk.scene_ideas;

    move || {
        if !ideas.is_picking() {
            return None;
        }

        Some(match inspector.inspected_untracked() {
            Some(Inspected::Section(section)) => {
                let section = StoredValue::new(section);

                link_dialog::link_dialog(
                    PINNING,
                    Signal::derive(move || {
                        ideas
                            .every_idea()
                            .into_iter()
                            .filter(|idea| !desk.structure.is_pinned(&idea.id))
                            .collect()
                    }),
                    move |chosen| desk.structure.pin(section.get_value(), chosen),
                    move || ideas.stop_picking(),
                )
                .into_any()
            }
            _ => link_dialog::link_dialog(
                LINKING,
                Signal::derive(move || {
                    inspector
                        .scene()
                        .map(|scene| ideas.waiting_for(&scene))
                        .unwrap_or_default()
                }),
                move |chosen| {
                    if let Some(scene) = inspector.scene_untracked() {
                        ideas.link(scene, chosen);
                    }
                },
                move || ideas.stop_picking(),
            )
            .into_any(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_field_offers_the_opening_words_of_an_untitled_scene() {
        // given:
        let untitled = Label {
            shown: "The rain had stopped".to_owned(),
            titled: false,
        };

        // expect:
        assert_eq!(placeholder_of(&untitled), "The rain had stopped");
    }

    #[test]
    fn the_title_field_of_a_titled_scene_offers_nothing() {
        // given:
        let titled = Label {
            shown: "Harbour".to_owned(),
            titled: true,
        };

        // expect:
        assert_eq!(placeholder_of(&titled), "");
    }
}
