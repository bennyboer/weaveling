use std::sync::Arc;

use access::{AccessAuthorizer, KeepsAccess};
use authorizing::{AccessWatch, Act, Authorizer, Verdict};
use belongings::Belongings;
use clock::Clock;
use eventsourcing::{Agent, EventStore, ServiceError, Standing, Version};
use projects_support::{KeepsProjects, KnownProjects};
use registry::Registry;
use time::OffsetDateTime;
use tombstones::Tombstones;
use transactions::{Transaction, Transactions};

use crate::board::{Board, BoardCommand, BoardError, BoardEvent, IdeaLink, ProjectLink};
use crate::catalog::{BoardCatalog, BoardSummary};
use crate::error::BoardsError;
use crate::id::BoardId;
use crate::service::{self, BoardService, Open};
use crate::size::Size;
use crate::spot::Spot;

/// What boards keeps of its own: its events, its list, its claims, and the transactions they are written in.
pub struct BoardStores {
    pub store: Arc<dyn EventStore<BoardEvent>>,
    pub transactions: Arc<dyn Transactions>,
    pub catalog: Arc<dyn BoardCatalog>,
    pub tombstones: Arc<dyn Tombstones>,
    pub registry: Arc<dyn Registry>,
}

/// What boards keeps from other features' messages: what the ideas belong to, which projects were deleted, and access.
pub struct Remembered {
    pub belongings: Arc<dyn Belongings>,
    pub projects: Arc<dyn KnownProjects>,
    pub access: AccessAuthorizer,
}

#[derive(Clone)]
pub struct BoardsCore {
    clock: Arc<dyn Clock>,
    service: BoardService,
    transactions: Arc<dyn Transactions>,
    catalog: Arc<dyn BoardCatalog>,
    tombstones: Arc<dyn Tombstones>,
    belongings: Arc<dyn Belongings>,
    projects: Arc<dyn KnownProjects>,
    access: AccessAuthorizer,
    authorizer: Arc<dyn Authorizer>,
}

const IDEA: &str = "idea";
const PROJECT: &str = "project";

impl BoardsCore {
    pub fn new(
        stores: BoardStores,
        remembered: Remembered,
        authorizer: Arc<dyn Authorizer>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let BoardStores {
            store,
            transactions,
            catalog,
            tombstones,
            registry,
        } = stores;
        let Remembered {
            belongings,
            projects,
            access,
        } = remembered;

        Self {
            service: BoardService::new(store, registry, clock.clone()),
            transactions,
            clock,
            catalog,
            tombstones,
            belongings,
            projects,
            access,
            authorizer,
        }
    }

    pub async fn open(&self, project: &str, agent: &Agent) -> Result<Open, BoardsError> {
        let project = ProjectLink::from(project);
        self.assert_may(None, agent, Act::Read, &project, || {
            BoardsError::ProjectNotThere
        })
        .await?;
        let id = transactions::retrying!(&*self.transactions, |transaction| {
            self.assert_project_still_there(transaction, &project)
                .await?;
            self.service.claim(transaction, &project, agent).await
        })?;

        Ok(Open {
            id,
            standing: self.service.latest(None, &id).await?,
        })
    }

    pub async fn read(&self, board: &str, agent: &Agent) -> Result<Standing<Board>, BoardsError> {
        let board: BoardId = board.parse()?;
        let standing = self.service.latest(None, &board).await?;
        self.assert_may(None, agent, Act::Read, standing.state.project(), || {
            service::not_found(&board)
        })
        .await?;

        Ok(standing)
    }

    pub async fn watch_access(&self, board: &str) -> Result<AccessWatch, BoardsError> {
        let board: BoardId = board.parse()?;
        let standing = self.service.latest(None, &board).await?;

        Ok(self
            .authorizer
            .watch_access(standing.state.project().as_str()))
    }

