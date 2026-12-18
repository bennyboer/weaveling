/// What feedback is asked for: in a project or a copy, narrowed to places, by whom and how it is shown.
mod asked;
/// Replies in the threads under pieces given.
mod replying;
/// Watching reading copies, so you are told of feedback given on them.
mod watched;

pub use asked::Asked;
pub use replying::{replies, replies_counted, reply, rewrite_reply, thread};
pub use watched::{watch, watched_among, watching};

use std::collections::HashMap;

use feedback_contract::{
    AboutDTO, AskedDTO, COUNTED_AT_ONCE, CommentBlockDTO, DraftFeedbackRequest, FeedbackCountDTO,
    FeedbackDTO, FeedbackKindDTO, ListedGiverDTO, MentionableDTO, MentionedDTO, PendingDTO,
    RewriteFeedbackRequest, SubjectDTO, SubmitDraftsRequest, refused,
};
use gloo_net::http::Request;

use crate::feedback::mentioning::Someone;
use crate::feedback::model::{
    About, CommentBlock, Feedback, FeedbackCount, FeedbackId, FeedbackKind, Giver, Pending, Who,
};
use crate::http;
use crate::http::ApiError;
use crate::projects::model::ProjectId;
use crate::readings::reading_copies::ReadingCopyId;

const FEEDBACK: &str = "/api/feedback";
const SUBJECT: &str = "comment";

/// Submits the drafts shown together, so everyone in their project sees them; answers with what was submitted.
pub async fn submit(drafts: &[FeedbackId]) -> Result<Vec<Feedback>, ApiError> {
    let payload = SubmitDraftsRequest {
        drafts: drafts.iter().map(ToString::to_string).collect(),
    };
    let response =
        http::sent_with(Request::post(&format!("{FEEDBACK}/submitted")), &payload).await?;
    let submitted: Vec<FeedbackDTO> = http::parsed(response, SUBJECT).await?;

    submitted.into_iter().map(Feedback::try_from).collect()
}

/// How much feedback each reading copy holds: what is not done yet, and your drafts.
/// It asks for as many copies at once as the feedback counts, so any number of copies takes few questions.
pub async fn counted_on_reading_copies(
    copies: &[ReadingCopyId],
) -> Result<HashMap<ReadingCopyId, FeedbackCount>, ApiError> {
    let mut counted = HashMap::new();
    for batch in copies.chunks(COUNTED_AT_ONCE) {
        let asked = AskedDTO {
            subjects: batch
                .iter()
                .map(|copy| SubjectDTO::ReadingCopy(copy.to_string()))
                .collect(),
            ..AskedDTO::default()
        };
        let response = http::sent(Request::get(&format!(
            "{FEEDBACK}/counts?{}",
            asked.to_query()
        )))
        .await?;
        let told: Vec<FeedbackCountDTO> = http::parsed(response, SUBJECT).await?;
        counted.extend(told.into_iter().map(|count| {
            (
                ReadingCopyId::from(count.id),
                FeedbackCount {
                    not_done: count.not_done,
                    your_drafts: count.your_drafts,
                },
            )
        }));
    }

    Ok(counted)
}

/// The pieces asked for by their ids, as you find them: those not there for you any more are left out.
/// They are asked for as many at once as the feedback counts at once.
pub async fn pieces(ids: &[FeedbackId]) -> Result<Vec<Feedback>, ApiError> {
    let mut found = Vec::new();
    for some in ids.chunks(feedback_contract::COUNTED_AT_ONCE) {
        let named = some
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let response = http::sent(Request::get(&format!("{FEEDBACK}/pieces?ids={named}"))).await?;
        let told: Vec<FeedbackDTO> = http::parsed(response, SUBJECT).await?;
        for piece in told {
            found.push(Feedback::try_from(piece)?);
        }
    }

    Ok(found)
}

