use crate::comments::model::{Comment, CommentId, Visibility};
use crate::comments::piece_shown::SeenBy;

/// Your drafts among the comments held.
pub(super) fn drafts_among(comments: &[Comment]) -> Vec<Comment> {
    comments
        .iter()
        .filter(|piece| piece.draft && piece.by_you)
        .cloned()
        .collect()
}

/// The pieces submitted among the comments held, of any kind, done or not.
pub(super) fn given(comments: &[Comment]) -> Vec<Comment> {
    comments
        .iter()
        .filter(|piece| !piece.draft)
        .cloned()
        .collect()
}

/// The pieces seen by whoever is chosen, all of them where nobody is.
pub(super) fn seen_by_among(pieces: &[Comment], seen: Option<SeenBy>) -> Vec<Comment> {
    pieces
        .iter()
        .filter(|piece| seen.is_none_or(|seen| SeenBy::of(piece) == seen))
        .cloned()
        .collect()
}

/// The pieces of a kind submitted among the comments held, done or not.
pub(super) fn given_among(comments: &[Comment], visibility: Visibility) -> Vec<Comment> {
    comments
        .iter()
        .filter(|piece| !piece.draft && piece.visibility == visibility)
        .cloned()
        .collect()
}

/// The pieces done, or those not done, among some, as whoever looks at them sees it.
pub(super) fn done_among(pieces: &[Comment], done: bool, as_a_guest: bool) -> Vec<Comment> {
    pieces
        .iter()
        .filter(|piece| crate::comments::column::listed::done_as_seen(piece, as_a_guest) == done)
        .cloned()
        .collect()
}

/// Whether a piece shows as done to whoever looks at it.
/// A guest never finds a comment for the readers done, as marking it done is the members' own business.
pub(super) fn done_as_seen(piece: &Comment, as_a_guest: bool) -> bool {
    piece.done && !(as_a_guest && piece.visibility == Visibility::Readers)
}

pub(super) fn ids_of(pieces: &[Comment]) -> Vec<CommentId> {
    pieces.iter().map(|piece| piece.id.clone()).collect()
}

/// A piece as the server now holds it takes the place of the one held by its id; one not held is left out.
pub(super) fn replaced_in(comments: &mut [Comment], piece: Comment) {
    if let Some(held) = comments.iter_mut().find(|held| held.id == piece.id) {
        *held = piece;
    }
}

/// Whoever wrote the pieces, as `writer` names them, each once, in the order they first gave any.
pub(super) fn in_order_of_first(
    pieces: &[Comment],
    writer: impl Fn(&Comment) -> String,
) -> Vec<String> {
    let mut writers: Vec<String> = Vec::new();
    for piece in pieces {
        let named = writer(piece);
        if !writers.contains(&named) {
            writers.push(named);
        }
    }

    writers
}

/// The pieces one writer wrote, as `writer` names them.
pub(super) fn written_by(
    pieces: &[Comment],
    named: &str,
    writer: impl Fn(&Comment) -> String,
) -> Vec<Comment> {
    pieces
        .iter()
        .filter(|piece| writer(piece) == named)
        .cloned()
        .collect()
}
