use std::sync::Arc;

use fluent_bundle::FluentValue;
use leptos::prelude::*;
use leptos::task;

use crate::members::listed::Member;
use crate::outline::model::SectionId;
use crate::scenes::model::SceneId;
use crate::shared::components::toasts::Answer;
use crate::speech;
use crate::trash::told::WentIntoTheTrash;
use crate::writing::desk::WritingDesk;
use crate::writing::history::{Step, Walking};
use crate::writing::removals::Removing;

/// Scenes moved into the trash in one act, as the history keeps it, with the name of the first,
/// and the chosen sections removed with them, if there were any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trashing {
    scenes: Vec<SceneId>,
    named: String,
    sections: Option<Removing>,
}

impl Trashing {
    /// How the toasts name the scenes: by the first one's name, or by their count.
    fn shape(&self) -> Vec<(&'static str, FluentValue<'static>)> {
        match (self.scenes.len(), self.named.as_str()) {
            (1, "") => vec![("shape", "unnamed".into())],
            (1, named) => vec![
                ("shape", "named".into()),
                ("scene", named.to_owned().into()),
            ],
            (count, _) => vec![("shape", "several".into()), ("count", count.into())],
        }
    }

    fn as_step(&self) -> Step {
        Step::Trashed(self.clone())
    }
}

/// Moves scenes into the project's trash and removes the sections given, in their order,
/// and once the server took them, keeps that as one step and says so, in a toast that undoes the step
/// or leads to the trash, where the scenes can be restored later.
/// While someone else is writing in one of the scenes, nothing is moved, and a toast says who.
pub fn trash(desk: WritingDesk, scenes: Vec<SceneId>, sections: Vec<SectionId>) {
    let Some(first) = scenes.first() else {
        return crate::writing::removals::remove(desk, scenes, sections);
    };
    if crate::writing::trashed::someone_writing_in(desk, &scenes) {
        return;
    }
    let named = untrack(|| desk.labels.of_scene(first))
        .shown
        .trim()
        .to_owned();
    let sections = match sections.is_empty() {
        true => None,
        false => crate::writing::removals::removing(desk, Vec::new(), sections),
    };
    let trashing = Trashing {
        scenes,
        named,
        sections,
    };

    crate::writing::trashed::put_in(desk, trashing, move |trashing| {
        desk.history.took(trashing.as_step());
        crate::writing::trashed::tell_trashed(desk, trashing);
    });
}

/// Walks a step that moved scenes into the trash: back by restoring the sections removed with them,
/// then the scenes, while each still lies in the trash; forth by moving them in again while none
/// of them does, and removing the sections again. Else the toast says it no longer fits.
pub fn walk(desk: WritingDesk, trashing: &Trashing, walking: Walking) -> bool {
    let in_the_trash = desk.structure.in_the_trash();
    let scenes_fit = match walking {
        Walking::Back => trashing
            .scenes
            .iter()
            .all(|scene| untrack(|| in_the_trash.was_put(scene))),
        Walking::Forth => trashing.scenes.iter().all(|scene| {
            !untrack(|| in_the_trash.was_put(scene))
                && (untrack(|| desk.structure.holds(scene))
                    || desk.loose.in_order_untracked().contains(scene))
        }),
    };
    if !scenes_fit {
        crate::writing::trashed::tell_unfit(desk, trashing, walking);
        return false;
    }
    let sections_fit = trashing.sections.as_ref().is_none_or(|removing| {
        untrack(|| crate::writing::removals::fits(desk.structure, removing, walking))
    });
    if !sections_fit {
        desk.toasts.tell(speech::say(match walking {
            Walking::Back => "undo-removed-since",
            Walking::Forth => "redo-removed-since",
        }));
        return false;
    }

    match walking {
        Walking::Back => crate::writing::trashed::restore(desk, trashing.clone()),
        Walking::Forth => {
            if crate::writing::trashed::someone_writing_in(desk, &trashing.scenes) {
                return false;
            }
            crate::writing::trashed::put_in(desk, trashing.clone(), move |trashing| {
                crate::writing::trashed::tell_walked(desk, &trashing, Walking::Forth);
            });
        }
    }

    true
}

/// Moves the scenes into the trash and removes the sections, and once the server took them,
/// goes on with the scenes it took, and with the sections if it took all of them.
fn put_in(desk: WritingDesk, trashing: Trashing, then: impl FnOnce(Trashing) + 'static) {
    let in_the_trash = desk.structure.in_the_trash();
    let putting: Vec<_> = trashing
        .scenes
        .iter()
        .map(|scene| in_the_trash.put_in(scene.clone()))
        .collect();
    let removing = trashing
        .sections
        .as_ref()
        .map(|removing| crate::writing::removals::walked(desk, removing, Walking::Forth))
        .unwrap_or_default();
    let Trashing {
        scenes,
        named,
        sections,
    } = trashing;

    task::spawn_local(async move {
        let mut taken = Vec::new();
        for (scene, putting) in scenes.into_iter().zip(putting) {
            if putting.await {
                taken.push(scene);
            }
        }
        let removed = crate::writing::removals::all_landed(desk, removing).await;
        if !taken.is_empty() {
            then(Trashing {
                scenes: taken,
                named,
                sections: sections.filter(|_| removed),
            });
        }
    });
}

