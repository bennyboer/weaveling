use assets_core::{AssetId, Contents, Piece};
use serde_json::json;
use snapshots::Snapshotted;

use super::InMemoryContents;

fn an_asset(seconds: i64) -> AssetId {
    AssetId::generate(
        ids::OffsetDateTime::from_unix_timestamp(seconds).expect("a plausible moment"),
    )
}

#[tokio::test]
async fn the_contents_put_back_hold_every_piece_byte_for_byte() {
    // given: an asset's original and one of its widths, and another asset's original
    let contents = InMemoryContents::new();
    let drawn = an_asset(1_000);
    let pictured = an_asset(2_000);
    contents
        .keep(&drawn, Piece::Original, &[0x00, 0x7f, 0x80, 0xff])
        .await
        .expect("keeping should succeed");
    contents
        .keep(&drawn, Piece::Width(320), &[0x52, 0x49, 0x46, 0x46])
        .await
        .expect("keeping should succeed");
    contents
        .keep(&pictured, Piece::Original, &[])
        .await
        .expect("keeping should succeed");

    // when: what they hold is put back into contents begun anew
    let begun_anew = InMemoryContents::new();
    begun_anew
        .put_back(contents.held())
        .expect("the contents read back what they wrote");

    // then: each piece reads back the same bytes
    assert_eq!(
        begun_anew
            .read(&drawn, Piece::Original)
            .await
            .expect("reading should succeed"),
        Some(vec![0x00, 0x7f, 0x80, 0xff])
    );
    assert_eq!(
        begun_anew
            .read(&drawn, Piece::Width(320))
            .await
            .expect("reading should succeed"),
        Some(vec![0x52, 0x49, 0x46, 0x46])
    );
    assert_eq!(
        begun_anew
            .read(&pictured, Piece::Original)
            .await
            .expect("reading should succeed"),
        Some(vec![])
    );
    // and: they hold the same as the contents they were taken from
    assert_eq!(begun_anew.held(), contents.held());
}

#[test]
fn bytes_not_written_as_base64_are_unreadable() {
    // given: contents
    let contents = InMemoryContents::new();

    // when: a piece whose bytes are no base64 is put back
    let put_back = contents.put_back(json!([{
        "asset": an_asset(1_000).to_string(),
        "piece": "Original",
        "bytes": "not base64!"
    }]));

    // then: it is refused
    assert!(put_back.is_err());
}
