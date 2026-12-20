use leptos::prelude::*;

use crate::boards::carrying;
use crate::boards::carrying::CARD;
use crate::boards::model::{Board, Placement, PositionedIdea, Size, Spot};
use crate::boards::service;
use crate::boards::service::Reshaping;
use crate::boards::viewport::Viewport;
use crate::ideas::followed::FollowedIdeas;
use crate::ideas::model::{Idea, IdeaId};
use crate::ideas::service as ideas;
use crate::ideas::working;
use crate::ideas::working::Ideas;
use crate::projects::model::ProjectId;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::problem::Refused;
use crate::shared::networking::working_copy;
use crate::shared::networking::working_copy::{Versioned, WorkingCopy};
use boards_contract::BoardEventDTO;

const STEP: i64 = 40;
const COLUMNS: i64 = 3;

#[derive(Clone, Debug, PartialEq)]
enum Intent {
    Pin {
        idea: IdeaId,
        at: Placement,
    },
    Reshape {
        idea: IdeaId,
        to: Option<Spot>,
        size: Option<Size>,
    },
    Unpin {
        idea: IdeaId,
    },
}

/// The board of a project as the author works on it: the ideas pinned on it, each where it lies,
/// and the project's ideas not pinned yet, waiting beside it.
/// Built once, it reads the board and follows it live, follows the project's ideas, and reads
/// them again where the board pins one not known yet.
#[derive(Clone, Copy)]
pub struct OpenBoard {
    problem: Refused,
    board: Memo<Option<Board>>,
    pool: FollowedIdeas,
    working: WorkingCopy<Board, Intent>,
    capturing: Action<(String, Placement), ()>,
}

impl OpenBoard {
    pub fn of_project(project: &ProjectId) -> Self {
        let problem = Refused::new();
        let failed = move |failure| problem.tell(failure);
        let working = crate::boards::open_board::working_on(project.clone(), failed);
        let board = Memo::new(move |_| working.shown());
        let pool = FollowedIdeas::follow(project, failed);
        let project = StoredValue::new(project.clone());

        let open = Self {
            problem,
            board,
            pool,
            working,
            capturing: Action::new_local(move |(title, at): &(String, Placement)| {
                let (project, title, at) = (project.get_value(), title.clone(), *at);

                async move {
                    if board.get_untracked().is_none() {
                        return;
                    }

                    let caught = match ideas::capture(&project, &title).await {
                        Ok(caught) => caught,
                        Err(failure) => return problem.tell(failure),
                    };
                    let idea = caught.id.clone();
                    pool.copies().take_in(idea.clone(), caught);

                    working.intend(Intent::Pin { idea, at });
                }
            }),
        };
        working.read_again();
        working.following(
            "boards",
            |held| ("board", held.id.to_string()),
            |held: Board, event: BoardEventDTO| held.taken_in(event),
        );
        open.read_the_pool_again_for_ideas_not_known();

        open
    }

    /// Reads the project's ideas again where the board pins one they do not hold yet,
    /// once for each version of the board.
    fn read_the_pool_again_for_ideas_not_known(self) {
        let (working, pool) = (self.working, self.pool);
        let listed_again_at = StoredValue::new(None::<u64>);
        Effect::new(move || {
            let Some(version) = working.confirmed().map(|held| held.version) else {
                return;
            };
            let unknown = pool.is_read()
                && working.confirmed_untracked().is_some_and(|open| {
                    open.ideas
                        .iter()
                        .any(|pinned| !pool.copies().is_listed(&pinned.idea))
                });
            if unknown && listed_again_at.get_value() != Some(version) {
                listed_again_at.set_value(Some(version));
                pool.read_again();
            }
        });
    }

    pub fn ready(self) -> bool {
        self.board.get().is_some()
    }

    /// What failed on the board, shown until it is dismissed.
    pub fn problem(self) -> Refused {
        self.problem
    }

    pub fn pinned(self) -> Vec<(Idea, Placement)> {
        let pool = self.in_pool();

        self.board
            .with(|open| crate::boards::open_board::pinned_among(open.as_ref(), &pool))
    }

    pub fn unpinned(self) -> Vec<Idea> {
        let pool = self.in_pool();

        self.board
            .with(|open| crate::boards::open_board::unpinned_among(open.as_ref(), pool))
    }

    pub fn capture(self, title: String, at: Placement) {
        self.capturing.dispatch((title, at));
    }

    pub fn pin(self, idea: IdeaId, seen: Viewport) {
        let at = Placement {
            spot: next_spot(self.board.get_untracked().as_ref(), seen),
            size: CARD,
        };

        self.working.intend(Intent::Pin { idea, at });
    }

    pub fn reshape(self, idea: IdeaId, to: Option<Spot>, size: Option<Size>) {
        self.working.intend(Intent::Reshape { idea, to, size });
    }

