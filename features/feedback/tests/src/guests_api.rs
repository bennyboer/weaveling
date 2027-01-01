use access::HearsAccess;
use axum::http::StatusCode;
use eventsourcing::{AccountId, Agent, AggregateId, EventStore, GuestId, Version};
use feedback_contract::{
    AboutDTO, CommentBlockDTO, CommentRunDTO, DraftFeedbackRequest, FeedbackDTO, ListedGiverDTO,
    MentionedDTO, ReadingCopyPlaceDTO, RewriteFeedbackRequest, refused,
};
use feedback_core::{FeedbackEvent, GuestGiver, KIND, ReadingCopyLink, Submission};
use feedback_messaging::{DropDraftsOfGuestsGoneListener, EraseCommentsOfGuestsForgottenListener};
use guests_support::{HearsGuestAccess, Subject};
use inbox::{InMemoryInbox, InboxedEffect};
use messaging::{Listener, Message, RoutingKey};
use serde_json::json;
use std::sync::Arc;
use transactions::InMemoryTransactions;

use crate::support;
use crate::support::READING_COPY;
use crate::wiring;
use crate::wiring::Fed;

/// The feedback, having heard that priya joined the loom's copy as a guest.
async fn priya_joined() -> Fed {
    let feedback = wiring::a_workbench().await;
    feedback
        .let_guest_in(
            None,
            &Agent::Guest(GuestId::from("guest_priya")),
            &Subject::new("reading_copy", READING_COPY),
            1,
            clock::at(1_000),
        )
        .await
        .expect("hearing of a guest should succeed");
    feedback
        .remember_guest_name(None, &GuestId::from("guest_priya"), "Priya", 1)
        .await
        .expect("hearing a guest's name should succeed");

    feedback
}

#[tokio::test]
async fn a_guest_writes_nothing_for_the_readers() {
    // given: priya, a guest of the loom's copy
    let feedback = priya_joined().await;

    // when: she asks to draft a comment for the readers
    let asked = support::as_guest(&feedback, "guest_priya")
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            visibility: feedback_contract::VisibilityDTO::Readers,
            about: support::a_passage(),
            comment: support::saying("Mine."),
        })
        .await;

    // then: it is refused, as comments for the readers are the authors'
    asked.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(
        support::refusal(&asked),
        refused::FOR_THE_READERS_BY_AUTHORS
    );
}

#[tokio::test]
async fn a_guest_drafts_submits_rewrites_and_deletes_their_own_feedback_on_their_copy() {
    // given: priya, a guest of the loom's copy
    let feedback = priya_joined().await;
    let priya = support::as_guest(&feedback, "guest_priya");

    // when: she drafts on a passage, and submits it
    let draft = support::drafted(
        &priya,
        support::a_passage(),
        support::saying("This stopped me."),
    )
    .await;
    support::submitting_on(&priya, READING_COPY)
        .await
        .assert_status_ok();

    // then: she finds it given, as hers
    let seen = support::on_the_copy(&priya).await;
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].id, draft.id);
    assert!(!seen[0].draft);
    assert!(seen[0].by_you);
    // and: ada, an owner, finds it given too
    assert!(
        support::on_the_copy(&support::as_(&feedback, "account_ada"))
            .await
            .iter()
            .any(|piece| piece.id == draft.id)
    );

    // when: she rewrites it, then deletes it
    priya
        .put(&format!("/feedback/{}/comment", draft.id))
        .json(&RewriteFeedbackRequest {
            comment: support::saying("This stopped me, twice."),
        })
        .await
        .assert_status_ok();
    priya
        .delete(&format!("/feedback/{}", draft.id))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: nothing of hers is left
    assert_eq!(support::on_the_copy(&priya).await, vec![]);
}

