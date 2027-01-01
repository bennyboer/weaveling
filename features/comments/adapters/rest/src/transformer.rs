use std::collections::HashMap;
use std::str::FromStr;

use comments_contract::{
    AboutDTO, AskedDTO, CommentBlockDTO, CommentCountDTO, CommentDTO, CommentRunDTO, GiverDTO,
    ListedGiverDTO, LiveWorkPlaceDTO, MentionableDTO, MentionedDTO, PendingDTO, PlaceDTO,
    ReadingCopyPlaceDTO, SubjectDTO, VisibilityDTO, refused,
};
use comments_core::{
    About, Asked, BlockPath, CommentBlock, CommentId, CommentRun, CommentText, Counted, Giver,
    ListedComment, LiveWorkPlace, Mentionable, Mentioned, MentionedAs, Pending, Places,
    ProjectLink, ReadingCopyLink, ReadingCopyPlace, SceneLink, SectionLink, Subject, Visibility,
};
use eventsourcing::{AccountId, Agent, GuestId};
use serving::Problem;

pub fn to_pending_dto(pending: &Pending) -> PendingDTO {
    let counted = |count: &usize| u32::try_from(*count).unwrap_or(u32::MAX);

    PendingDTO {
        scenes: pending
            .scenes
            .iter()
            .map(|(scene, count)| (scene.to_string(), counted(count)))
            .collect(),
        sections: pending
            .sections
            .iter()
            .map(|(section, count)| (section.to_string(), counted(count)))
            .collect(),
        total: counted(&pending.total),
    }
}

pub fn to_count_dto(counted: &Counted) -> CommentCountDTO {
    CommentCountDTO {
        id: match &counted.subject {
            Subject::ReadingCopy(copy) => copy.to_string(),
            Subject::Comment(piece) => piece.to_string(),
            Subject::LiveWork(project) => project.to_string(),
        },
        submitted: u32::try_from(counted.submitted).unwrap_or(u32::MAX),
        not_done: u32::try_from(counted.not_done).unwrap_or(u32::MAX),
        your_drafts: u32::try_from(counted.your_drafts).unwrap_or(u32::MAX),
    }
}

pub fn to_dto(comment: &ListedComment, asking: &Agent) -> CommentDTO {
    CommentDTO {
        id: comment.id.to_string(),
        about: to_about_dto(&comment.about),
        visibility: match comment.visibility {
            Visibility::Members => VisibilityDTO::Members,
            Visibility::Readers => VisibilityDTO::Readers,
            Visibility::Private => VisibilityDTO::Private,
        },
        text: comment
            .text
            .as_ref()
            .map(|text| to_comment_dto(text, &comment.mentioned))
            .unwrap_or_default(),
        draft: comment.is_draft(),
        by_you: &comment.written_by == asking,
        written_by: comment.written_by_name.clone(),
        by_a_guest: comment.by_a_guest,
        written_at: clock::text::serialize(comment.written_at),
        submitted_at: comment.submitted_at.map(clock::text::serialize),
        edited: comment.edited,
        done: comment.done,
        replies: u32::try_from(comment.replies).unwrap_or(u32::MAX),
        erased: comment.is_erased(),
        replied_to_by_others: comment.replied_to_by_others,
        in_the_trash: comment.in_the_trash,
    }
}

/// What a piece is to be, as asked for.
pub fn visibility_of(visibility: VisibilityDTO) -> Visibility {
    match visibility {
        VisibilityDTO::Members => Visibility::Members,
        VisibilityDTO::Readers => Visibility::Readers,
        VisibilityDTO::Private => Visibility::Private,
    }
}

/// What a comment says, each mention answered as the person is now.
pub fn to_comment_dto(
    text: &CommentText,
    mentioned: &HashMap<Mentioned, MentionedAs>,
) -> Vec<CommentBlockDTO> {
    text.blocks()
        .iter()
        .map(|block| to_comment_block_dto(block, mentioned))
        .collect()
}

fn to_about_dto(about: &About) -> AboutDTO {
    match about {
        About::ReadingCopy {
            reading_copy,
            place,
        } => AboutDTO::ReadingCopy {
            reading_copy: reading_copy.to_string(),
            place: to_reading_copy_place_dto(place),
        },
        About::Comment {
            comment: comments, ..
        } => AboutDTO::Comment {
            comment: comments.to_string(),
        },
        About::LiveWork { project, place } => AboutDTO::LiveWork {
            project: project.to_string(),
            place: to_live_work_place_dto(place),
        },
    }
}