    pub async fn pin(
        &self,
        board: &str,
        idea: IdeaLink,
        at: Spot,
        size: Size,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Standing<Board>, BoardsError> {
        let board: BoardId = board.parse()?;
        let project = self.writable_project(&board, agent).await?;
        self.assert_idea_of_no_other_project(&idea, &project)
            .await?;

        self.carry_out(
            &board,
            BoardCommand::Pin { idea, at, size },
            expected,
            agent,
        )
        .await
    }

    pub async fn reshape(
        &self,
        board: &str,
        idea: IdeaLink,
        to: Option<Spot>,
        size: Option<Size>,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Standing<Board>, BoardsError> {
        self.write(
            board,
            BoardCommand::Reshape { idea, to, size },
            expected,
            agent,
        )
        .await
    }

    pub async fn unpin(
        &self,
        board: &str,
        idea: IdeaLink,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Standing<Board>, BoardsError> {
        self.write(board, BoardCommand::Unpin { idea }, expected, agent)
            .await
    }

    pub async fn catalogue(
        &self,
        within: Option<&mut Transaction>,
        board: &BoardId,
    ) -> Result<(), BoardsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            let standing = self.service.latest(Some(&mut *transaction), board).await?;
            if standing.state.is_discarded() {
                self.catalog
                    .forget(transaction, board, self.clock.now())
                    .await?;
            } else {
                self.catalog
                    .remember(transaction, &BoardSummary::of(*board, &standing.state))
                    .await?;
            }

            Ok(())
        })
    }

    pub async fn index_pins(
        &self,
        within: Option<&mut Transaction>,
        board: &BoardId,
    ) -> Result<(), BoardsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            let standing = self.service.latest(Some(&mut *transaction), board).await?;
            let holding: Vec<IdeaLink> = if standing.state.is_discarded() {
                Vec::new()
            } else {
                pinned(&standing.state)
            };
            self.catalog.holds(transaction, *board, &holding).await?;

