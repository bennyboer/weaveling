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
const PROJECT: &str = "project";
const BLOCK: &str = "block";

/// A project the account keeps from inviting it, or from sharing anything with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockedProject {
    pub id: String,
    pub project: String,
    pub name: Option<String>,
}

/// The projects the account keeps from inviting it.
pub async fn blocked_projects() -> Result<Vec<BlockedProject>, ApiError> {
    let told: BlocksDTO = http::parsed(http::sent(Request::get(BLOCKS)).await?, BLOCK).await?;

    Ok(crate::blocking::service::projects_in(told))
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

/// The projects kept from inviting the address the link's token stands for.
pub async fn blocked_for_address(token: &str) -> Result<Vec<BlockedProject>, ApiError> {
    let response = http::sent(Request::get(ADDRESS).query([("token", token)])).await?;
    let told: BlocksDTO = http::parsed(response, BLOCK).await?;

    Ok(crate::blocking::service::projects_in(told))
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

fn projects_in(told: BlocksDTO) -> Vec<BlockedProject> {
    told.blocks
        .into_iter()
        .filter(|block| block.from == BlockedFromDTO::Inviting)
        .map(|block| match block.subject {
            ListedSubjectDTO::Project { id, name } => BlockedProject {
                id: block.id,
                project: id,
                name,
            },
        })
        .collect()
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
    fn a_project_blocked_from_inviting_is_read_with_its_name_or_without() {
        // given: two projects blocked from inviting, one named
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
            ],
        };

        // expect: each is read with its id, its project and its name where told
        assert_eq!(
            crate::blocking::service::projects_in(told),
            vec![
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
            ]
        );
    }
}
