use access::HearsAccess;
use accounts_support::HearsAccountNames;
use axum::http::StatusCode;
use axum_test::{TestResponse, TestServer};
use std::sync::Arc;

use clock::TickingClock;
use eventsourcing::{AccountId, Agent, AggregateId, EventStore, GuestId, Version};
use feedback_contract::{
    AboutDTO, CommentBlockDTO, CommentRunDTO, DraftFeedbackRequest, FeedbackDTO, MentionableDTO,
    MentionedDTO, ReadingCopyPlaceDTO, RewriteFeedbackRequest, refused,
};
use feedback_core::{
    FeedbackEvent, KIND, KnownProjectGuestLink, MentionedReader, ReadingCopyLink, SharedSubject,
};
use guests_support::{HearsGuestAccess, Subject};

use crate::support;
use crate::support::{CLOSING_COPY, NOW, READING_COPY};
use crate::wiring;
use crate::wiring::Fed;

/// A comment mentioning someone, by their account, and saying a few words after.
fn mentioning(account: &str, then: &str) -> Vec<CommentBlockDTO> {
    mentioning_who(
        MentionedDTO::Account {
            account: account.to_owned(),
        },
        then,
    )
}

/// A comment mentioning a guest without an account, and saying a few words after.
fn mentioning_a_guest(guest: &str, then: &str) -> Vec<CommentBlockDTO> {
    mentioning_who(
        MentionedDTO::Guest {
            guest: guest.to_owned(),
        },
        then,
    )
}

fn mentioning_who(who: MentionedDTO, then: &str) -> Vec<CommentBlockDTO> {
    vec![CommentBlockDTO::Paragraph {
        runs: vec![
            CommentRunDTO::Mention {
                who,
                name: None,
                in_project: false,
            },
            CommentRunDTO::Text {
                text: then.to_owned(),
                emphasis: false,
                strong: false,
                link: None,
            },
        ],
    }]
}

async fn drafting(server: &TestServer, comment: Vec<CommentBlockDTO>) -> TestResponse {
    server
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            visibility: feedback_contract::VisibilityDTO::Members,
            about: support::a_passage(),
            comment,
        })
        .await
}

/// The first run of what a piece says.
fn first_run(piece: &FeedbackDTO) -> CommentRunDTO {
    match &piece.comment[0] {
        CommentBlockDTO::Paragraph { runs } => runs[0].clone(),
        other => panic!("a paragraph, not {other:?}"),
    }
}

#[tokio::test]
async fn a_guest_who_gave_no_feedback_on_the_copy_is_mentioned_by_nobody() {
    // given: ada, an owner of the loom, and nobody else given feedback on its copy
    let feedback = wiring::a_workbench().await;
    let ada = support::as_(&feedback, "account_ada");

    // when: she drafts a comment mentioning a guest
    let mentioning_a_guest = drafting(
        &ada,
        vec![CommentBlockDTO::Paragraph {
            runs: vec![CommentRunDTO::Mention {
                who: MentionedDTO::Guest {
                    guest: "guest_priya".to_owned(),
                },
                name: None,
                in_project: false,
            }],
        }],
    )
    .await;

    // then: the mention is refused
    mentioning_a_guest.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(
        support::refusal(&mentioning_a_guest),
        refused::MENTION_UNKNOWN
    );
}