#[tokio::test]
async fn a_guest_finds_only_their_own_feedback() {
    // given: ada's feedback given on the loom's copy, and priya, a guest of it
    let feedback = priya_joined().await;
    let ada = support::as_(&feedback, "account_ada");
    support::drafted(&ada, support::a_passage(), support::saying("Mine.")).await;
    support::submitting_on(&ada, READING_COPY)
        .await
        .assert_status_ok();
    let given = support::on_the_copy(&ada).await;
    assert_eq!(given.len(), 1);

    // when: priya asks for the feedback on the copy, and for ada's piece by its id
    let priya = support::as_guest(&feedback, "guest_priya");
    let seen = support::on_the_copy(&priya).await;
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
    let priya = support::as_guest(&feedback, "guest_priya");
    let mallory = support::as_guest(&feedback, "guest_mallory");
    let on_another = AboutDTO::ReadingCopy {
        reading_copy: "copy_weft".to_owned(),
        place: ReadingCopyPlaceDTO::Whole,
    };

    // when: priya drafts on another copy of the same project, and asks for its feedback and the project's
    let drafted_elsewhere = priya
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            visibility: feedback_contract::VisibilityDTO::Members,
            about: on_another,
            comment: support::saying("Elsewhere."),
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
            visibility: feedback_contract::VisibilityDTO::Members,
            about: support::a_passage(),
            comment: support::saying("Me too."),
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
async fn a_guest_finds_the_feedback_on_their_copy_no_more_once_it_closes() {
    // given: priya, a guest of the copy that closes a day after now
    let clock = Arc::new(clock::TickingClock::at(clock::at(support::NOW)));
    let feedback = wiring::a_workbench_on(clock.clone()).await;
    feedback
        .let_guest_in(
            None,
            &Agent::Guest(GuestId::from("guest_priya")),
            &Subject::new("reading_copy", support::CLOSING_COPY),
            1,
            clock::at(1_000),
        )
        .await
        .expect("hearing of a guest should succeed");
    let priya = support::as_guest(&feedback, "guest_priya");
    let asked = format!(
        "/feedback/on?subjects=reading_copy:{}",
        support::CLOSING_COPY
    );
    priya.get(&asked).await.assert_status_ok();

    // when: two days pass, and the copy closes
    clock.set(clock::at(support::NOW + 2 * 24 * 60 * 60));

    // then: its feedback is not there for her
    priya.get(&asked).await.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn while_its_project_lies_in_the_trash_a_guest_finds_and_gives_no_feedback_on_their_copy() {
    // given: priya, a guest of the loom's copy
    let feedback = priya_joined().await;
    let priya = support::as_guest(&feedback, "guest_priya");
    let asked = format!("/feedback/on?subjects=reading_copy:{READING_COPY}");
    let draft = || {
        priya.post("/feedback").json(&DraftFeedbackRequest {
            visibility: feedback_contract::VisibilityDTO::Members,
            about: support::a_passage(),
            comment: support::saying("Still here?"),
        })
    };

    // when: the loom is put in the trash
    feedback
        .remember_trash(None, "project_loom", Version::of(1), true)
        .await
        .expect("remembering should succeed");

    // then: its copy's feedback is not there for her, and she gives none
    priya.get(&asked).await.assert_status(StatusCode::NOT_FOUND);
    draft().await.assert_status(StatusCode::NOT_FOUND);

    // when: the loom is taken out of the trash again
    feedback
        .remember_trash(None, "project_loom", Version::of(2), false)
        .await
        .expect("remembering should succeed");

    // then: she finds its feedback and gives hers again
    priya.get(&asked).await.assert_status_ok();
    draft().await.assert_status(StatusCode::CREATED);
}

#[tokio::test]
async fn a_guest_mentions_nobody() {
    // given: priya, a guest of the loom's copy
    let feedback = priya_joined().await;
    let priya = support::as_guest(&feedback, "guest_priya");

    // when: she drafts mentioning ada, a reader of the project
    let mentioning = priya
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            visibility: feedback_contract::VisibilityDTO::Members,
            about: support::a_passage(),
            comment: vec![CommentBlockDTO::Paragraph {
                runs: vec![CommentRunDTO::Mention {
                    who: MentionedDTO::Account {
                        account: "account_ada".to_owned(),
                    },
                    name: None,
                    in_project: false,
                }],
            }],
        })
        .await;

    // then: it is refused, as a guest learns nobody in the project
    mentioning.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(support::refusal(&mentioning), refused::MENTION_UNKNOWN);
}

