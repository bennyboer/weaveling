use leptos::prelude::*;
use leptos::{IntoView, ev, html};
use web_sys::{ScrollIntoViewOptions, ScrollLogicalPosition};

use crate::comments::pending::PendingHere;
use crate::outline::model::{Section, SectionId};
use crate::scenes::model::SceneId;
use crate::shared::components::drawer;
use crate::shared::components::drawer::{Edge, Inside};
use crate::shared::components::icons;
use crate::shared::components::icons::Icon;
use crate::speech;
use crate::trash::link::Shown;
use crate::writing::desk::WritingDesk;
use crate::writing::viewport::SCENE_PLACE;
use crate::writing::walk::{Stop, Towards};
use crate::writing::work_rail::Fold;

pub const WORK_RAIL: &str = "work-rail";

/// A line in the contents: a section or a scene, and how many comments on it are not done yet,
/// a section's counting its scenes too, and while folded the sections under it.
enum Entry {
    Section(SectionEntry),
    Scene {
        id: SceneId,
        depth: usize,
        not_done: u32,
    },
}

/// A section's line in the contents: its title, how deep it is, and whether and how it is folded.
struct SectionEntry {
    id: SectionId,
    title: String,
    depth: usize,
    foldable: bool,
    fold: Fold,
    not_done: u32,
}

pub fn contents(desk: WritingDesk) -> impl IntoView {
    let rail = desk.work_rail;
    let not_done = use_context::<PendingHere>();

    drawer::drawer(
        rail.drawer(),
        Edge::Left,
        || speech::say("contents"),
        Inside {
            id: WORK_RAIL,
            named: speech::said("contents").into(),
            called: "contents",
            head: (
                html::p().class("tally").child(speech::said("contents")),
                folding_everything(desk),
            ),
            body: (
                html::ol().class("rail-entries").child(move || {
                    entries(desk, not_done)
                        .into_iter()
                        .map(|entry| row(entry, desk))
                        .collect::<Vec<_>>()
                }),
                html::div()
                    .class("rail-foot")
                    .child(crate::trash::link::link(
                        desk.structure.project(),
                        Shown::Named,
                    )),
            ),
        },
    )
}

fn folding_everything(desk: WritingDesk) -> impl IntoView {
    let rail = desk.work_rail;
    let all_unfolded = move || {
        crate::writing::contents::sections_listed(desk)
            .iter()
            .all(|(_, section)| {
                let nests = nests(desk, &section.section);

                match rail.fold_of(&section.section, nests) {
                    Fold::Open => true,
                    Fold::Outlined => {
                        crate::outline::model::scenes_in(&section.attachments).is_empty()
                    }
                    Fold::Folded => !foldable(desk, section),
                }
            })
    };

    let all_folded = move || {
        crate::writing::contents::sections_listed(desk)
            .iter()
            .all(|(_, section)| {
                !foldable(desk, section)
                    || rail.fold_of(&section.section, nests(desk, &section.section)) == Fold::Folded
            })
    };

    (
        html::button()
            .r#type("button")
            .class("fold-all")
            .attr("aria-label", speech::said("contents-unfold-all"))
            .attr("title", speech::said("contents-unfold-all"))
            .disabled(all_unfolded)
            .on(ev::click, move |_| rail.unfold_all())
            .child(icons::mark(Icon::UnfoldAll)),
        html::button()
            .r#type("button")
            .class("fold-all")
            .attr("aria-label", speech::said("contents-fold-all"))
            .attr("title", speech::said("contents-fold-all"))
            .disabled(all_folded)
            .on(ev::click, move |_| rail.fold_all())
            .child(icons::mark(Icon::FoldAll)),
    )
}

fn entries(desk: WritingDesk, not_done: Option<PendingHere>) -> Vec<Entry> {
    let rail = desk.work_rail;
    let on_scene = |scene: &SceneId| not_done.map_or(0, |not_done| not_done.on_scene(scene));
    let mut entries = Vec::new();
    let mut folded_below: Option<(usize, usize)> = None;

    for (depth, section) in crate::writing::contents::sections_listed(desk) {
        let scenes = crate::outline::model::scenes_in(&section.attachments);
        let in_it = not_done.map_or(0, |not_done| not_done.on_section(&section.section))
            + scenes.iter().map(on_scene).sum::<u32>();
        if let Some((_, at)) = folded_below.filter(|(folded, _)| depth > *folded) {
            if let Some(Entry::Section(entry)) = entries.get_mut(at) {
                entry.not_done += in_it;
            }
            continue;
        }
        let fold = rail.fold_of(&section.section, nests(desk, &section.section));
        folded_below = (fold == Fold::Folded).then_some((depth, entries.len()));

        entries.push(Entry::Section(SectionEntry {
            id: section.section.clone(),
            title: section.title.clone(),
            depth,
            foldable: foldable(desk, &section),
            fold,
            not_done: in_it,
        }));
        if fold == Fold::Open {
            entries.extend(scenes.into_iter().map(|id| Entry::Scene {
                not_done: on_scene(&id),
                id,
                depth: depth + 1,
            }));
        }
    }

    entries
}

