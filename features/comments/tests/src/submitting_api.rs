use accounts_support::HearsAccountNames;
use axum::http::StatusCode;
use axum_test::{TestResponse, TestServer};
use comments_contract::{
    AboutDTO, COUNTED_AT_ONCE, CommentBlockDTO, CommentCountDTO, CommentDTO, CommentRunDTO,
    ListedGiverDTO, PendingDTO, ReadingCopyPlaceDTO, RewriteCommentRequest, refused,
};

use std::sync::Arc;

use comments_contract::DraftCommentRequest;
use comments_core::{SceneLink, SectionLink, ToldSection};

use clock::TickingClock;
use eventsourcing::AccountId;

use crate::support;
use crate::support::{CLOSING_COPY, NOW, READING_COPY};
use crate::wiring;

async fn submitted(server: &TestServer) -> Vec<CommentDTO> {
    let response = support::submitting_on(server, "copy_loom").await;
    response.assert_status_ok();

    response.json::<Vec<CommentDTO>>()
}

#[tokio::test]
async fn drafts_are_submitted_together_and_then_seen_by_everyone() {
    // given: two drafts of ada's, and one of hedy's
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    let hedy = support::as_(&comments, "account_hedy");
    support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    support::drafted(
        &ada,
        support::in_the_copy(ReadingCopyPlaceDTO::Whole),
        support::saying("Lovely."),
    )
    .await;
    support::drafted(
        &hedy,
        support::a_passage(),
        support::saying("Still thinking."),
    )
    .await;

    // when: ada submits hers
    let sent = submitted(&ada).await;

    // then: both of hers are submitted, and no longer drafts
    assert_eq!(sent.len(), 2);
    for piece in &sent {
        assert!(!piece.draft);
        assert!(piece.by_you);
        assert!(piece.submitted_at.is_some());
        assert!(!piece.edited && !piece.done);
    }
    // and: hedy sees them, not hers, beside her own draft
    let seen = support::on_the_copy(&hedy).await;
    assert_eq!(seen.len(), 3);
    assert_eq!(
        seen.iter().filter(|piece| !piece.by_you).count(),
        2,
        "ada's two, submitted"
    );
    assert!(seen.iter().any(|piece| piece.by_you && piece.draft));
    // and: submitting again sends nothing more
    assert_eq!(submitted(&ada).await, vec![]);
}

#[tokio::test]
async fn submitted_comments_is_marked_edited_once_changed_and_deleted_by_its_writer_alone() {
    // given: a comment of ada's, submitted
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    let hedy = support::as_(&comments, "account_hedy");
    let given = support::drafted(
        &ada,
        support::a_passage(),
        support::saying("First thought."),
    )
    .await;
    submitted(&ada).await;

    // when: she changes it
    let changed = ada
        .put(&format!("/comments/{}/text", given.id))
        .json(&RewriteCommentRequest {
            text: support::saying("Second thought."),
        })
        .await;

    // then: it says the new words and is marked edited
    changed.assert_status_ok();
    let changed = changed.json::<CommentDTO>();
    assert_eq!(changed.text, support::saying("Second thought."));
    assert!(changed.edited);
    // and: hedy may neither change nor delete it
    let rewriting = hedy
        .put(&format!("/comments/{}/text", given.id))
        .json(&RewriteCommentRequest {
            text: support::saying("Not mine."),
        })
        .await;
    rewriting.assert_status(StatusCode::FORBIDDEN);
    assert_eq!(support::refusal(&rewriting), refused::NOT_YOURS);
    hedy.delete(&format!("/comments/{}", given.id))
        .await
        .assert_status(StatusCode::FORBIDDEN);

    // when: ada deletes it
    ada.delete(&format!("/comments/{}", given.id))
        .await
        .assert_status(StatusCode::NO_CONTENT);

    // then: nobody finds it
    assert_eq!(support::on_the_copy(&hedy).await, vec![]);
}

async fn counted(server: &TestServer, ids: &[&str]) -> Vec<CommentCountDTO> {
    let response = server
        .get(&format!(
            "/comments/counts?subjects={}",
            ids.iter()
                .map(|id| format!("reading_copy:{id}"))
                .collect::<Vec<_>>()
                .join(",")
        ))
        .await;
    response.assert_status_ok();

    response.json::<Vec<CommentCountDTO>>()
}

#[tokio::test]
async fn each_copy_counts_what_is_not_done_and_your_drafts_on_it_in_the_order_asked() {
    // given: two comments of ada's submitted on the copy, and a draft of hers and of hedy's after
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    let hedy = support::as_(&comments, "account_hedy");
    support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    support::drafted(&ada, support::a_passage(), support::saying("Lovely.")).await;
    submitted(&ada).await;
    support::drafted(
        &ada,
        support::a_passage(),
        support::saying("Still thinking."),
    )
    .await;
    support::drafted(&hedy, support::a_passage(), support::saying("Mine.")).await;

    // when: ada counts the copy and another
    let seen = counted(&ada, &["copy_weft", "copy_loom"]).await;

    // then: each is counted in the order asked, her own drafts alone among the drafts
    assert_eq!(
        seen,
        vec![
            CommentCountDTO {
                id: "copy_weft".to_owned(),
                submitted: 0,
                not_done: 0,
                your_drafts: 0,
            },
            CommentCountDTO {
                id: "copy_loom".to_owned(),
                submitted: 2,
                not_done: 2,
                your_drafts: 1,
            },
        ]
    );
}