fn to_live_work_place_dto(place: &LiveWorkPlace) -> LiveWorkPlaceDTO {
    match place {
        LiveWorkPlace::Passage { scene, quote } => LiveWorkPlaceDTO::Passage {
            scene: scene.to_string(),
            quote: quote.clone(),
        },
        LiveWorkPlace::Scene(scene) => LiveWorkPlaceDTO::Scene {
            scene: scene.to_string(),
        },
        LiveWorkPlace::Section(section) => LiveWorkPlaceDTO::Section {
            section: section.to_string(),
        },
    }
}

fn to_reading_copy_place_dto(place: &ReadingCopyPlace) -> ReadingCopyPlaceDTO {
    match place {
        ReadingCopyPlace::Passage {
            scene,
            block_path,
            from,
            to,
            quote,
        } => ReadingCopyPlaceDTO::Passage {
            scene: scene.to_string(),
            block_path: block_path.indices().to_vec(),
            from: *from,
            to: *to,
            quote: quote.clone(),
        },
        ReadingCopyPlace::Scene(scene) => ReadingCopyPlaceDTO::Scene {
            scene: scene.to_string(),
        },
        ReadingCopyPlace::Section(section) => ReadingCopyPlaceDTO::Section {
            section: section.to_string(),
        },
        ReadingCopyPlace::Whole => ReadingCopyPlaceDTO::Whole,
    }
}

pub fn about_of(about: AboutDTO) -> Result<About, Problem> {
    match about {
        AboutDTO::ReadingCopy {
            reading_copy,
            place,
        } => Ok(About::ReadingCopy {
            reading_copy: ReadingCopyLink::from(reading_copy),
            place: reading_copy_place_of(place),
        }),
        AboutDTO::Comment { .. } => Err(Problem::rejected(
            refused::SUBJECT_UNKNOWN,
            "a reply is sent at once, never drafted",
        )),
        AboutDTO::LiveWork { project, place } => Ok(About::LiveWork {
            project: ProjectLink::from(project),
            place: match place {
                LiveWorkPlaceDTO::Passage { scene, quote } => LiveWorkPlace::Passage {
                    scene: SceneLink::from(scene),
                    quote,
                },
                LiveWorkPlaceDTO::Scene { scene } => LiveWorkPlace::Scene(SceneLink::from(scene)),
                LiveWorkPlaceDTO::Section { section } => {
                    LiveWorkPlace::Section(SectionLink::from(section))
                }
            },
        }),
    }
}

fn reading_copy_place_of(place: ReadingCopyPlaceDTO) -> ReadingCopyPlace {
    match place {
        ReadingCopyPlaceDTO::Passage {
            scene,
            block_path,
            from,
            to,
            quote,
        } => ReadingCopyPlace::Passage {
            scene: SceneLink::from(scene),
            block_path: BlockPath::new(block_path),
            from,
            to,
            quote,
        },
        ReadingCopyPlaceDTO::Scene { scene } => ReadingCopyPlace::Scene(SceneLink::from(scene)),
        ReadingCopyPlaceDTO::Section { section } => {
            ReadingCopyPlace::Section(SectionLink::from(section))
        }
        ReadingCopyPlaceDTO::Whole => ReadingCopyPlace::Whole,
    }
}

fn to_comment_block_dto(
    block: &CommentBlock,
    mentioned: &HashMap<Mentioned, MentionedAs>,
) -> CommentBlockDTO {
    let runs = |runs: &[CommentRun]| {
        runs.iter()
            .map(|run| to_comment_run_dto(run, mentioned))
            .collect()
    };

    match block {
        CommentBlock::Paragraph(said) => CommentBlockDTO::Paragraph { runs: runs(said) },
        CommentBlock::List { ordered, items } => CommentBlockDTO::List {
            ordered: *ordered,
            items: items.iter().map(|item| runs(item)).collect(),
        },
        CommentBlock::Quote(said) => CommentBlockDTO::Quote { runs: runs(said) },
    }
}

fn to_comment_run_dto(
    run: &CommentRun,
    mentioned: &HashMap<Mentioned, MentionedAs>,
) -> CommentRunDTO {
    match run {
        CommentRun::Mention { who } => CommentRunDTO::Mention {
            who: match who {
                Mentioned::Account(account) => MentionedDTO::Account {
                    account: account.to_string(),
                },
                Mentioned::Guest(guest) => MentionedDTO::Guest {
                    guest: guest.to_string(),
                },
            },
            name: mentioned.get(who).and_then(|found| found.name.clone()),
            in_project: mentioned.get(who).is_some_and(|found| found.in_project),
        },
        CommentRun::Text {
            text,
            emphasis,
            strong,
            link,
        } => CommentRunDTO::Text {
            text: text.clone(),
            emphasis: *emphasis,
            strong: *strong,
            link: link.clone(),
        },
        CommentRun::Break => CommentRunDTO::Break,
    }
}

