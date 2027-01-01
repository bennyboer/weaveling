use axum::http::StatusCode;
use comments_contract::{
    CommentBlockDTO, CommentDTO, CommentRunDTO, DraftCommentRequest, ReadingCopyPlaceDTO,
    RewriteCommentRequest, SubmitDraftsRequest, refused,
};
use comments_core::COMMENTING_ALLOWED;
use serde_json::Value;

use crate::support;
use crate::wiring;

#[tokio::test]
async fn a_draft_is_written_about_a_passage_a_scene_a_section_or_the_whole_copy() {
    // given: the comments
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");

    // when: ada drafts on each kind of place
    let mut made = Vec::new();
    for about in [
        support::a_passage(),
        support::in_the_copy(ReadingCopyPlaceDTO::Scene {
            scene: "scene_harbour".to_owned(),
        }),
        support::in_the_copy(ReadingCopyPlaceDTO::Section {
            section: "section_morning".to_owned(),
        }),
        support::in_the_copy(ReadingCopyPlaceDTO::Whole),
    ] {
        made.push(support::drafted(&ada, about, support::saying("This stopped me.")).await);
    }

    // then: each is a draft of hers, about what she chose
    for draft in &made {
        assert!(draft.draft);
        assert!(draft.by_you);
        assert_eq!(draft.text, support::saying("This stopped me."));
    }
    assert_eq!(made[0].about, support::a_passage());
    assert_eq!(
        made[3].about,
        support::in_the_copy(ReadingCopyPlaceDTO::Whole)
    );
    // and: she finds them on the copy, in the order she wrote them
    assert_eq!(support::on_the_copy(&ada).await, made);
}

