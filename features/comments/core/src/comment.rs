use std::error::Error;
use std::fmt::{self, Display, Formatter};

use eventsourcing::{AccountId, Agent, GuestId};

/// What someone says in a comment: paragraphs, lists and quotes of text,
/// in italics, in bold or linked, drawn as a reading copy's text is.
/// What is quoted says nothing of its own, so a comment must say something besides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentText(Vec<CommentBlock>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommentBlock {
    Paragraph(Vec<CommentRun>),
    /// A list, each item one line of runs.
    List {
        ordered: bool,
        items: Vec<Vec<CommentRun>>,
    },
    /// A line quoted, as a reply quotes what it answers.
    Quote(Vec<CommentRun>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommentRun {
    Text {
        text: String,
        emphasis: bool,
        strong: bool,
        /// Where it leads: a page on the web or an address to mail.
        link: Option<String>,
    },
    Break,
    /// Someone mentioned: an account, or a guest without one.
    Mention {
        who: Mentioned,
    },
}

/// Who a comment mentions: an account, or a guest without one, by their ids.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Mentioned {
    Account(AccountId),
    Guest(GuestId),
}

impl Mentioned {
    /// Whether it is the agent, as whoever wrote the comment.
    pub fn is(&self, agent: &Agent) -> bool {
        match (self, agent) {
            (Self::Account(mentioned), Agent::Account(account)) => mentioned == account,
            (Self::Guest(mentioned), Agent::Guest(guest)) => mentioned == guest,
            (Self::Account(_), Agent::Guest(_) | Agent::Local | Agent::System)
            | (Self::Guest(_), Agent::Account(_) | Agent::Local | Agent::System) => false,
        }
    }
}

impl From<&Mentioned> for Agent {
    fn from(mentioned: &Mentioned) -> Self {
        match mentioned {
            Mentioned::Account(account) => Agent::Account(account.clone()),
            Mentioned::Guest(guest) => Agent::Guest(guest.clone()),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvalidCommentText {
    Blank,
    /// A line is broken by a run of its own, never inside the text.
    ControlCharacter,
    TooLong {
        max: usize,
        actual: usize,
    },
    /// A link leads somewhere other than a page on the web or an address to mail.
    LinkUnsafe,
    LinkTooLong {
        max: usize,
    },
    TooManyMentions {
        max: usize,
    },
}

const LINKS_LEAD_TO: [&str; 3] = ["http://", "https://", "mailto:"];

impl CommentText {
    pub const MAX_CHARS: usize = 10_000;
    pub const MAX_LINK_CHARS: usize = 2_000;
    pub const MAX_MENTIONS: usize = 50;

    pub fn new(blocks: Vec<CommentBlock>) -> Result<Self, InvalidCommentText> {
        let runs: Vec<(&CommentRun, bool)> = blocks
            .iter()
            .flat_map(|block| {
                let own = !matches!(block, CommentBlock::Quote(_));
                block.runs().map(move |run| (run, own))
            })
            .collect();
        let texts = runs.iter().filter_map(|(run, own)| match run {
            CommentRun::Text { text, link, .. } => Some((text, link, *own)),
            CommentRun::Break | CommentRun::Mention { .. } => None,
        });

        let mentions = runs
            .iter()
            .filter(|(run, _)| matches!(run, CommentRun::Mention { .. }))
            .count();
        if mentions > Self::MAX_MENTIONS {
            return Err(InvalidCommentText::TooManyMentions {
                max: Self::MAX_MENTIONS,
            });
        }
        let mut said = 0;
        let mut anything = runs
            .iter()
            .any(|(run, own)| *own && matches!(run, CommentRun::Mention { .. }));
        for (text, link, own) in texts {
            if text.chars().any(char::is_control) {
                return Err(InvalidCommentText::ControlCharacter);
            }
            if link
                .as_deref()
                .is_some_and(|link| link.chars().count() > Self::MAX_LINK_CHARS)
            {
                return Err(InvalidCommentText::LinkTooLong {
                    max: Self::MAX_LINK_CHARS,
                });
            }
            if link
                .as_deref()
                .is_some_and(|link| !leads_somewhere_safe(link))
            {
                return Err(InvalidCommentText::LinkUnsafe);
            }
            said += text.chars().count();
            anything |= own && !text.trim().is_empty();
        }
        if !anything {
            return Err(InvalidCommentText::Blank);
        }
        if said > Self::MAX_CHARS {
            return Err(InvalidCommentText::TooLong {
                max: Self::MAX_CHARS,
                actual: said,
            });
        }

        Ok(Self(blocks))
    }

    pub fn blocks(&self) -> &[CommentBlock] {
        &self.0
    }

    /// Whoever it mentions that what it said before did not.
    pub fn newly_mentioned(&self, before: &CommentText) -> Vec<Mentioned> {
        let already = before.mentioned();

        self.mentioned()
            .into_iter()
            .filter(|who| !already.contains(who))
            .collect()
    }

    /// Whoever it mentions, each once, in the order first mentioned.
    pub fn mentioned(&self) -> Vec<Mentioned> {
        let mut mentioned: Vec<Mentioned> = Vec::new();
        for run in self.0.iter().flat_map(CommentBlock::runs) {
            if let CommentRun::Mention { who } = run
                && !mentioned.contains(who)
            {
                mentioned.push(who.clone());
            }
        }

        mentioned
    }
}

impl CommentBlock {
    fn runs(&self) -> Box<dyn Iterator<Item = &CommentRun> + '_> {
        match self {
            Self::Paragraph(runs) | Self::Quote(runs) => Box::new(runs.iter()),
            Self::List { items, .. } => Box::new(items.iter().flatten()),
        }
    }
}

fn leads_somewhere_safe(link: &str) -> bool {
    let link = link.to_ascii_lowercase();

    !link.chars().any(char::is_whitespace)
        && LINKS_LEAD_TO.iter().any(|scheme| {
            link.strip_prefix(scheme)
                .is_some_and(|rest| !rest.is_empty())
        })
}

impl Display for InvalidCommentText {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Blank => write!(f, "a comment must say something"),
            Self::ControlCharacter => write!(f, "a comment must not contain control characters"),
            Self::TooLong { max, actual } => {
                write!(
                    f,
                    "a comment must be at most {max} characters, got {actual}"
                )
            }
            Self::LinkUnsafe => {
                write!(
                    f,
                    "a link must lead to a page on the web or an address to mail"
                )
            }
            Self::LinkTooLong { max } => {
                write!(f, "a link must be at most {max} characters")
            }
            Self::TooManyMentions { max } => {
                write!(f, "a comment mentions at most {max} people")
            }
        }
    }
}

