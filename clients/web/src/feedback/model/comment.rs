use feedback_contract::{CommentBlockDTO, CommentRunDTO, MentionedDTO};

/// What someone says in a piece of feedback.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CommentBlock {
    Paragraph(Vec<CommentRun>),
    List {
        ordered: bool,
        items: Vec<Vec<CommentRun>>,
    },
    /// A line quoted, as a reply quotes what it answers.
    Quote(Vec<CommentRun>),
}

/// Who is mentioned: an account, by its id, or a guest without one, by theirs.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Who {
    Account(String),
    Guest(String),
}

impl Who {
    /// The kind of mention and the id, as the comment editor takes them.
    pub fn kind_and_id(&self) -> (&'static str, &str) {
        match self {
            Self::Account(account) => ("account", account),
            Self::Guest(guest) => ("guest", guest),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CommentRun {
    /// Someone mentioned, by their account, with the name they go by, none once their account is deleted,
    /// and whether they are still in the project, so their page may be opened.
    Mention {
        who: Who,
        name: Option<String>,
        in_project: bool,
    },
    Text {
        text: String,
        emphasis: bool,
        strong: bool,
        link: Option<String>,
    },
    Break,
}

/// What a comment block says, as the feedback tells it.
pub fn to_comment_block(dto: CommentBlockDTO) -> CommentBlock {
    match dto {
        CommentBlockDTO::Paragraph { runs } => CommentBlock::Paragraph(
            runs.into_iter()
                .map(crate::feedback::model::to_comment_run)
                .collect(),
        ),
        CommentBlockDTO::List { ordered, items } => CommentBlock::List {
            ordered,
            items: items
                .into_iter()
                .map(|item| {
                    item.into_iter()
                        .map(crate::feedback::model::to_comment_run)
                        .collect()
                })
                .collect(),
        },
        CommentBlockDTO::Quote { runs } => CommentBlock::Quote(
            runs.into_iter()
                .map(crate::feedback::model::to_comment_run)
                .collect(),
        ),
    }
}

/// A run of a comment, as the feedback tells it.
pub fn to_comment_run(dto: CommentRunDTO) -> CommentRun {
    match dto {
        CommentRunDTO::Mention {
            who,
            name,
            in_project,
        } => CommentRun::Mention {
            who: crate::feedback::model::to_who(who),
            name,
            in_project,
        },
        CommentRunDTO::Text {
            text,
            emphasis,
            strong,
            link,
        } => CommentRun::Text {
            text,
            emphasis,
            strong,
            link,
        },
        CommentRunDTO::Break => CommentRun::Break,
    }
}

/// Who is mentioned, as the feedback tells it.
pub fn to_who(dto: MentionedDTO) -> Who {
    match dto {
        MentionedDTO::Account { account } => Who::Account(account),
        MentionedDTO::Guest { guest } => Who::Guest(guest),
    }
}

impl From<&CommentBlock> for CommentBlockDTO {
    fn from(block: &CommentBlock) -> Self {
        match block {
            CommentBlock::Paragraph(runs) => Self::Paragraph {
                runs: runs.iter().map(CommentRunDTO::from).collect(),
            },
            CommentBlock::List { ordered, items } => Self::List {
                ordered: *ordered,
                items: items
                    .iter()
                    .map(|item| item.iter().map(CommentRunDTO::from).collect())
                    .collect(),
            },
            CommentBlock::Quote(runs) => Self::Quote {
                runs: runs.iter().map(CommentRunDTO::from).collect(),
            },
        }
    }
}

impl From<&CommentRun> for CommentRunDTO {
    fn from(run: &CommentRun) -> Self {
        match run {
            CommentRun::Mention {
                who,
                name,
                in_project,
            } => Self::Mention {
                who: match who {
                    Who::Account(account) => MentionedDTO::Account {
                        account: account.clone(),
                    },
                    Who::Guest(guest) => MentionedDTO::Guest {
                        guest: guest.clone(),
                    },
                },
                name: name.clone(),
                in_project: *in_project,
            },
            CommentRun::Text {
                text,
                emphasis,
                strong,
                link,
            } => Self::Text {
                text: text.clone(),
                emphasis: *emphasis,
                strong: *strong,
                link: link.clone(),
            },
            CommentRun::Break => Self::Break,
        }
    }
}