#[tokio::test]
async fn the_members_of_a_project_are_offered_by_the_names_they_go_by_to_whoever_reads_it() {
    // given: the loom, with ada, its owner, and bea, its reader, named, and otto and hedy, its authors, not
    let feedback = wiring::a_workbench().await;
    let asking = |account| {
        support::as_(&feedback, account)
            .get("/feedback/mentionable?project=project_loom&subject=reading_copy:copy_loom")
    };

    // when: bea asks whom its feedback may mention
    let offered = asking("account_bea").await;

    // then: ada and bea are offered by their names, those without one left out
    offered.assert_status_ok();
    assert_eq!(
        offered.json::<Vec<MentionableDTO>>(),
        vec![
            MentionableDTO {
                who: MentionedDTO::Account {
                    account: "account_ada".to_owned(),
                },
                name: "Ada".to_owned(),
            },
            MentionableDTO {
                who: MentionedDTO::Account {
                    account: "account_bea".to_owned(),
                },
                name: "Bea".to_owned(),
            },
        ]
    );

    // when: someone outside the loom asks the same
    let outside = asking("account_mallory").await;

    // then: the project is not there for them
    outside.assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn someone_in_the_project_is_mentioned_and_named_as_they_go_by_now() {
    // given: ada, an owner, and bea, a reader, in the loom
    let feedback = wiring::a_workbench().await;
    let ada = support::as_(&feedback, "account_ada");

    // when: ada drafts a comment mentioning bea
    let response = drafting(&ada, mentioning("account_bea", " which boats?")).await;

    // then: it is kept, the mention named as bea goes by
    response.assert_status(StatusCode::CREATED);
    assert_eq!(
        first_run(&response.json::<FeedbackDTO>()),
        CommentRunDTO::Mention {
            who: MentionedDTO::Account {
                account: "account_bea".to_owned(),
            },
            name: Some("Bea".to_owned()),
            in_project: true,
        }
    );
    // and: so it is read back
    let drafts = ada
        .get("/feedback/drafts?subjects=reading_copy:copy_loom")
        .await
        .json::<Vec<FeedbackDTO>>();
    assert_eq!(
        first_run(&drafts[0]),
        CommentRunDTO::Mention {
            who: MentionedDTO::Account {
                account: "account_bea".to_owned(),
            },
            name: Some("Bea".to_owned()),
            in_project: true,
        }
    );
}

#[tokio::test]
async fn nobody_outside_the_project_is_mentioned_in_a_draft_a_change_or_a_reply() {
    // given: ada's comment given in the loom, and grace, who is in no project of it
    let feedback = wiring::a_workbench().await;
    let ada = support::as_(&feedback, "account_ada");
    let given = support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    support::submitting_on(&ada, "copy_loom")
        .await
        .assert_status_ok();

    // when: ada mentions grace in a draft, in a change, and in a reply
    let in_a_draft = drafting(&ada, mentioning("account_grace", " look.")).await;
    let in_a_change = ada
        .put(&format!("/feedback/{}/comment", given.id))
        .json(&RewriteFeedbackRequest {
            comment: mentioning("account_grace", " look."),
        })
        .await;
    let in_a_reply = ada
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            visibility: feedback_contract::VisibilityDTO::Members,
            about: AboutDTO::Feedback {
                feedback: given.id.clone(),
            },
            comment: mentioning("account_grace", " look."),
        })
        .await;

    // then: each is refused, as only someone in the project is mentioned
    for refused_one in [in_a_draft, in_a_change, in_a_reply] {
        refused_one.assert_status(StatusCode::BAD_REQUEST);
        assert_eq!(support::refusal(&refused_one), refused::MENTION_UNKNOWN);
    }
}

#[tokio::test]
async fn someone_mentioned_whose_account_is_gone_is_named_no_more() {
    // given: ada's draft mentioning bea
    let feedback = wiring::a_workbench().await;
    let ada = support::as_(&feedback, "account_ada");
    drafting(&ada, mentioning("account_bea", " which boats?"))
        .await
        .assert_status(StatusCode::CREATED);

    // when: bea's account is deleted
    feedback
        .forget_account_name(None, &AccountId::from("account_bea"), clock::at(NOW))
        .await
        .expect("forgetting the name should succeed");

    // then: the mention stays, naming nobody
    let drafts = ada
        .get("/feedback/drafts?subjects=reading_copy:copy_loom")
        .await
        .json::<Vec<FeedbackDTO>>();
    assert_eq!(
        first_run(&drafts[0]),
        CommentRunDTO::Mention {
            who: MentionedDTO::Account {
                account: "account_bea".to_owned(),
            },
            name: None,
            in_project: true,
        }
    );
}

#[tokio::test]
async fn someone_mentioned_who_left_the_project_is_still_named_and_the_comment_still_changed_but_not_mentioned_anew()
 {
    // given: ada's draft mentioning bea
    let feedback = wiring::a_workbench().await;
    let ada = support::as_(&feedback, "account_ada");
    let draft = drafting(&ada, mentioning("account_bea", " which boats?"))
        .await
        .json::<FeedbackDTO>();

    // when: bea leaves the loom
    feedback
        .remember_role(
            None,
            "project_loom",
            &AccountId::from("account_bea"),
            Version::of(10),
            None,
        )
        .await
        .expect("hearing bea leave should succeed");

    // then: the mention still names her, as no longer in the project
    let drafts = ada
        .get("/feedback/drafts?subjects=reading_copy:copy_loom")
        .await
        .json::<Vec<FeedbackDTO>>();
    assert_eq!(
        first_run(&drafts[0]),
        CommentRunDTO::Mention {
            who: MentionedDTO::Account {
                account: "account_bea".to_owned(),
            },
            name: Some("Bea".to_owned()),
            in_project: false,
        }
    );

    // when: ada changes the draft, still mentioning bea
    let changed = ada
        .put(&format!("/feedback/{}/comment", draft.id))
        .json(&RewriteFeedbackRequest {
            comment: mentioning("account_bea", " which ships?"),
        })
        .await;
    // then: it is changed, as bea was mentioned before
    changed.assert_status_ok();

    // when: ada mentions bea in a new draft
    let anew = drafting(&ada, mentioning("account_bea", " look.")).await;
    // then: it is refused, as bea is in the project no more
    anew.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(support::refusal(&anew), refused::MENTION_UNKNOWN);
}