#[tokio::test]
async fn what_the_authors_do_with_feedback_does_not_admit_a_guest() {
    // given: priya's feedback given on the loom's copy
    let feedback = priya_joined().await;
    let priya = support::as_guest(&feedback, "guest_priya");
    let given = support::drafted(&priya, support::a_passage(), support::saying("Given.")).await;
    support::submitting_on(&priya, READING_COPY)
        .await
        .assert_status_ok();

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
async fn the_authors_find_the_feedback_of_a_guest_under_the_name_they_go_by_and_among_the_givers() {
    // given: priya's feedback given on the loom's copy
    let feedback = priya_joined().await;
    let priya = support::as_guest(&feedback, "guest_priya");
    let given = support::drafted(
        &priya,
        support::a_passage(),
        support::saying("This stopped me."),
    )
    .await;
    support::submitting_on(&priya, READING_COPY)
        .await
        .assert_status_ok();
    let ada = support::as_(&feedback, "account_ada");

    // when: ada, an owner, reads the copy's feedback and asks who gave feedback in the project
    let seen = support::on_the_copy(&ada).await;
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
        .remember_guest_name(None, &GuestId::from("guest_priya"), "Priya R.", 2)
        .await
        .expect("hearing a guest renamed should succeed");

    // then: her feedback is named by it
    let renamed = support::on_the_copy(&ada).await;
    assert_eq!(
        renamed
            .iter()
            .find(|piece| piece.id == given.id)
            .and_then(|piece| piece.written_by.as_deref()),
        Some("Priya R.")
    );
}

async fn replying(
    server: &axum_test::TestServer,
    to: &str,
    comment: &str,
) -> axum_test::TestResponse {
    server
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            visibility: feedback_contract::VisibilityDTO::Members,
            about: AboutDTO::Feedback {
                feedback: to.to_owned(),
            },
            comment: support::saying(comment),
        })
        .await
}

async fn thread_of(server: &axum_test::TestServer, root: &str) -> axum_test::TestResponse {
    server
        .get(&format!("/feedback/on?subjects=feedback:{root}"))
        .await
}

#[tokio::test]
async fn a_guest_follows_the_replies_to_their_feedback_and_replies_in_their_thread() {
    // given: priya's feedback given on the loom's copy
    let feedback = priya_joined().await;
    let priya = support::as_guest(&feedback, "guest_priya");
    let given = support::drafted(
        &priya,
        support::a_passage(),
        support::saying("This stopped me."),
    )
    .await;
    support::submitting_on(&priya, READING_COPY)
        .await
        .assert_status_ok();
    let ada = support::as_(&feedback, "account_ada");

    // when: ada replies to it, and priya replies in turn
    replying(&ada, &given.id, "Why so?")
        .await
        .assert_status(StatusCode::CREATED);
    replying(&priya, &given.id, "The boats.")
        .await
        .assert_status(StatusCode::CREATED);

    // then: priya finds both replies in her thread, ada's named by ada's name
    let thread = thread_of(&priya, &given.id)
        .await
        .json::<Vec<FeedbackDTO>>();
    assert_eq!(
        thread
            .iter()
            .map(|reply| (reply.written_by.as_deref(), reply.by_you))
            .collect::<Vec<_>>(),
        vec![(Some("Ada"), false), (Some("Priya"), true)]
    );
    // and: she finds her piece counted with both
    let counted = priya
        .get(&format!("/feedback/counts?subjects=feedback:{}", given.id))
        .await;
    counted.assert_status_ok();
    // and: ada finds priya's reply, marked as a guest's
    let seen_by_ada = thread_of(&ada, &given.id).await.json::<Vec<FeedbackDTO>>();
    assert!(seen_by_ada[1].by_a_guest);
}