/// A piece as its own page shows it, none where it is not there for you: a comment as it is,
/// and a reply as the comment its thread began with, along with the reply, so the page can point it out.
pub async fn on_its_page(
    id: &FeedbackId,
) -> Result<Option<(Feedback, Option<FeedbackId>)>, ApiError> {
    let response = http::sent(Request::get(&format!("{FEEDBACK}/pieces?ids={id}"))).await?;
    let told: Vec<FeedbackDTO> = http::parsed(response, SUBJECT).await?;
    let Some(found) = told.into_iter().next() else {
        return Ok(None);
    };
    match found.about {
        AboutDTO::Feedback { feedback: root } => {
            let root = pieces(&[FeedbackId::from(root)]).await?.into_iter().next();

            Ok(root.map(|root| (root, Some(id.clone()))))
        }
        AboutDTO::ReadingCopy { .. } => Ok(Some((Feedback::try_from(found)?, None))),
    }
}

/// Your own drafts where asked, oldest first, which only you see until you submit them.
pub async fn drafts(asked: &Asked) -> Result<Vec<Feedback>, ApiError> {
    asked::listed("drafts", asked, "").await
}

/// The feedback submitted where asked, in every copy, oldest first, and if asked only what is pending or done (`status`).
pub async fn submitted(
    asked: &Asked,
    status: Option<&'static str>,
) -> Result<Vec<Feedback>, ApiError> {
    let only = status
        .map(|status| format!("&status={status}"))
        .unwrap_or_default();

    asked::listed("on", asked, &only).await
}

/// What one page of the feedback submitted is asked with.
pub struct PageAsked<'a> {
    /// Where the feedback is asked for.
    pub asked: &'a Asked,
    /// Only what is pending or done, where asked.
    pub status: Option<&'static str>,
    pub order: &'static str,
    /// The piece the page begins after, if any.
    pub after: Option<&'a FeedbackId>,
    pub at_most: usize,
}

