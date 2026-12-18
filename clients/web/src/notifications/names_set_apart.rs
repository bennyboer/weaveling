use leptos::html;
use leptos::prelude::*;

/// Sets a name apart where a notice says it.
pub(super) fn named(name: &str) -> String {
    format!("{NAMED_FROM}{name}{NAMED_TO}")
}

const NAMED_FROM: char = '\u{E001}';
const NAMED_TO: char = '\u{E002}';

/// What a notice says, its names set apart.
pub(super) fn emphasised(said: &str) -> Vec<AnyView> {
    crate::notifications::names_set_apart::pieces(said)
        .into_iter()
        .map(|(is_a_name, piece)| {
            if is_a_name {
                html::b().child(piece).into_any()
            } else {
                piece.into_any()
            }
        })
        .collect()
}

/// What a notice says, in pieces, each told whether it is a name.
fn pieces(said: &str) -> Vec<(bool, String)> {
    let mut pieces = Vec::new();
    let mut rest = said;
    while let Some((before, from)) = rest.split_once(NAMED_FROM) {
        let (name, after) = from.split_once(NAMED_TO).unwrap_or((from, ""));
        pieces.push((false, before.to_owned()));
        pieces.push((true, name.to_owned()));
        rest = after;
    }
    pieces.push((false, rest.to_owned()));
    pieces.retain(|(_, piece)| !piece.is_empty());

    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_notice_says_is_cut_into_its_names_and_the_words_between() {
        // given: a notice naming who and where
        let said = format!(
            "{} made you an author of {}.",
            named("Ada"),
            named("The Loom")
        );

        // expect: the names apart from the words between them
        assert_eq!(
            pieces(&said),
            [
                (true, "Ada".to_owned()),
                (false, " made you an author of ".to_owned()),
                (true, "The Loom".to_owned()),
                (false, ".".to_owned()),
            ]
        );
    }

    #[test]
    fn a_notice_naming_nobody_is_one_piece() {
        // expect: words without a name are one piece, not a name
        assert_eq!(pieces("Nothing new."), [(false, "Nothing new.".to_owned())]);
    }
}