#[tokio::test]
async fn a_guest_follows_no_thread_but_their_own() {
    // given: ada's feedback given on the loom's copy, a reply on it, and priya, a guest of the copy
    let feedback = priya_joined().await;
    let ada = support::as_(&feedback, "account_ada");
    let hers = support::drafted(&ada, support::a_passage(), support::saying("Mine.")).await;
    support::submitting_on(&ada, READING_COPY)
        .await
        .assert_status_ok();
    replying(&ada, &hers.id, "And more.")
        .await
        .assert_status(StatusCode::CREATED);
    let priya = support::as_guest(&feedback, "guest_priya");

    // when: priya asks for ada's thread, and replies in it
    let asked = thread_of(&priya, &hers.id).await;
    let replied = replying(&priya, &hers.id, "Me too.").await;

    // then: neither is there for her
    asked.assert_status(StatusCode::NOT_FOUND);
    replied.assert_status(StatusCode::NOT_FOUND);
}

/// The feedback, having heard that marta, an account outside the loom project, joined its copy as herself.
async fn marta_joined() -> Fed {
    let feedback = wiring::a_workbench().await;
    feedback
        .let_guest_in(
            None,
            &Agent::Account(AccountId::from("account_marta")),
            &Subject::new("reading_copy", READING_COPY),
            1,
            clock::at(1_000),
        )
        .await
        .expect("hearing of an account that joined should succeed");

    feedback
}

#[tokio::test]
async fn an_account_let_in_to_a_copy_gives_feedback_there_as_a_guest_and_is_marked_as_one() {
    // given: ada's feedback given on the loom's copy, and marta, an account outside the project, let in to it
    let feedback = marta_joined().await;
    let ada = support::as_(&feedback, "account_ada");
    support::drafted(&ada, support::a_passage(), support::saying("Mine.")).await;
    support::submitting_on(&ada, READING_COPY)
        .await
        .assert_status_ok();
    let marta = support::as_(&feedback, "account_marta");

    // when: marta drafts on a passage, and submits it
    let hers = support::drafted(
        &marta,
        support::a_passage(),
        support::saying("This stopped me."),
    )
    .await;
    support::submitting_on(&marta, READING_COPY)
        .await
        .assert_status_ok();

    // then: she finds her own alone on the copy, not ada's
    let seen = support::on_the_copy(&marta).await;
    assert_eq!(
        seen.iter().map(|piece| &piece.id).collect::<Vec<_>>(),
        vec![&hers.id]
    );
    assert!(seen[0].by_you);
    // and: ada finds it marked as a guest's, as marta is one to the project
    let given = support::on_the_copy(&ada).await;
    let found = given
        .iter()
        .find(|piece| piece.id == hers.id)
        .expect("ada finds marta's feedback");
    assert!(found.by_a_guest);
    // and: ada's own is no guest's
    assert!(
        given
            .iter()
            .filter(|piece| piece.id != hers.id)
            .all(|piece| !piece.by_a_guest)
    );

    // when: ada replies to it, and marta replies in turn
    for (server, said) in [(&ada, "Why so?"), (&marta, "The boats.")] {
        server
            .post("/feedback")
            .json(&DraftFeedbackRequest {
                visibility: feedback_contract::VisibilityDTO::Members,
                about: AboutDTO::Feedback {
                    feedback: hers.id.clone(),
                },
                comment: support::saying(said),
            })
            .await
            .assert_status(StatusCode::CREATED);
    }

    // then: marta follows her thread, and ada finds marta's reply marked as a guest's and her own not
    let thread = |server: &axum_test::TestServer| {
        server.get(&format!("/feedback/on?subjects=feedback:{}", hers.id))
    };
    let followed = thread(&marta).await;
    followed.assert_status_ok();
    assert_eq!(followed.json::<Vec<FeedbackDTO>>().len(), 2);
    let seen_by_ada = thread(&ada).await.json::<Vec<FeedbackDTO>>();
    assert_eq!(
        seen_by_ada
            .iter()
            .map(|reply| reply.by_a_guest)
            .collect::<Vec<_>>(),
        vec![false, true]
    );
}