/// Restores the sections removed with the scenes, then takes the scenes out of the trash again.
/// One that can no longer be is said in a toast, and the step is dropped.
fn restore(desk: WritingDesk, trashing: Trashing) {
    let in_the_trash = desk.structure.in_the_trash();
    let restoring = trashing
        .sections
        .as_ref()
        .map(|removing| crate::writing::removals::walked(desk, removing, Walking::Back))
        .unwrap_or_default();

    task::spawn_local(async move {
        let mut restored = crate::writing::removals::all_landed(desk, restoring).await;
        for scene in &trashing.scenes {
            restored &= in_the_trash.restore(scene.clone()).await.is_ok();
        }
        match restored {
            true => crate::writing::trashed::tell_walked(desk, &trashing, Walking::Back),
            false => {
                desk.history.forget(&trashing.as_step());
                crate::writing::trashed::tell_unfit(desk, &trashing, Walking::Back);
            }
        }
    });
}

/// Whether someone else is writing in one of the scenes, which a toast then says.
fn someone_writing_in(desk: WritingDesk, scenes: &[SceneId]) -> bool {
    let writing = scenes
        .iter()
        .map(|scene| untrack(|| desk.presence.in_scene(scene)))
        .find_map(|present| writer_among(&present));
    let Some(who) = writing else {
        return false;
    };
    desk.toasts.tell(match who {
        Some(who) => speech::say_with("scene-being-written", &[("who", who.into())]),
        None => speech::say("scene-being-written-unnamed"),
    });

    true
}

fn tell_trashed(desk: WritingDesk, trashing: Trashing) {
    let count = trashing.scenes.len();
    let named = trashing.named.clone();

    crate::trash::told::tell(
        desk.toasts,
        WentIntoTheTrash {
            saying: Arc::new(move || match (count, named.as_str()) {
                (1, "") => speech::say("scene-trashed-unnamed"),
                (1, named) => speech::say_with("scene-trashed", &[("scene", named.into())]),
                (count, _) => speech::say_with("scenes-trashed", &[("count", count.into())]),
            }),
            undo: Arc::new(move || {
                crate::writing::history::undo_step(desk, trashing.as_step());
            }),
            open_trash: Some(desk.open_trash.get_value()),
        },
    );
}

fn tell_walked(desk: WritingDesk, trashing: &Trashing, walking: Walking) {
    let (told, answer, back) = match (walking, trashing.sections.is_some()) {
        (Walking::Back, false) => ("undone-trashed", "toast-redo", Walking::Forth),
        (Walking::Back, true) => ("undone-removed", "toast-redo", Walking::Forth),
        (Walking::Forth, false) => ("redone-trashed", "toast-undo", Walking::Back),
        (Walking::Forth, true) => ("redone-removed", "toast-undo", Walking::Back),
    };
    let again = Answer {
        label: Arc::new(move || speech::say(answer)),
        chosen: Arc::new(move || crate::writing::history::walk(desk, back)),
    };
    let trashing = trashing.clone();

    desk.toasts.tell_answerable(
        Arc::new(move || match trashing.sections {
            Some(_) => speech::say_with(told, &[("shape", "chosen".into())]),
            None => speech::say_with(told, &trashing.shape()),
        }),
        vec![again],
    );
}

fn tell_unfit(desk: WritingDesk, trashing: &Trashing, walking: Walking) {
    let told = match walking {
        Walking::Back => "undo-trashed-since",
        Walking::Forth => "redo-trashed-since",
    };

    desk.toasts.tell(speech::say_with(told, &trashing.shape()));
}

/// Whether someone else is in a scene, and their name if the members tell one.
fn writer_among(present: &[(String, Option<Member>)]) -> Option<Option<String>> {
    let (_, member) = present.first()?;

    Some(member.as_ref().and_then(|member| member.name.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::model::AccountId;
    use crate::members::listed::Role;

    fn a_member(name: Option<&str>) -> Member {
        Member {
            account: AccountId::from("account_grace".to_owned()),
            role: Role::Author,
            name: name.map(str::to_owned),
            email: None,
            picture: None,
        }
    }

    fn trashing(scenes: &[&str], named: &str) -> Trashing {
        Trashing {
            scenes: scenes
                .iter()
                .map(|scene| SceneId::from((*scene).to_owned()))
                .collect(),
            named: named.to_owned(),
            sections: None,
        }
    }

    #[test]
    fn nobody_else_in_the_scene_lets_it_be_trashed() {
        // expect: no writer among nobody
        assert_eq!(writer_among(&[]), None);
    }

    #[test]
    fn someone_else_in_the_scene_is_named_if_the_members_tell_a_name() {
        // expect: a member with a name is named
        assert_eq!(
            writer_among(&[("account_grace".to_owned(), Some(a_member(Some("Grace"))))]),
            Some(Some("Grace".to_owned()))
        );
        // and: one without a name, or not known among the members, is still someone
        assert_eq!(
            writer_among(&[("account_grace".to_owned(), Some(a_member(None)))]),
            Some(None)
        );
        assert_eq!(writer_among(&[("account_bo".to_owned(), None)]), Some(None));
    }

    #[test]
    fn a_step_is_told_by_the_name_of_its_scene_or_by_their_count() {
        // expect: one named scene by its name
        assert_eq!(
            trashing(&["scene_a"], "The arrival").shape(),
            vec![("shape", "named".into()), ("scene", "The arrival".into())]
        );
        // and: one without a name as a scene
        assert_eq!(
            trashing(&["scene_a"], "").shape(),
            vec![("shape", "unnamed".into())]
        );
        // and: several by their count, whatever the first is named
        assert_eq!(
            trashing(&["scene_a", "scene_b"], "The arrival").shape(),
            vec![("shape", "several".into()), ("count", 2.into())]
        );
    }
}
