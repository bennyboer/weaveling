use serde::{Deserialize, Serialize};

/// What is blocked, written as its kind beside its id; the instance, being one, has none.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", content = "id", rename_all = "kebab-case")]
pub enum BlockedSubjectDTO {
    Project(String),
    Instance,
}

/// What it is blocked from.
/// Inviting covers both an invitation into a project and whatever the project shares;
/// mailing covers every mail someone did not ask for themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum BlockedFromDTO {
    Inviting,
    Mailing,
}

/// Asks to block something from something, for the account signed in.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct BlockRequest {
    pub subject: BlockedSubjectDTO,
    pub from: BlockedFromDTO,
}

/// What a block keeps out, as listed: its kind beside its id, and its name as last heard of, where it was.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ListedSubjectDTO {
    Project {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    Instance,
}

/// Something the account blocks from something, which it can allow again by the id.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct BlockDTO {
    pub id: String,
    pub subject: ListedSubjectDTO,
    pub from: BlockedFromDTO,
}

/// The blocks of the account signed in.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct BlocksDTO {
    pub blocks: Vec<BlockDTO>,
}

pub const BLOCKED: &str = "block.blocked";
pub const LIFTED: &str = "block.lifted";
pub const FORGOTTEN: &str = "block.forgotten";
pub const EVERY_BLOCK: &str = "block.#";

/// Who blocks, written as its kind beside its id: an account's id, or the digest of an address.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "kind", content = "id", rename_all = "kebab-case")]
pub enum BlockedByDTO {
    Account(String),
    Address(String),
}

/// What happened to a block, as it is published.
/// The block's id and its version stand in the envelope, so a copy kept elsewhere
/// settles a block lifted and made again by the newest version.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "name")]
pub enum BlockEventDTO {
    /// Blocked anew, or again after it was lifted.
    #[serde(rename = "BLOCKED")]
    Blocked {
        by: BlockedByDTO,
        subject: BlockedSubjectDTO,
        from: BlockedFromDTO,
    },
    /// Allowed again; it may be blocked again later.
    #[serde(rename = "LIFTED")]
    Lifted,
    /// Gone for good, with whoever blocked: a copy is to let go of it,
    /// and nothing told of it later is to bring it back.
    #[serde(rename = "FORGOTTEN")]
    Forgotten,
}

/// Asks for a link to what an address blocks, mailed to that address in the language told, as its tag.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct AddressLinkRequest {
    pub email: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

/// The token from the link mailed to an address, as `?token=`.
/// It stands for the address, so the address itself is never sent.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct AddressTokenRequest {
    pub token: String,
}

pub mod refused {
    /// Only an account signed in blocks, lifts its blocks and lists them.
    pub const FOR_ACCOUNTS: &str = "blocks-for-accounts";
    /// What was given as an address is none.
    pub const EMAIL_INVALID: &str = "blocks-email-invalid";
    /// A link was asked for the address too often lately.
    pub const TRIES_HELD_BACK: &str = "blocks-tries-held-back";
    /// What was asked makes no sense to block: a project from mailing, or the instance from inviting.
    pub const NOT_BLOCKABLE: &str = "blocks-not-blockable";

    pub const EVERY: [&str; 4] = [FOR_ACCOUNTS, EMAIL_INVALID, TRIES_HELD_BACK, NOT_BLOCKABLE];
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_listed_block_names_its_subject_beside_its_kind_and_id_where_known() {
        // given: a block of the loom, named, and one of a project not named
        let named = BlockDTO {
            id: "block_1".to_owned(),
            subject: ListedSubjectDTO::Project {
                id: "project_loom".to_owned(),
                name: Some("The Loom".to_owned()),
            },
            from: BlockedFromDTO::Inviting,
        };
        let unnamed = BlockDTO {
            subject: ListedSubjectDTO::Project {
                id: "project_2".to_owned(),
                name: None,
            },
            ..named.clone()
        };

        // expect: the name stands beside the kind and the id, and is left out where unknown
        assert_eq!(
            serde_json::to_value(&named).expect("a block writes"),
            json!({
                "id": "block_1",
                "subject": { "kind": "project", "id": "project_loom", "name": "The Loom" },
                "from": "inviting",
            })
        );
        assert_eq!(
            serde_json::to_value(&unnamed).expect("a block writes")["subject"],
            json!({ "kind": "project", "id": "project_2" })
        );
    }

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

    #[test]
    fn the_instance_blocked_from_mailing_is_written_by_its_kind_alone_and_read_back() {
        // given: the instance blocked from mailing, as asked and as listed
        let asked = BlockRequest {
            subject: BlockedSubjectDTO::Instance,
            from: BlockedFromDTO::Mailing,
        };
        let listed = BlockDTO {
            id: "block_1".to_owned(),
            subject: ListedSubjectDTO::Instance,
            from: BlockedFromDTO::Mailing,
        };

        // when: each is written
        let written = (
            serde_json::to_value(&asked).expect("a request writes"),
            serde_json::to_value(&listed).expect("a block writes"),
        );

        // then: the instance has no id, and the purpose is named
        assert_eq!(
            written,
            (
                json!({ "subject": { "kind": "instance" }, "from": "mailing" }),
                json!({ "id": "block_1", "subject": { "kind": "instance" }, "from": "mailing" }),
            )
        );
        // and: each reads back as it was
        assert_eq!(
            serde_json::from_value::<BlockRequest>(written.0).ok(),
            Some(asked)
        );
        assert_eq!(
            serde_json::from_value::<BlockDTO>(written.1).ok(),
            Some(listed)
        );
    }
}
