mod telling;
mod transformer;

pub use telling::TellingFollowers;

use std::error::Error;
use std::fmt::{self, Display, Formatter};
use std::sync::Arc;

use admission::Caller::{Guest, SignedIn};
use admission::{RouteOptions, Routes, TimeLimit};
use async_trait::async_trait;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing;
use axum::{Extension, Json};
use comments_contract::{
    AboutDTO, AskedDTO, ChangeVisibilityRequest, CommentCountDTO, CommentDTO, DraftCommentRequest,
    GiverDTO, ListedGiverDTO, MentionableDTO, MentionableQuery, PendingDTO, PlaceDTO,
    RewriteCommentRequest, SubjectDTO, SubmitDraftsRequest, UnknownKind, VisibilityDTO,
    WatchingDTO, order, refused, seen_by, status,
};
use comments_core::{
    Asked, CommentsCore, CommentsError, InvalidCommentText, Order, Page, ProjectLink, SectionLink,
    Status, Subject, Visibility,
};
use eventsourcing::Agent;
use live::{About, AccessWatch, Broadcaster, Gate, GatedTopic, Topic};
use serde::Deserialize;
use serving::Problem;

struct ReadersGate(CommentsCore);

#[async_trait]
impl Gate for ReadersGate {
    async fn admits(
        &self,
        agent: &Agent,
        project: &str,
    ) -> Result<bool, Box<dyn Error + Send + Sync>> {
        Ok(self.0.may_follow(project, agent).await?)
    }

    async fn watch(&self, project: &str) -> AccessWatch {
        self.0.watch_access(project)
    }
}

/// The changes to the comments given in one project: those everyone following it hears,
/// or those one writer alone hears, of the comments only they see, named as `given_by=` names them.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GivenCommentChanges {
    #[serde(with = "live::as_text")]
    pub project: ProjectLink,
    pub heard_by_writer_alone: Option<String>,
}

impl GivenCommentChanges {
    /// What everyone following `project` hears.
    pub fn in_project(project: ProjectLink) -> Self {
        Self {
            project,
            heard_by_writer_alone: None,
        }
    }

    /// What `writer` alone hears in `project`, of the comments only they see.
    pub fn heard_by(project: ProjectLink, writer: &Agent) -> Self {
        Self {
            project,
            heard_by_writer_alone: Some(transformer::writer_named(writer)),
        }
    }
}

impl Display for GivenCommentChanges {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.project, f)
    }
}

fn given_comments_changes_of(about: &About) -> Option<GivenCommentChanges> {
    about
        .get("project")
        .map(|project| GivenCommentChanges::in_project(ProjectLink::from(project.as_str())))
}

fn heard_by_the_follower_alone(
    followed: &GivenCommentChanges,
    follower: &Agent,
) -> GivenCommentChanges {
    GivenCommentChanges::heard_by(followed.project.clone(), follower)
}

/// Whoever may read a project follows the comments given in it under `comments`, about `{ project }`,
/// and hears beside them of the comments only they see.
pub fn topic(
    comments: CommentsCore,
    broadcaster: Broadcaster<GivenCommentChanges>,
) -> Arc<dyn Topic> {
    Arc::new(
        GatedTopic::new(
            "comments",
            broadcaster,
            given_comments_changes_of,
            Arc::new(ReadersGate(comments)),
        )
        .also_hearing_their_own(heard_by_the_follower_alone),
    )
}