/// How many comments not done yet lie in an entry, beside its name, where there are any.
fn not_done_count(not_done: u32) -> impl IntoView {
    (not_done > 0).then(|| {
        let said = speech::say_with("contents-not-done", &[("count", not_done.into())]);

        html::span()
            .class("not-done")
            .attr("aria-label", said.clone())
            .attr("title", said)
            .child(not_done.to_string())
    })
}

/// The sections the contents list: those of the section shown, or of the whole work.
fn sections_listed(desk: WritingDesk) -> Vec<(usize, Section)> {
    desk.structure
        .sections_shown(desk.walk.shown().section().as_ref())
}

fn nests(desk: WritingDesk, section: &SectionId) -> bool {
    untrack(|| desk.structure.has_children(section))
}

fn foldable(desk: WritingDesk, section: &Section) -> bool {
    !crate::outline::model::scenes_in(&section.attachments).is_empty()
        || nests(desk, &section.section)
}

fn row(entry: Entry, desk: WritingDesk) -> impl IntoView {
    match entry {
        Entry::Section(entry) => section_row(entry, desk).into_any(),
        Entry::Scene {
            id,
            depth,
            not_done,
        } => scene_row(id, depth, not_done, desk).into_any(),
    }
}

fn section_row(entry: SectionEntry, desk: WritingDesk) -> impl IntoView {
    let SectionEntry {
        id,
        title,
        depth,
        foldable,
        fold,
        not_done,
    } = entry;
    let shown = match title.trim() {
        "" => speech::say("heading-untitled"),
        _ => title,
    };
    let id = StoredValue::new(id);

    html::li()
        .class("rail-section")
        .style(("--depth", depth.to_string()))
        .child((
            foldable.then(|| fold_button(id, &shown, fold, desk)),
            html::button()
                .r#type("button")
                .class("rail-entry")
                .on(ev::click, move |_| {
                    go_to(Stop::Heading(id.get_value()), desk)
                })
                .child((
                    html::span().class("title").child(shown),
                    not_done_count(not_done),
                )),
        ))
}

fn fold_button(
    section: StoredValue<SectionId>,
    shown: &str,
    fold: Fold,
    desk: WritingDesk,
) -> impl IntoView + use<> {
    let unfolded = fold != Fold::Folded;

    html::button()
        .r#type("button")
        .class("fold")
        .attr("aria-expanded", unfolded.to_string())
        .attr(
            "aria-label",
            match unfolded {
                true => speech::say_with("outline-fold", &[("section", shown.into())]),
                false => speech::say_with("contents-unfold", &[("section", shown.into())]),
            },
        )
        .on(ev::click, move |_| {
            desk.work_rail.turn(section.get_value(), fold)
        })
        .child(match unfolded {
            true => icons::mark(Icon::Open),
            false => icons::mark(Icon::Closed),
        })
}

fn scene_row(id: SceneId, depth: usize, not_done: u32, desk: WritingDesk) -> impl IntoView {
    let id = StoredValue::new(id);

    html::li()
        .class("rail-scene")
        .style(("--depth", depth.to_string()))
        .child(
            html::button()
                .r#type("button")
                .class("rail-entry")
                .on(ev::click, move |_| go_to(Stop::Scene(id.get_value()), desk))
                .child((
                    html::span().class("title").child(move || {
                        let label = id.with_value(|scene| desk.labels.of_scene(scene));

                        match label.shown.trim() {
                            "" => speech::say("scene-an-empty-one"),
                            _ => label.shown,
                        }
                    }),
                    not_done_count(not_done),
                )),
        )
}

fn go_to(stop: Stop, desk: WritingDesk) {
    if let Stop::Scene(scene) = &stop
        && let Ok(Some(place)) = document().query_selector(&format!("[{SCENE_PLACE}=\"{scene}\"]"))
    {
        let centred = ScrollIntoViewOptions::new();
        centred.set_block(ScrollLogicalPosition::Center);
        place.scroll_into_view_with_scroll_into_view_options(&centred);
    }
    if !desk.walk.arrive(&stop, Towards::After) {
        desk.walk.arrive_when_drawn(stop);
    }

    let narrow = window()
        .match_media("(width <= 60rem)")
        .ok()
        .flatten()
        .is_some_and(|query| query.matches());
    if narrow {
        desk.work_rail.drawer().close();
    }
}
