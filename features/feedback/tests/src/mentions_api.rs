use access::HearsAccess;
use axum::http::StatusCode;
use axum_test::{TestResponse, TestServer};
use eventsourcing::{AccountId, Version};
use feedback_contract::{
    AboutDTO, CommentBlockDTO, CommentRunDTO, DraftFeedbackRequest, FeedbackDTO, MentionableDTO,
    MentionedDTO, RewriteFeedbackRequest, refused,
};

use crate::support::{NOW, a_passage, as_, drafted, feedback, refusal, saying};

/// A comment mentioning someone, by their account, and saying a few words after.
fn mentioning(account: &str, then: &str) -> Vec<CommentBlockDTO> {
    vec![CommentBlockDTO::Paragraph {
        runs: vec![
            CommentRunDTO::Mention {
                who: MentionedDTO::Account {
                    account: account.to_owned(),
                },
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
            about: a_passage(),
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
async fn a_guest_is_mentioned_by_nobody_yet() {
    // given: ada, an owner of the loom
    let feedback = feedback().await;
    let ada = as_(&feedback, "account_ada");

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
    assert_eq!(refusal(&mentioning_a_guest), refused::MENTION_UNKNOWN);
}

#[tokio::test]
async fn the_members_of_a_project_are_offered_by_the_names_they_go_by_to_whoever_reads_it() {
    // given: the loom, with ada, its owner, and bea, its reader, named, and otto and hedy, its authors, not
    let feedback = feedback().await;
    let asking = |account| {
        as_(&feedback, account)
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
    let feedback = feedback().await;
    let ada = as_(&feedback, "account_ada");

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
    let feedback = feedback().await;
    let ada = as_(&feedback, "account_ada");
    let given = drafted(&ada, a_passage(), saying("Which boats?")).await;
    crate::support::submitting_on(&ada, "copy_loom")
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
            about: AboutDTO::Feedback {
                feedback: given.id.clone(),
            },
            comment: mentioning("account_grace", " look."),
        })
        .await;

    // then: each is refused, as only someone in the project is mentioned
    for refused_one in [in_a_draft, in_a_change, in_a_reply] {
        refused_one.assert_status(StatusCode::BAD_REQUEST);
        assert_eq!(refusal(&refused_one), refused::MENTION_UNKNOWN);
    }
}

#[tokio::test]
async fn someone_mentioned_whose_account_is_gone_is_named_no_more() {
    // given: ada's draft mentioning bea
    let feedback = feedback().await;
    let ada = as_(&feedback, "account_ada");
    drafting(&ada, mentioning("account_bea", " which boats?"))
        .await
        .assert_status(StatusCode::CREATED);

    // when: bea's account is deleted
    feedback
        .account_gone(None, &AccountId::from("account_bea"), clock::at(NOW))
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
    let feedback = feedback().await;
    let ada = as_(&feedback, "account_ada");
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
    assert_eq!(refusal(&anew), refused::MENTION_UNKNOWN);
}
