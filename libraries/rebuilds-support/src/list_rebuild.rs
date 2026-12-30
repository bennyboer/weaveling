use messaging::{Message, RoutingKey, Unshaped};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// A feature telling that the rebuild of one of its lists changed.
pub const CHANGED: &str = "list-rebuild.changed";

/// The rebuild of one list, whole, as the feature keeping the list tells it.
/// Each change counts up `changes`, so a change heard late does not undo a newer one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListRebuildDTO {
    /// The list, named on its own, such as `scene-catalog`.
    pub list: String,
    /// The listeners that keep the list from what they hear.
    /// A finished rebuild settles the refusals they gave up before it started. A copy names none.
    pub listeners: Vec<String>,
    pub feature: String,
    /// The shape the list was last rebuilt to, or none if it never was.
    pub shape_kept: Option<u32>,
    /// The shape the list has in the version running now.
    pub shape_wanted: u32,
    pub standing: Standing,
    #[serde(with = "time::serde::rfc3339::option")]
    pub started_at: Option<OffsetDateTime>,
    pub started_by: StartedBy,
    #[serde(with = "time::serde::rfc3339::option")]
    pub finished_at: Option<OffsetDateTime>,
    /// When the rebuild last moved on, to tell one that is stuck.
    #[serde(with = "time::serde::rfc3339::option")]
    pub moved_at: Option<OffsetDateTime>,
    /// How many entries are rebuilt so far, and about how many there are in all.
    pub done: u64,
    pub about: u64,
    /// The first entries that could not be rebuilt, named by their ids, and how many failed in all.
    pub failed: Vec<String>,
    pub failures: u64,
    /// How often the rebuild changed, counted past every change before it.
    pub changes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Standing {
    UpToDate,
    Running,
    /// Waiting for the feature that owns what the list copies to tell it all again.
    Waiting {
        owner: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum StartedBy {
    Nobody,
    Automatically,
    Operator { account: String },
}

impl ListRebuildDTO {
    /// The message that tells it, at the moment given.
    pub fn message(&self, now: OffsetDateTime) -> Message {
        Message::opening(
            RoutingKey::parse(CHANGED).expect("the routing key of a list rebuild changed is plain"),
            serde_json::to_value(self).expect("a list rebuild is always written"),
            now,
        )
    }

    /// Whether the rebuild runs or waits.
    pub fn is_running(&self) -> bool {
        self.standing != Standing::UpToDate
    }
}

/// The rebuild a message tells of.
pub fn list_rebuild_in(message: &Message) -> Result<ListRebuildDTO, Unshaped> {
    message.payload_as()
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use time::macros::datetime;

    use super::*;

    fn running() -> ListRebuildDTO {
        ListRebuildDTO {
            list: "scene-catalog".to_owned(),
            listeners: vec!["catalogue-scene".to_owned()],
            feature: "scenes".to_owned(),
            shape_kept: Some(3),
            shape_wanted: 4,
            standing: Standing::Running,
            started_at: Some(datetime!(2026-12-30 10:02 UTC)),
            started_by: StartedBy::Automatically,
            finished_at: None,
            moved_at: Some(datetime!(2026-12-30 10:05 UTC)),
            done: 41_200,
            about: 120_000,
            failed: vec!["scene_1".to_owned()],
            failures: 1,
            changes: 7,
        }
    }

    #[test]
    fn a_list_rebuild_comes_back_from_its_message_whole() {
        // given: a rebuild running
        let rebuild = running();

        // when: it is told and read back
        let message = rebuild.message(datetime!(2026-12-30 10:06 UTC));
        let read = crate::list_rebuild_in(&message).expect("the message tells a rebuild");

        // then: it is told on its routing key, and read back as it was
        assert_eq!(message.routing.to_string(), CHANGED);
        assert_eq!(read, rebuild);
    }

    #[test]
    fn who_started_it_and_how_it_stands_are_told_by_their_kind() {
        // given: a rebuild an operator started, waiting for a restatement
        let rebuild = ListRebuildDTO {
            standing: Standing::Waiting {
                owner: "projects".to_owned(),
            },
            started_by: StartedBy::Operator {
                account: "account_1".to_owned(),
            },
            ..running()
        };

        // when: it is written
        let written = serde_json::to_value(&rebuild).expect("a list rebuild is written");

        // then: both say their kind
        assert_eq!(
            written["standing"],
            json!({ "kind": "waiting", "owner": "projects" })
        );
        assert_eq!(
            written["started_by"],
            json!({ "kind": "operator", "account": "account_1" })
        );
    }

    #[test]
    fn only_a_rebuild_up_to_date_is_not_running() {
        // expect: running and waiting count as running
        assert!(running().is_running());
        assert!(
            ListRebuildDTO {
                standing: Standing::Waiting {
                    owner: "projects".to_owned()
                },
                ..running()
            }
            .is_running()
        );
        // and: up to date does not
        assert!(
            !ListRebuildDTO {
                standing: Standing::UpToDate,
                ..running()
            }
            .is_running()
        );
    }
}
