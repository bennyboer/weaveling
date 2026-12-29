use time::format_description::well_known::Rfc3339;
use time::{Duration, OffsetDateTime};
use trash_contract::{TrashedDTO, kind};

use crate::accounts::model::AccountId;
use crate::members::model::Member;
use crate::shared::networking::http::ApiError;

/// How close to its end a thing in the trash is told as soon gone, rather than by its date.
const SOON: Duration = Duration::days(3);

/// What kind of thing lies in a project's trash, which decides which feature restores it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TrashedKind {
    Scene,
    Idea,
}

impl TrashedKind {
    pub fn message(self) -> &'static str {
        match self {
            Self::Scene => "trashed-kind-scene",
            Self::Idea => "trashed-kind-idea",
        }
    }
}

/// A scene or an idea in a project's trash: what it was called, the account that deleted it
/// if an account did, and until when it can be restored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trashed {
    pub kind: TrashedKind,
    pub id: String,
    pub title: String,
    pub deleted_by: Option<AccountId>,
    pub until: OffsetDateTime,
}

pub fn to_trashed(told: TrashedDTO) -> Result<Trashed, ApiError> {
    Ok(Trashed {
        kind: match told.kind.as_str() {
            kind::SCENE => TrashedKind::Scene,
            kind::IDEA => TrashedKind::Idea,
            _ => return Err(ApiError::Unexpected),
        },
        id: told.id,
        title: told.title,
        deleted_by: told.deleted_by.map(AccountId::from),
        until: OffsetDateTime::parse(&told.until, &Rfc3339).map_err(|_| ApiError::Unexpected)?,
    })
}

/// The title a thing in the trash was given, trimmed.
/// Nothing when it had none, so the page names it as untitled.
pub fn title_given(trashed: &Trashed) -> Option<&str> {
    match trashed.title.trim() {
        "" => None,
        title => Some(title),
    }
}

/// The name of whoever deleted a thing, as the project's members know them.
/// Nothing when no account deleted it, or when that account is no longer a member or has no name.
pub fn deleter_named(trashed: &Trashed, members: &[Member]) -> Option<String> {
    let deleted_by = trashed.deleted_by.as_ref()?;

    members
        .iter()
        .find(|member| &member.account == deleted_by)?
        .name
        .clone()
}

/// In how many days a thing in the trash is gone for good, counting a day begun as a whole one,
/// once that is soon; until then nothing, as its date tells it well enough.
pub fn days_left(until: OffsetDateTime, now: OffsetDateTime) -> Option<i64> {
    let left = until - now;
    if left > SOON {
        return None;
    }
    let whole = left.whole_days();

    Some(
        if left > Duration::days(whole) {
            whole + 1
        } else {
            whole
        }
        .max(1),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::members::model::Role;

    fn told(kind: &str, deleted_by: Option<&str>) -> TrashedDTO {
        TrashedDTO {
            kind: kind.to_owned(),
            id: "scene_1".to_owned(),
            title: "Chapter One".to_owned(),
            deleted_by: deleted_by.map(str::to_owned),
            until: "2026-12-29T10:00:00Z".to_owned(),
        }
    }

    fn a_member(account: &str, name: Option<&str>) -> Member {
        Member {
            account: AccountId::from(account.to_owned()),
            role: Role::Author,
            name: name.map(str::to_owned),
            email: None,
            picture: None,
        }
    }

    #[test]
    fn a_thing_told_reads_as_its_kind_with_who_deleted_it_and_until_when() {
        // when: a scene in the trash is read
        let trashed = to_trashed(told(kind::SCENE, Some("account_ada"))).expect("it reads");

        // then: it is a scene, deleted by ada, kept until the time told
        assert_eq!(trashed.kind, TrashedKind::Scene);
        assert_eq!(
            trashed.deleted_by,
            Some(AccountId::from("account_ada".to_owned()))
        );
        assert_eq!(
            trashed.until,
            OffsetDateTime::parse("2026-12-29T10:00:00Z", &Rfc3339).expect("a time")
        );
    }

    #[test]
    fn a_kind_not_known_is_unexpected() {
        // expect: a thing of a kind not known is refused
        assert!(to_trashed(told("board", None)).is_err());
    }

    #[test]
    fn a_thing_without_a_title_is_told_as_having_none() {
        // given: a scene with a title, one without, and one with only spaces
        let titled = |title: &str| Trashed {
            title: title.to_owned(),
            ..to_trashed(told(kind::SCENE, None)).expect("it reads")
        };

        // expect: the title given, trimmed
        assert_eq!(title_given(&titled(" Chapter One ")), Some("Chapter One"));
        // and: none for an empty title or one of only spaces, which the page shows as untitled
        assert_eq!(title_given(&titled("")), None);
        assert_eq!(title_given(&titled("   ")), None);
    }

    #[test]
    fn whoever_deleted_a_thing_is_named_as_the_members_know_them() {
        // given: ada, a member with a name, and a member without one
        let members = [
            a_member("account_ada", Some("Ada")),
            a_member("account_nameless", None),
        ];
        let deleted_by = |account: Option<&str>| {
            deleter_named(
                &to_trashed(told(kind::IDEA, account)).expect("it reads"),
                &members,
            )
        };

        // expect: ada by her name
        assert_eq!(deleted_by(Some("account_ada")), Some("Ada".to_owned()));
        // and: nobody named for no account, one gone, or one without a name
        assert_eq!(deleted_by(None), None);
        assert_eq!(deleted_by(Some("account_gone")), None);
        assert_eq!(deleted_by(Some("account_nameless")), None);
    }

    #[test]
    fn a_thing_long_from_its_end_is_told_by_its_date() {
        // given: now
        let now = OffsetDateTime::UNIX_EPOCH;

        // expect: nothing told of days while more than three are left
        assert_eq!(days_left(now + Duration::days(29), now), None);
        assert_eq!(days_left(now + Duration::hours(73), now), None);
    }

    #[test]
    fn a_thing_near_its_end_is_told_in_days_a_day_begun_counting_whole() {
        // given: now
        let now = OffsetDateTime::UNIX_EPOCH;

        // expect: three days left exactly
        assert_eq!(days_left(now + Duration::days(3), now), Some(3));
        // and: a day and a little more as two
        assert_eq!(days_left(now + Duration::hours(25), now), Some(2));
        // and: a few hours, or a moment already past, as one
        assert_eq!(days_left(now + Duration::hours(5), now), Some(1));
        assert_eq!(days_left(now - Duration::hours(1), now), Some(1));
    }
}
