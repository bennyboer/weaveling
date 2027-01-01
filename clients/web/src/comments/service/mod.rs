/// What comments are asked for: in a project or a copy, narrowed to places, by whom and how it is shown.
mod asked;
/// Replies in the threads under pieces given.
mod replying;
/// Watching reading copies, so you are told of comments given on them.
mod watched;

pub use asked::Asked;
pub use replying::{replies, replies_counted, reply, rewrite_reply, thread};
pub use watched::{watch, watched_among, watching};

use std::collections::HashMap;

use comments_contract::{
    AboutDTO, AskedDTO, COUNTED_AT_ONCE, ChangeVisibilityRequest, CommentCountDTO, CommentDTO,
    DraftCommentRequest, ListedGiverDTO, MentionableDTO, PendingDTO, RewriteCommentRequest,
    SubjectDTO, SubmitDraftsRequest,
};

use crate::comments::mentioning::Someone;
use crate::comments::model::{
    About, Comment, CommentBlock, CommentCount, CommentId, Giver, Pending, Visibility,
};
use crate::projects::model::ProjectId;
use crate::readings::reading_copies::ReadingCopyId;
use crate::shared::networking::http;
use crate::shared::networking::http::ApiError;
use crate::shared::networking::request::Request;

const COMMENTS: &str = "/api/comments";
const SUBJECT: &str = "comment";

/// Submits the drafts shown together, so everyone in their project sees them; answers with what was submitted.
pub async fn submit(drafts: &[CommentId]) -> Result<Vec<Comment>, ApiError> {
    let payload = SubmitDraftsRequest {
        drafts: drafts.iter().map(ToString::to_string).collect(),
    };
    let response =
        http::sent_with(Request::post(&format!("{COMMENTS}/submitted")), &payload).await?;
    let submitted: Vec<CommentDTO> = http::parsed(response, SUBJECT).await?;

    submitted
        .into_iter()
        .map(crate::comments::model::to_comment)
        .collect()
}

/// How many comments each reading copy holds: what is not done yet, and your drafts.
/// It asks for as many copies at once as the comments count, so any number of copies takes few questions.
pub async fn counted_on_reading_copies(
    copies: &[ReadingCopyId],
) -> Result<HashMap<ReadingCopyId, CommentCount>, ApiError> {
    let mut counted = HashMap::new();
    for batch in copies.chunks(COUNTED_AT_ONCE) {
        let asked = AskedDTO {
            subjects: batch
                .iter()
                .map(|copy| SubjectDTO::ReadingCopy(copy.to_string()))
                .collect(),
            ..AskedDTO::default()
        };
        let told: Vec<CommentCountDTO> =
            http::got(&format!("{COMMENTS}/counts?{}", asked.to_query()), SUBJECT).await?;
        counted.extend(told.into_iter().map(|count| {
            (
                ReadingCopyId::from(count.id),
                CommentCount {
                    not_done: count.not_done,
                    your_drafts: count.your_drafts,
                },
            )
        }));
    }

    Ok(counted)
}

/// The pieces asked for by their ids, as you find them: those not there for you any more are left out.
/// They are asked for as many at once as the comments count at once.
pub async fn pieces(ids: &[CommentId]) -> Result<Vec<Comment>, ApiError> {
    let mut found = Vec::new();
    for some in ids.chunks(comments_contract::COUNTED_AT_ONCE) {
        let named = some
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let told: Vec<CommentDTO> =
            http::got(&format!("{COMMENTS}/pieces?ids={named}"), SUBJECT).await?;
        for piece in told {
            found.push(crate::comments::model::to_comment(piece)?);
        }
    }

    Ok(found)
}

/// A piece as its own page shows it, none where it is not there for you: a comment as it is,
/// and a reply as the comment its thread began with, along with the reply, so the page can point it out.
pub async fn on_its_page(id: &CommentId) -> Result<Option<(Comment, Option<CommentId>)>, ApiError> {
    let told: Vec<CommentDTO> = http::got(&format!("{COMMENTS}/pieces?ids={id}"), SUBJECT).await?;
    let Some(found) = told.into_iter().next() else {
        return Ok(None);
    };
    match found.about {
        AboutDTO::Comment { comment: root } => {
            let root = crate::comments::service::pieces(&[CommentId::from(root)])
                .await?
                .into_iter()
                .next();

            Ok(root.map(|root| (root, Some(id.clone()))))
        }
        AboutDTO::ReadingCopy { .. } | AboutDTO::LiveWork { .. } => {
            Ok(Some((crate::comments::model::to_comment(found)?, None)))
        }
    }
}