#[tokio::test]
async fn an_account_let_in_to_a_copy_mentions_nobody_and_finds_nothing_else_of_the_project() {
    // given: marta, an account outside the loom project, let in to its copy
    let feedback = marta_joined().await;
    let marta = support::as_(&feedback, "account_marta");

    // when: she mentions ada, and asks for the project's feedback, another copy's and what is pending
    let mentioning = marta
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            visibility: feedback_contract::VisibilityDTO::Members,
            about: support::a_passage(),
            comment: vec![CommentBlockDTO::Paragraph {
                runs: vec![CommentRunDTO::Mention {
                    who: MentionedDTO::Account {
                        account: "account_ada".to_owned(),
                    },
                    name: None,
                    in_project: false,
                }],
            }],
        })
        .await;
    let of_the_project = marta.get("/feedback/on?project=project_loom").await;
    let elsewhere = marta
        .get("/feedback/on?subjects=reading_copy:copy_weft")
        .await;
    let pending = marta
        .get(&format!(
            "/feedback/pending?subjects=reading_copy:{READING_COPY}"
        ))
        .await;

    // then: the mention is refused, as she learns nobody in the project
    mentioning.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(support::refusal(&mentioning), refused::MENTION_UNKNOWN);
    // and: none of the rest is there for her
    for refused in [of_the_project, elsewhere, pending] {
        refused.assert_status(StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
async fn an_account_let_in_nowhere_gives_no_feedback_on_a_copy_of_a_project_it_is_not_in() {
    // given: the feedback, having heard of nobody let in
    let feedback = wiring::a_workbench().await;

    // when: marta, an account outside the loom project, drafts on its copy
    let drafting = support::as_(&feedback, "account_marta")
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            visibility: feedback_contract::VisibilityDTO::Members,
            about: support::a_passage(),
            comment: support::saying("Me too."),
        })
        .await;

    // then: the copy is not there for her
    drafting.assert_status(StatusCode::NOT_FOUND);
}

/// The ids of what one finds on the loom's copy, submitted and drafts alike.
async fn ids_on_the_copy(server: &axum_test::TestServer) -> Vec<String> {
    support::on_the_copy(server)
        .await
        .into_iter()
        .map(|piece| piece.id)
        .collect()
}

#[tokio::test]
async fn the_drafts_of_a_guest_on_their_copy_are_dropped_and_what_they_gave_stays() {
    // given: priya gave a comment on the loom's copy and left a draft there, and jonas, another guest, left one too
    let feedback = priya_joined().await;
    feedback
        .let_guest_in(
            None,
            &Agent::Guest(GuestId::from("guest_jonas")),
            &Subject::new("reading_copy", READING_COPY),
            1,
            clock::at(1_000),
        )
        .await
        .expect("hearing of a guest should succeed");
    let priya = support::as_guest(&feedback, "guest_priya");
    let jonas = support::as_guest(&feedback, "guest_jonas");
    let given = support::drafted(&priya, support::a_passage(), support::saying("Given.")).await;
    support::submitting_on(&priya, READING_COPY)
        .await
        .assert_status_ok();
    support::drafted(
        &priya,
        support::a_passage(),
        support::saying("Left unsent."),
    )
    .await;
    let his = support::drafted(&jonas, support::a_passage(), support::saying("His.")).await;
    feedback.settle().await;

    // when: priya's drafts on the copy are dropped
    feedback
        .drop_drafts_of_guest(
            &Agent::Guest(GuestId::from("guest_priya")),
            &ReadingCopyLink::from(READING_COPY),
        )
        .await
        .expect("dropping a guest's drafts should succeed");
    feedback.settle().await;

    // then: what she gave stays, her draft is gone, and jonas keeps his
    assert_eq!(ids_on_the_copy(&priya).await, vec![given.id]);
    assert_eq!(ids_on_the_copy(&jonas).await, vec![his.id]);
}

