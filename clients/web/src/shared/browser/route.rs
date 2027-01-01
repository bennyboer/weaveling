use crate::feedback::model::FeedbackId;
use crate::ideas::model::IdeaId;
use crate::projects::model::ProjectId;
use crate::readings::reading_copies::ReadingCopyId;
use crate::scenes::model::SceneId;
use crate::speech;

/// The address the browser shows now, with the named parts of its query left out.
pub fn here_without(names: &[&str]) -> Option<String> {
    let here = web_sys::Url::new(&leptos::prelude::window().location().href().ok()?).ok()?;
    for name in names {
        here.search_params().delete(name);
    }

    Some(format!("{}{}", here.pathname(), here.search()))
}

pub const WORKSPACE: &str = "/";
pub const TRASH: &str = "/trash";
pub const INVITATION: &str = "/invitation";
pub const SETUP: &str = "/setup";
pub const ACCOUNT: &str = "/account";
pub const SECURITY: &str = "/account/security";
pub const STORAGE: &str = "/account/storage";
pub const NOTIFICATION_SETTINGS: &str = "/account/notifications";
pub const BLOCKED: &str = "/account/blocked";
pub const INSTANCE_ACCOUNTS: &str = "/instance/accounts";
pub const INSTANCE_INVITATIONS: &str = "/instance/invitations";
pub const INSTANCE_STORAGE: &str = "/instance/storage";

const SLUG_CHARS: usize = 60;

/// The security page as someone who just signed up sees it first.
/// It offers to set up a passkey or a second step.
pub fn welcomed() -> String {
    format!("{SECURITY}?welcome")
}

pub fn project(id: &ProjectId, named: &str) -> String {
    let slug = slugify(named);

    if slug.is_empty() {
        writing(&id.to_string())
    } else {
        writing(&format!("{slug}-{id}"))
    }
}

pub fn board(project: &str) -> String {
    format!("/projects/{project}/board")
}

pub fn trash(project: &str) -> String {
    format!("/projects/{project}/trash")
}

pub fn outline(project: &str) -> String {
    format!("/projects/{project}/outline")
}

pub fn writing(project: &str) -> String {
    format!("/projects/{project}/write")
}

pub fn reading(project: &str) -> String {
    format!("/projects/{project}/read")
}

pub fn reading_copy(project: &str, copy: &str) -> String {
    format!("/projects/{project}/read/{copy}")
}

/// A reading copy opened at a piece of its feedback.
pub fn feedback_in_reading_copy(
    project: &str,
    copy: &ReadingCopyId,
    feedback: &FeedbackId,
) -> String {
    format!(
        "{}?feedback={feedback}",
        reading_copy(project, copy.as_str())
    )
}

pub fn loose_scenes(project: &str) -> String {
    format!("/projects/{project}/write/loose")
}

pub fn loose_scene_at(project: &str, scene: &SceneId) -> String {
    format!("/projects/{project}/write/loose?scene={scene}")
}

pub fn writing_at(project: &str, scene: &SceneId) -> String {
    format!("/projects/{project}/write?scene={scene}")
}

/// The writing view at a scene, with the figure holding one of its assets chosen.
pub fn writing_at_asset(project: &str, scene: &SceneId, asset: &str) -> String {
    format!("/projects/{project}/write?scene={scene}&asset={asset}")
}

/// The loose scenes at one of them, with the figure holding one of its assets chosen.
pub fn loose_scene_at_asset(project: &str, scene: &SceneId, asset: &str) -> String {
    format!("/projects/{project}/write/loose?scene={scene}&asset={asset}")
}

/// The page a link to a reading copy leads whoever follows it to. The token comes after the `#`, so it never reaches a log.
pub const SHARED: &str = "/shared";

/// Where a link to a reading copy leads whoever follows it.
pub fn shared_link(token: &str) -> String {
    format!("{SHARED}#{token}")
}

/// Where a link a mail carried signs a guest in once, its token after the `#`, so it reaches no log;
/// the piece of feedback it leads to, if any, in `?feedback=`.
pub const GUEST_SIGN_IN: &str = "/guest/sign-in";

/// The page that stops mail. The token comes after the `#`, so it never reaches a log.
pub const UNSUBSCRIBE: &str = "/unsubscribe";

/// The page where an address sees what it blocks, without an account.
/// The token of the link mailed to it comes after the `#`, so it never reaches a log.
pub const BLOCKED_ADDRESS: &str = "/blocked/address";

/// The page that forgets a guest, from the link in a guest invitation mail.
/// The token comes after the `#`, so it never reaches a log.
pub const GUEST_FORGET: &str = "/guest/forget";

/// The page a guest lands on once forgotten.
pub const GUEST_FORGOTTEN: &str = "/guest/forgotten";

/// The guest's view, of the one reading copy the guest signed in on this device joined.
pub const GUEST_READING: &str = "/guest/reading";

/// The guest's view opened at a piece of feedback, its place in the text and, for a reply, its thread.
pub fn guest_reading_at(feedback: &str) -> String {
    format!("{GUEST_READING}?feedback={feedback}")
}

/// What others shared with the account signed in, through links it joined.
pub const SHARED_WITH_YOU: &str = "/shared-with-you";