/// Your own drafts where asked, oldest first, which only you see until you submit them.
pub async fn drafts(asked: &Asked) -> Result<Vec<Comment>, ApiError> {
    asked::listed("drafts", asked, "").await
}

/// The comments submitted where asked, in every copy, oldest first, and if asked only what is pending or done (`status`).
pub async fn submitted(
    asked: &Asked,
    status: Option<&'static str>,
) -> Result<Vec<Comment>, ApiError> {
    let only = status
        .map(|status| format!("&status={status}"))
        .unwrap_or_default();

    asked::listed("on", asked, &only).await
}

/// What one page of the comments submitted are asked with.
pub struct PageAsked<'a> {
    /// Where the comments are asked for.
    pub asked: &'a Asked,
    /// Only what is pending or done, where asked.
    pub status: Option<&'static str>,
    /// Only what is seen by the readers or by the members, where asked.
    pub seen_by: Option<&'static str>,
    pub order: &'static str,
    /// The piece the page begins after, if any.
    pub after: Option<&'a CommentId>,
    pub at_most: usize,
}

/// One page of the comments submitted where asked: in an order, after a piece, and at most so many,
/// and if asked only what is pending or done, and only what is seen by some.
pub async fn page_in(page: PageAsked<'_>) -> Result<Vec<Comment>, ApiError> {
    let PageAsked {
        asked,
        status,
        seen_by,
        order,
        after,
        at_most,
    } = page;
    let only = status
        .map(|status| format!("&status={status}"))
        .unwrap_or_default();
    let after = after
        .map(|after| format!("&after={after}"))
        .unwrap_or_default();
    let seen = seen_by
        .map(|seen| format!("&seen_by={seen}"))
        .unwrap_or_default();
    let found: Vec<CommentDTO> = http::got(
        &format!(
            "{COMMENTS}/on?{}&order={order}&limit={at_most}{only}{seen}{after}",
            asked.query()
        ),
        SUBJECT,
    )
    .await?;

    found
        .into_iter()
        .map(crate::comments::model::to_comment)
        .collect()
}

/// How many comments given where asked is not done yet, in every copy: on each scene, on each section itself, and in all.
pub async fn pending(asked: &Asked) -> Result<Pending, ApiError> {
    let told: PendingDTO =
        http::got(&format!("{COMMENTS}/pending?{}", asked.query()), SUBJECT).await?;

    Ok(crate::comments::model::to_pending(told))
}

/// Whoever gave comments in a project, in the order they first submitted any.
pub async fn givers_in(project: &ProjectId) -> Result<Vec<Giver>, ApiError> {
    let told: Vec<ListedGiverDTO> =
        http::got(&format!("{COMMENTS}/givers?project={project}"), SUBJECT).await?;

    Ok(told
        .into_iter()
        .map(crate::comments::model::to_giver)
        .collect())
}

/// Whom comments in a project may mention, and on a subject, a reading copy or a thread on one,
/// whoever its comments may mention besides.
pub async fn mentionable_in(
    project: &ProjectId,
    on: Option<&SubjectDTO>,
) -> Result<Vec<Someone>, ApiError> {
    let on = on.map_or_else(String::new, |on| format!("&subject={on}"));
    let told: Vec<MentionableDTO> = http::got(
        &format!("{COMMENTS}/mentionable?project={project}{on}"),
        SUBJECT,
    )
    .await?;

    Ok(told
        .into_iter()
        .map(|mentionable| Someone {
            who: crate::comments::model::to_who(mentionable.who),
            name: mentionable.name,
        })
        .collect())
}

/// How often your drafts in a copy just made are asked for again until they list a draft, and how long between.
const ASKED_AGAIN_AT_MOST: u32 = 20;
const ASKED_AGAIN_AFTER_MILLISECONDS: i32 = 150;