/// Who may be mentioned on a subject, named as `subjects=` names it, as ada asks, by name.
async fn offered_on(feedback: &Fed, subject: &str) -> Vec<String> {
    support::as_(feedback, "account_ada")
        .get(&format!(
            "/feedback/mentionable?project=project_loom&subject={subject}"
        ))
        .await
        .json::<Vec<MentionableDTO>>()
        .into_iter()
        .map(|offered| offered.name)
        .collect()
}

/// A guest, or an account outside the project, let in to the copy under a name, who comments on it.
async fn gave_on(feedback: &Fed, copy: &str, who: Agent, name: &str) {
    feedback
        .let_guest_in(
            None,
            &who,
            &Subject::new("reading_copy", copy),
            1,
            clock::at(1_000),
        )
        .await
        .expect("hearing of a guest should succeed");
    let server = match &who {
        Agent::Guest(guest) => {
            feedback
                .remember_guest_name(None, guest, name, 1)
                .await
                .expect("hearing a guest's name should succeed");
            support::as_guest(feedback, guest.as_str())
        }
        Agent::Account(account) => {
            feedback
                .remember_account_name(None, account, name)
                .await
                .expect("hearing a name should succeed");
            support::as_(feedback, account.as_str())
        }
        Agent::Local | Agent::System => panic!("only a guest or an account gives feedback"),
    };
    support::drafted(
        &server,
        AboutDTO::ReadingCopy {
            reading_copy: copy.to_owned(),
            place: ReadingCopyPlaceDTO::Whole,
        },
        support::saying("Lovely."),
    )
    .await;
    support::submitting_on(&server, copy)
        .await
        .assert_status(StatusCode::OK);
}

/// Whom the loom knows a guest as, joined and consenting to mentions by mail or not.
async fn known_as(feedback: &Fed, guest: &str, consents: bool) {
    let known = KnownProjectGuestLink::from(format!("known_{guest}"));
    feedback
        .remember_guest_known_as(None, &known, &GuestId::from(guest), clock::at(1_000), 1)
        .await
        .expect("hearing of a known guest should succeed");
    feedback
        .remember_consent_to_mentions(None, &known, consents, clock::at(1_000), 2)
        .await
        .expect("hearing a consent should succeed");
}

#[tokio::test]
async fn on_a_copy_whoever_gave_feedback_there_is_offered_besides_a_guest_only_where_they_consent()
{
    // given: on the loom's copy, priya, a guest consenting to mentions by mail, jonas, one not,
    // and marta, an account outside the project, each gave feedback
    let feedback = three_gave_on_the_copy().await;

    // when: ada asks whom the copy's feedback may mention, a thread's there, and the weft's, where nobody gave any
    let thread = support::on_the_copy(&support::as_(&feedback, "account_ada")).await[0]
        .id
        .clone();
    let on_the_loom = offered_on(&feedback, &format!("reading_copy:{READING_COPY}")).await;
    let in_a_thread = offered_on(&feedback, &format!("feedback:{thread}")).await;
    let on_the_weft = offered_on(&feedback, "reading_copy:copy_weft").await;

    // then: on the copy and in its thread the members, then marta and priya, and not jonas;
    // on the weft the members alone
    assert_eq!(on_the_loom, ["Ada", "Bea", "Marta", "Priya"]);
    assert_eq!(in_a_thread, on_the_loom);
    assert_eq!(on_the_weft, ["Ada", "Bea"]);
}

#[tokio::test]
async fn once_a_copy_closed_nobody_but_the_members_is_offered_on_it() {
    // given: marta, an account outside the project, gave feedback on a copy that closes a day from now
    let clock = Arc::new(TickingClock::at(clock::at(NOW)));
    let feedback = wiring::a_workbench_on(clock.clone()).await;
    gave_on(
        &feedback,
        CLOSING_COPY,
        Agent::Account(AccountId::from("account_marta")),
        "Marta",
    )
    .await;
    assert_eq!(
        offered_on(&feedback, &format!("reading_copy:{CLOSING_COPY}")).await,
        ["Ada", "Bea", "Marta"]
    );

    // when: two days pass
    clock.set(clock::at(NOW + 2 * 24 * 60 * 60));

    // then: only the members are offered on it
    assert_eq!(
        offered_on(&feedback, &format!("reading_copy:{CLOSING_COPY}")).await,
        ["Ada", "Bea"]
    );
}

