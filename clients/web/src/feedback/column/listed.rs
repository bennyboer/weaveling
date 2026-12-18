use crate::feedback::model::{Feedback, FeedbackId, FeedbackKind};

/// Your drafts among the feedback held.
pub(super) fn drafts_among(feedback: &[Feedback]) -> Vec<Feedback> {
    feedback
        .iter()
        .filter(|piece| piece.draft && piece.by_you)
        .cloned()
        .collect()
}

/// The pieces of a kind submitted among the feedback held, done or not.
pub(super) fn given_among(feedback: &[Feedback], kind: FeedbackKind) -> Vec<Feedback> {
    feedback
        .iter()
        .filter(|piece| !piece.draft && piece.kind == kind)
        .cloned()
        .collect()
}

/// The pieces done, or those not done, among some.
pub(super) fn done_among(pieces: &[Feedback], done: bool) -> Vec<Feedback> {
    pieces
        .iter()
        .filter(|piece| piece.done == done)
        .cloned()
        .collect()
}

pub(super) fn ids_of(pieces: &[Feedback]) -> Vec<FeedbackId> {
    pieces.iter().map(|piece| piece.id.clone()).collect()
}

/// A piece as the server now holds it takes the place of the one held by its id; one not held is left out.
pub(super) fn replaced_in(feedback: &mut [Feedback], piece: Feedback) {
    if let Some(held) = feedback.iter_mut().find(|held| held.id == piece.id) {
        *held = piece;
    }
}

/// Whoever wrote the pieces, as `writer` names them, each once, in the order they first gave any.
pub(super) fn in_order_of_first(
    pieces: &[Feedback],
    writer: impl Fn(&Feedback) -> String,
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
    pieces: &[Feedback],
    named: &str,
    writer: impl Fn(&Feedback) -> String,
) -> Vec<Feedback> {
    pieces
        .iter()
        .filter(|piece| writer(piece) == named)
        .cloned()
        .collect()
}