/// Waits a few seconds at most until your drafts in a reading copy list the draft,
/// as the list hears of each draft a moment after it is begun, and a draft on a copy just made only once
/// the comments heard of the copy; a page read before then would miss it.
pub async fn until_listed_among_your_drafts(copy: &ReadingCopyId, draft: &CommentId) {
    let asked = Asked::in_reading_copy(copy);
    for _ in 0..ASKED_AGAIN_AT_MOST {
        if let Ok(drafts) = drafts(&asked).await
            && drafts.iter().any(|listed| &listed.id == draft)
        {
            return;
        }
        http::a_moment(ASKED_AGAIN_AFTER_MILLISECONDS).await;
    }
}

/// Starts a draft of a comment for the members, for the readers or for you alone, which only you see until you submit it.
pub async fn draft(
    about: &About,
    visibility: Visibility,
    text: &[CommentBlock],
) -> Result<Comment, ApiError> {
    let payload = DraftCommentRequest {
        about: crate::comments::model::to_about_dto(about),
        visibility: crate::comments::model::to_visibility_dto(visibility),
        text: text
            .iter()
            .map(crate::comments::model::to_comment_block_dto)
            .collect(),
    };
    let response = http::sent_with(Request::post(COMMENTS), &payload).await?;
    let drafted: CommentDTO = http::parsed(response, SUBJECT).await?;

    crate::comments::model::to_comment(drafted)
}

/// Keeps a comment on the live work at once, for the members or for you alone, as nobody is asked to submit it.
pub async fn comment_on_the_live_work(
    about: &About,
    visibility: Visibility,
    text: &[CommentBlock],
) -> Result<Comment, ApiError> {
    crate::comments::service::draft(about, visibility, text).await
}

/// Rewrites what a piece of your comments say.
pub async fn rewrite(comment: &CommentId, text: &[CommentBlock]) -> Result<Comment, ApiError> {
    let payload = RewriteCommentRequest {
        text: text
            .iter()
            .map(crate::comments::model::to_comment_block_dto)
            .collect(),
    };
    let response = http::sent_with(
        Request::put(&format!("{COMMENTS}/{comment}/text")),
        &payload,
    )
    .await?;
    let rewritten: CommentDTO = http::parsed(response, SUBJECT).await?;

    crate::comments::model::to_comment(rewritten)
}

/// Changes who sees a comment of yours, as long as nobody else replied to it.
pub async fn change_visibility(
    comment: &CommentId,
    visibility: Visibility,
) -> Result<Comment, ApiError> {
    let payload = ChangeVisibilityRequest {
        visibility: crate::comments::model::to_visibility_dto(visibility),
    };
    let response = http::sent_with(
        Request::put(&format!("{COMMENTS}/{comment}/visibility")),
        &payload,
    )
    .await?;
    let changed: CommentDTO = http::parsed(response, SUBJECT).await?;

    crate::comments::model::to_comment(changed)
}

/// Marks a comment given as done, or not done again.
pub async fn mark_done(comment: &CommentId, done: bool) -> Result<Comment, ApiError> {
    let at = format!("{COMMENTS}/{comment}/done");
    let response = http::sent(if done {
        Request::put(&at)
    } else {
        Request::delete(&at)
    })
    .await?;
    let marked: CommentDTO = http::parsed(response, SUBJECT).await?;

    crate::comments::model::to_comment(marked)
}

/// Deletes a comment: a member's goes into the project's trash, a guest's is gone for good.
pub async fn delete(comment: &CommentId) -> Result<(), ApiError> {
    let response = http::sent(Request::delete(&format!("{COMMENTS}/{comment}"))).await?;

    http::checked(response, SUBJECT).await?;

    Ok(())
}

/// Takes a comment out of the trash, back where it was, its words and its replies with it.
pub async fn restore(comment: &str) -> Result<(), ApiError> {
    let response = http::sent(Request::post(&format!("{COMMENTS}/{comment}/restore"))).await?;

    http::checked(response, SUBJECT).await?;

    Ok(())
}

/// Deletes a comment in the trash for good, its replies with it.
pub async fn purge(comment: &str) -> Result<(), ApiError> {
    let response = http::sent(Request::post(&format!("{COMMENTS}/{comment}/purge"))).await?;

    http::checked(response, SUBJECT).await?;

    Ok(())
}