            Ok(())
        })
    }

    /// The ids of every board recorded, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn board_ids_after(
        &self,
        after: Option<&str>,
        at_most: u64,
    ) -> Result<Vec<BoardId>, BoardsError> {
        let after: Option<BoardId> = after.map(str::parse).transpose()?;

        self.service.ids_after(after.as_ref(), at_most).await
    }

    /// The ids of every board catalogued, after `after`, in the order of their ids' bytes, for a rebuild.
    pub async fn catalogued_ids_after(
        &self,
        after: Option<&str>,
        at_most: usize,
    ) -> Result<Vec<BoardId>, BoardsError> {
        let after = after.map(str::parse).transpose()?;

        Ok(self.catalog.ids_after(after, at_most).await?)
    }

    /// How many boards are catalogued, for a rebuild to tell how far it is.
    pub async fn catalogued_count(&self) -> Result<u64, BoardsError> {
        Ok(self.catalog.count().await?)
    }

    /// Catalogues a board again from its stream, with the ideas it holds, for a rebuild.
    /// A board whose stream is gone is forgotten.
    pub async fn recatalogue(&self, board: &str) -> Result<(), BoardsError> {
        let id: BoardId = board.parse()?;
        let recorded = self.service.latest_if_any(&id).await?.is_some();

        transactions::retrying!(&*self.transactions, |transaction| {
            if recorded {
                self.catalogue(Some(&mut *transaction), &id).await?;
                self.index_pins(Some(transaction), &id).await?;
            } else {
                self.catalog
                    .forget(transaction, &id, self.clock.now())
                    .await?;
            }

            Ok::<_, BoardsError>(())
        })
    }

    pub async fn lay_tombstone(
        &self,
        within: Option<&mut Transaction>,
        idea: &str,
        at: OffsetDateTime,
    ) -> Result<(), BoardsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.catalog
                .lay_tombstone(transaction, &IdeaLink::from(idea), at)
                .await?;
            self.belongings.forget(transaction, IDEA, idea, at).await?;

            Ok(())
        })
    }

    pub async fn let_go_everywhere(
        &self,
        within: Option<&mut Transaction>,
        idea: &str,
    ) -> Result<(), BoardsError> {
        let gone = IdeaLink::from(idea);

        transactions::joining!(&*self.transactions, within, |transaction| {
            for board in self.catalog.boards_holding(transaction, &gone).await? {
                self.let_go(transaction, board, &gone).await?;
            }

            Ok(())
        })
    }

    pub async fn let_go_of_the_gone(
        &self,
        within: Option<&mut Transaction>,
        board: &BoardId,
    ) -> Result<(), BoardsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            let still_pinned = pinned(
                &self
                    .service
                    .latest(Some(&mut *transaction), board)
                    .await?
                    .state,
            );
            let Some(gone) = self
                .catalog
                .held_though_tombstoned(transaction, *board)
                .await?
                .into_iter()
                .find(|idea| still_pinned.contains(idea))
            else {
                return Ok(());
            };
            self.let_go(transaction, *board, &gone).await?;

            Ok(())
        })
    }

    pub async fn sweep(&self, project: &str) -> Result<(), BoardsError> {
        let Some(board) = self.service.board_of(&ProjectLink::from(project)).await? else {
            return Ok(());
        };

        self.discard_as_the_system(&board).await
    }

    async fn discard_as_the_system(&self, board: &BoardId) -> Result<(), BoardsError> {
        let Some(standing) = self.service.latest_if_any(board).await? else {
            return Ok(());
        };
        self.assert_may(
            None,
            &Agent::System,
            Act::Write,
            standing.state.project(),
            || service::not_found(board),
        )
        .await?;
        let discarded = transactions::retrying!(&*self.transactions, |transaction| {
            self.service
                .carry_out_if_any(transaction, board, BoardCommand::Discard, &Agent::System)
                .await
        });

        match discarded {
            Err(BoardsError::Events(ServiceError::Refused(BoardError::Discarded))) => Ok(()),
            carried_out => carried_out,
        }
    }

    /// Forgets whole the boards discarded before the time given, at most `at_most` of them,
    /// their events, the mark of when they ended and their project's key. Tells how many it looked at.
    pub async fn forget_ended_boards(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, BoardsError> {
        let due = self.service.ended_before(before, at_most).await?;
        for board in &due {
            transactions::retrying!(&*self.transactions, |transaction| {
                self.service
                    .forget_if_ended_before(transaction, *board, before)
                    .await?;

                Ok::<_, BoardsError>(())
            })?;
        }

        Ok(u64::try_from(due.len()).unwrap_or(u64::MAX))
    }

    pub async fn forget_tombstones_laid_before(
        &self,
        before: OffsetDateTime,
        at_most: u64,
    ) -> Result<u64, BoardsError> {
        transactions::retrying!(&*self.transactions, |transaction| {
            let forgotten = self
                .tombstones
                .forget_laid_before(transaction, before, at_most)
                .await?;
            let access = self
                .access
                .forget_tombstones_laid_before(transaction, before, at_most)
                .await?;

            Ok(forgotten + access)
        })
    }

    async fn let_go(
        &self,
        transaction: &mut Transaction,
        board: BoardId,
        gone: &IdeaLink,
    ) -> Result<(), BoardsError> {
        let standing = self.service.latest(Some(&mut *transaction), &board).await?;
        self.assert_may(
            Some(&mut *transaction),
            &Agent::System,
            Act::Write,
            standing.state.project(),
            || service::not_found(&board),
        )
        .await?;
        match self
            .service
            .carry_out(
                transaction,
                &board,
                BoardCommand::Unpin { idea: gone.clone() },
                None,
                &Agent::System,
            )
            .await
        {
            Ok(_)
            | Err(BoardsError::Events(ServiceError::Refused(
                BoardError::NotPinned | BoardError::Discarded,
            ))) => Ok(()),
            Err(refused) => Err(refused),
        }
    }

    async fn write(
        &self,
        board: &str,
        command: BoardCommand,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Standing<Board>, BoardsError> {
        let board: BoardId = board.parse()?;
        self.assert_may_write(&board, agent).await?;

        self.carry_out(&board, command, expected, agent).await
    }

    async fn carry_out(
        &self,
        board: &BoardId,
        command: BoardCommand,
        expected: Option<Version>,
        agent: &Agent,
    ) -> Result<Standing<Board>, BoardsError> {
        transactions::retrying!(
            &*self.transactions,
            eventsourcing::tries_for(expected),
            |transaction| {
                self.service
                    .carry_out(transaction, board, command.clone(), expected, agent)
                    .await
            }
        )?;

        self.service.latest(None, board).await
    }

    /// Refuses a project that has a tombstone, as it was deleted.
    async fn assert_project_still_there(
        &self,
        transaction: &mut Transaction,
        project: &ProjectLink,
    ) -> Result<(), BoardsError> {
        if self
            .projects
            .is_deleted(Some(&mut *transaction), project.as_str())
            .await?
        {
            return Err(BoardsError::ProjectNotThere);
        }

        Ok(())
    }

    /// Refuses an idea known to belong to another project than the one given.
    async fn assert_idea_of_no_other_project(
        &self,
        idea: &IdeaLink,
        project: &ProjectLink,
    ) -> Result<(), BoardsError> {
        if self
            .belongings
            .owner_of(IDEA, idea.as_str(), PROJECT)
            .await?
            .is_some_and(|known| known != project.as_str())
        {
            return Err(BoardsError::IdeaNotThere);
        }

        Ok(())
    }

    /// Refuses unless the agent may write on the board.
    async fn assert_may_write(&self, board: &BoardId, agent: &Agent) -> Result<(), BoardsError> {
        self.writable_project(board, agent).await?;

        Ok(())
    }

    /// The project of a board the agent may write on.
    async fn writable_project(
        &self,
        board: &BoardId,
        agent: &Agent,
    ) -> Result<ProjectLink, BoardsError> {
        let standing = self.service.latest(None, board).await?;
        let project = standing.state.project().clone();

        self.assert_may(None, agent, Act::Write, &project, || {
            service::not_found(board)
        })
        .await?;

        Ok(project)
    }

    /// Refuses unless the agent may act on the project: a reader who may not is no author,
    /// and to anyone else it is refused as `otherwise` says.
    async fn assert_may(
        &self,
        within: Option<&mut Transaction>,
        agent: &Agent,
        act: Act,
        project: &ProjectLink,
        otherwise: impl FnOnce() -> BoardsError,
    ) -> Result<(), BoardsError> {
        match self
            .authorizer
            .verdict(within, agent, act, project.as_str())
            .await?
        {
            Verdict::Allowed => Ok(()),
            Verdict::ReadOnly => Err(BoardsError::NotAnAuthor),
            Verdict::NotThere => Err(otherwise()),
        }
    }
}

/// The stored roles decide who may see and change the project's boards.
impl KeepsAccess for BoardsCore {
    type Refused = BoardsError;

    fn kept_access(&self) -> &AccessAuthorizer {
        &self.access
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }

    fn clock(&self) -> &dyn Clock {
        &*self.clock
    }
}

impl KeepsProjects for BoardsCore {
    type Refused = BoardsError;

    fn kept_projects(&self) -> &dyn KnownProjects {
        &*self.projects
    }

    fn transactions(&self) -> &dyn Transactions {
        &*self.transactions
    }

    fn clock(&self) -> &dyn Clock {
        &*self.clock
    }
}

fn pinned(board: &Board) -> Vec<IdeaLink> {
    board
        .ideas()
        .into_iter()
        .map(|positioned| positioned.idea)
        .collect()
}

#[async_trait::async_trait]
impl ideas_support::HearsIdeaProjects for BoardsCore {
    type Refused = BoardsError;

    /// Stores which project an idea belongs to, so that no board of another project can pin it.
    async fn remember_idea_project(
        &self,
        within: Option<&mut Transaction>,
        idea: &str,
        project: &str,
    ) -> Result<(), BoardsError> {
        transactions::joining!(&*self.transactions, within, |transaction| {
            self.belongings
                .remember(transaction, IDEA, idea, PROJECT, project)
                .await?;

            Ok(())
        })
    }
}
