use crate::comment::{CommentBlock, CommentRun, CommentText, Mentioned};

/// What a mention quotes, as the comment was when it mentioned: the passage its thread is on, if any,
/// and what the comment said as plain text, both cut short.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Quote {
    pub passage: Option<String>,
    pub said: Vec<Quoted>,
}

/// A stretch of a comment quoted: its text, or someone it mentions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Quoted {
    Text(String),
    Mention(Mentioned),
}

impl Quote {
    /// About this many characters of the passage, and of the comment's text, are quoted; the rest is cut off.
    pub const MOST_CHARS: usize = 400;

    /// The quote of a comment on the passage, if any.
    /// It holds the comment's own words: its paragraphs and list items each on a line of their own,
    /// without what it quotes of others, without formatting.
    pub fn of(text: &CommentText, passage: Option<&str>) -> Self {
        let mut said: Vec<Quoted> = Vec::new();
        for (each, block) in text
            .blocks()
            .iter()
            .filter(|block| !matches!(block, CommentBlock::Quote(_)))
            .enumerate()
        {
            if each > 0 {
                crate::quote::push_text(&mut said, "\n");
            }
            let lines: Vec<&Vec<CommentRun>> = match block {
                CommentBlock::Paragraph(runs) | CommentBlock::Quote(runs) => vec![runs],
                CommentBlock::List { items, .. } => items.iter().collect(),
            };
            for (line, runs) in lines.into_iter().enumerate() {
                if line > 0 {
                    crate::quote::push_text(&mut said, "\n");
                }
                for run in runs {
                    match run {
                        CommentRun::Text { text, .. } => crate::quote::push_text(&mut said, text),
                        CommentRun::Break => crate::quote::push_text(&mut said, "\n"),
                        CommentRun::Mention { who } => said.push(Quoted::Mention(who.clone())),
                    }
                }
            }
        }

        Self {
            passage: passage.map(crate::quote::cut),
            said: crate::quote::cut_said(said),
        }
    }
}

/// About this many characters of what a comment said name it in the trash; the rest is cut off.
pub const TITLE_CHARS: usize = 80;

/// What names a comment in the trash: its first line of its own words, without whom it mentions,
/// cut to about `TITLE_CHARS` characters.
pub fn title_of(text: &CommentText) -> String {
    let said: String = Quote::of(text, None)
        .said
        .iter()
        .filter_map(|stretch| match stretch {
            Quoted::Text(text) => Some(text.as_str()),
            Quoted::Mention(_) => None,
        })
        .collect();
    let first = said
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();

    match first.char_indices().nth(TITLE_CHARS) {
        Some((at, _)) => format!("{}\u{2026}", first[..at].trim_end()),
        None => first.to_owned(),
    }
}

fn push_text(said: &mut Vec<Quoted>, text: &str) {
    match said.last_mut() {
        Some(Quoted::Text(before)) => before.push_str(text),
        _ => said.push(Quoted::Text(text.to_owned())),
    }
}

/// Text cut to about `Quote::MOST_CHARS` characters, ending with an ellipsis where it was cut.
fn cut(text: &str) -> String {
    match text.char_indices().nth(Quote::MOST_CHARS) {
        Some((at, _)) => format!("{}\u{2026}", text[..at].trim_end()),
        None => text.to_owned(),
    }
}

/// What a comment said, its text cut to about `Quote::MOST_CHARS` characters in all, and nothing quoted after the cut.
fn cut_said(said: Vec<Quoted>) -> Vec<Quoted> {
    let mut left = Quote::MOST_CHARS;
    let mut kept = Vec::new();
    for stretch in said {
        match stretch {
            Quoted::Text(text) => {
                let count = text.chars().count();
                if count > left {
                    let at = text
                        .char_indices()
                        .nth(left)
                        .map_or(text.len(), |(at, _)| at);
                    kept.push(Quoted::Text(format!("{}\u{2026}", text[..at].trim_end())));
                    return kept;
                }
                left -= count;
                kept.push(Quoted::Text(text));
            }
            Quoted::Mention(who) => kept.push(Quoted::Mention(who)),
        }
    }

    kept
}

#[cfg(test)]
mod tests {
    use eventsourcing::AccountId;

    use super::*;

    fn text(said: &str) -> CommentRun {
        CommentRun::Text {
            text: said.to_owned(),
            emphasis: false,
            strong: true,
            link: None,
        }
    }

    fn bea() -> Mentioned {
        Mentioned::Account(AccountId::from("account_bea"))
    }

    #[test]
    fn a_quote_holds_the_own_words_of_the_comment_as_plain_lines_and_whom_it_mentions() {
        // given: a reply quoting what it answers, then a paragraph mentioning bea and a list
        let comment = CommentText::new(vec![
            CommentBlock::Quote(vec![text("What was said before.")]),
            CommentBlock::Paragraph(vec![
                CommentRun::Mention { who: bea() },
                text(" look here,"),
                CommentRun::Break,
                text("and here:"),
            ]),
            CommentBlock::List {
                ordered: false,
                items: vec![vec![text("the boats")], vec![text("the nets")]],
            },
        ])
        .expect("a comment is fine");

        // when: it is quoted on a passage
        let quote = Quote::of(&comment, Some("The fishing boats."));

        // then: it holds the passage, and its own words, each paragraph, break and item on a line
        assert_eq!(
            quote,
            Quote {
                passage: Some("The fishing boats.".to_owned()),
                said: vec![
                    Quoted::Mention(bea()),
                    Quoted::Text(" look here,\nand here:\nthe boats\nthe nets".to_owned()),
                ],
            }
        );
    }

    #[test]
    fn a_long_passage_and_a_long_comment_are_cut_with_an_ellipsis() {
        // given: a comment of 500 characters, mentioning bea after them, on a passage as long
        let long = "a".repeat(500);
        let comment = CommentText::new(vec![CommentBlock::Paragraph(vec![
            text(&long),
            CommentRun::Mention { who: bea() },
        ])])
        .expect("a comment is fine");

        // when: it is quoted
        let quote = Quote::of(&comment, Some(&long));

        // then: both are cut at 400 characters, ending with an ellipsis, and nothing after the cut is quoted
        let cut = format!("{}\u{2026}", "a".repeat(Quote::MOST_CHARS));
        assert_eq!(quote.passage, Some(cut.clone()));
        assert_eq!(quote.said, vec![Quoted::Text(cut)]);
    }

    #[test]
    fn a_comment_is_named_in_the_trash_by_its_first_line_of_own_words_cut_short() {
        // given: a reply quoting what it answers, then a paragraph mentioning bea on a long first line, and a second line
        let long = "b".repeat(100);
        let comment = CommentText::new(vec![
            CommentBlock::Quote(vec![text("What was said before.")]),
            CommentBlock::Paragraph(vec![
                CommentRun::Mention { who: bea() },
                text(&format!("  {long}")),
                CommentRun::Break,
                text("and more"),
            ]),
        ])
        .expect("a comment is fine");

        // when: it is named
        let title = crate::quote::title_of(&comment);

        // then: it is the first line of its own words, without the mention, cut at 80 characters with an ellipsis
        assert_eq!(title, format!("{}\u{2026}", "b".repeat(TITLE_CHARS)));
    }
}
