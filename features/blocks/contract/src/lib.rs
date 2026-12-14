use serde::{Deserialize, Serialize};

/// What an account blocks, written as its kind beside its id.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", content = "id", rename_all = "kebab-case")]
pub enum BlockedSubjectDTO {
    Project(String),
}

/// What the account blocks it from.
/// Inviting covers both an invitation into a project and whatever the project shares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum BlockedFromDTO {
    Inviting,
}

/// Asks to block something from something, for the account signed in.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct BlockRequest {
    pub subject: BlockedSubjectDTO,
    pub from: BlockedFromDTO,
}

/// Something the account blocks from something, which it can allow again by the id.
/// What is blocked is named as it was last heard of, where it was.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct BlockDTO {
    pub id: String,
    pub subject: BlockedSubjectDTO,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject_name: Option<String>,
    pub from: BlockedFromDTO,
}

/// The blocks of the account signed in.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct BlocksDTO {
    pub blocks: Vec<BlockDTO>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_block_is_written_as_the_kind_and_id_of_what_is_blocked_and_the_name_of_what_from() {
        // given: a project blocked from inviting
        let asked = BlockRequest {
            subject: BlockedSubjectDTO::Project("project_1".to_owned()),
            from: BlockedFromDTO::Inviting,
        };

        // expect: it is written as kind and id, and the purpose by its name
        assert_eq!(
            serde_json::to_value(&asked).expect("a request writes"),
            json!({ "subject": { "kind": "project", "id": "project_1" }, "from": "inviting" })
        );
    }
}
