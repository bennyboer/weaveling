use axum::http::StatusCode;
use eventsourcing::GuestId;
use feedback_contract::{
    AboutDTO, CommentBlockDTO, CommentRunDTO, DraftFeedbackRequest, FeedbackDTO, ListedGiverDTO,
    ReadingCopyPlaceDTO, RewriteFeedbackRequest, refused,
};
use feedback_core::{JoinedGuest, ReadingCopyLink, Subject};

use crate::support::{
    Fed, READING_COPY, a_passage, as_, as_guest, drafted, feedback, on_the_copy, refusal, saying,
    submitting_on,
};

/// The feedback, having heard that priya joined the loom's copy as a guest.
async fn priya_joined() -> Fed {
    let feedback = feedback().await;
    feedback
        .guest_joined(
            None,
            &GuestId::from("guest_priya"),
            &JoinedGuest {
                subject: Subject::ReadingCopy(ReadingCopyLink::from(READING_COPY)),
                name: "Priya".to_owned(),
            },
            1,
        )
        .await
        .expect("hearing of a guest should succeed");

    feedback
}

#[tokio::test]
async fn a_guest_drafts_submits_rewrites_and_deletes_their_own_feedback_on_their_copy() {
    // given: priya, a guest of the loom's copy
    let feedback = priya_joined().await;
    let priya = as_guest(&feedback, "guest_priya");

    // when: she drafts on a passage, and submits it
    let draft = drafted(&priya, a_passage(), saying("This stopped me.")).await;
    submitting_on(&priya, READING_COPY).await.assert_status_ok();

    // then: she finds it given, as hers
    let seen = on_the_copy(&priya).await;
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].id, draft.id);
    assert!(!seen[0].draft);
    assert!(seen[0].by_you);
    // and: ada, an owner, finds it given too
    assert!(
        on_the_copy(&as_(&feedback, "account_ada"))
            .await
            .iter()
            .any(|piece| piece.id == draft.id)
    );

    // when: she rewrites it, then deletes it
    priya
        .put(&format!("/feedback/{}/comment", draft.id))
        .json(&RewriteFeedbackRequest {
            comment: saying("This stopped me, twice."),
        })
        .await
        .assert_status_ok();
    priya
        .delete(&format!("/feedback/{}", draft.id))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: nothing of hers is left
    assert_eq!(on_the_copy(&priya).await, vec![]);
}

#[tokio::test]
async fn a_guest_finds_only_their_own_feedback() {
    // given: ada's feedback given on the loom's copy, and priya, a guest of it
    let feedback = priya_joined().await;
    let ada = as_(&feedback, "account_ada");
    drafted(&ada, a_passage(), saying("Mine.")).await;
    submitting_on(&ada, READING_COPY).await.assert_status_ok();
    let given = on_the_copy(&ada).await;
    assert_eq!(given.len(), 1);

    // when: priya asks for the feedback on the copy, and for ada's piece by its id
    let priya = as_guest(&feedback, "guest_priya");
    let seen = on_the_copy(&priya).await;
    let asked = priya
        .get(&format!("/feedback/pieces?ids={}", given[0].id))
        .await;

    // then: she finds none of it
    assert_eq!(seen, vec![]);
    asked.assert_status_ok();
    assert_eq!(
        asked.json::<Vec<serde_json::Value>>(),
        Vec::<serde_json::Value>::new()
    );
}

