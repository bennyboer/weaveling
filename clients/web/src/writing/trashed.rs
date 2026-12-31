use std::sync::Arc;

use leptos::prelude::*;

use crate::members::listed::Member;
use crate::scenes::model::SceneId;
use crate::speech;
use crate::trash::model::TrashedKind;
use crate::trash::told::WentIntoTheTrash;
use crate::writing::desk::WritingDesk;

/// Moves scenes into the project's trash and says so, in a toast that undoes it at once
/// or leads to the trash, where they can be restored later.
/// While someone else is writing in one of the scenes, nothing is moved, and a toast says who.
pub fn trash(desk: WritingDesk, scenes: Vec<SceneId>) {
    let Some(first) = scenes.first() else {
        return;
    };
    let writing = scenes
        .iter()
        .map(|scene| untrack(|| desk.presence.in_scene(scene)))
        .find_map(|present| writer_among(&present));
    if let Some(who) = writing {
        desk.toasts.tell(match who {
            Some(who) => speech::say_with("scene-being-written", &[("who", who.into())]),
            None => speech::say("scene-being-written-unnamed"),
        });
        return;
    }
    let named = untrack(|| desk.labels.of_scene(first))
        .shown
        .trim()
        .to_owned();
    let count = scenes.len();
    let ids = scenes
        .iter()
        .map(|scene| scene.as_str().to_owned())
        .collect();
    let in_the_trash = desk.structure.in_the_trash();
    for scene in scenes {
        in_the_trash.put_in(scene);
    }

    crate::trash::told::tell(
        desk.toasts,
        WentIntoTheTrash {
            saying: Arc::new(move || match (count, named.as_str()) {
                (1, "") => speech::say("scene-trashed-unnamed"),
                (1, named) => speech::say_with("scene-trashed", &[("scene", named.into())]),
                (count, _) => speech::say_with("scenes-trashed", &[("count", count.into())]),
            }),
            kind: TrashedKind::Scene,
            ids,
            open_trash: desk.open_trash.get_value(),
            restored: Arc::new(move |scene: &str| {
                in_the_trash.taken_out(&SceneId::from(scene.to_owned()));
            }),
            refused: desk.problems,
        },
    );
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
}