#[tokio::test]
async fn the_feedback_drops_the_drafts_of_a_guest_forgotten_as_the_guests_tell_it() {
    // given: priya, a guest on the loom's copy, who gave a comment and left a draft there
    let feedback = priya_joined().await;
    let priya = support::as_guest(&feedback, "guest_priya");
    let given = support::drafted(&priya, support::a_passage(), support::saying("Given.")).await;
    support::submitting_on(&priya, READING_COPY)
        .await
        .assert_status_ok();
    support::drafted(
        &priya,
        support::a_passage(),
        support::saying("Left unsent."),
    )
    .await;
    feedback.settle().await;
    let listener = InboxedEffect::new(
        DropDraftsOfGuestsGoneListener::new((*feedback).clone()),
        Arc::new(InMemoryTransactions::new()),
        Arc::new(InMemoryInbox::new(Arc::new(clock::FixedClock::new(
            clock::at(0),
        )))),
    );
    let forgotten = Message::opening(
        RoutingKey::parse(guests_contract::FORGOTTEN).expect("a declared key"),
        json!({
            "event": { "version": 0, "name": "FORGOTTEN" },
            "aggregate": { "id": "guest_priya", "kind": "guest", "version": 4 },
            "agent": { "kind": "system" },
            "occurred_at": "2023-11-14T22:13:20Z",
            "context": {
                "project": "project_loom",
                "subject": format!("reading_copy:{READING_COPY}"),
            },
        }),
        clock::at(1_700_000_000),
    );

    // when: the guests tell she was forgotten
    assert!(listener.hears(&forgotten.routing));
    listener
        .handle(&forgotten)
        .await
        .expect("a guest forgotten is taken in");
    feedback.settle().await;

    // then: her draft is gone, and what she gave stays
    assert_eq!(ids_on_the_copy(&priya).await, vec![given.id]);
}

#[tokio::test]
async fn the_feedback_drops_the_drafts_of_an_account_whose_shut_out_settled_as_the_guests_tell_it()
{
    // given: marta, an account let in to the loom's copy, who left a draft there
    let feedback = wiring::a_workbench().await;
    feedback
        .let_guest_in(
            None,
            &Agent::Account(AccountId::from("account_marta")),
            &Subject::new("reading_copy", READING_COPY),
            1,
            clock::at(1_000),
        )
        .await
        .expect("hearing of an account let in should succeed");
    let marta = support::as_(&feedback, "account_marta");
    support::drafted(
        &marta,
        support::a_passage(),
        support::saying("Left unsent."),
    )
    .await;
    feedback.settle().await;
    let listener = InboxedEffect::new(
        DropDraftsOfGuestsGoneListener::new((*feedback).clone()),
        Arc::new(InMemoryTransactions::new()),
        Arc::new(InMemoryInbox::new(Arc::new(clock::FixedClock::new(
            clock::at(0),
        )))),
    );
    let settled = Message::opening(
        RoutingKey::parse(guests_contract::SHUT_OUT_SETTLED).expect("a declared key"),
        json!({
            "event": { "version": 0, "name": "SHUT_OUT_SETTLED" },
            "aggregate": { "id": "guest_of_marta", "kind": "guest", "version": 3 },
            "agent": { "kind": "system" },
            "occurred_at": "2023-11-14T22:13:20Z",
            "context": {
                "project": "project_loom",
                "subject": format!("reading_copy:{READING_COPY}"),
                "account": "account_marta",
            },
        }),
        clock::at(1_700_000_000),
    );

    // when: the guests tell that her shut-out settled
    assert!(listener.hears(&settled.routing));
    listener
        .handle(&settled)
        .await
        .expect("a shut-out settled is taken in");
    feedback.settle().await;

    // then: her draft is gone
    assert_eq!(ids_on_the_copy(&marta).await, Vec::<String>::new());
}

/// `guest.forgotten` for a guest of the loom's copy, saying whether their comments are to be deleted,
/// and, for an account let in as a guest, naming it.
fn forgotten(guest: &str, delete_comments: bool, account: Option<&str>) -> Message {
    let mut context = json!({
        "project": "project_loom",
        "subject": format!("reading_copy:{READING_COPY}"),
    });
    if let Some(account) = account {
        context["account"] = json!(account);
    }

    Message::opening(
        RoutingKey::parse(guests_contract::FORGOTTEN).expect("a declared key"),
        json!({
            "event": { "version": 0, "name": "FORGOTTEN", "delete_comments": delete_comments },
            "aggregate": { "id": guest, "kind": "guest", "version": 4 },
            "agent": { "kind": "system" },
            "occurred_at": "2023-11-14T22:13:20Z",
            "context": context,
        }),
        clock::at(1_700_000_000),
    )
}

