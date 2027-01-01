use leptos::prelude::*;
use leptos::{IntoView, html};

use crate::outline::model::SectionId;
use crate::readings::sharing::ChosenAtFirst;
use crate::shared::components::icons::Icon;
use crate::writing::desk::WritingDesk;
use crate::writing::heading;
use crate::writing::inspector::Inspected;
use crate::writing::margin::{Marked, Menu};
use crate::writing::menus::comment_flag;
use crate::writing::menus::margin_menu;
use crate::writing::menus::margin_menu::{Face, MarginMenu};
use crate::writing::question::Question;

pub fn section_margin(section: SectionId, depth: Memo<usize>, desk: WritingDesk) -> impl IntoView {
    let marked = Marked::Section(section.clone());
    let flagged = Inspected::Section(section.clone());
    let section = StoredValue::new(section);

    html::div()
        .class(move || format!("heading-margin level-{}", heading::level_of(depth.get())))
        .child((
            comment_flag::comment_flag(flagged, desk),
            MarginMenu::on(
                "section-actions",
                Face::Icon(Icon::More),
                (marked, Menu::Changing),
                desk,
            )
            .view(move || section_actions(section, desk)),
        ))
}

/// What may be done with a section: nested or lifted where it may be, removed, shared.
fn section_actions(section: StoredValue<SectionId>, desk: WritingDesk) -> AnyView {
    let (nests, lifts) = section.with_value(|section| {
        (
            untrack(|| desk.structure.can_nest(section)),
            untrack(|| desk.structure.can_lift(section)),
        )
    });

    (
        nests.then(|| {
            margin_menu::keyed_item("menu-nest", ("Tab", "keys-tab"), move || {
                desk.margin.close();
                crate::writing::section_steps::nest(section.get_value(), desk);
            })
        }),
        lifts.then(|| {
            margin_menu::keyed_item("menu-lift", ("Shift+Tab", "keys-shift-tab"), move || {
                desk.margin.close();
                crate::writing::section_steps::lift(section.get_value(), desk);
            })
        }),
        margin_menu::item("menu-remove-section", false, move || {
            remove(section.get_value(), desk);
        }),
        margin_menu::item("comments-comment", false, move || {
            desk.margin.close();
            crate::writing::commenting::begin_on_the_whole(
                Inspected::Section(section.get_value()),
                desk,
            );
        }),
        margin_menu::item("menu-share-copy", false, move || {
            desk.margin.close();
            desk.sharing
                .ask(ChosenAtFirst::Section(section.get_value()));
        }),
    )
        .into_any()
}

/// Removes a section at once where it holds no scenes; otherwise asks what becomes of them.
fn remove(section: SectionId, desk: WritingDesk) {
    let holds_scenes = untrack(|| !desk.structure.scenes_of(&section).is_empty());
    if holds_scenes {
        desk.margin.ask(Question::RemoveSection(section));
    } else {
        desk.margin.close();
        crate::writing::removals::remove(desk, Vec::new(), vec![section]);
    }
}
