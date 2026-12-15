use blocks_contract::{
    BlockRequest, BlockedFromDTO, BlockedSubjectDTO, BlocksDTO, ListedSubjectDTO,
};
use gloo_net::http::Request;

use crate::http;
use crate::http::ApiError;

const BLOCKS: &str = "/api/blocks";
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