/// One page of the feedback submitted where asked: in an order, after a piece, and at most so many,
/// and if asked only what is pending or done.
pub async fn page_in(page: PageAsked<'_>) -> Result<Vec<Feedback>, ApiError> {
    let PageAsked {
        asked,
        status,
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
    let response = http::sent(Request::get(&format!(
        "{FEEDBACK}/on?{}&order={order}&limit={at_most}{only}{after}",
        asked.query()
    )))
    .await?;
    let found: Vec<FeedbackDTO> = http::parsed(response, SUBJECT).await?;

    found.into_iter().map(Feedback::try_from).collect()
}

/// How much feedback given where asked is not done yet, in every copy: on each scene, on each section itself, and in all.
pub async fn pending(asked: &Asked) -> Result<Pending, ApiError> {
    let response = http::sent(Request::get(&format!(
        "{FEEDBACK}/pending?{}",
        asked.query()
    )))
    .await?;
    let told: PendingDTO = http::parsed(response, SUBJECT).await?;

    Ok(Pending::from(told))
}

/// Whoever gave feedback in a project, in the order they first submitted any.
pub async fn givers_in(project: &ProjectId) -> Result<Vec<Giver>, ApiError> {
    let response = http::sent(Request::get(&format!(
        "{FEEDBACK}/givers?project={project}"
    )))
    .await?;
    let told: Vec<ListedGiverDTO> = http::parsed(response, SUBJECT).await?;

    Ok(told.into_iter().map(Giver::from).collect())
}

/// Whom feedback in a project may mention, and on a subject, a reading copy or a thread on one,
/// whoever its feedback may mention besides.
pub async fn mentionable_in(
    project: &ProjectId,
    on: Option<&SubjectDTO>,
) -> Result<Vec<Someone>, ApiError> {
    let on = on.map_or_else(String::new, |on| format!("&subject={on}"));
    let response = http::sent(Request::get(&format!(
        "{FEEDBACK}/mentionable?project={project}{on}"
    )))
    .await?;
    let told: Vec<MentionableDTO> = http::parsed(response, SUBJECT).await?;

    Ok(told
        .into_iter()
        .map(|mentionable| Someone {
            who: match mentionable.who {
                MentionedDTO::Account { account } => Who::Account(account),
                MentionedDTO::Guest { guest } => Who::Guest(guest),
            },
            name: mentionable.name,
        })
        .collect())
}

/// How often a draft in a copy just made is asked again while the feedback has not heard of the copy yet, and how long between.
const ASKED_AGAIN_AT_MOST: u32 = 20;
const ASKED_AGAIN_AFTER_MILLISECONDS: i32 = 150;

/// Starts a draft in a reading copy just made, asking again for a few seconds while the feedback has not heard of the copy yet,
/// as it hears of each copy a moment after it is made.
pub async fn draft_in_new_copy(
    about: &About,
    kind: FeedbackKind,
    comment: &[CommentBlock],
) -> Result<Feedback, ApiError> {
    let mut asked = 1;
    loop {
        let drafted = draft(about, kind, comment).await;
        if let Err(failed) = &drafted
            && asked < ASKED_AGAIN_AT_MOST
            && http::refused_as(failed, refused::READING_COPY_UNKNOWN)
        {
            asked += 1;
            http::a_moment(ASKED_AGAIN_AFTER_MILLISECONDS).await;
            continue;
        }

        return drafted;
    }
}

/// Waits a few seconds at most until your drafts in a reading copy list the draft,
/// as the list hears of each draft a moment after it is begun; a page read before then would miss it.
pub async fn until_listed_among_your_drafts(copy: &ReadingCopyId, draft: &FeedbackId) {
    let asked = Asked::in_copy(copy);
    for _ in 0..ASKED_AGAIN_AT_MOST {
        if let Ok(drafts) = drafts(&asked).await
            && drafts.iter().any(|listed| &listed.id == draft)
        {
            return;
        }
        http::a_moment(ASKED_AGAIN_AFTER_MILLISECONDS).await;
    }
}

/// Starts a draft of a comment or of a remark, which only you see until you submit it.
pub async fn draft(
    about: &About,
    kind: FeedbackKind,
    comment: &[CommentBlock],
) -> Result<Feedback, ApiError> {
    let payload = DraftFeedbackRequest {
        about: AboutDTO::from(about),
        kind: match kind {
            FeedbackKind::Comment => FeedbackKindDTO::Comment,
            FeedbackKind::Remark => FeedbackKindDTO::Remark,
        },
        comment: comment.iter().map(CommentBlockDTO::from).collect(),
    };
    let response = http::sent_with(Request::post(FEEDBACK), &payload).await?;
    let drafted: FeedbackDTO = http::parsed(response, SUBJECT).await?;

    Feedback::try_from(drafted)
}

/// Rewrites what a piece of your feedback says.
pub async fn rewrite(
    feedback: &FeedbackId,
    comment: &[CommentBlock],
) -> Result<Feedback, ApiError> {
    let payload = RewriteFeedbackRequest {
        comment: comment.iter().map(CommentBlockDTO::from).collect(),
    };
    let response = http::sent_with(
        Request::put(&format!("{FEEDBACK}/{feedback}/comment")),
        &payload,
    )
    .await?;
    let rewritten: FeedbackDTO = http::parsed(response, SUBJECT).await?;

    Feedback::try_from(rewritten)
}

/// Marks a piece of feedback given as done, or not done again.
pub async fn mark_done(feedback: &FeedbackId, done: bool) -> Result<Feedback, ApiError> {
    let at = format!("{FEEDBACK}/{feedback}/done");
    let response = http::sent(if done {
        Request::put(&at)
    } else {
        Request::delete(&at)
    })
    .await?;
    let marked: FeedbackDTO = http::parsed(response, SUBJECT).await?;

    Feedback::try_from(marked)
}

/// Deletes a piece of your feedback.
pub async fn delete(feedback: &FeedbackId) -> Result<(), ApiError> {
    let response = http::sent(Request::delete(&format!("{FEEDBACK}/{feedback}"))).await?;

    http::checked(response, SUBJECT).await?;

    Ok(())
}