/// The listener erasing the comments of guests forgotten, on an inbox of its own.
fn erasing_listener(feedback: &Fed) -> InboxedEffect<EraseCommentsOfGuestsForgottenListener> {
    InboxedEffect::new(
        EraseCommentsOfGuestsForgottenListener::new((**feedback).clone()),
        Arc::new(InMemoryTransactions::new()),
        Arc::new(InMemoryInbox::new(Arc::new(clock::FixedClock::new(
            clock::at(0),
        )))),
    )
}

#[tokio::test]
async fn a_guest_forgotten_asking_for_their_comments_to_go_finds_them_erased_and_the_replies_on_them_stay()
 {
    // given: priya, a guest on the loom's copy, who gave a comment there, and ada's reply on it
    let feedback = priya_joined().await;
    let priya = support::as_guest(&feedback, "guest_priya");
    let ada = support::as_(&feedback, "account_ada");
    support::drafted(
        &priya,
        support::a_passage(),
        support::saying("Which boats?"),
    )
    .await;
    support::submitting_on(&priya, READING_COPY)
        .await
        .assert_status_ok();
    let given = support::on_the_copy(&ada).await.remove(0);
    let reply = ada
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            visibility: feedback_contract::VisibilityDTO::Members,
            about: AboutDTO::Feedback {
                feedback: given.id.clone(),
            },
            comment: support::saying("The fishing boats."),
        })
        .await;
    reply.assert_status(StatusCode::CREATED);
    let listener = erasing_listener(&feedback);
    let told = forgotten("guest_priya", true, None);

    // when: the guests tell she was forgotten, asking for her comments to go
    assert!(listener.hears(&told.routing));
    listener
        .handle(&told)
        .await
        .expect("a guest forgotten is taken in");
    feedback.settle().await;

    // then: her comment keeps its place, saying nothing and naming nobody
    let seen = support::on_the_copy(&ada).await;
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].id, given.id);
    assert!(seen[0].erased);
    assert!(seen[0].comment.is_empty());
    assert_eq!(seen[0].written_by, None);
    // and: ada's reply on it still reads
    let replies = ada
        .get(&format!("/feedback/on?subjects=feedback:{}", given.id))
        .await
        .json::<Vec<FeedbackDTO>>();
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].comment, support::saying("The fishing boats."));
}

#[tokio::test]
async fn a_guest_forgotten_keeping_their_comments_and_an_account_forgotten_as_a_guest_find_nothing_erased()
 {
    // given: priya, a guest on the loom's copy, and marta, an account let in to it, each having given a comment
    let feedback = priya_joined().await;
    feedback
        .let_guest_in(
            None,
            &Agent::Account(AccountId::from("account_marta")),
            &Subject::new("reading_copy", READING_COPY),
            1,
            clock::at(1_000),
        )
        .await
        .expect("hearing of an account let in should succeed");
    for (server, said) in [
        (support::as_guest(&feedback, "guest_priya"), "Which boats?"),
        (support::as_(&feedback, "account_marta"), "Lovely."),
    ] {
        support::drafted(&server, support::a_passage(), support::saying(said)).await;
        support::submitting_on(&server, READING_COPY)
            .await
            .assert_status_ok();
    }
    let listener = erasing_listener(&feedback);

    // when: the guests tell priya was forgotten keeping her comments,
    // and marta forgotten as a guest asking for hers to go
    for told in [
        forgotten("guest_priya", false, None),
        forgotten("guest_of_marta", true, Some("account_marta")),
    ] {
        listener
            .handle(&told)
            .await
            .expect("a guest forgotten is taken in");
    }
    feedback.settle().await;

    // then: both comments still say what they said
    let seen = support::on_the_copy(&support::as_(&feedback, "account_ada")).await;
    assert_eq!(seen.len(), 2);
    assert!(
        seen.iter()
            .all(|piece| !piece.erased && !piece.comment.is_empty())
    );
}

