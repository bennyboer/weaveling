use blocks_contract::{
    AddressLinkRequest, BlockRequest, BlockedFromDTO, BlockedSubjectDTO, BlocksDTO,
    ListedSubjectDTO,
};
use gloo_net::http::Request;

use crate::http;
use crate::http::ApiError;

const BLOCKS: &str = "/api/blocks";
const ADDRESS: &str = "/api/blocks/address";
const ADDRESS_LINK: &str = "/api/blocks/address/link";
const UNSUBSCRIBE: &str = "/api/blocks/unsubscribe";
const RESUBSCRIBE: &str = "/api/blocks/resubscribe";
const UNSUBSCRIBING: &str = "unsubscribing";
const PROJECT: &str = "project";
const BLOCK: &str = "block";

/// A project the account keeps from inviting it, or from sharing anything with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockedProject {
    pub id: String,
    pub project: String,
    pub name: Option<String>,
}

/// What is blocked, as a page lists it: the projects kept from inviting,
/// and the block of mail from the instance by its id, if there is one.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Blocked {
    pub projects: Vec<BlockedProject>,
    pub mail: Option<String>,
}

/// What the account blocks.
pub async fn blocked() -> Result<Blocked, ApiError> {
    let told: BlocksDTO = http::parsed(http::sent(Request::get(BLOCKS)).await?, BLOCK).await?;

    Ok(crate::blocking::service::blocked_in(told))
}

/// Allows again what a block kept out.
pub async fn allow_again(block: &str) -> Result<(), ApiError> {
    let response = http::sent(Request::delete(&format!("{BLOCKS}/{block}"))).await?;

    http::checked(response, BLOCK).await.map(|_| ())
}

/// Has a link to what the address blocks mailed to it, in the language the page speaks.
/// The answer is the same whatever the address.
pub async fn mail_address_link(email: &str) -> Result<(), ApiError> {
    let asked = AddressLinkRequest {
        email: email.to_owned(),
        language: Some(crate::speech::spoken_here().tag().to_owned()),
    };
    let response = http::sent_with(Request::post(ADDRESS_LINK), &asked).await?;

    http::checked(response, BLOCK).await.map(|_| ())
}

/// What the address the link's token stands for blocks.
pub async fn blocked_for_address(token: &str) -> Result<Blocked, ApiError> {
    let response = http::sent(Request::get(ADDRESS).query([("token", token)])).await?;
    let told: BlocksDTO = http::parsed(response, BLOCK).await?;

    Ok(crate::blocking::service::blocked_in(told))
}

/// Makes the blocks of the address the link's token stands for the account's signed in.
pub async fn hand_address_blocks_over(token: &str) -> Result<(), ApiError> {
    let response =
        http::sent(Request::post(&format!("{ADDRESS}/hand-over")).query([("token", token)]))
            .await?;

    http::checked(response, BLOCK).await.map(|_| ())
}

/// Allows again what a block of the address the link's token stands for kept out.
pub async fn allow_again_for_address(token: &str, block: &str) -> Result<(), ApiError> {
    let response =
        http::sent(Request::delete(&format!("{ADDRESS}/{block}")).query([("token", token)]))
            .await?;

    http::checked(response, BLOCK).await.map(|_| ())
}

/// Stops mail to the address behind the token from an unsubscribe link.
pub async fn unsubscribe(token: &str) -> Result<(), ApiError> {
    crate::blocking::service::sent_link(UNSUBSCRIBE, token).await
}

/// Restarts mail to the address behind the token from an unsubscribe link.
pub async fn resubscribe(token: &str) -> Result<(), ApiError> {
    crate::blocking::service::sent_link(RESUBSCRIBE, token).await
}

async fn sent_link(to: &str, token: &str) -> Result<(), ApiError> {
    http::checked(
        http::sent(Request::post(to).query([("token", token)])).await?,
        UNSUBSCRIBING,
    )
    .await
    .map(|_| ())
}

fn blocked_in(told: BlocksDTO) -> Blocked {
    let mut blocked = Blocked::default();
    for block in told.blocks {
        match (block.subject, block.from) {
            (ListedSubjectDTO::Project { id, name }, BlockedFromDTO::Inviting) => {
                blocked.projects.push(BlockedProject {
                    id: block.id,
                    project: id,
                    name,
                });
            }
            (ListedSubjectDTO::Instance, BlockedFromDTO::Mailing) => blocked.mail = Some(block.id),
            (ListedSubjectDTO::Project { .. }, BlockedFromDTO::Mailing)
            | (ListedSubjectDTO::Instance, BlockedFromDTO::Inviting) => {}
        }
    }

    blocked
}

/// Blocks a project from inviting the account, or from sharing anything with it.
pub async fn block_inviting_by(project: &str) -> Result<(), ApiError> {
    let asked = BlockRequest {
        subject: BlockedSubjectDTO::Project(project.to_owned()),
        from: BlockedFromDTO::Inviting,
    };
    let response = http::sent_with(Request::post(BLOCKS), &asked).await?;

    http::checked(response, PROJECT).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use blocks_contract::BlockDTO;

    use super::*;

    #[test]
    fn projects_blocked_from_inviting_are_read_by_name_beside_the_block_of_mail() {
        // given: two projects blocked from inviting, one named, and mail from the instance blocked
        let told = BlocksDTO {
            blocks: vec![
                BlockDTO {
                    id: "block_1".to_owned(),
                    subject: ListedSubjectDTO::Project {
                        id: "project_1".to_owned(),
                        name: Some("The Loom".to_owned()),
                    },
                    from: BlockedFromDTO::Inviting,
                },
                BlockDTO {
                    id: "block_2".to_owned(),
                    subject: ListedSubjectDTO::Project {
                        id: "project_2".to_owned(),
                        name: None,
                    },
                    from: BlockedFromDTO::Inviting,
                },
                BlockDTO {
                    id: "block_3".to_owned(),
                    subject: ListedSubjectDTO::Instance,
                    from: BlockedFromDTO::Mailing,
                },
            ],
        };

        // expect: each project is read with its id, its project and its name where told, and the mail by its block
        assert_eq!(
            crate::blocking::service::blocked_in(told),
            Blocked {
                projects: vec![
                    BlockedProject {
                        id: "block_1".to_owned(),
                        project: "project_1".to_owned(),
                        name: Some("The Loom".to_owned()),
                    },
                    BlockedProject {
                        id: "block_2".to_owned(),
                        project: "project_2".to_owned(),
                        name: None,
                    },
                ],
                mail: Some("block_3".to_owned()),
            }
        );
    }
}
