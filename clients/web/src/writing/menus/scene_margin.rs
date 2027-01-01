use leptos::html::Input;
use leptos::prelude::*;
use leptos::{IntoView, ev, html};

use crate::readings::sharing::ChosenAtFirst;
use crate::scenes::model::SceneId;
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;
use crate::writing::desk::WritingDesk;
use crate::writing::inspector::Inspected;
use crate::writing::margin::{Marked, Menu};
use crate::writing::menus::comment_flag;
use crate::writing::menus::margin_menu;
use crate::writing::menus::margin_menu::{Face, MarginMenu};
use crate::writing::scene_moves::SceneMove;
use crate::writing::side::Side;

pub fn scene_margin(scene: SceneId, desk: WritingDesk) -> impl IntoView {
    let scene = StoredValue::new(scene);
    let renaming = Memo::new(move |_| scene.with_value(|scene| desk.margin.is_renaming(scene)));

    html::div().class("scene-margin").child((
        (desk.side == Side::Work).then(|| grip(scene, desk)),
        move || match renaming.get() {
            true => renaming_field(scene.get_value(), desk).into_any(),
            false => scene_label(scene.get_value(), desk).into_any(),
        },
        comment_flag::comment_flag(Inspected::Scene(scene.get_value()), desk),
        MarginMenu::on(
            "scene-actions",
            Face::Icon(Icon::More),
            (Marked::Scene(scene.get_value()), Menu::Changing),
            desk,
        )
        .view(move || scene_actions(scene, desk)),
    ))
}

/// The grip a scene in the work is dragged by to move it.
fn grip(scene: StoredValue<SceneId>, desk: WritingDesk) -> impl IntoView {
    html::button()
        .r#type("button")
        .class("menu-button grip")
        .attr("tabindex", "-1")
        .attr("aria-label", speech::said("move-scene"))
        .attr("title", speech::said("drag-to-move"))
        .on(ev::pointerdown, move |event| {
            event.prevent_default();
            desk.moving.pick_up(scene.get_value());
        })
        .child(icons::mark(Icon::Grip))
}

/// What may be done with a scene: renamed, taken out of the work or brought in, shared,
/// moved into the trash.
fn scene_actions(scene: StoredValue<SceneId>, desk: WritingDesk) -> AnyView {
    (
        margin_menu::item("menu-rename", false, move || {
            desk.margin.start_renaming(scene.get_value())
        }),
        match desk.side {
            Side::Work => margin_menu::item("menu-take-out", false, move || {
                desk.margin.close();
                let out = SceneMove::to(desk.structure, scene.get_value(), None);
                crate::writing::scene_moves::moved(desk, vec![out]);
            })
            .into_any(),
            Side::Loose => margin_menu::item("menu-bring-in", false, move || {
                desk.margin.place(scene.get_value())
            })
            .into_any(),
        },
        margin_menu::item("comments-comment", false, move || {
            desk.margin.close();
            crate::writing::commenting::begin_on_the_whole(
                Inspected::Scene(scene.get_value()),
                desk,
            );
        }),
        (desk.side == Side::Work).then(|| {
            margin_menu::item("menu-share-copy", false, move || {
                desk.margin.close();
                desk.sharing.ask(ChosenAtFirst::Scene(scene.get_value()));
            })
        }),
        margin_menu::item("menu-delete-scene", true, move || {
            desk.margin.close();
            crate::writing::trashed::trash(desk, vec![scene.get_value()], Vec::new());
        }),
    )
        .into_any()
}

fn scene_label(scene: SceneId, desk: WritingDesk) -> impl IntoView {
    let label = Memo::new(move |_| desk.labels.of_scene(&scene));

    html::p()
        .class("scene-label")
        .class(("untitled", move || label.with(|label| !label.titled)))
        .child(move || label.with(|label| label.shown.clone()))
}

fn renaming_field(scene: SceneId, desk: WritingDesk) -> impl IntoView {
    let field: NodeRef<Input> = NodeRef::new();
    let placeholder = untrack(|| desk.labels.of_scene(&scene)).shown;
    let title = desk.labels.title_of(&scene);
    let scene = StoredValue::new(scene);
    Effect::new(move || {
        if let Some(shown) = field.get() {
            let _ = shown.focus();
            shown.select();
        }
    });
    let finish = move || {
        if scene.with_value(|scene| desk.margin.stop_renaming(scene))
            && let Some(shown) = field.get_untracked()
        {
            desk.labels
                .rename(scene.get_value(), shown.value().trim().to_owned());
            desk.margin.return_to_writing();
        }
    };

    html::input()
        .class("scene-label renaming")
        .attr("aria-label", speech::said("scene-title"))
        .attr("placeholder", placeholder)
        .prop("value", title)
        .node_ref(field)
        .on(ev::blur, move |_| finish())
        .on(ev::keydown, move |event| match event.key().as_str() {
            "Enter" => {
                event.prevent_default();
                finish();
            }
            "Escape" => {
                event.prevent_default();
                scene.with_value(|scene| desk.margin.stop_renaming(scene));
                desk.margin.return_to_writing();
            }
            _ => {}
        })
}
