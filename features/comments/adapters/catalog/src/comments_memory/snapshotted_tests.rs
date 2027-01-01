use comments_core::{
    About, BlockPath, CataloguedComment, CommentBlock, CommentCatalog, CommentId, CommentRun,
    CommentText, Mentioned, ProjectLink, ReadingCopyLink, ReadingCopyPlace, SceneLink, Visibility,
    WithTheirComments,
};
use eventsourcing::{AccountId, Agent, GuestId};
use serde_json::json;
use snapshots::Snapshotted;
use transactions::{InMemoryTransactions, Transactions};

use super::InMemoryCommentCatalog;

fn saying_to(who: Mentioned, text: &str) -> CommentText {
    CommentText::new(vec![
        CommentBlock::Paragraph(vec![
            CommentRun::Mention { who },
            CommentRun::Text {
                text: text.to_owned(),
                emphasis: true,
                strong: false,
                link: None,
            },
        ]),
        CommentBlock::List {
            ordered: false,
            items: vec![vec![CommentRun::Break]],
        },
    ])
    .expect("a comment saying something is fine")
}

fn a_comment_on_a_passage() -> CataloguedComment {
    CataloguedComment {
        id: CommentId::generate(clock::at(1_000)),
        project: ProjectLink::from("project_loom"),
        about: About::ReadingCopy {
            reading_copy: ReadingCopyLink::from("copy_loom"),
            place: ReadingCopyPlace::Passage {
                scene: SceneLink::from("scene_harbour"),
                block_path: BlockPath::new(vec![0, 2]),
                from: 3,
                to: 9,
                quote: "boats".to_owned(),
            },
        },
        visibility: Visibility::Members,
        text: Some(saying_to(
            Mentioned::Guest(GuestId::from("guest_priya")),
            " slow here.",
        )),
        written_by: Agent::Account(AccountId::from("account_ada")),
        written_at: clock::at(1_000),
        submitted_at: Some(clock::at(1_100)),
        edited: true,
        done: false,
        in_the_trash: false,
    }
}

fn an_erased_comment_for_the_readers_in_reply(to: CommentId) -> CataloguedComment {
    CataloguedComment {
        id: CommentId::generate(clock::at(2_000)),
        project: ProjectLink::from("project_loom"),
        about: About::Comment { comment: to },
        visibility: Visibility::Readers,
        text: None,
        written_by: Agent::System,
        written_at: clock::at(2_000),
        submitted_at: None,
        edited: false,
        done: true,
        in_the_trash: false,
    }
}

#[tokio::test]
async fn the_comments_put_back_is_found_as_it_was_with_the_writers_who_are_gone() {
    // given: a comment on a passage, an erased comment for the readers replying to it, and a writer who is gone
    let catalog = InMemoryCommentCatalog::new();
    let comment = a_comment_on_a_passage();
    let for_readers = an_erased_comment_for_the_readers_in_reply(comment.id);
    let gone = Agent::Guest(GuestId::from("guest_bo"));
    let mut transaction = InMemoryTransactions::new()
        .begin()
        .await
        .expect("beginning should succeed");
    catalog
        .keep(&mut transaction, &comment)
        .await
        .expect("keeping should succeed");
    catalog
        .keep(&mut transaction, &for_readers)
        .await
        .expect("keeping should succeed");
    catalog
        .lay_tombstone_of_writer(
            &mut transaction,
            &gone,
            WithTheirComments::Erase,
            clock::at(3_000),
        )
        .await
        .expect("laying should succeed");
    transaction
        .finish()
        .await
        .expect("finishing should succeed");

    // when: what it holds is put back into a catalog begun anew
    let begun_anew = InMemoryCommentCatalog::new();
    begun_anew
        .put_back(catalog.held())
        .expect("the catalog reads back what it wrote");

    // then: each piece is found as it was
    assert_eq!(
        begun_anew
            .pieces(&[comment.id, for_readers.id])
            .await
            .expect("reading should succeed"),
        vec![comment, for_readers]
    );

    // and: the writer who is gone asked the same of their comments
    assert_eq!(
        begun_anew
            .what_gone_writer_asked_for_comments(None, &gone)
            .await
            .expect("reading should succeed"),
        Some(WithTheirComments::Erase)
    );

    // and: it writes what it was given
    assert_eq!(begun_anew.held(), catalog.held());
}

#[test]
fn a_reply_to_what_is_no_piece_of_comments_is_unreadable() {
    // given: a catalog
    let catalog = InMemoryCommentCatalog::new();
    let piece = CommentId::generate(clock::at(1_000));

    // when: a reply to what is no comment is put back
    let put_back = catalog.put_back(json!({
        "pieces": [{
            "id": piece.to_string(),
            "project": "project_loom",
            "about": { "Comment": { "comment": "not a piece" } },
            "visibility": "members",
            "text": null,
            "written_by": "system",
            "written_at": "1970-01-01T00:16:40Z",
            "submitted_at": null,
            "edited": false,
            "done": false
        }],
        "gone_writers": []
    }));

    // then: it is refused, naming what could not be read
    assert!(put_back.is_err_and(|unreadable| unreadable.why.contains("the piece a reply answers")));
}