#[tokio::test]
async fn no_more_copies_are_counted_at_once_than_the_contract_says() {
    // given: as many copies as are counted at once, and one more
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    let ids: Vec<String> = (0..=COUNTED_AT_ONCE)
        .map(|at| format!("copy_{at}"))
        .collect();
    let ids: Vec<&str> = ids.iter().map(String::as_str).collect();

    // expect: as many as the contract says are counted
    assert_eq!(
        counted(&ada, &ids[..COUNTED_AT_ONCE]).await.len(),
        COUNTED_AT_ONCE
    );
    // and: one more is refused
    let refused_one_more = ada
        .get(&format!(
            "/comments/counts?subjects={}",
            ids.iter()
                .map(|id| format!("reading_copy:{id}"))
                .collect::<Vec<_>>()
                .join(",")
        ))
        .await;
    refused_one_more.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(
        support::refusal(&refused_one_more),
        refused::TOO_MANY_COUNTED
    );
}

#[tokio::test]
async fn comments_given_is_marked_done_and_not_done_again_but_a_draft_is_not_there_for_it() {
    // given: a comment of ada's submitted, and a draft of hers
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    let hedy = support::as_(&comments, "account_hedy");
    let given = support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    submitted(&ada).await;
    let draft = support::drafted(
        &ada,
        support::a_passage(),
        support::saying("Still thinking."),
    )
    .await;

    // when: hedy marks the comment done
    let marked = hedy.put(&format!("/comments/{}/done", given.id)).await;

    // then: it is done, for everyone, and counted no more as not done
    marked.assert_status_ok();
    assert!(marked.json::<CommentDTO>().done);
    assert!(
        support::on_the_copy(&ada)
            .await
            .iter()
            .any(|piece| piece.id == given.id && piece.done)
    );
    assert_eq!(counted(&ada, &["copy_loom"]).await[0].not_done, 0);

    // when: it is marked not done again
    let unmarked = hedy.delete(&format!("/comments/{}/done", given.id)).await;

    // then: it is not done
    unmarked.assert_status_ok();
    assert!(!unmarked.json::<CommentDTO>().done);
    // and: a draft is not there to be marked
    ada.put(&format!("/comments/{}/done", draft.id))
        .await
        .assert_status(StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_comments_on_a_scene_is_found_in_every_copy_on_it_and_on_passages_in_it_but_no_draft() {
    // given: in two copies, a passage and the scene commented on and submitted
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    let in_another = |place| AboutDTO::ReadingCopy {
        reading_copy: "copy_weft".to_owned(),
        place,
    };
    support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    support::drafted(
        &ada,
        in_another(ReadingCopyPlaceDTO::Scene {
            scene: "scene_harbour".to_owned(),
        }),
        support::saying("Slow."),
    )
    .await;
    // and: one on another scene and one on the whole copy
    support::drafted(
        &ada,
        support::in_the_copy(ReadingCopyPlaceDTO::Scene {
            scene: "scene_market".to_owned(),
        }),
        support::saying("Elsewhere."),
    )
    .await;
    support::drafted(
        &ada,
        support::in_the_copy(ReadingCopyPlaceDTO::Whole),
        support::saying("Lovely."),
    )
    .await;
    submitted(&ada).await;
    support::submitting_on(&ada, "copy_weft")
        .await
        .assert_status_ok();
    // and: a draft on the scene still
    support::drafted(
        &ada,
        support::a_passage(),
        support::saying("Still thinking."),
    )
    .await;

    // when: the scene's comments are asked for
    let response = ada
        .get("/comments/on?project=project_loom&places=scene:scene_harbour")
        .await;

    // then: the passage and the scene are found, from both copies, and nothing else
    response.assert_status_ok();
    let found: Vec<String> = response
        .json::<Vec<CommentDTO>>()
        .iter()
        .map(|piece| match &piece.text[..] {
            [CommentBlockDTO::Paragraph { runs }] => match &runs[..] {
                [CommentRunDTO::Text { text, .. }] => text.clone(),
                _ => String::new(),
            },
            _ => String::new(),
        })
        .collect();
    assert_eq!(found, ["Which boats?", "Slow."]);
}

#[tokio::test]
async fn a_section_asked_for_with_its_scenes_finds_the_comments_on_any_of_them() {
    // given: a passage in a scene, the section itself, another scene, and the whole copy commented on and submitted
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    let boats = support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    let long = support::drafted(
        &ada,
        support::in_the_copy(ReadingCopyPlaceDTO::Section {
            section: "section_morning".to_owned(),
        }),
        support::saying("Long."),
    )
    .await;
    support::drafted(
        &ada,
        support::in_the_copy(ReadingCopyPlaceDTO::Scene {
            scene: "scene_market".to_owned(),
        }),
        support::saying("Elsewhere."),
    )
    .await;
    support::drafted(
        &ada,
        support::in_the_copy(ReadingCopyPlaceDTO::Whole),
        support::saying("Lovely."),
    )
    .await;
    submitted(&ada).await;

    // when: the section and the scene in it are asked for together
    let found = ada
        .get("/comments/on?project=project_loom&places=section:section_morning,scene:scene_harbour")
        .await;

    // then: the passage in the scene and the section itself are found, and nothing else
    found.assert_status_ok();
    let found: Vec<String> = found
        .json::<Vec<CommentDTO>>()
        .into_iter()
        .map(|piece| piece.id)
        .collect();
    assert_eq!(found, [boats.id, long.id]);
}

#[tokio::test]
async fn the_comments_on_a_section_is_found_on_it_alone_and_what_is_not_done_is_counted_by_scene_and_section()
 {
    // given: a passage and its scene, a section, and the whole copy commented on and submitted, and a draft on the section
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    let the_section = || {
        support::in_the_copy(ReadingCopyPlaceDTO::Section {
            section: "section_morning".to_owned(),
        })
    };
    support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    support::drafted(
        &ada,
        support::in_the_copy(ReadingCopyPlaceDTO::Scene {
            scene: "scene_harbour".to_owned(),
        }),
        support::saying("Slow."),
    )
    .await;
    let on_section = support::drafted(&ada, the_section(), support::saying("Long.")).await;
    support::drafted(
        &ada,
        support::in_the_copy(ReadingCopyPlaceDTO::Whole),
        support::saying("Lovely."),
    )
    .await;
    submitted(&ada).await;
    support::drafted(&ada, the_section(), support::saying("Still thinking.")).await;

    // when: the section's comments are asked for
    let found = ada
        .get("/comments/on?project=project_loom&places=section:section_morning")
        .await;

    // then: what was given on the section itself is found, and no draft
    found.assert_status_ok();
    let found = found.json::<Vec<CommentDTO>>();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, on_section.id);

    // when: what is not done in the project is counted
    let counted = ada.get("/comments/pending?project=project_loom").await;

    // then: the scene holds two, the section one, the whole copy no place, and all four are counted together
    counted.assert_status_ok();
    assert_eq!(
        counted.json::<PendingDTO>(),
        PendingDTO {
            scenes: [("scene_harbour".to_owned(), 2)].into(),
            sections: [("section_morning".to_owned(), 1)].into(),
            total: 4,
        }
    );
}

#[tokio::test]
async fn comments_asked_for_nowhere_in_particular_or_on_what_is_not_known_is_refused() {
    // given: the comments
    let ada = support::as_(&wiring::a_workbench().await, "account_ada");

    // expect: nothing named, a subject of no known kind, or a place of no known kind are refused
    for (asked, refused_as) in [
        ("/comments/on?status=pending", refused::PLACE_UNNAMED),
        (
            "/comments/on?subjects=character:mira",
            refused::SUBJECT_UNKNOWN,
        ),
        ("/comments/on?subjects=copy_loom", refused::SUBJECT_UNKNOWN),
        ("/comments/on?places=chapter:one", refused::PLACE_UNKNOWN),
        (
            "/comments/counts?subjects=board:one",
            refused::SUBJECT_UNKNOWN,
        ),
    ] {
        let response = ada.get(asked).await;
        response.assert_status(StatusCode::BAD_REQUEST);
        assert_eq!(support::refusal(&response), refused_as, "{asked}");
    }
}

#[tokio::test]
async fn a_project_copies_and_places_in_the_text_narrow_the_comments_together() {
    // given: the same scene commented on in two copies of the project, and in a copy of another project
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    let on_the_harbour = |copy: &str| AboutDTO::ReadingCopy {
        reading_copy: copy.to_owned(),
        place: ReadingCopyPlaceDTO::Scene {
            scene: "scene_harbour".to_owned(),
        },
    };
    let in_loom =
        support::drafted(&ada, on_the_harbour("copy_loom"), support::saying("Slow.")).await;
    let in_weft = support::drafted(
        &ada,
        on_the_harbour("copy_weft"),
        support::saying("Still slow."),
    )
    .await;
    support::drafted(
        &ada,
        on_the_harbour("copy_shuttle"),
        support::saying("Elsewhere."),
    )
    .await;
    for copy in ["copy_loom", "copy_weft", "copy_shuttle"] {
        support::submitting_on(&ada, copy).await.assert_status_ok();
    }
    let found = |response: TestResponse| -> Vec<String> {
        response.assert_status_ok();
        response
            .json::<Vec<CommentDTO>>()
            .into_iter()
            .map(|piece| piece.id)
            .collect()
    };

    // when: the scene is asked for in the project
    let in_the_project = ada
        .get("/comments/on?project=project_loom&places=scene:scene_harbour")
        .await;
    // then: both copies of the project are found, not the other project's
    assert_eq!(found(in_the_project), [in_loom.id.clone(), in_weft.id]);

    // when: the scene is asked for in one copy
    let in_one_copy = ada
        .get("/comments/on?subjects=reading_copy:copy_loom&places=scene:scene_harbour")
        .await;
    // then: only that copy's is found
    assert_eq!(found(in_one_copy), [in_loom.id]);
}

#[tokio::test]
async fn the_comments_given_on_a_project_is_found_in_every_copy_of_it_but_no_draft() {
    // given: a comment given in one copy and another, a draft, and a comment in a copy of another project
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    support::drafted(
        &ada,
        AboutDTO::ReadingCopy {
            reading_copy: "copy_weft".to_owned(),
            place: ReadingCopyPlaceDTO::Whole,
        },
        support::saying("Lovely."),
    )
    .await;
    submitted(&ada).await;
    support::submitting_on(&ada, "copy_weft")
        .await
        .assert_status_ok();
    support::drafted(
        &ada,
        support::a_passage(),
        support::saying("Still thinking."),
    )
    .await;
    support::drafted(
        &ada,
        AboutDTO::ReadingCopy {
            reading_copy: "copy_shuttle".to_owned(),
            place: ReadingCopyPlaceDTO::Whole,
        },
        support::saying("Elsewhere."),
    )
    .await;
    support::submitting_on(&ada, "copy_shuttle")
        .await
        .assert_status_ok();

    // when: the project's comments are asked for
    let found = ada.get("/comments/on?project=project_loom").await;

    // then: both given in it are found, and neither the draft nor the other project's comment
    found.assert_status_ok();
    let found = found.json::<Vec<CommentDTO>>();
    assert_eq!(found.len(), 2);
    assert!(found.iter().all(|piece| !piece.draft));

    // and: only the two are counted pending in it
    let pending = ada.get("/comments/pending?project=project_loom").await;
    assert_eq!(pending.json::<PendingDTO>().total, 2);
}

#[tokio::test]
async fn the_comments_pending_on_some_scenes_is_found_at_once_and_no_more_scenes_than_the_contract_says()
 {
    // given: passages in two scenes commented on, one marked done, the scene itself, and a draft, all in a copy
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    let in_the_market = support::in_the_copy(ReadingCopyPlaceDTO::Passage {
        scene: "scene_market".to_owned(),
        block_path: vec![1],
        from: 0,
        to: 4,
        quote: "fish".to_owned(),
    });
    let boats = support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    let done = support::drafted(&ada, in_the_market.clone(), support::saying("Done with.")).await;
    let slow = support::drafted(
        &ada,
        support::in_the_copy(ReadingCopyPlaceDTO::Scene {
            scene: "scene_harbour".to_owned(),
        }),
        support::saying("Slow."),
    )
    .await;
    submitted(&ada).await;
    ada.put(&format!("/comments/{}/done", done.id))
        .await
        .assert_status_ok();
    support::drafted(&ada, in_the_market, support::saying("Still thinking.")).await;
    let on_both = "/comments/on?project=project_loom&places=scene:scene_harbour,scene:scene_market";
    let ids = |found: Vec<CommentDTO>| found.into_iter().map(|piece| piece.id).collect::<Vec<_>>();

    // when: what is pending on both scenes is asked for
    let pending = ada.get(&format!("{on_both}&status=pending")).await;

    // then: the passage and the scene pending are found, and nothing done, nor the draft
    pending.assert_status_ok();
    assert_eq!(ids(pending.json()), [boats.id.clone(), slow.id.clone()]);
    // and: what is done is found when asked for
    assert_eq!(
        ids(ada.get(&format!("{on_both}&status=done")).await.json()),
        std::slice::from_ref(&done.id)
    );
    // and: all of it without a status
    assert_eq!(
        ids(ada.get(on_both).await.json()),
        [boats.id, done.id, slow.id]
    );
    // and: a status unheard of is refused
    let unheard = ada.get(&format!("{on_both}&status=urgent")).await;
    unheard.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(support::refusal(&unheard), refused::STATUS_UNKNOWN);
    // and: no more scenes than the contract says are looked on at once
    let many: Vec<String> = (0..=COUNTED_AT_ONCE)
        .map(|at| format!("scene:scene_{at}"))
        .collect();
    let refused_many = ada
        .get(&format!(
            "/comments/on?project=project_loom&places={}",
            many.join(",")
        ))
        .await;
    refused_many.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(support::refusal(&refused_many), refused::TOO_MANY_COUNTED);
}

#[tokio::test]
async fn the_comments_on_a_project_is_paged_newest_or_oldest_first_and_counted_whole() {
    // given: three comments submitted one after another, the last on the whole copy
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    let mut ids = Vec::new();
    for (place, said) in [
        (support::a_passage(), "First."),
        (
            support::in_the_copy(ReadingCopyPlaceDTO::Scene {
                scene: "scene_harbour".to_owned(),
            }),
            "Second.",
        ),
        (support::in_the_copy(ReadingCopyPlaceDTO::Whole), "Third."),
    ] {
        ids.push(
            support::drafted(&ada, place, support::saying(said))
                .await
                .id,
        );
        submitted(&ada).await;
    }
    let listed =
        |found: Vec<CommentDTO>| found.into_iter().map(|piece| piece.id).collect::<Vec<_>>();

    // when: two of them are asked for newest first
    let first = ada
        .get("/comments/on?project=project_loom&order=newest&limit=2")
        .await;

    // then: the two newest come
    first.assert_status_ok();
    assert_eq!(listed(first.json()), [ids[2].clone(), ids[1].clone()]);
    // and: the page after them holds the oldest
    let next = ada
        .get(&format!(
            "/comments/on?project=project_loom&order=newest&limit=2&after={}",
            ids[1]
        ))
        .await;
    assert_eq!(listed(next.json()), [ids[0].clone()]);
    // and: oldest first unless asked
    assert_eq!(
        listed(ada.get("/comments/on?project=project_loom").await.json()),
        ids
    );
    // and: an order unheard of, or more than the contract says at once, is refused
    let unheard = ada
        .get("/comments/on?project=project_loom&order=random")
        .await;
    unheard.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(support::refusal(&unheard), refused::ORDER_UNKNOWN);
    let too_many = ada
        .get(&format!(
            "/comments/on?project=project_loom&limit={}",
            COUNTED_AT_ONCE + 1
        ))
        .await;
    too_many.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(support::refusal(&too_many), refused::TOO_MANY_COUNTED);
    // and: all three are counted pending, the one on the whole copy too
    let pending = ada.get("/comments/pending?project=project_loom").await;
    assert_eq!(pending.json::<PendingDTO>().total, 3);
}

#[tokio::test]
async fn a_listing_asked_without_a_limit_holds_no_more_than_the_contract_says_at_once() {
    // given: one comment more than the contract lists at once, submitted in the copy
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    for said in 0..=COUNTED_AT_ONCE {
        support::drafted(
            &ada,
            support::a_passage(),
            support::saying(&said.to_string()),
        )
        .await;
        if said % 50 == 49 {
            submitted(&ada).await;
        }
    }
    submitted(&ada).await;

    // when: the project's comments are asked for without a limit
    let first = ada.get("/comments/on?project=project_loom").await;

    // then: the first page holds as many as the contract says at once, the oldest first
    first.assert_status_ok();
    let first = first.json::<Vec<CommentDTO>>();
    assert_eq!(first.len(), COUNTED_AT_ONCE);
    // and: the page after the last of them holds the newest
    let rest = ada
        .get(&format!(
            "/comments/on?project=project_loom&after={}",
            first[COUNTED_AT_ONCE - 1].id
        ))
        .await
        .json::<Vec<CommentDTO>>();
    assert_eq!(rest.len(), 1);
}

#[tokio::test]
async fn whoever_gave_comments_in_a_project_is_listed_as_a_giver_and_their_comments_found_alone() {
    // given: ada and then bea commenting in the project, ada again, and bea's draft not yet submitted
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    let bea = support::as_(&comments, "account_bea");
    let boats = support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    submitted(&ada).await;
    let slow = support::drafted(&bea, support::a_passage(), support::saying("Slow.")).await;
    submitted(&bea).await;
    let lovely = support::drafted(&ada, support::a_passage(), support::saying("Lovely.")).await;
    submitted(&ada).await;
    support::drafted(
        &bea,
        support::a_passage(),
        support::saying("Still thinking."),
    )
    .await;

    // when: bea asks who gave comments in the project
    let givers = bea.get("/comments/givers?project=project_loom").await;

    // then: ada and bea by the names they signed up with, in the order they first gave any, bea told which one is bea
    givers.assert_status_ok();
    assert_eq!(
        givers.json::<Vec<ListedGiverDTO>>(),
        [
            ListedGiverDTO {
                giver: "account:account_ada".to_owned(),
                by_you: false,
                name: Some("Ada".to_owned()),
            },
            ListedGiverDTO {
                giver: "account:account_bea".to_owned(),
                by_you: true,
                name: Some("Bea".to_owned()),
            },
        ]
    );

    // when: the project's comments are asked for by ada alone, and by bea alone
    let by_ada = bea
        .get("/comments/on?project=project_loom&given_by=account:account_ada")
        .await;
    let by_bea = bea
        .get("/comments/on?project=project_loom&given_by=account:account_bea")
        .await;

    // then: each finds what that reader submitted, not bea's draft
    let ids = |response: axum_test::TestResponse| -> Vec<String> {
        response.assert_status_ok();
        response
            .json::<Vec<CommentDTO>>()
            .into_iter()
            .map(|piece| piece.id)
            .collect()
    };
    assert_eq!(ids(by_ada), [boats.id, lovely.id]);
    assert_eq!(ids(by_bea), [slow.id]);
    // and: what is pending is counted by the same narrowing
    let pending_by_ada = bea
        .get("/comments/pending?project=project_loom&given_by=account:account_ada")
        .await;
    pending_by_ada.assert_status_ok();
    assert_eq!(pending_by_ada.json::<PendingDTO>().total, 2);

    // and: a giver of no known kind is refused
    let unknown = bea.get("/comments/on?given_by=robot:someone").await;
    unknown.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(support::refusal(&unknown), refused::GIVER_UNKNOWN);
}

#[tokio::test]
async fn comments_is_drafted_and_submitted_only_while_its_copy_is_open() {
    // given: a draft in a copy that closes a day from now
    let clock = Arc::new(TickingClock::at(clock::at(NOW)));
    let comments = wiring::a_workbench_on(clock.clone()).await;
    let ada = support::as_(&comments, "account_ada");
    let in_the_closing_copy = || AboutDTO::ReadingCopy {
        reading_copy: CLOSING_COPY.to_owned(),
        place: ReadingCopyPlaceDTO::Whole,
    };
    support::drafted(&ada, in_the_closing_copy(), support::saying("Lovely.")).await;

    // when: two days pass, and the draft is submitted
    clock.set(clock::at(NOW + 2 * 24 * 60 * 60));
    let submitting = support::submitting_on(&ada, CLOSING_COPY).await;

    // then: it is refused, as the copy is closed
    submitting.assert_status(StatusCode::CONFLICT);
    assert_eq!(support::refusal(&submitting), refused::READING_COPY_CLOSED);

    // when: another draft is begun in it
    let drafting = ada
        .post("/comments")
        .json(&DraftCommentRequest {
            visibility: comments_contract::VisibilityDTO::Members,
            about: in_the_closing_copy(),
            text: support::saying("Too late?"),
        })
        .await;

    // then: it is refused too
    drafting.assert_status(StatusCode::CONFLICT);
    assert_eq!(support::refusal(&drafting), refused::READING_COPY_CLOSED);
    // and: a copy open without end still takes comments
    support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
}

#[tokio::test]
async fn a_draft_whose_copy_closes_while_it_is_submitted_is_refused_and_nothing_given() {
    // given: ada's draft on the copy
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;

    // when: the copy closes after the submission looked at it, before it is written
    comments.copies().close_for_lookups_within();
    let submitting = support::submitting_on(&ada, READING_COPY).await;

    // then: it is refused, as the copy is closed
    submitting.assert_status(StatusCode::CONFLICT);
    assert_eq!(support::refusal(&submitting), refused::READING_COPY_CLOSED);
    // and: nothing was given on the closed copy
    assert!(
        ada.get(&format!(
            "/comments/on?subjects=reading_copy:{READING_COPY}"
        ))
        .await
        .json::<Vec<CommentDTO>>()
        .is_empty(),
        "a closed copy's drafts are dropped by the sweep, so one submitted would stay against its closing"
    );
}

#[tokio::test]
async fn comments_names_whoever_gave_it_until_their_account_is_deleted() {
    // given: ada's comments given
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    let bea = support::as_(&comments, "account_bea");
    support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    submitted(&ada).await;
    let named_by = |found: Vec<CommentDTO>| -> Vec<Option<String>> {
        found.into_iter().map(|piece| piece.written_by).collect()
    };

    // when: bea reads the copy's comments
    let seen = bea
        .get(&format!(
            "/comments/on?subjects=reading_copy:{READING_COPY}"
        ))
        .await;

    // then: it names ada by the name ada signed up with
    seen.assert_status_ok();
    assert_eq!(named_by(seen.json()), [Some("Ada".to_owned())]);

    // when: ada's account is deleted, and the comments read again
    comments
        .forget_account_name(None, &AccountId::from("account_ada"), clock::at(NOW))
        .await
        .expect("forgetting a name should succeed");
    let seen = bea
        .get(&format!(
            "/comments/on?subjects=reading_copy:{READING_COPY}"
        ))
        .await;

    // then: the comments stay, naming nobody
    seen.assert_status_ok();
    assert_eq!(named_by(seen.json()), [None]);
    // and: ada is listed as a giver still, under no name
    let givers = bea.get("/comments/givers?project=project_loom").await;
    assert_eq!(givers.json::<Vec<ListedGiverDTO>>()[0].name, None);
}

#[tokio::test]
async fn drafts_left_in_a_copy_once_it_closes_are_dropped_and_comments_given_stays() {
    // given: in the copy closing a day from now ada's comments given and drafts of ada and bea, and in an open copy a draft
    let clock = Arc::new(TickingClock::at(clock::at(NOW)));
    let comments = wiring::a_workbench_on(clock.clone()).await;
    let ada = support::as_(&comments, "account_ada");
    let bea = support::as_(&comments, "account_bea");
    let in_the_closing_copy = || AboutDTO::ReadingCopy {
        reading_copy: CLOSING_COPY.to_owned(),
        place: ReadingCopyPlaceDTO::Whole,
    };
    support::drafted(&ada, in_the_closing_copy(), support::saying("Lovely.")).await;
    support::submitting_on(&ada, CLOSING_COPY)
        .await
        .assert_status_ok();
    support::drafted(&ada, in_the_closing_copy(), support::saying("And then?")).await;
    support::drafted(&bea, in_the_closing_copy(), support::saying("Hm.")).await;
    let open = support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;

    // when: two days pass, and the drafts of closed copies are dropped
    clock.set(clock::at(NOW + 2 * 24 * 60 * 60));
    let closed = comments
        .drop_drafts_of_closed_copies(10)
        .await
        .expect("dropping should succeed");

    // then: the closing copy was closed out, its drafts gone, what was given there kept
    assert_eq!(closed, 1);
    for (who, left) in [(&ada, 0), (&bea, 0)] {
        assert_eq!(
            who.get(&format!(
                "/comments/drafts?subjects=reading_copy:{CLOSING_COPY}"
            ))
            .await
            .json::<Vec<CommentDTO>>()
            .len(),
            left
        );
    }
    assert_eq!(
        ada.get(&format!(
            "/comments/on?subjects=reading_copy:{CLOSING_COPY}"
        ))
        .await
        .json::<Vec<CommentDTO>>()
        .len(),
        1
    );
    // and: the draft in the open copy stays
    let left: Vec<String> = ada
        .get(&format!(
            "/comments/drafts?subjects=reading_copy:{READING_COPY}"
        ))
        .await
        .json::<Vec<CommentDTO>>()
        .into_iter()
        .map(|piece| piece.id)
        .collect();
    assert_eq!(left, [open.id]);
    // and: asked again, nothing is left to do
    assert_eq!(
        comments
            .drop_drafts_of_closed_copies(10)
            .await
            .expect("dropping again should succeed"),
        0
    );
}

#[tokio::test]
async fn the_drafts_of_a_deleted_account_go_and_what_it_gave_stays_naming_nobody() {
    // given: ada's comments given, and ada's drafts in two copies
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    let bea = support::as_(&comments, "account_bea");
    support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    submitted(&ada).await;
    support::drafted(
        &ada,
        support::a_passage(),
        support::saying("Still thinking."),
    )
    .await;
    support::drafted(
        &ada,
        AboutDTO::ReadingCopy {
            reading_copy: "copy_weft".to_owned(),
            place: ReadingCopyPlaceDTO::Whole,
        },
        support::saying("Later."),
    )
    .await;
    let account = AccountId::from("account_ada");

    // when: ada's account is deleted, and its drafts are dropped as its deletion asks
    comments
        .forget_account_name(None, &account, clock::at(NOW))
        .await
        .expect("forgetting the name should succeed");
    comments
        .drop_drafts_of(&account)
        .await
        .expect("dropping the drafts should succeed");

    // then: none of ada's drafts is left, in either copy
    for copy in [READING_COPY, "copy_weft"] {
        assert!(
            ada.get(&format!("/comments/drafts?subjects=reading_copy:{copy}"))
                .await
                .json::<Vec<CommentDTO>>()
                .is_empty(),
            "{copy}"
        );
    }
    // and: what ada gave stays for the authors, naming nobody
    let given = bea.get("/comments/on?project=project_loom").await;
    let given = given.json::<Vec<CommentDTO>>();
    assert_eq!(given.len(), 1);
    assert_eq!(given[0].written_by, None);
}

#[tokio::test]
async fn only_the_drafts_named_are_submitted_and_one_by_someone_else_or_given_already_is_passed_over()
 {
    // given: two drafts of ada's, one of hedy's, and a comment of ada's given already
    let comments = wiring::a_workbench().await;
    let (ada, hedy) = (
        support::as_(&comments, "account_ada"),
        support::as_(&comments, "account_hedy"),
    );
    let given = support::drafted(
        &ada,
        support::a_passage(),
        support::saying("Given already."),
    )
    .await;
    support::submitting_on(&ada, READING_COPY)
        .await
        .assert_status_ok();
    let shown = support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    let later = support::drafted(
        &ada,
        support::a_passage(),
        support::saying("Saved a moment later."),
    )
    .await;
    let hedys = support::drafted(&hedy, support::a_passage(), support::saying("Mine.")).await;

    // when: ada submits the draft she was shown, naming hedy's and the one given too
    let response = ada
        .post("/comments/submitted")
        .json(&comments_contract::SubmitDraftsRequest {
            drafts: vec![shown.id.clone(), hedys.id.clone(), given.id.clone()],
        })
        .await;

    // then: only her draft named is submitted
    response.assert_status_ok();
    let submitted = response.json::<Vec<CommentDTO>>();
    assert_eq!(
        submitted
            .iter()
            .map(|piece| piece.id.as_str())
            .collect::<Vec<_>>(),
        [shown.id.as_str()]
    );
    // and: the draft saved later stays a draft, and so does hedy's
    let drafts_of = |server: &TestServer| {
        server.get(&format!(
            "/comments/drafts?subjects=reading_copy:{READING_COPY}"
        ))
    };
    let ada_s = drafts_of(&ada).await.json::<Vec<CommentDTO>>();
    assert_eq!(
        ada_s
            .iter()
            .map(|piece| piece.id.as_str())
            .collect::<Vec<_>>(),
        [later.id.as_str()]
    );
    assert_eq!(drafts_of(&hedy).await.json::<Vec<CommentDTO>>().len(), 1);

    // when: more drafts are named than are counted at once
    let too_many = ada
        .post("/comments/submitted")
        .json(&comments_contract::SubmitDraftsRequest {
            drafts: vec![later.id.clone(); comments_contract::COUNTED_AT_ONCE + 1],
        })
        .await;
    // then: it is refused
    too_many.assert_status(StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_draft_submitted_just_before_its_writers_drafts_are_dropped_stays_given() {
    // given: ada's draft, listed as a draft
    let comments = wiring::a_workbench().await;
    let ada = support::as_(&comments, "account_ada");
    let bea = support::as_(&comments, "account_bea");
    support::drafted(&ada, support::a_passage(), support::saying("Which boats?")).await;
    // and: submitted, before the catalog heard of it
    support::submitting_on(
        &support::unsettled_as(&comments, "account_ada"),
        READING_COPY,
    )
    .await
    .assert_status_ok();

    // when: ada's drafts are dropped, as her account is deleted keeping her comments
    comments
        .drop_drafts_of(&AccountId::from("account_ada"))
        .await
        .expect("dropping should succeed");
    comments.settle().await;

    // then: what she submitted stays, for the authors to read
    let given = bea
        .get("/comments/on?project=project_loom")
        .await
        .json::<Vec<CommentDTO>>();
    assert_eq!(
        given.len(),
        1,
        "a submission is not the drafts sweep's to delete"
    );
    assert!(!given[0].text.is_empty(), "its words stay");
}

#[tokio::test]
async fn a_draft_submitted_just_before_its_copy_closes_stays_given() {
    // given: ada's draft in the copy closing a day from now, listed as a draft
    let clock = Arc::new(TickingClock::at(clock::at(NOW)));
    let comments = wiring::a_workbench_on(clock.clone()).await;
    let ada = support::as_(&comments, "account_ada");
    support::drafted(
        &ada,
        AboutDTO::ReadingCopy {
            reading_copy: CLOSING_COPY.to_owned(),
            place: ReadingCopyPlaceDTO::Whole,
        },
        support::saying("Lovely."),
    )
    .await;
    // and: submitted, before the catalog heard of it
    support::submitting_on(
        &support::unsettled_as(&comments, "account_ada"),
        CLOSING_COPY,
    )
    .await
    .assert_status_ok();

    // when: two days pass, and the drafts of closed copies are dropped
    clock.set(clock::at(NOW + 2 * 24 * 60 * 60));
    comments
        .drop_drafts_of_closed_copies(10)
        .await
        .expect("dropping should succeed");
    comments.settle().await;

    // then: what she submitted stays
    let given = ada
        .get(&format!(
            "/comments/on?subjects=reading_copy:{CLOSING_COPY}"
        ))
        .await
        .json::<Vec<CommentDTO>>();
    assert_eq!(
        given.len(),
        1,
        "a submission is not the drafts sweep's to delete"
    );
}

#[tokio::test]
async fn the_comments_within_a_section_are_those_on_its_scenes_and_sections_however_deep_in_every_copy()
 {
    // given: the loom outlined as a morning, with a market under it, and an evening
    let comments = wiring::a_workbench().await;
    let told = |section: &str, parent: Option<&str>, scenes: &[&str]| ToldSection {
        section: SectionLink::from(section),
        parent: parent.map(SectionLink::from),
        scenes: scenes.iter().map(|scene| SceneLink::from(*scene)).collect(),
    };
    comments
        .remember_outline(
            None,
            "project_loom",
            &[
                told("section_morning", None, &["scene_harbour"]),
                told("section_market", Some("section_morning"), &["scene_stalls"]),
                told("section_evening", None, &["scene_lamps"]),
            ],
            1,
        )
        .await
        .expect("keeping the outline should succeed");
    // and: ada's comments on the harbour, on the stalls, on the market itself, on the lamps and on the whole copy
    let ada = support::as_(&comments, "account_ada");
    let in_scene = |scene: &str| {
        support::in_the_copy(ReadingCopyPlaceDTO::Scene {
            scene: scene.to_owned(),
        })
    };
    let harbour = support::drafted(&ada, support::a_passage(), support::saying("Boats.")).await;
    let stalls = support::drafted(&ada, in_scene("scene_stalls"), support::saying("Fish.")).await;
    let market = support::drafted(
        &ada,
        support::in_the_copy(ReadingCopyPlaceDTO::Section {
            section: "section_market".to_owned(),
        }),
        support::saying("Busy."),
    )
    .await;
    support::drafted(&ada, in_scene("scene_lamps"), support::saying("Dark.")).await;
    support::drafted(
        &ada,
        support::in_the_copy(ReadingCopyPlaceDTO::Whole),
        support::saying("Lovely."),
    )
    .await;
    submitted(&ada).await;
    let ids = |found: Vec<CommentDTO>| found.into_iter().map(|piece| piece.id).collect::<Vec<_>>();

    // when: what lies within the morning is asked for
    let within = ada
        .get("/comments/on?project=project_loom&within=section_morning")
        .await;

    // then: the harbour, the stalls and the market under it, not the evening nor the whole copy
    within.assert_status_ok();
    assert_eq!(
        ids(within.json()),
        [harbour.id.clone(), stalls.id.clone(), market.id.clone()]
    );
    // and: within the market, the market and its stalls alone, in the copy asked for too
    let in_the_market = ada
        .get(&format!(
            "/comments/on?project=project_loom&subjects=reading_copy:{READING_COPY}&within=section_market"
        ))
        .await;
    assert_eq!(ids(in_the_market.json()), [stalls.id, market.id]);
    // and: what is pending within the morning is counted alike
    let pending = ada
        .get("/comments/pending?project=project_loom&within=section_morning")
        .await;
    assert_eq!(pending.json::<PendingDTO>().total, 3);
    // and: nothing lies within a section the outline does not hold
    let nowhere = ada
        .get("/comments/on?project=project_loom&within=section_gone")
        .await;
    assert!(ids(nowhere.json()).is_empty());
    // and: a section asked within no project is refused
    let no_project = ada
        .get(&format!(
            "/comments/on?subjects=reading_copy:{READING_COPY}&within=section_morning"
        ))
        .await;
    no_project.assert_status(StatusCode::BAD_REQUEST);
    assert_eq!(support::refusal(&no_project), refused::WITHIN_NO_PROJECT);
}
