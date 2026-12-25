use std::collections::HashMap;

use assets_core::{AssetId, Piece};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use snapshots::{Bytes, Snapshotted, Unreadable};

use super::InMemoryContents;

#[derive(Serialize, Deserialize)]
struct Written {
    asset: String,
    piece: WrittenPiece,
    bytes: Bytes,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
enum WrittenPiece {
    Original,
    Width(u32),
}

/// Every stored piece of every asset, its bytes written as base64 text.
impl Snapshotted for InMemoryContents {
    fn held(&self) -> Value {
        let mut written: Vec<Written> = self
            .kept()
            .iter()
            .map(|((asset, piece), bytes)| Written {
                asset: asset.to_string(),
                piece: match piece {
                    Piece::Original => WrittenPiece::Original,
                    Piece::Width(width) => WrittenPiece::Width(*width),
                },
                bytes: Bytes(bytes.clone()),
            })
            .collect();
        written.sort_by(|one, other| (&one.asset, &one.piece).cmp(&(&other.asset, &other.piece)));

        snapshots::written(&written)
    }

    fn put_back(&self, held: Value) -> Result<(), Unreadable> {
        let written: Vec<Written> = snapshots::read(held)?;
        let mut kept = HashMap::new();
        for each in written {
            let asset: AssetId = each.asset.parse().map_err(|invalid| Unreadable {
                why: format!("{} names no asset with contents: {invalid}", each.asset),
            })?;
            let piece = match each.piece {
                WrittenPiece::Original => Piece::Original,
                WrittenPiece::Width(width) => Piece::Width(width),
            };
            kept.insert((asset, piece), each.bytes.0);
        }
        *self.kept() = kept;

        Ok(())
    }
}