/// Someone comments may mention, as offered; none for whoever is neither an account nor a guest.
pub fn to_mentionable_dto(mentionable: &Mentionable) -> Option<MentionableDTO> {
    let who = match &mentionable.who {
        Agent::Account(account) => MentionedDTO::Account {
            account: account.to_string(),
        },
        Agent::Guest(guest) => MentionedDTO::Guest {
            guest: guest.to_string(),
        },
        Agent::Local | Agent::System => return None,
    };

    Some(MentionableDTO {
        who,
        name: mentionable.name.clone(),
    })
}

pub fn comment_of(blocks: Vec<CommentBlockDTO>) -> Result<Vec<CommentBlock>, Problem> {
    let runs = |runs: Vec<CommentRunDTO>| -> Result<Vec<CommentRun>, Problem> {
        runs.into_iter().map(comment_run_of).collect()
    };

    blocks
        .into_iter()
        .map(|block| {
            Ok(match block {
                CommentBlockDTO::Paragraph { runs: told } => CommentBlock::Paragraph(runs(told)?),
                CommentBlockDTO::List { ordered, items } => CommentBlock::List {
                    ordered,
                    items: items.into_iter().map(runs).collect::<Result<_, _>>()?,
                },
                CommentBlockDTO::Quote { runs: told } => CommentBlock::Quote(runs(told)?),
            })
        })
        .collect()
}

fn comment_run_of(run: CommentRunDTO) -> Result<CommentRun, Problem> {
    Ok(match run {
        CommentRunDTO::Mention {
            who: MentionedDTO::Account { account },
            ..
        } => CommentRun::Mention {
            who: Mentioned::Account(AccountId::from(account.as_str())),
        },
        CommentRunDTO::Mention {
            who: MentionedDTO::Guest { guest },
            ..
        } => CommentRun::Mention {
            who: Mentioned::Guest(GuestId::from(guest.as_str())),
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
    })
}

/// Which comments are asked for, as the core tells it: a list left empty does not narrow.
pub fn asked_of(asked: AskedDTO) -> Result<Asked, Problem> {
    let mut scenes = Vec::new();
    let mut sections = Vec::new();
    for place in &asked.places {
        match place {
            PlaceDTO::Scene(scene) => scenes.push(SceneLink::from(scene.as_str())),
            PlaceDTO::Section(section) => sections.push(SectionLink::from(section.as_str())),
        }
    }

    Ok(Asked {
        project: asked.project,
        subjects: (!asked.subjects.is_empty())
            .then(|| asked.subjects.into_iter().map(subject_of).collect())
            .transpose()?,
        places: (!asked.places.is_empty()).then_some(Places::Text { scenes, sections }),
        given_by: (!asked.given_by.is_empty())
            .then(|| asked.given_by.into_iter().map(agent_of).collect()),
        visibilities_from_anyone: Vec::new(),
        seen_by: None,
        read_by: None,
        within: None,
    })
}

fn agent_of(giver: GiverDTO) -> Agent {
    match giver {
        GiverDTO::Local => Agent::Local,
        GiverDTO::Account(account) => Agent::Account(AccountId::from(account.as_str())),
        GiverDTO::Guest(guest) => Agent::Guest(GuestId::from(guest.as_str())),
    }
}

/// How `given_by=` names a writer, the system named as itself, as no comment of its own is ever heard of.
pub fn writer_named(writer: &Agent) -> String {
    match to_giver_dto(writer) {
        Some(giver) => giver.to_string(),
        None => "system".to_owned(),
    }
}

/// How `given_by=` names whoever gave comments; the system gives none.
fn to_giver_dto(giver: &Agent) -> Option<GiverDTO> {
    match giver {
        Agent::Local => Some(GiverDTO::Local),
        Agent::Account(account) => Some(GiverDTO::Account(account.to_string())),
        Agent::Guest(guest) => Some(GiverDTO::Guest(guest.to_string())),
        Agent::System => None,
    }
}

pub fn to_listed_giver_dto(giver: &Giver, asking: &Agent) -> Option<ListedGiverDTO> {
    to_giver_dto(&giver.agent).map(|named| ListedGiverDTO {
        giver: named.to_string(),
        by_you: &giver.agent == asking,
        name: giver.name.clone(),
    })
}

pub fn subject_of(subject: SubjectDTO) -> Result<Subject, Problem> {
    match subject {
        SubjectDTO::ReadingCopy(copy) => {
            Ok(Subject::ReadingCopy(ReadingCopyLink::from(copy.as_str())))
        }
        SubjectDTO::LiveWork(project) => Ok(Subject::LiveWork(ProjectLink::from(project))),
        SubjectDTO::Comment(piece) => {
            CommentId::from_str(&piece)
                .map(Subject::Comment)
                .map_err(|_| {
                    Problem::rejected(
                        refused::SUBJECT_UNKNOWN,
                        format!("no comment is named {piece}"),
                    )
                })
        }
    }
}