    pub fn unpin(self, idea: IdeaId) {
        self.working.intend(Intent::Unpin { idea });
    }

    pub fn retitle(self, idea: IdeaId, title: String) {
        self.pool
            .copies()
            .intend(&idea, working::Intent::Retitle { title });
    }

    /// The project's ideas as the board works on them.
    /// An inspector docked beside the board shares them.
    pub fn ideas(self) -> Ideas {
        self.pool.copies()
    }

    fn in_pool(self) -> Vec<Idea> {
        self.pool.copies().shown()
    }
}

/// The board as its working copy holds it, read and changed in the project.
fn working_on(
    project: ProjectId,
    failed: impl Fn(ApiError) + 'static,
) -> WorkingCopy<Board, Intent> {
    let reading = project.clone();

    WorkingCopy::new(
        move |on: Board, intent: Intent| {
            let project = project.clone();

            async move { intent.made_on(&on, &project).await }
        },
        move || {
            let project = reading.clone();

            async move { service::open(&project).await }
        },
        failed,
    )
}

/// The ideas pinned on the board, each where it lies; one not in the pool is not drawn.
fn pinned_among(board: Option<&Board>, pool: &[Idea]) -> Vec<(Idea, Placement)> {
    board
        .map(|open| {
            open.ideas
                .iter()
                .filter_map(|held| drawn(held, pool))
                .collect()
        })
        .unwrap_or_default()
}

/// The ideas of the pool not pinned on the board; none while the board is not open yet.
fn unpinned_among(board: Option<&Board>, pool: Vec<Idea>) -> Vec<Idea> {
    let Some(held) = board else {
        return Vec::new();
    };

    pool.into_iter()
        .filter(|idea| !held.holds(&idea.id))
        .collect()
}

fn drawn(held: &PositionedIdea, pool: &[Idea]) -> Option<(Idea, Placement)> {
    pool.iter().find(|idea| idea.id == held.idea).map(|idea| {
        (
            idea.clone(),
            Placement {
                spot: held.spot,
                size: held.size,
            },
        )
    })
}

impl Versioned for Board {
    fn version(&self) -> u64 {
        self.version
    }
}

impl working_copy::Intent<Board> for Intent {
    fn lay_over(&self, open: &mut Board) {
        match self {
            Self::Pin { idea, at } => {
                if !open.holds(idea) {
                    open.ideas.push(PositionedIdea {
                        idea: idea.clone(),
                        spot: at.spot,
                        size: at.size,
                    });
                }
            }
            Self::Reshape { idea, to, size } => {
                let Some(nth) = open.ideas.iter().position(|held| &held.idea == idea) else {
                    return;
                };
                let held = &mut open.ideas[nth];

                if let Some(to) = to {
                    held.spot = *to;
                }

                if let Some(size) = size {
                    held.size = *size;
                }

                if to.is_some() {
                    let raised = open.ideas.remove(nth);
                    open.ideas.push(raised);
                }
            }
            Self::Unpin { idea } => open.ideas.retain(|held| &held.idea != idea),
        }
    }

    fn merged_after(&self, earlier: &Self) -> Option<Self> {
        match (self, earlier) {
            (
                Self::Reshape { idea, to, size },
                Self::Reshape {
                    idea: before,
                    to: earlier_to,
                    size: earlier_size,
                },
            ) => (idea == before).then(|| Self::Reshape {
                idea: idea.clone(),
                to: to.or(*earlier_to),
                size: size.or(*earlier_size),
            }),
            _ => None,
        }
    }
}

impl Intent {
    async fn made_on(&self, on: &Board, project: &ProjectId) -> Result<Board, ApiError> {
        match self {
            Self::Pin { idea, at } => service::pin(&on.id, idea, *at, on.version).await,
            Self::Reshape { idea, to, size } => {
                service::reshape(Reshaping {
                    board: &on.id,
                    idea,
                    to: *to,
                    size: *size,
                    on: on.version,
                })
                .await
            }
            Self::Unpin { idea } => {
                service::unpin(&on.id, idea, on.version).await?;
                service::open(project).await
            }
        }
    }
}

fn next_spot(board: Option<&Board>, seen: Viewport) -> Spot {
    let taken = board
        .map(|open| open.ideas.iter().map(|held| held.spot).collect::<Vec<_>>())
        .unwrap_or_default();
    let from = seen.on_board(Spot { x: 0, y: 0 });
    let mut nth = 0;

    while taken.contains(&slot(nth, from)) {
        nth += 1;
    }

    slot(nth, from)
}

fn slot(nth: i64, from: Spot) -> Spot {
    carrying::snapped(Spot {
        x: from.x + STEP + (nth % COLUMNS) * (STEP * 5),
        y: from.y + STEP + (nth / COLUMNS) * (STEP * 3),
    })
}