/// Whether a piece's events keep a guest's name in a submission.
async fn named_in_submissions(feedback: &Fed, piece: &str) -> bool {
    feedback
        .events()
        .read_from(None, &AggregateId::from(piece), KIND, Version::ZERO)
        .await
        .expect("reading the stream should succeed")
        .into_iter()
        .any(|recorded| {
            matches!(
                recorded.event,
                FeedbackEvent::Submitted {
                    submission: Some(Submission {
                        by_a_guest: Some(GuestGiver { name: Some(_) }),
                        ..
                    })
                }
            )
        })
}

/// Priya's comment submitted on a passage of the loom's copy, not yet in the catalog.
async fn priya_submitted_unsettled(feedback: &Fed) -> FeedbackDTO {
    support::drafted(
        &support::as_guest(feedback, "guest_priya"),
        support::a_passage(),
        support::saying("Which boats?"),
    )
    .await;
    let unsettled = axum_test::TestServer::new(
        feedback.unsettled_as(Agent::Guest(GuestId::from("guest_priya"))),
    );
    let response = support::submitting_on(&unsettled, READING_COPY).await;
    response.assert_status_ok();

    response.json::<Vec<FeedbackDTO>>().remove(0)
}

#[tokio::test]
async fn a_comment_heard_of_only_after_its_forgotten_guests_comments_were_erased_is_erased_all_the_same()
 {
    // given: priya's comment on the loom's copy, submitted but not yet in the catalog
    let feedback = priya_joined().await;
    let given = priya_submitted_unsettled(&feedback).await;
    // and: the guests telling she was forgotten asking for her comments to go, taken in before her comment reached the catalog
    erasing_listener(&feedback)
        .handle(&forgotten("guest_priya", true, None))
        .await
        .expect("a guest forgotten is taken in");

    // when: what was published settles
    feedback.settle().await;

    // then: her comment keeps its place, saying nothing and naming nobody
    let seen = support::on_the_copy(&support::as_(&feedback, "account_ada")).await;
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].id, given.id);
    assert!(seen[0].erased);
    assert!(seen[0].comment.is_empty());
    assert_eq!(seen[0].written_by, None);
}

#[tokio::test]
async fn a_comment_heard_of_only_after_its_guest_was_forgotten_keeping_their_comments_keeps_no_name()
 {
    // given: priya's comment on the loom's copy, submitted but not yet in the catalog
    let feedback = priya_joined().await;
    let given = priya_submitted_unsettled(&feedback).await;
    // and: the guests telling she was forgotten keeping her comments, taken in before her comment reached the catalog
    erasing_listener(&feedback)
        .handle(&forgotten("guest_priya", false, None))
        .await
        .expect("a guest forgotten is taken in");

    // when: what was published settles
    feedback.settle().await;

    // then: what her comment's events keep names her no more
    assert!(!named_in_submissions(&feedback, &given.id).await);
    // and: it still says what it said
    let seen = support::on_the_copy(&support::as_(&feedback, "account_ada")).await;
    assert_eq!(seen[0].comment, support::saying("Which boats?"));
}

#[tokio::test]
async fn a_guest_forgotten_keeping_their_comments_leaves_no_name_in_what_they_submitted() {
    // given: priya, a guest on the loom's copy going by Priya, who gave a comment there
    let feedback = priya_joined().await;
    let priya = support::as_guest(&feedback, "guest_priya");
    let given = support::drafted(
        &priya,
        support::a_passage(),
        support::saying("Which boats?"),
    )
    .await;
    support::submitting_on(&priya, READING_COPY)
        .await
        .assert_status_ok();
    assert!(named_in_submissions(&feedback, &given.id).await);

    // when: the guests tell she was forgotten, keeping her comments
    erasing_listener(&feedback)
        .handle(&forgotten("guest_priya", false, None))
        .await
        .expect("a guest forgotten is taken in");
    feedback.settle().await;

    // then: what her comment's events keep names her no more
    assert!(!named_in_submissions(&feedback, &given.id).await);
    // and: it still says what it said
    let seen = support::on_the_copy(&support::as_(&feedback, "account_ada")).await;
    assert_eq!(seen[0].comment, support::saying("Which boats?"));
}