#[tokio::test]
async fn a_draft_is_seen_by_whoever_wrote_it_alone() {
    // given: a draft of ada's
    let comments = wiring::a_workbench().await;
    let draft = support::drafted(
        &support::as_(&comments, "account_ada"),
        support::a_passage(),
        support::saying("Mine."),
    )
    .await;
    let hedy = support::as_(&comments, "account_hedy");

    // expect: hedy finds nothing on the copy
    assert_eq!(support::on_the_copy(&hedy).await, vec![]);
    // and: to her it is not there to rewrite or delete
    hedy.put(&format!("/comments/{}/text", draft.id))
        .json(&RewriteCommentRequest {
            text: support::saying("Not mine."),
        })
        .await
        .assert_status(StatusCode::NOT_FOUND);
    hedy.delete(&format!("/comments/{}", draft.id))
        .await
        .assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_draft_is_rewritten_and_deleted_by_whoever_wrote_it() {
    // given: a draft of ada's
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    let draft = support::drafted(
        &ada,
        support::a_passage(),
        support::saying("First thought."),
    )
    .await;
    // and: what she says now, formatted
    let now = vec![
        CommentBlockDTO::Paragraph {
            runs: vec![
                CommentRunDTO::Text {
                    text: "Second".to_owned(),
                    emphasis: true,
                    strong: true,
                    link: None,
                },
                CommentRunDTO::Break,
                CommentRunDTO::Text {
                    text: " thought, see ".to_owned(),
                    emphasis: false,
                    strong: false,
                    link: None,
                },
                CommentRunDTO::Text {
                    text: "here".to_owned(),
                    emphasis: false,
                    strong: false,
                    link: Some("https://example.org".to_owned()),
                },
            ],
        },
        CommentBlockDTO::List {
            ordered: true,
            items: vec![
                vec![CommentRunDTO::Text {
                    text: "one".to_owned(),
                    emphasis: false,
                    strong: false,
                    link: None,
                }],
                vec![],
            ],
        },
    ];

    // when: she rewrites it
    let rewritten = ada
        .put(&format!("/comments/{}/text", draft.id))
        .json(&RewriteCommentRequest { text: now.clone() })
        .await;

    // then: it says what she says now, as she formatted it
    rewritten.assert_status_ok();
    assert_eq!(rewritten.json::<CommentDTO>().text, now);
    assert_eq!(support::on_the_copy(&ada).await[0].text, now);

    // when: she deletes it
    ada.delete(&format!("/comments/{}", draft.id))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: it is gone
    assert_eq!(support::on_the_copy(&ada).await, vec![]);
}

#[tokio::test]
async fn a_blank_draft_an_unsafe_link_or_a_passage_holding_nothing_or_too_much_is_refused() {
    // given: the comments
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");

    // expect: a draft saying nothing is refused
    let blank = ada
        .post("/comments")
        .json(&DraftCommentRequest {
            visibility: comments_contract::VisibilityDTO::Members,
            about: support::in_the_copy(ReadingCopyPlaceDTO::Whole),
            text: support::saying("  "),
        })
        .await;
    blank.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(support::refusal(&blank), refused::COMMENT_BLANK);
    // and: a link to a script is refused
    let scripted = ada
        .post("/comments")
        .json(&DraftCommentRequest {
            visibility: comments_contract::VisibilityDTO::Members,
            about: support::in_the_copy(ReadingCopyPlaceDTO::Whole),
            text: vec![CommentBlockDTO::Paragraph {
                runs: vec![CommentRunDTO::Text {
                    text: "click".to_owned(),
                    emphasis: false,
                    strong: false,
                    link: Some("javascript:alert(1)".to_owned()),
                }],
            }],
        })
        .await;
    scripted.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(support::refusal(&scripted), refused::COMMENT_LINK_UNSAFE);
    // and: a passage of no characters is refused
    let empty = ada
        .post("/comments")
        .json(&DraftCommentRequest {
            visibility: comments_contract::VisibilityDTO::Members,
            about: support::in_the_copy(ReadingCopyPlaceDTO::Passage {
                scene: "scene_harbour".to_owned(),
                block_path: vec![0],
                from: 4,
                to: 4,
                quote: String::new(),
            }),
            text: support::saying("Hm."),
        })
        .await;
    empty.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(support::refusal(&empty), refused::PASSAGE_EMPTY);
    // and: a passage quoting more than may be kept is refused
    let long = ada
        .post("/comments")
        .json(&DraftCommentRequest {
            visibility: comments_contract::VisibilityDTO::Members,
            about: support::in_the_copy(ReadingCopyPlaceDTO::Passage {
                scene: "scene_harbour".to_owned(),
                block_path: vec![0],
                from: 0,
                to: 10_001,
                quote: "a".repeat(10_001),
            }),
            text: support::saying("Hm."),
        })
        .await;
    long.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(support::refusal(&long), refused::PASSAGE_TOO_LONG);
    // and: a passage lying deeper than any may is refused as such
    let deep = ada
        .post("/comments")
        .json(&DraftCommentRequest {
            visibility: comments_contract::VisibilityDTO::Members,
            about: support::in_the_copy(ReadingCopyPlaceDTO::Passage {
                scene: "scene_harbour".to_owned(),
                block_path: vec![0; 65],
                from: 0,
                to: 1,
                quote: "a".to_owned(),
            }),
            text: support::saying("Hm."),
        })
        .await;
    deep.assert_status(StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(support::refusal(&deep), refused::PASSAGE_TOO_DEEP);
    // and: nothing was drafted
    assert_eq!(support::on_the_copy(&ada).await, vec![]);
}

#[tokio::test]
async fn drafts_are_asked_for_by_where_they_lie_and_are_neither_pending_nor_done() {
    // given: a draft of ada's on the copy
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    let draft = support::drafted(&ada, support::a_passage(), support::saying("Mine.")).await;

    // expect: she finds it on its scene as on its copy
    let on_scene = ada
        .get("/comments/drafts?project=project_loom&places=scene:scene_harbour")
        .await;
    on_scene.assert_status_ok();
    assert_eq!(on_scene.json::<Vec<CommentDTO>>(), vec![draft]);
    // and: drafts asked for by status are refused, as they have none
    let by_status = ada
        .get("/comments/drafts?project=project_loom&places=scene:scene_harbour&status=pending")
        .await;
    by_status.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(support::refusal(&by_status), refused::STATUS_UNKNOWN);
}

#[tokio::test]
async fn a_draft_refused_for_another_reason_uses_up_none_of_the_comments_of_the_hour() {
    // given: ada, one draft short of the comments one may give each hour
    let comments = wiring::a_workbench().await;
    let ada = support::unsettled_as(&comments, "account_ada");
    for _ in 1..COMMENTING_ALLOWED.most {
        support::drafted(&ada, support::a_passage(), support::saying("Again.")).await;
    }

    // when: she sends a draft mentioning a guest nobody knows
    let mentioning = ada
        .post("/comments")
        .json(&DraftCommentRequest {
            about: support::a_passage(),
            visibility: comments_contract::VisibilityDTO::Members,
            text: vec![comments_contract::CommentBlockDTO::Paragraph {
                runs: vec![comments_contract::CommentRunDTO::Mention {
                    who: comments_contract::MentionedDTO::Guest {
                        guest: "guest_priya".to_owned(),
                    },
                    name: None,
                    in_project: false,
                }],
            }],
        })
        .await;

    // then: it is refused
    mentioning.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(support::refusal(&mentioning), refused::MENTION_UNKNOWN);
    // and: her last draft of the hour is still taken
    support::drafted(&ada, support::a_passage(), support::saying("Last.")).await;
}

#[tokio::test]
async fn whoever_gave_their_comments_of_the_hour_is_told_to_wait_and_others_are_not() {
    // given: ada, having drafted as often as one may give comments each hour
    let comments = wiring::a_workbench().await;
    let ada = support::unsettled_as(&comments, "account_ada");
    let mut drafts = Vec::new();
    for _ in 0..COMMENTING_ALLOWED.most {
        drafts.push(
            support::drafted(&ada, support::a_passage(), support::saying("Again."))
                .await
                .id,
        );
    }

    // when: she drafts once more, and submits her drafts
    let drafting = ada
        .post("/comments")
        .json(&DraftCommentRequest {
            about: support::a_passage(),
            visibility: comments_contract::VisibilityDTO::Members,
            text: support::saying("Once more."),
        })
        .await;
    let submitting = ada
        .post("/comments/submitted")
        .json(&SubmitDraftsRequest {
            drafts: drafts[..10].to_vec(),
        })
        .await;

    // then: the draft is held back until the next hour
    drafting.assert_status(StatusCode::TOO_MANY_REQUESTS);
    let problem = drafting.json::<Value>();
    assert_eq!(problem["type"], refused::TOO_OFTEN);
    assert_eq!(problem["minutes"], 47);
    // and: her drafts are still submitted, as submitting gives only what was drafted
    submitting.assert_status_ok();
    // and: hedy still drafts
    support::drafted(
        &support::as_(&comments, "account_hedy"),
        support::a_passage(),
        support::saying("Mine."),
    )
    .await;
}