#[tokio::test]
async fn a_guest_gives_and_asks_for_feedback_on_their_copy_alone() {
    // given: priya, a guest of the loom's copy, and mallory, a guest nobody heard of
    let feedback = priya_joined().await;
    let priya = as_guest(&feedback, "guest_priya");
    let mallory = as_guest(&feedback, "guest_mallory");
    let on_another = AboutDTO::ReadingCopy {
        reading_copy: "copy_weft".to_owned(),
        place: ReadingCopyPlaceDTO::Whole,
    };

    // when: priya drafts on another copy of the same project, and asks for its feedback and the project's
    let drafted_elsewhere = priya
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            about: on_another,
            comment: saying("Elsewhere."),
        })
        .await;
    let asked_elsewhere = priya
        .get("/feedback/on?subjects=reading_copy:copy_weft")
        .await;
    let asked_of_the_project = priya.get("/feedback/on?project=project_loom").await;
    // and: mallory drafts on the loom's copy
    let by_mallory = mallory
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            about: a_passage(),
            comment: saying("Me too."),
        })
        .await;

    // then: none of it is there for them
    for refused in [
        drafted_elsewhere,
        asked_elsewhere,
        asked_of_the_project,
        by_mallory,
    ] {
        refused.assert_status(StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
async fn a_guest_mentions_nobody() {
    // given: priya, a guest of the loom's copy
    let feedback = priya_joined().await;
    let priya = as_guest(&feedback, "guest_priya");

    // when: she drafts mentioning ada, a reader of the project
    let mentioning = priya
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            about: a_passage(),
            comment: vec![CommentBlockDTO::Paragraph {
                runs: vec![CommentRunDTO::Mention {
                    account: "account_ada".to_owned(),
                    name: None,
                    in_project: false,
                }],
            }],
        })
        .await;

    // then: it is refused, as a guest learns nobody in the project
    mentioning.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(refusal(&mentioning), refused::MENTION_UNKNOWN);
}

#[tokio::test]
async fn what_the_authors_do_with_feedback_does_not_admit_a_guest() {
    // given: priya's feedback given on the loom's copy
    let feedback = priya_joined().await;
    let priya = as_guest(&feedback, "guest_priya");
    let given = drafted(&priya, a_passage(), saying("Given.")).await;
    submitting_on(&priya, READING_COPY).await.assert_status_ok();

    // when: she marks it done, and asks who gave feedback and what is pending
    let marked = priya.put(&format!("/feedback/{}/done", given.id)).await;
    let givers = priya.get("/feedback/givers?project=project_loom").await;
    let pending = priya
        .get(&format!(
            "/feedback/pending?subjects=reading_copy:{READING_COPY}"
        ))
        .await;

    // then: none of it admits her
    for refused in [marked, givers, pending] {
        refused.assert_status(StatusCode::UNAUTHORIZED);
    }
}

#[tokio::test]
async fn the_authors_find_a_guest_s_feedback_under_the_name_they_go_by_and_among_the_givers() {
    // given: priya's feedback given on the loom's copy
    let feedback = priya_joined().await;
    let priya = as_guest(&feedback, "guest_priya");
    let given = drafted(&priya, a_passage(), saying("This stopped me.")).await;
    submitting_on(&priya, READING_COPY).await.assert_status_ok();
    let ada = as_(&feedback, "account_ada");

    // when: ada, an owner, reads the copy's feedback and asks who gave feedback in the project
    let seen = on_the_copy(&ada).await;
    let givers = ada
        .get("/feedback/givers?project=project_loom")
        .await
        .json::<Vec<ListedGiverDTO>>();

    // then: the piece is named by the name priya goes by
    let hers = seen
        .iter()
        .find(|piece| piece.id == given.id)
        .expect("ada finds priya's feedback");
    assert_eq!(hers.written_by.as_deref(), Some("Priya"));
    assert!(hers.by_a_guest, "the authors see she is a guest");
    // and: priya is among the givers, as a guest, by her name
    assert!(givers.contains(&ListedGiverDTO {
        giver: "guest:guest_priya".to_owned(),
        by_you: false,
        name: Some("Priya".to_owned()),
    }));
    // and: what she gave is found by her alone
    let hers_alone = ada
        .get("/feedback/on?project=project_loom&given_by=guest:guest_priya")
        .await
        .json::<Vec<FeedbackDTO>>();
    assert_eq!(
        hers_alone.iter().map(|piece| &piece.id).collect::<Vec<_>>(),
        vec![&given.id]
    );

    // when: priya goes by another name
    feedback
        .guest_renamed(None, &GuestId::from("guest_priya"), "Priya R.", 2)
        .await
        .expect("hearing a guest renamed should succeed");

    // then: her feedback is named by it
    let renamed = on_the_copy(&ada).await;
    assert_eq!(
        renamed
            .iter()
            .find(|piece| piece.id == given.id)
            .and_then(|piece| piece.written_by.as_deref()),
        Some("Priya R.")
    );
}
