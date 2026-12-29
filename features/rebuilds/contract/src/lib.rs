use serde::{Deserialize, Serialize};

/// How the rebuild of one list stands, for an operator.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct RebuildDTO {
    /// The list, named on its own, such as `scene-catalog`.
    pub list: String,
    pub feature: String,
    pub shape_kept: Option<u32>,
    pub shape_wanted: u32,
    pub standing: RebuildStandingDTO,
    pub started_at: Option<String>,
    pub started_by: RebuildStartedByDTO,
    pub finished_at: Option<String>,
    pub done: u64,
    pub about: u64,
    pub failed: Vec<String>,
    pub failures: u64,
    /// Whether it runs but has not moved on for a while.
    pub stuck: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum RebuildStandingDTO {
    UpToDate,
    Running,
    Waiting { owner: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum RebuildStartedByDTO {
    Nobody,
    Automatically,
    Operator { account: String },
}

/// Every list known, by the feature that keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct RebuildsDTO {
    pub lists: Vec<RebuildDTO>,
}

/// How many lists are rebuilt now, for the status bar.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct RebuildsSummaryDTO {
    pub running: u64,
}

pub mod refused {
    pub const NOT_AN_OPERATOR: &str = "not-an-operator";
    pub const UNKNOWN_LIST: &str = "rebuild-unknown-list";
    pub const ALREADY_RUNNING: &str = "rebuild-already-running";

    pub const EVERY: [&str; 3] = [NOT_AN_OPERATOR, UNKNOWN_LIST, ALREADY_RUNNING];
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn how_a_rebuild_stands_and_who_started_it_are_told_by_their_kind() {
        // given: a rebuild waiting, started by an operator
        let standing = RebuildStandingDTO::Waiting {
            owner: "projects".to_owned(),
        };
        let started_by = RebuildStartedByDTO::Operator {
            account: "account_1".to_owned(),
        };

        // expect: both are written with their kind
        assert_eq!(
            serde_json::to_value(standing).expect("written"),
            json!({ "kind": "waiting", "owner": "projects" })
        );
        assert_eq!(
            serde_json::to_value(started_by).expect("written"),
            json!({ "kind": "operator", "account": "account_1" })
        );
        // and: a list up to date says so
        assert_eq!(
            serde_json::to_value(RebuildStandingDTO::UpToDate).expect("written"),
            json!({ "kind": "up-to-date" })
        );
    }
}