pub fn router(comments: CommentsCore) -> Routes {
    Routes::new()
        .route(
            "/comments",
            routing::post(draft),
            RouteOptions {
                admitted: &[SignedIn, Guest],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/comments/drafts",
            routing::get(drafts_on),
            RouteOptions {
                admitted: &[SignedIn, Guest],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/comments/submitted",
            routing::post(submit_on),
            RouteOptions {
                admitted: &[SignedIn, Guest],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/comments/counts",
            routing::get(counted_on),
            RouteOptions {
                admitted: &[SignedIn, Guest],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/comments/on",
            routing::get(submitted_on),
            RouteOptions {
                admitted: &[SignedIn, Guest],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/comments/pending",
            routing::get(pending),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/comments/givers",
            routing::get(givers_in),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/comments/mentionable",
            routing::get(mentionable_in),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/comments/pieces",
            routing::get(pieces),
            RouteOptions {
                admitted: &[SignedIn, Guest],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/comments/watching",
            routing::get(watching).put(watch).delete(stop_watching),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/comments/watched",
            routing::get(watched_among),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/comments/{comment}",
            routing::delete(delete),
            RouteOptions {
                admitted: &[SignedIn, Guest],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/comments/{comment}/text",
            routing::put(rewrite),
            RouteOptions {
                admitted: &[SignedIn, Guest],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/comments/{comment}/visibility",
            routing::put(visibility_changed),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/comments/{comment}/done",
            routing::put(marked_done).delete(marked_not_done),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/comments/{comment}/restore",
            routing::post(restore),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .route(
            "/comments/{comment}/purge",
            routing::post(purge_now),
            RouteOptions {
                admitted: &[SignedIn],
                limit: TimeLimit::default(),
            },
        )
        .with_state(comments)
}

/// Which comments are asked for, as `AskedDTO` tells it: `project=`, `subjects=`, `places=` and `given_by=`, each narrowing the others;
/// and, if asked, only what lies within a part of the project's work, only what is pending or done,
/// only what is seen by the readers or the members, a page at a time.
#[derive(Deserialize)]
struct AskedFor {
    project: Option<String>,
    subjects: Option<String>,
    places: Option<String>,
    given_by: Option<String>,
    seen_by: Option<String>,
    within: Option<String>,
    status: Option<String>,
    order: Option<String>,
    after: Option<String>,
    limit: Option<usize>,
}

impl AskedFor {
    /// Which comments are asked for: in a project, on some subjects, at some places in them, given by some, each narrowing the others.
    fn asked(&self) -> Result<Asked, Problem> {
        let asked = AskedDTO {
            project: self.project.clone(),
            subjects: subjects_named(self.subjects.as_deref().unwrap_or_default())?,
            places: PlaceDTO::listed(self.places.as_deref().unwrap_or_default()).map_err(
                |UnknownKind(named)| {
                    Problem::rejected(
                        refused::PLACE_UNKNOWN,
                        format!("a place is a scene or a section, never {named}"),
                    )
                },
            )?,
            given_by: GiverDTO::listed(self.given_by.as_deref().unwrap_or_default()).map_err(
                |UnknownKind(named)| {
                    Problem::rejected(
                        refused::GIVER_UNKNOWN,
                        format!("comments are given locally or by an account, never by {named}"),
                    )
                },
            )?,
        };
        if !asked.names_anything() {
            return Err(Problem::rejected(
                refused::PLACE_UNNAMED,
                "comments are asked for in a project, on some subjects, at some places or given by some",
            ));
        }

        if self.within.is_some() && self.project.is_none() {
            return Err(Problem::rejected(
                refused::WITHIN_NO_PROJECT,
                "comments are asked for within a part of a project's work, and the project is named",
            ));
        }

        Ok(Asked {
            seen_by: self.seen_by()?,
            within: self.within.as_deref().map(SectionLink::from),
            ..transformer::asked_of(asked)?
        })
    }

    fn seen_by(&self) -> Result<Option<Visibility>, Problem> {
        match self.seen_by.as_deref() {
            None => Ok(None),
            Some(seen_by::READERS) => Ok(Some(Visibility::Readers)),
            Some(seen_by::MEMBERS) => Ok(Some(Visibility::Members)),
            Some(seen_by::PRIVATE) => Ok(Some(Visibility::Private)),
            Some(unknown) => Err(Problem::rejected(
                refused::SEEN_BY_UNKNOWN,
                format!("comments are seen by the readers or by the members, never by {unknown}"),
            )),
        }
    }

    /// Where what is pending is counted: neither a status nor a page, as it counts what is pending, all of it.
    fn pending_asked(&self) -> Result<Asked, Problem> {
        if self.status.is_some()
            || self.order.is_some()
            || self.after.is_some()
            || self.limit.is_some()
        {
            return Err(Problem::rejected(
                refused::STATUS_UNKNOWN,
                "what is pending is counted whole, neither by status nor a page at a time",
            ));
        }

        self.asked()
    }

    /// Where drafts are asked for or submitted: the places alone, as a draft is neither pending nor done.
    fn drafts_asked(&self) -> Result<Asked, Problem> {
        if self.status.is_some() {
            return Err(Problem::rejected(
                refused::STATUS_UNKNOWN,
                "a draft is neither pending nor done before it is submitted",
            ));
        }

        self.asked()
    }

    /// The page of a listing asked for: oldest first unless asked, after a piece, and at most so many.
    fn page(&self) -> Result<Page, Problem> {
        let order = match self.order.as_deref() {
            None | Some(order::OLDEST) => Order::Oldest,
            Some(order::NEWEST) => Order::Newest,
            Some(unknown) => {
                return Err(Problem::rejected(
                    refused::ORDER_UNKNOWN,
                    format!("comments are listed oldest or newest first, never {unknown}"),
                ));
            }
        };

        Ok(Page {
            order,
            after: self.after.clone(),
            at_most: self.limit,
        })
    }

    fn status(&self) -> Result<Option<Status>, Problem> {
        match self.status.as_deref() {
            None => Ok(None),
            Some(status::PENDING) => Ok(Some(Status::Pending)),
            Some(status::DONE) => Ok(Some(Status::Done)),
            Some(unknown) => Err(Problem::rejected(
                refused::STATUS_UNKNOWN,
                format!("comments are pending or done, never {unknown}"),
            )),
        }
    }
}

/// The subjects named, parted by commas, each as its kind and its id.
fn subjects_named(named: &str) -> Result<Vec<SubjectDTO>, Problem> {
    SubjectDTO::listed(named).map_err(|UnknownKind(named)| {
        Problem::rejected(
            refused::SUBJECT_UNKNOWN,
            format!("comments are given on reading copies, never {named}"),
        )
    })
}

/// The one subject `subject=` names, as watching is asked of one subject at a time.
#[derive(Deserialize)]
struct Watched {
    subject: Option<String>,
}

impl Watched {
    fn subject(&self) -> Result<Subject, Problem> {
        let mut named = crate::subjects_named(self.subject.as_deref().unwrap_or_default())?;
        match (named.pop(), named.is_empty()) {
            (Some(subject), true) => transformer::subject_of(subject),
            _ => Err(Problem::rejected(
                refused::SUBJECT_UNKNOWN,
                "watching is asked of one subject at a time",
            )),
        }
    }
}

async fn watching(
    State(comments): State<CommentsCore>,
    Extension(agent): Extension<Agent>,
    Query(watched): Query<Watched>,
) -> Result<Json<WatchingDTO>, Problem> {
    let watching = comments
        .watching(&watched.subject()?, &agent)
        .await
        .map_err(problem_of)?;

    Ok(Json(WatchingDTO { watching }))
}

/// The subjects you watch among those `subjects=` names, as `subjects=` names them, in the order asked.
async fn watched_among(
    State(comments): State<CommentsCore>,
    Extension(agent): Extension<Agent>,
    Query(asked): Query<OnSubjects>,
) -> Result<Json<Vec<String>>, Problem> {
    let subjects = subjects_named(&asked.subjects)?
        .into_iter()
        .map(transformer::subject_of)
        .collect::<Result<_, _>>()?;
    let watched = comments
        .watched_among(subjects, &agent)
        .await
        .map_err(problem_of)?;

    Ok(Json(
        watched
            .iter()
            .map(crate::telling::to_subject_name)
            .collect(),
    ))
}

async fn watch(
    State(comments): State<CommentsCore>,
    Extension(agent): Extension<Agent>,
    Query(watched): Query<Watched>,
) -> Result<StatusCode, Problem> {
    comments
        .watch(&watched.subject()?, &agent)
        .await
        .map_err(problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

async fn stop_watching(
    State(comments): State<CommentsCore>,
    Extension(agent): Extension<Agent>,
    Query(watched): Query<Watched>,
) -> Result<StatusCode, Problem> {
    comments
        .stop_watching(&watched.subject()?, &agent)
        .await
        .map_err(problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

async fn submitted_on(
    State(comments): State<CommentsCore>,
    Extension(agent): Extension<Agent>,
    Query(asked_for): Query<AskedFor>,
) -> Result<Json<Vec<CommentDTO>>, Problem> {
    let found = comments
        .submitted(
            &asked_for.asked()?,
            asked_for.status()?,
            &asked_for.page()?,
            &agent,
        )
        .await
        .map_err(problem_of)?;

    Ok(Json(
        found
            .iter()
            .map(|piece| transformer::to_dto(piece, &agent))
            .collect(),
    ))
}

/// The pieces asked for by their ids, parted by commas.
#[derive(Deserialize)]
struct ByIds {
    ids: String,
}

async fn pieces(
    State(comments): State<CommentsCore>,
    Extension(agent): Extension<Agent>,
    Query(asked): Query<ByIds>,
) -> Result<Json<Vec<CommentDTO>>, Problem> {
    let ids: Vec<String> = asked
        .ids
        .split(',')
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect();
    let found = comments.pieces(&ids, &agent).await.map_err(problem_of)?;

    Ok(Json(
        found
            .iter()
            .map(|piece| transformer::to_dto(piece, &agent))
            .collect(),
    ))
}

/// The project whose givers are listed.
#[derive(Deserialize)]
struct InProject {
    project: String,
}

async fn pending(
    State(comments): State<CommentsCore>,
    Extension(agent): Extension<Agent>,
    Query(asked_for): Query<AskedFor>,
) -> Result<Json<PendingDTO>, Problem> {
    let pending = comments
        .pending(&asked_for.pending_asked()?, &agent)
        .await
        .map_err(problem_of)?;

    Ok(Json(transformer::to_pending_dto(&pending)))
}

async fn givers_in(
    State(comments): State<CommentsCore>,
    Extension(agent): Extension<Agent>,
    Query(asked): Query<InProject>,
) -> Result<Json<Vec<ListedGiverDTO>>, Problem> {
    let givers = comments
        .givers_in(&asked.project, &agent)
        .await
        .map_err(problem_of)?;

    Ok(Json(
        givers
            .iter()
            .filter_map(|giver| transformer::to_listed_giver_dto(giver, &agent))
            .collect(),
    ))
}

/// Whom comments in a project may mention, and on a subject in it besides.
async fn mentionable_in(
    State(comments): State<CommentsCore>,
    Extension(agent): Extension<Agent>,
    Query(asked): Query<MentionableQuery>,
) -> Result<Json<Vec<MentionableDTO>>, Problem> {
    let on = asked
        .subject
        .as_deref()
        .map(subjects_named)
        .transpose()?
        .and_then(|named| named.into_iter().next())
        .map(transformer::subject_of)
        .transpose()?;
    let mentionable = comments
        .mentionable_in(&asked.project, on.as_ref(), &agent)
        .await
        .map_err(problem_of)?;

    Ok(Json(
        mentionable
            .iter()
            .filter_map(transformer::to_mentionable_dto)
            .collect(),
    ))
}

/// The subjects whose comments are counted, as `subjects=` names them in `AskedDTO`.
#[derive(Deserialize)]
struct OnSubjects {
    subjects: String,
}

async fn counted_on(
    State(comments): State<CommentsCore>,
    Extension(agent): Extension<Agent>,
    Query(asked): Query<OnSubjects>,
) -> Result<Json<Vec<CommentCountDTO>>, Problem> {
    let subjects = subjects_named(&asked.subjects)?
        .into_iter()
        .map(transformer::subject_of)
        .collect::<Result<_, _>>()?;
    let counted = comments
        .counted_on(subjects, &agent)
        .await
        .map_err(problem_of)?;

    Ok(Json(
        counted.iter().map(transformer::to_count_dto).collect(),
    ))
}

async fn drafts_on(
    State(comments): State<CommentsCore>,
    Extension(agent): Extension<Agent>,
    Query(asked_for): Query<AskedFor>,
) -> Result<Json<Vec<CommentDTO>>, Problem> {
    let found = comments
        .drafts(&asked_for.drafts_asked()?, &agent)
        .await
        .map_err(problem_of)?;

    Ok(Json(
        found
            .iter()
            .map(|piece| transformer::to_dto(piece, &agent))
            .collect(),
    ))
}

async fn submit_on(
    State(comments): State<CommentsCore>,
    Extension(agent): Extension<Agent>,
    Json(asked): Json<SubmitDraftsRequest>,
) -> Result<Json<Vec<CommentDTO>>, Problem> {
    let submitted = comments
        .submit(&asked.drafts, &agent)
        .await
        .map_err(problem_of)?;

    Ok(Json(
        submitted
            .iter()
            .map(|piece| transformer::to_dto(piece, &agent))
            .collect(),
    ))
}

async fn draft(
    State(comments): State<CommentsCore>,
    Extension(agent): Extension<Agent>,
    Json(asked): Json<DraftCommentRequest>,
) -> Result<(StatusCode, Json<CommentDTO>), Problem> {
    if let AboutDTO::Comment { comment: to } = &asked.about {
        if asked.visibility == VisibilityDTO::Readers {
            return Err(problem_of(CommentsError::RepliesSentAtOnce));
        }
        let replied = comments
            .reply(to, transformer::comment_of(asked.text)?, &agent)
            .await
            .map_err(problem_of)?;

        return Ok((
            StatusCode::CREATED,
            Json(transformer::to_dto(&replied, &agent)),
        ));
    }
    let drafted = comments
        .draft(
            transformer::about_of(asked.about)?,
            transformer::visibility_of(asked.visibility),
            transformer::comment_of(asked.text)?,
            &agent,
        )
        .await
        .map_err(problem_of)?;

    Ok((
        StatusCode::CREATED,
        Json(transformer::to_dto(&drafted, &agent)),
    ))
}

async fn rewrite(
    State(comments): State<CommentsCore>,
    Extension(agent): Extension<Agent>,
    Path(id): Path<String>,
    Json(asked): Json<RewriteCommentRequest>,
) -> Result<Json<CommentDTO>, Problem> {
    let rewritten = comments
        .rewrite(&id, transformer::comment_of(asked.text)?, &agent)
        .await
        .map_err(problem_of)?;

    Ok(Json(transformer::to_dto(&rewritten, &agent)))
}

async fn visibility_changed(
    State(comments): State<CommentsCore>,
    Extension(agent): Extension<Agent>,
    Path(id): Path<String>,
    Json(asked): Json<ChangeVisibilityRequest>,
) -> Result<Json<CommentDTO>, Problem> {
    let changed = comments
        .change_visibility(&id, transformer::visibility_of(asked.visibility), &agent)
        .await
        .map_err(problem_of)?;

    Ok(Json(transformer::to_dto(&changed, &agent)))
}

async fn marked_done(
    State(comments): State<CommentsCore>,
    Extension(agent): Extension<Agent>,
    Path(id): Path<String>,
) -> Result<Json<CommentDTO>, Problem> {
    mark(&comments, &id, true, &agent).await
}

async fn marked_not_done(
    State(comments): State<CommentsCore>,
    Extension(agent): Extension<Agent>,
    Path(id): Path<String>,
) -> Result<Json<CommentDTO>, Problem> {
    mark(&comments, &id, false, &agent).await
}

async fn mark(
    comments: &CommentsCore,
    id: &str,
    done: bool,
    agent: &Agent,
) -> Result<Json<CommentDTO>, Problem> {
    let marked = comments
        .mark_done(id, done, agent)
        .await
        .map_err(problem_of)?;

    Ok(Json(transformer::to_dto(&marked, agent)))
}

async fn delete(
    State(comments): State<CommentsCore>,
    Extension(agent): Extension<Agent>,
    Path(id): Path<String>,
) -> Result<StatusCode, Problem> {
    comments.delete(&id, &agent).await.map_err(problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

async fn restore(
    State(comments): State<CommentsCore>,
    Extension(agent): Extension<Agent>,
    Path(id): Path<String>,
) -> Result<StatusCode, Problem> {
    comments.restore(&id, &agent).await.map_err(problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

async fn purge_now(
    State(comments): State<CommentsCore>,
    Extension(agent): Extension<Agent>,
    Path(id): Path<String>,
) -> Result<StatusCode, Problem> {
    comments.purge_now(&id, &agent).await.map_err(problem_of)?;

    Ok(StatusCode::NO_CONTENT)
}

pub(crate) fn problem_of(refusal: CommentsError) -> Problem {
    match refusal {
        CommentsError::InvalidCommentText(reason) => match reason {
            InvalidCommentText::Blank => Problem::rejected(refused::COMMENT_BLANK, reason),
            InvalidCommentText::ControlCharacter => {
                Problem::rejected(refused::COMMENT_CONTROL_CHARACTER, reason)
            }
            InvalidCommentText::TooLong { max, actual } => {
                Problem::rejected(refused::COMMENT_TOO_LONG, reason)
                    .with("max", max)
                    .with("actual", actual)
            }
            InvalidCommentText::LinkUnsafe => {
                Problem::rejected(refused::COMMENT_LINK_UNSAFE, reason)
            }
            InvalidCommentText::LinkTooLong { max } => {
                Problem::rejected(refused::COMMENT_LINK_TOO_LONG, reason).with("max", max)
            }
            InvalidCommentText::TooManyMentions { max } => {
                Problem::rejected(refused::COMMENT_TOO_MANY_MENTIONS, reason).with("max", max)
            }
        },
        CommentsError::PassageEmpty => Problem::unprocessable(refused::PASSAGE_EMPTY, refusal),
        CommentsError::PassageTooLong => Problem::unprocessable(refused::PASSAGE_TOO_LONG, refusal)
            .with("max", comments_core::ReadingCopyPlace::MAX_QUOTE_CHARS),
        CommentsError::PassageTooDeep => Problem::unprocessable(refused::PASSAGE_TOO_DEEP, refusal),
        CommentsError::CommentNotThere => Problem::not_found(serving::NOT_FOUND, refusal),
        CommentsError::NotYours => Problem::forbidden(refused::NOT_YOURS, refusal),
        CommentsError::LimitReached(reached) => {
            Problem::limit_reached(refused::LIMIT_REACHED, reached, reached.most)
        }
        CommentsError::TooOften { wait } => Problem::waiting(refused::TOO_OFTEN, refusal, wait),
        CommentsError::TooManyCounted => Problem::rejected(refused::TOO_MANY_COUNTED, refusal)
            .with("max", comments_core::COUNTED_AT_ONCE),
        CommentsError::ReadingCopyClosed => Problem::refused(refused::READING_COPY_CLOSED, refusal),
        CommentsError::ReplyNotMarked => Problem::refused(refused::REPLY_NOT_MARKED, refusal),
        CommentsError::RepliedToByOthers => {
            Problem::refused(refused::REPLIED_TO_BY_OTHERS, refusal)
        }
        CommentsError::ReplyFollowsItsThread => {
            Problem::refused(refused::REPLY_FOLLOWS_ITS_THREAD, refusal)
        }
        CommentsError::RepliesSentAtOnce => Problem::rejected(refused::SUBJECT_UNKNOWN, refusal),
        CommentsError::MentionUnknown => Problem::rejected(refused::MENTION_UNKNOWN, refusal),
        CommentsError::ReadingCopyUnknown => {
            Problem::refused(refused::READING_COPY_UNKNOWN, refusal)
        }
        CommentsError::ProjectNotThere => Problem::not_found(serving::NOT_FOUND, refusal),
        CommentsError::ProjectUnnamed => Problem::rejected(refused::PLACE_UNNAMED, refusal),
        CommentsError::MarkedByAuthorsAlone => {
            Problem::forbidden(refused::MARKED_BY_AUTHORS, refusal)
        }
        CommentsError::ReadersWrittenForByAuthorsAlone => {
            Problem::forbidden(refused::FOR_THE_READERS_BY_AUTHORS, refusal)
        }
        CommentsError::OnlyMeByMembersAlone => {
            Problem::forbidden(refused::ONLY_ME_BY_MEMBERS, refusal)
        }
        CommentsError::NoReadersThere => Problem::rejected(refused::NO_READERS_THERE, refusal),
        CommentsError::Catalog(_)
        | CommentsError::ReadingCopies(_)
        | CommentsError::Outlines(_)
        | CommentsError::Tombstones(_)
        | CommentsError::Trash(_)
        | CommentsError::Transaction(_)
        | CommentsError::Events(_)
        | CommentsError::Watches(_)
        | CommentsError::Authorizer(_)
        | CommentsError::Access(_)
        | CommentsError::AccountNames(_)
        | CommentsError::GuestAccess(_)
        | CommentsError::Throttles(_) => Problem::unexpected(refusal),
    }
}