/// A subject shared with the account signed in, by its kind and its id, read as itself.
pub fn shared_subject(kind: &str, id: &str) -> String {
    format!("{SHARED_WITH_YOU}/{kind}/{id}")
}

/// A subject shared with the account signed in, read as itself, opened at a piece of its feedback.
pub fn shared_subject_at(kind: &str, id: &str, feedback: &FeedbackId) -> String {
    format!("{}?feedback={feedback}", shared_subject(kind, id))
}

/// The page a guest's own link leads them back to. The token comes after the `#`, so it never reaches a log.
pub const GUEST: &str = "/guest";

/// Where a guest's own link leads them back, as themselves.
pub fn personal_link(token: &str) -> String {
    format!("{GUEST}#{token}")
}

/// Someone's own page, as whoever knows them sees them.
pub fn person(account: &str) -> String {
    format!("/people/{account}")
}

pub fn members(project: &str) -> String {
    format!("/projects/{project}/members")
}

pub fn members_invited(project: &str) -> String {
    format!("/projects/{project}/members/invited")
}

pub fn feedback(project: &str) -> String {
    format!("/projects/{project}/feedback")
}

/// A piece of feedback on a page of its own, so it can be linked to.
pub fn feedback_piece(project: &str, piece: &FeedbackId) -> String {
    format!("/projects/{project}/feedback/{piece}")
}

pub fn pool(project: &str) -> String {
    format!("/projects/{project}/ideas")
}

pub fn idea_segment(id: &IdeaId, named: &str) -> String {
    let slug = slugify(named);

    if slug.is_empty() {
        id.to_string()
    } else {
        format!("{slug}-{id}")
    }
}

pub fn idea(project: &str, id: &IdeaId, named: &str) -> String {
    format!("/projects/{project}/ideas/{}", idea_segment(id, named))
}

pub fn named(segment: &str) -> String {
    match segment
        .rsplit_once('-')
        .filter(|(slug, trailing)| trailing.contains('_') && !slug.is_empty())
    {
        Some((slug, _)) => slug
            .split('-')
            .map(capitalised)
            .collect::<Vec<_>>()
            .join(" "),
        _ => speech::say("untitled"),
    }
}

fn capitalised(word: &str) -> String {
    let mut letters = word.chars();

    match letters.next() {
        Some(first) => first.to_uppercase().collect::<String>() + letters.as_str(),
        None => String::new(),
    }
}

pub fn idea_id(segment: &str) -> IdeaId {
    IdeaId::from(trailing_id(segment))
}

pub fn project_id(segment: &str) -> ProjectId {
    ProjectId::from(trailing_id(segment))
}

fn trailing_id(segment: &str) -> String {
    match segment
        .rsplit_once('-')
        .filter(|(_, trailing)| trailing.contains('_'))
    {
        Some((_, trailing)) => trailing.to_owned(),
        None => segment.to_owned(),
    }
}

fn slugify(named: &str) -> String {
    let mut slug = String::new();
    let mut open = false;

    for letter in named.chars().take(SLUG_CHARS) {
        if letter.is_alphanumeric() {
            slug.extend(letter.to_lowercase());
            open = true;
        } else if open {
            slug.push('-');
            open = false;
        }
    }

    slug.trim_end_matches('-').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slugged_address_reads_back_as_a_title() {
        // expect: the slug's words in title case
        assert_eq!(named("the-silent-loom-project_034Jlq"), "The Silent Loom");
    }

    #[test]
    fn one_word_is_still_a_title() {
        // expect: a one word slug reads as that word in title case
        assert_eq!(named("lautstille-project_034Jlq"), "Lautstille");
    }

    #[test]
    fn an_address_with_no_slug_has_no_name_to_show() {
        // expect: a bare id reads as untitled
        assert_eq!(named("project_034Jlq"), "Untitled");
    }

    #[test]
    fn an_id_that_never_had_an_underscore_is_not_mistaken_for_a_slug() {
        // expect: words without an id read as untitled
        assert_eq!(named("the-silent-loom"), "Untitled");
    }

    #[test]
    fn a_title_survives_the_round_trip_through_an_address() {
        // given: a titled project
        let id = ProjectId::from("project_034Jlq".to_owned());

        // when: its address is made
        let address = project(&id, "The Silent Loom");

        // then: it carries the title slugged before the id
        let segment = "the-silent-loom-project_034Jlq";
        assert_eq!(
            address,
            format!("/projects/{segment}/write"),
            "a project opens on writing"
        );
        // and: the title and id read back from it
        assert_eq!(named(segment), "The Silent Loom");
        assert_eq!(project_id(segment), id);
    }

    #[test]
    fn feedback_in_a_reading_copy_opens_the_copy_at_it() {
        // given: a reading copy and a piece of feedback on it
        let copy = ReadingCopyId::from("copy_1".to_owned());
        let feedback = FeedbackId::from("feedback_1".to_owned());

        // expect: the copy's address, asking for the piece
        assert_eq!(
            feedback_in_reading_copy("the-weft-project_1", &copy, &feedback),
            "/projects/the-weft-project_1/read/copy_1?feedback=feedback_1"
        );
    }
}