impl Error for InvalidCommentText {}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(text: &str) -> CommentRun {
        CommentRun::Text {
            text: text.to_owned(),
            emphasis: false,
            strong: false,
            link: None,
        }
    }

    fn linked(text: &str, to: &str) -> CommentRun {
        CommentRun::Text {
            text: text.to_owned(),
            emphasis: false,
            strong: false,
            link: Some(to.to_owned()),
        }
    }

    fn saying(runs: Vec<CommentRun>) -> Result<CommentText, InvalidCommentText> {
        CommentText::new(vec![CommentBlock::Paragraph(runs)])
    }

    #[test]
    fn a_comment_holds_paragraphs_and_lists_of_formatted_text_as_written() {
        // given: a paragraph in bold and italics with a break, and a list
        let blocks = vec![
            CommentBlock::Paragraph(vec![
                CommentRun::Text {
                    text: "This line ".to_owned(),
                    emphasis: true,
                    strong: true,
                    link: None,
                },
                CommentRun::Break,
                plain(" stopped me. "),
            ]),
            CommentBlock::List {
                ordered: true,
                items: vec![vec![plain("keep it")], vec![]],
            },
        ];

        // expect: it is kept as written, spaces between runs included
        assert_eq!(
            CommentText::new(blocks.clone()).map(|comment| comment.blocks().to_vec()),
            Ok(blocks)
        );
    }

    #[test]
    fn a_comment_says_something_and_not_too_much() {
        // expect: nothing but blanks, breaks and empty lists say nothing
        assert_eq!(CommentText::new(vec![]), Err(InvalidCommentText::Blank));
        assert_eq!(
            saying(vec![plain("  "), CommentRun::Break]),
            Err(InvalidCommentText::Blank)
        );
        assert_eq!(
            CommentText::new(vec![CommentBlock::List {
                ordered: false,
                items: vec![vec![]],
            }]),
            Err(InvalidCommentText::Blank)
        );
        // and: a quote alone says nothing of its own, even mentioning someone
        let bea = || CommentRun::Mention {
            who: Mentioned::Account(AccountId::from("account_bea")),
        };
        assert_eq!(
            CommentText::new(vec![
                CommentBlock::Quote(vec![bea(), plain("Which boats?")]),
                CommentBlock::Paragraph(vec![plain(" ")]),
            ]),
            Err(InvalidCommentText::Blank)
        );
        // and: mentioning someone of one's own does say something
        assert!(CommentText::new(vec![CommentBlock::Paragraph(vec![bea()])]).is_ok());
        // and: more than ten thousand characters, counted over every run, are too many
        assert_eq!(
            saying(vec![plain(&"a".repeat(6_000)), plain(&"b".repeat(4_001))]),
            Err(InvalidCommentText::TooLong {
                max: CommentText::MAX_CHARS,
                actual: 10_001
            })
        );
    }

    #[test]
    fn a_link_is_at_most_two_thousand_characters_long() {
        // given: a link just as long as may be, and one a character longer
        let longest = format!("https://example.org/{}", "a".repeat(2_000 - 20));
        let too_long = format!("{longest}a");
        // expect: the first is linked
        assert!(saying(vec![linked("here", &longest)]).is_ok());
        // and: the second is refused
        assert_eq!(
            saying(vec![linked("here", &too_long)]),
            Err(InvalidCommentText::LinkTooLong {
                max: CommentText::MAX_LINK_CHARS
            })
        );
    }

    #[test]
    fn a_comment_mentions_at_most_fifty_people() {
        // given: someone mentioned
        let bea = || CommentRun::Mention {
            who: Mentioned::Account(AccountId::from("account_bea")),
        };
        // expect: fifty mentions are kept
        assert!(saying(vec![bea(); 50]).is_ok());
        // and: one more is refused, a quote's counted too
        assert_eq!(
            CommentText::new(vec![
                CommentBlock::Paragraph(vec![bea(); 50]),
                CommentBlock::Quote(vec![bea()]),
            ]),
            Err(InvalidCommentText::TooManyMentions {
                max: CommentText::MAX_MENTIONS
            })
        );
    }

    #[test]
    fn a_line_is_broken_by_a_run_of_its_own_and_never_inside_the_text() {
        // expect: a line break or another control character in a run is refused
        for broken in ["one\ntwo", "bell\u{7}"] {
            assert_eq!(
                saying(vec![plain(broken)]),
                Err(InvalidCommentText::ControlCharacter),
                "{broken:?}"
            );
        }
    }

    #[test]
    fn a_link_leads_to_a_page_on_the_web_or_an_address_to_mail() {
        // expect: the web and mail are linked to
        for safe in [
            "https://example.org/page",
            "HTTP://example.org",
            "mailto:lena@example.org",
        ] {
            assert!(saying(vec![linked("here", safe)]).is_ok(), "{safe}");
        }
        // and: scripts, data, files, nothing after the scheme or spaces are refused
        for unsafe_link in [
            "javascript:alert(1)",
            "data:text/html,hi",
            "file:///etc/passwd",
            "https://",
            "https://exa mple.org",
            "example.org",
        ] {
            assert_eq!(
                saying(vec![linked("here", unsafe_link)]),
                Err(InvalidCommentText::LinkUnsafe),
                "{unsafe_link}"
            );
        }
    }

    #[test]
    fn whoever_is_mentioned_is_named_once_in_the_order_first_mentioned() {
        // given: a comment mentioning bea, then otto, then bea again in a list
        let mention = |account: &str| CommentRun::Mention {
            who: Mentioned::Account(AccountId::from(account)),
        };
        let comment = CommentText::new(vec![
            CommentBlock::Paragraph(vec![
                mention("account_bea"),
                plain(" and "),
                mention("account_otto"),
            ]),
            CommentBlock::List {
                ordered: false,
                items: vec![vec![mention("account_bea")]],
            },
        ])
        .expect("a comment mentioning people is fine");

        // expect: bea and otto, each once
        assert_eq!(
            comment.mentioned(),
            vec![
                Mentioned::Account(AccountId::from("account_bea")),
                Mentioned::Account(AccountId::from("account_otto"))
            ]
        );
    }
}