/// The feedback, on whose copy of the loom priya, a guest consenting to mentions by mail, jonas, one not,
/// and marta, an account outside the project, each gave feedback.
async fn three_gave_on_the_copy() -> Fed {
    let feedback = wiring::a_workbench().await;
    for (guest, name, consents) in [
        ("guest_priya", "Priya", true),
        ("guest_jonas", "Jonas", false),
    ] {
        gave_on(
            &feedback,
            READING_COPY,
            Agent::Guest(GuestId::from(guest)),
            name,
        )
        .await;
        known_as(&feedback, guest, consents).await;
    }
    gave_on(
        &feedback,
        READING_COPY,
        Agent::Account(AccountId::from("account_marta")),
        "Marta",
    )
    .await;

    feedback
}

#[tokio::test]
async fn whoever_is_offered_on_a_copy_is_mentioned_there_by_name_and_nobody_else() {
    // given: priya, consenting, jonas, not, and marta, outside the project, gave feedback on the loom's copy
    let feedback = three_gave_on_the_copy().await;
    let ada = support::as_(&feedback, "account_ada");

    // when: ada drafts a comment mentioning priya, one mentioning marta, and one mentioning jonas
    let priya = drafting(&ada, mentioning_a_guest("guest_priya", " which boats?")).await;
    let marta = drafting(&ada, mentioning("account_marta", " agreed?")).await;
    let jonas = drafting(&ada, mentioning_a_guest("guest_jonas", " which boats?")).await;

    // then: priya and marta are mentioned by the names they go by, neither in the project
    priya.assert_status(StatusCode::CREATED);
    assert_eq!(
        first_run(&priya.json::<FeedbackDTO>()),
        CommentRunDTO::Mention {
            who: MentionedDTO::Guest {
                guest: "guest_priya".to_owned(),
            },
            name: Some("Priya".to_owned()),
            in_project: false,
        }
    );
    marta.assert_status(StatusCode::CREATED);
    assert_eq!(
        first_run(&marta.json::<FeedbackDTO>()),
        CommentRunDTO::Mention {
            who: MentionedDTO::Account {
                account: "account_marta".to_owned(),
            },
            name: Some("Marta".to_owned()),
            in_project: false,
        }
    );
    // and: jonas, who does not consent, is refused
    jonas.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(support::refusal(&jonas), refused::MENTION_UNKNOWN);

    // when: ada replies in a thread on the copy, mentioning priya, and rewrites her draft to mention jonas
    let thread = support::on_the_copy(&ada).await[0].id.clone();
    let replying = ada
        .post("/feedback")
        .json(&DraftFeedbackRequest {
            visibility: feedback_contract::VisibilityDTO::Members,
            about: AboutDTO::Feedback { feedback: thread },
            comment: mentioning_a_guest("guest_priya", " see?"),
        })
        .await;
    let rewriting = ada
        .put(&format!(
            "/feedback/{}/comment",
            marta.json::<FeedbackDTO>().id
        ))
        .json(&RewriteFeedbackRequest {
            comment: mentioning_a_guest("guest_jonas", " agreed?"),
        })
        .await;

    // then: the reply is sent, and the rewriting refused
    replying.assert_status(StatusCode::CREATED);
    rewriting.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(support::refusal(&rewriting), refused::MENTION_UNKNOWN);
}

#[tokio::test]
async fn an_account_outside_the_project_is_told_apart_with_the_copy_it_reads_the_mention_in() {
    // given: marta, outside the loom project, gave feedback on its copy
    let feedback = wiring::a_workbench().await;
    let events = feedback.events();
    gave_on(
        &feedback,
        READING_COPY,
        Agent::Account(AccountId::from("account_marta")),
        "Marta",
    )
    .await;
    let ada = support::as_(&feedback, "account_ada");

    // when: ada gives a comment mentioning marta and bea, who reads the project
    let mut comment = mentioning("account_marta", " and ");
    comment.extend(mentioning("account_bea", " agreed?"));
    let piece = drafting(&ada, comment).await.json::<FeedbackDTO>().id;
    support::submitting_on(&ada, READING_COPY)
        .await
        .assert_status_ok();

    // then: both are told of it, marta as a guest, reading it in the loom's copy
    let kept = events
        .read_from(
            None,
            &AggregateId::from(piece.as_str()),
            KIND,
            Version::ZERO,
        )
        .await
        .expect("reading the stream should succeed");
    let Some(FeedbackEvent::Mentioned { readers, .. }) =
        kept.last().map(|recorded| &recorded.event)
    else {
        panic!("the last event tells of the mention");
    };
    assert_eq!(
        readers,
        &vec![
            MentionedReader::AccountAsGuest {
                account: AccountId::from("account_marta"),
                subject: SharedSubject::ReadingCopy(ReadingCopyLink::from(READING_COPY)),
            },
            MentionedReader::Account(AccountId::from("account_bea")),
        ]
    );
}
