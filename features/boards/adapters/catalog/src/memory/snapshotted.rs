use boards_core::{BoardId, BoardSummary, IdeaLink, ProjectLink};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Snapshotted, Unreadable};

use super::{InMemoryBoardCatalog, Listed, Pins};

#[derive(Serialize, Deserialize)]
struct Written {
    boards: Vec<WrittenBoard>,
    pins: Vec<WrittenPins>,
}

#[derive(Serialize, Deserialize)]
struct WrittenBoard {
    id: String,
    project: String,
}

#[derive(Serialize, Deserialize)]
struct WrittenPins {
    board: String,
    ideas: Vec<String>,
}

/// Every board listed with its project, and the ideas each board holds in their order.
impl Snapshotted for InMemoryBoardCatalog {
    fn held(&self) -> Value {
        let mut boards: Vec<WrittenBoard> = self
            .read()
            .values()
            .map(|summary| WrittenBoard {
                id: summary.id.to_string(),
                project: summary.project.as_str().to_owned(),
            })
            .collect();
        boards.sort_by(|one, other| one.id.cmp(&other.id));
        let mut pins: Vec<WrittenPins> = self
            .read_pins()
            .by_board
            .iter()
            .map(|(board, ideas)| WrittenPins {
                board: board.to_string(),
                ideas: ideas.iter().map(|idea| idea.as_str().to_owned()).collect(),
            })
            .collect();
        pins.sort_by(|one, other| one.board.cmp(&other.board));

        snapshots::written(&Written { boards, pins })
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Written = snapshots::read(held)?;
        let mut listed = Listed::new();
        for each in written.boards {
            let id = board_in(&each.id)?;
            listed.insert(
                id,
                BoardSummary {
                    id,
                    project: ProjectLink::from(each.project),
                },
            );
        }
        let mut pins = Pins::default();
        for each in written.pins {
            let board = board_in(&each.board)?;
            let ideas: Vec<IdeaLink> = each.ideas.into_iter().map(IdeaLink::from).collect();
            for idea in &ideas {
                pins.by_idea.entry(idea.clone()).or_default().insert(board);
            }
            pins.by_board.insert(board, ideas);
        }
        let mut into_listed = self.write();
        let mut into_pins = self.write_pins();
        *into_listed = listed;
        *into_pins = pins;

        Ok(())
    }
}

fn board_in(raw: &str) -> Result<BoardId, Unreadable> {
    raw.parse().map_err(|invalid| Unreadable {
        why: format!("{raw} is no board id: {invalid}"),
    })
}
