use std::fmt::{self, Display, Formatter};

use outline_tree::{Tree, Unfit};

use eventsourcing::{
    Agent, Aggregate, AggregateContext, AggregateId, AggregateType, Event, EventMetadata,
    EventName, Version,
};
use limits::{Limit, LimitReached};
use thiserror::Error;
use time::{Duration, OffsetDateTime};

use crate::id::{OutlineId, SectionId};
use crate::title::SectionTitle;

pub const KIND: AggregateType = AggregateType::of("outline");

/// The sections of one outline.
pub const SECTIONS_PER_OUTLINE: Limit = Limit::of("sections in one outline", 5_000);

/// How deep sections may lie within each other, a section at the top lying one deep.
pub const SECTION_DEPTH: Limit = Limit::of("levels of sections", 10);

/// How many removed sections an outline remembers at most, to restore them; it forgets the oldest first.
pub const REMEMBERED_REMOVALS: usize = 100;

/// How long an outline remembers a removed section, to restore it.
pub const REMEMBERED_FOR: Duration = Duration::days(30);

impl From<&OutlineId> for AggregateId {
    fn from(id: &OutlineId) -> Self {
        AggregateId::from(id.to_string())
    }
}

const STARTED: EventName = EventName::of("STARTED");
const SECTION_ADDED: EventName = EventName::of("SECTION_ADDED");
const SECTION_RETITLED: EventName = EventName::of("SECTION_RETITLED");
const SECTION_MOVED: EventName = EventName::of("SECTION_MOVED");
const SECTION_PROMOTED: EventName = EventName::of("SECTION_PROMOTED");
const SECTION_DEMOTED: EventName = EventName::of("SECTION_DEMOTED");
const SECTION_REMOVED: EventName = EventName::of("SECTION_REMOVED");
const ATTACHED: EventName = EventName::of("ATTACHED");
const DETACHED: EventName = EventName::of("DETACHED");
const REMOVED_FORGOTTEN: EventName = EventName::of("REMOVED_FORGOTTEN");
const DISCARDED: EventName = EventName::of("DISCARDED");
const SNAPSHOTTED: EventName = EventName::of("SNAPSHOTTED");

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ProjectLink(String);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SceneLink(String);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IdeaLink(String);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Attachment {
    Scene(SceneLink),
    Idea(IdeaLink),
}

/// A section as it stands in the outline, as the snapshot keeps it.
pub type PlacedSection = outline_tree::PlacedSection<SectionId, SectionTitle, Attachment>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutlineCommand {
    Discard,
    Start {
        project: ProjectLink,
    },
    Add {
        section: SectionId,
        under: Option<SectionId>,
        after: Option<SectionId>,
        title: SectionTitle,
    },
    Retitle {
        section: SectionId,
        title: SectionTitle,
    },
    Move {
        section: SectionId,
        under: Option<SectionId>,
        after: Option<SectionId>,
    },
    Promote {
        section: SectionId,
    },
    Demote {
        section: SectionId,
    },
    Remove {
        section: SectionId,
    },
    Restore {
        section: SectionId,
        at: OffsetDateTime,
    },
    ForgetRemoved {
        at: OffsetDateTime,
    },
    Attach {
        attachment: Attachment,
        to: SectionId,
        after: Option<Attachment>,
    },
    Detach {
        attachment: Attachment,
    },
}

/// A section the outline removed, as it was right before: under which section and after which sibling
/// it sat, its title, the sections inside it and what was attached to it, in their order.
/// The outline remembers it so that it can put the section back with its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovedSection {
    pub section: SectionId,
    pub under: Option<SectionId>,
    pub after: Option<SectionId>,
    pub title: SectionTitle,
    pub children: Vec<SectionId>,
    pub attachments: Vec<Attachment>,
    pub removed_at: OffsetDateTime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutlineEvent {
    Started {
        project: ProjectLink,
    },
    SectionAdded {
        section: SectionId,
        under: Option<SectionId>,
        after: Option<SectionId>,
        title: SectionTitle,
    },
    SectionRetitled {
        section: SectionId,
        title: SectionTitle,
    },
    SectionMoved {
        section: SectionId,
        under: Option<SectionId>,
        after: Option<SectionId>,
    },
    SectionPromoted {
        section: SectionId,
    },
    SectionDemoted {
        section: SectionId,
    },
    SectionRemoved {
        section: SectionId,
    },
    Attached {
        attachment: Attachment,
        to: SectionId,
        after: Option<Attachment>,
    },
    Detached {
        attachment: Attachment,
        from: SectionId,
    },
    RemovedForgotten {
        sections: Vec<SectionId>,
    },
    Discarded,
    Snapshotted {
        project: ProjectLink,
        sections: Vec<PlacedSection>,
        removed: Vec<RemovedSection>,
        discarded: bool,
    },
}

/// Personal data: what the author wrote, as the titles of the sections.
/// Its events also say which account made each change.
/// Kept so that authors can shape their work.
/// A removed section is remembered as it was, title included, so that it can be restored.
/// `forget-removed-sections` forgets it 30 days after it was removed,
/// and compacts the events, so that its title is gone from them too.
/// Cleaned up: `discard-outlines-of-deleted-project` discards it once its project is deleted.
/// `forget-ended-outlines` forgets its events, and with them every title, 90 days after it was discarded.
/// It lets go of its project's key with them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outline {
    project: ProjectLink,
    sections_tree: Tree<SectionId, SectionTitle, Attachment>,
    removed: Vec<RemovedSection>,
    discarded: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum OutlineError {
    #[error("an outline must be started before anything can be put in it")]
    NotStartedYet,
    #[error("an outline cannot be started twice")]
    AlreadyStarted,
    #[error("this outline has no such section")]
    NoSuchSection,
    #[error("this section is already in the outline")]
    AlreadyThere,
    #[error("this section was not removed from the outline lately")]
    NotRemoved,
    #[error("a section cannot be moved inside itself")]
    WouldContainItself,
    #[error("there is nothing at that place to sit after")]
    NoSuchNeighbour,
    #[error("this scene is not in the outline")]
    NotAttached,
    #[error("a discarded outline accepts no changes")]
    Discarded,
    #[error(transparent)]
    LimitReached(LimitReached),
}

impl ProjectLink {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<String> for ProjectLink {
    fn from(given: String) -> Self {
        Self(given)
    }
}

impl From<&str> for ProjectLink {
    fn from(given: &str) -> Self {
        Self(given.to_owned())
    }
}

impl Display for ProjectLink {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl SceneLink {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<String> for SceneLink {
    fn from(given: String) -> Self {
        Self(given)
    }
}

impl From<&str> for SceneLink {
    fn from(given: &str) -> Self {
        Self(given.to_owned())
    }
}

impl Display for SceneLink {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl IdeaLink {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<String> for IdeaLink {
    fn from(given: String) -> Self {
        Self(given)
    }
}

impl From<&str> for IdeaLink {
    fn from(given: &str) -> Self {
        Self(given.to_owned())
    }
}

impl Display for IdeaLink {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.0, f)
    }
}

impl Attachment {
    pub fn scene(id: &str) -> Self {
        Self::Scene(SceneLink::from(id))
    }

    pub fn idea(id: &str) -> Self {
        Self::Idea(IdeaLink::from(id))
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::Scene(scene) => scene.as_str(),
            Self::Idea(idea) => idea.as_str(),
        }
    }
}

impl Display for Attachment {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        Display::fmt(self.as_str(), f)
    }
}

/// How many levels deep the deepest section lies, a section at the top lying one deep.
fn deepest(tree: &Tree<SectionId, SectionTitle, Attachment>) -> usize {
    tree.reading_order()
        .iter()
        .map(|(nested, _)| nested + 1)
        .max()
        .unwrap_or(0)
}

impl From<Unfit> for OutlineError {
    fn from(unfit: Unfit) -> Self {
        match unfit {
            Unfit::NoSuchSection => Self::NoSuchSection,
            Unfit::AlreadyThere => Self::AlreadyThere,
            Unfit::WouldContainItself => Self::WouldContainItself,
            Unfit::NoSuchNeighbour => Self::NoSuchNeighbour,
            Unfit::NotAttached => Self::NotAttached,
        }
    }
}

impl Outline {
    /// Refuses a change that would leave the outline with more sections than it may hold,
    /// or nest them deeper than they may lie, unless they lay that deep already.
    fn assert_within_limits(
        &self,
        reshaped: &Tree<SectionId, SectionTitle, Attachment>,
    ) -> Result<(), OutlineError> {
        let held = self.sections_tree.reading_order().len();
        let holding = reshaped.reading_order().len();
        if holding > held {
            SECTIONS_PER_OUTLINE
                .assert_room_for(holding - held, held)
                .map_err(OutlineError::LimitReached)?;
        }
        let deep = crate::outline::deepest(&self.sections_tree);
        let deepening = crate::outline::deepest(reshaped);
        if deepening > deep {
            SECTION_DEPTH
                .assert_room_for(deepening - deep, deep)
                .map_err(OutlineError::LimitReached)?;
        }

        Ok(())
    }

    pub fn is_discarded(&self) -> bool {
        self.discarded
    }

    pub fn project(&self) -> &ProjectLink {
        &self.project
    }

    pub fn holds(&self, section: &SectionId) -> bool {
        self.sections_tree.holds(section)
    }

    pub fn title_of(&self, section: &SectionId) -> Option<&SectionTitle> {
        self.sections_tree.title_of(section)
    }

    pub fn parent_of(&self, section: &SectionId) -> Option<SectionId> {
        self.sections_tree.parent_of(section).copied()
    }

    pub fn children_of(&self, section: &SectionId) -> Vec<SectionId> {
        self.sections_tree.children_of(section).to_vec()
    }

    pub fn children(&self) -> &[SectionId] {
        self.sections_tree.top()
    }

    pub fn attachments_in(&self, section: &SectionId) -> Vec<Attachment> {
        self.sections_tree.attachments_in(section).to_vec()
    }

    pub fn section_holding(&self, attachment: &Attachment) -> Option<SectionId> {
        self.sections_tree.section_holding(attachment).copied()
    }

    pub fn sections(&self) -> Vec<PlacedSection> {
        self.sections_tree.placed()
    }

    pub fn attachments(&self) -> Vec<Attachment> {
        self.sections()
            .into_iter()
            .flat_map(|placed| placed.attachments)
            .collect()
    }

    pub fn reading_order(&self) -> Vec<SceneLink> {
        self.sections()
            .into_iter()
            .flat_map(|placed| placed.attachments)
            .filter_map(|held| match held {
                Attachment::Scene(scene) => Some(scene),
                Attachment::Idea(_) => None,
            })
            .collect()
    }

    /// The sections the outline removed and still remembers, the oldest first.
    pub fn removed(&self) -> &[RemovedSection] {
        &self.removed
    }

    /// Since when the outline remembers a removed section, the one removed first.
    pub fn oldest_removal(&self) -> Option<OffsetDateTime> {
        self.removed.iter().map(|removed| removed.removed_at).min()
    }

    /// The section as it stands, as the outline remembers it once removed.
    fn as_removed(&self, section: &SectionId, at: OffsetDateTime) -> Option<RemovedSection> {
        let under = self.parent_of(section);
        let siblings = match under {
            Some(parent) => self.sections_tree.children_of(&parent),
            None => self.sections_tree.top(),
        };
        let rank = siblings.iter().position(|sibling| sibling == section)?;

        Some(RemovedSection {
            section: *section,
            under,
            after: rank.checked_sub(1).map(|elder| siblings[elder]),
            title: self.title_of(section)?.clone(),
            children: self.children_of(section),
            attachments: self.attachments_in(section),
            removed_at: at,
        })
    }

    /// Remembers the removed section, forgetting what was removed too long before it,
    /// and the oldest while it remembers too many.
    fn remember(&mut self, removed: RemovedSection) {
        let since = removed.removed_at - REMEMBERED_FOR;
        self.removed
            .retain(|kept| kept.section != removed.section && kept.removed_at > since);
        self.removed.push(removed);
        let over = self.removed.len().saturating_sub(REMEMBERED_REMOVALS);
        self.removed.drain(..over);
    }

    /// The removed section as the outline remembers it, unless it was removed too long before `at`.
    fn remembered(&self, section: &SectionId, at: OffsetDateTime) -> Option<&RemovedSection> {
        self.removed
            .iter()
            .rev()
            .find(|removed| &removed.section == section)
            .filter(|removed| removed.removed_at + REMEMBERED_FOR > at)
    }

    /// Adds the section with its id where it was removed, moves the sections that were inside it
    /// back in, and attaches what was attached to it, each told by the event it would be told by
    /// on its own.
    fn restored(
        &self,
        section: SectionId,
        at: OffsetDateTime,
    ) -> Result<Vec<OutlineEvent>, OutlineError> {
        if self.holds(&section) {
            return Err(OutlineError::AlreadyThere);
        }
        let Some(RemovedSection {
            under,
            after,
            title,
            children,
            attachments,
            ..
        }) = self.remembered(&section, at).cloned()
        else {
            return Err(OutlineError::NotRemoved);
        };
        let mut reshaped = self.sections_tree.clone();
        reshaped.add(section, under, after.as_ref(), title.clone())?;
        let mut decided = vec![OutlineEvent::SectionAdded {
            section,
            under,
            after,
            title,
        }];

        let mut behind = None;
        for child in children {
            reshaped.move_to(&child, Some(section), behind.as_ref())?;
            decided.push(OutlineEvent::SectionMoved {
                section: child,
                under: Some(section),
                after: behind,
            });
            behind = Some(child);
        }

        let mut behind = None;
        for attachment in attachments {
            if let Some(from) = reshaped.section_holding(&attachment).copied() {
                decided.push(OutlineEvent::Detached {
                    attachment: attachment.clone(),
                    from,
                });
            }
            reshaped.attach(attachment.clone(), &section, behind.as_ref())?;
            decided.push(OutlineEvent::Attached {
                attachment: attachment.clone(),
                to: section,
                after: behind.replace(attachment),
            });
        }
        self.assert_within_limits(&reshaped)?;

        Ok(decided)
    }

    /// Stops a debug build when a change the outline decided on did not fit, as it never should.
    fn kept(change: Result<(), Unfit>) {
        debug_assert!(change.is_ok(), "a decided change should fit: {change:?}");
    }
}

impl Event for OutlineEvent {
    fn name(&self) -> EventName {
        match self {
            Self::Started { .. } => STARTED,
            Self::SectionAdded { .. } => SECTION_ADDED,
            Self::SectionRetitled { .. } => SECTION_RETITLED,
            Self::SectionMoved { .. } => SECTION_MOVED,
            Self::SectionPromoted { .. } => SECTION_PROMOTED,
            Self::SectionDemoted { .. } => SECTION_DEMOTED,
            Self::SectionRemoved { .. } => SECTION_REMOVED,
            Self::Attached { .. } => ATTACHED,
            Self::Detached { .. } => DETACHED,
            Self::RemovedForgotten { .. } => REMOVED_FORGOTTEN,
            Self::Discarded => DISCARDED,
            Self::Snapshotted { .. } => SNAPSHOTTED,
        }
    }

    fn version(&self) -> Version {
        Version::ZERO
    }

    fn is_snapshot(&self) -> bool {
        matches!(self, Self::Snapshotted { .. })
    }
}

impl Aggregate for Outline {
    type Command = OutlineCommand;
    type Event = OutlineEvent;
    type Error = OutlineError;

    const KIND: AggregateType = KIND;

    fn context(&self) -> AggregateContext {
        AggregateContext::default().with(context::PROJECT, self.project.to_string())
    }

    fn begin(command: OutlineCommand, _agent: &Agent) -> Result<Vec<OutlineEvent>, OutlineError> {
        match command {
            OutlineCommand::Start { project } => Ok(vec![OutlineEvent::Started { project }]),
            _ => Err(OutlineError::NotStartedYet),
        }
    }

    fn from_first(event: &OutlineEvent, _metadata: &EventMetadata) -> Option<Self> {
        match event {
            OutlineEvent::Started { project } => Some(Self {
                project: project.clone(),
                sections_tree: Tree::new(),
                removed: Vec::new(),
                discarded: false,
            }),
            OutlineEvent::Snapshotted {
                project,
                sections,
                removed,
                discarded,
            } => Some(Self {
                project: project.clone(),
                sections_tree: Tree::of(sections.iter().cloned()),
                removed: removed.clone(),
                discarded: *discarded,
            }),
            _ => None,
        }
    }

    fn decide(
        &self,
        command: OutlineCommand,
        _agent: &Agent,
    ) -> Result<Vec<OutlineEvent>, OutlineError> {
        if self.discarded {
            return Err(OutlineError::Discarded);
        }

        match command {
            OutlineCommand::Start { .. } => Err(OutlineError::AlreadyStarted),
            OutlineCommand::Discard => Ok(vec![OutlineEvent::Discarded]),
            OutlineCommand::Add {
                section,
                under,
                after,
                title,
            } => {
                self.sections_tree
                    .assert_addable(&section, under.as_ref(), after.as_ref())?;
                let mut reshaped = self.sections_tree.clone();
                reshaped.add(section, under, after.as_ref(), title.clone())?;
                self.assert_within_limits(&reshaped)?;

                Ok(vec![OutlineEvent::SectionAdded {
                    section,
                    under,
                    after,
                    title,
                }])
            }
            OutlineCommand::Retitle { section, title } => {
                self.sections_tree.assert_holds(&section)?;

                if self.title_of(&section) == Some(&title) {
                    return Ok(Vec::new());
                }

                Ok(vec![OutlineEvent::SectionRetitled { section, title }])
            }
            OutlineCommand::Move {
                section,
                under,
                after,
            } => {
                self.sections_tree
                    .assert_movable(&section, under.as_ref(), after.as_ref())?;
                let mut reshaped = self.sections_tree.clone();
                reshaped.move_to(&section, under, after.as_ref())?;
                self.assert_within_limits(&reshaped)?;

                Ok(vec![OutlineEvent::SectionMoved {
                    section,
                    under,
                    after,
                }])
            }
            OutlineCommand::Promote { section } => {
                self.sections_tree.assert_holds(&section)?;

                match self.parent_of(&section) {
                    None => Ok(Vec::new()),
                    Some(_) => Ok(vec![OutlineEvent::SectionPromoted { section }]),
                }
            }
            OutlineCommand::Demote { section } => {
                self.sections_tree.assert_holds(&section)?;

                match self.sections_tree.rank_of(&section) {
                    Some(0) | None => Ok(Vec::new()),
                    Some(_) => {
                        let mut reshaped = self.sections_tree.clone();
                        reshaped.demote(&section)?;
                        self.assert_within_limits(&reshaped)?;

                        Ok(vec![OutlineEvent::SectionDemoted { section }])
                    }
                }
            }
            OutlineCommand::Remove { section } => {
                self.sections_tree.assert_holds(&section)?;

                Ok(vec![OutlineEvent::SectionRemoved { section }])
            }
            OutlineCommand::Restore { section, at } => self.restored(section, at),
            OutlineCommand::ForgetRemoved { at } => {
                let sections: Vec<SectionId> = self
                    .removed
                    .iter()
                    .filter(|removed| removed.removed_at + REMEMBERED_FOR <= at)
                    .map(|removed| removed.section)
                    .collect();

                match sections.is_empty() {
                    true => Ok(Vec::new()),
                    false => Ok(vec![OutlineEvent::RemovedForgotten { sections }]),
                }
            }
            OutlineCommand::Attach {
                attachment,
                to,
                after,
            } => {
                self.sections_tree
                    .assert_attachable(&attachment, &to, after.as_ref())?;

                let mut decided = Vec::with_capacity(2);
                if let Some(from) = self.section_holding(&attachment) {
                    decided.push(OutlineEvent::Detached {
                        attachment: attachment.clone(),
                        from,
                    });
                }
                decided.push(OutlineEvent::Attached {
                    attachment,
                    to,
                    after,
                });

                Ok(decided)
            }
            OutlineCommand::Detach { attachment } => {
                let Some(from) = self.section_holding(&attachment) else {
                    return Err(OutlineError::NotAttached);
                };

                Ok(vec![OutlineEvent::Detached { attachment, from }])
            }
        }
    }

    fn apply(&mut self, event: &OutlineEvent, metadata: &EventMetadata) {
        match event {
            OutlineEvent::Started { .. } => {}
            OutlineEvent::Discarded => self.discarded = true,
            OutlineEvent::SectionAdded {
                section,
                under,
                after,
                title,
            } => {
                self.removed.retain(|removed| &removed.section != section);
                Self::kept(
                    self.sections_tree
                        .add(*section, *under, after.as_ref(), title.clone()),
                )
            }
            OutlineEvent::SectionRetitled { section, title } => {
                Self::kept(self.sections_tree.retitle(section, title.clone()))
            }
            OutlineEvent::SectionMoved {
                section,
                under,
                after,
            } => Self::kept(self.sections_tree.move_to(section, *under, after.as_ref())),
            OutlineEvent::SectionPromoted { section } => {
                Self::kept(self.sections_tree.promote(section))
            }
            OutlineEvent::SectionDemoted { section } => {
                Self::kept(self.sections_tree.demote(section))
            }
            OutlineEvent::SectionRemoved { section } => {
                if let Some(removed) = self.as_removed(section, metadata.occurred_at) {
                    self.remember(removed);
                }
                Self::kept(self.sections_tree.remove(section))
            }
            OutlineEvent::Attached {
                attachment,
                to,
                after,
            } => Self::kept(
                self.sections_tree
                    .attach(attachment.clone(), to, after.as_ref()),
            ),
            OutlineEvent::Detached { attachment, .. } => {
                Self::kept(self.sections_tree.detach(attachment))
            }
            OutlineEvent::RemovedForgotten { sections } => self
                .removed
                .retain(|removed| !sections.contains(&removed.section)),
            OutlineEvent::Snapshotted {
                project,
                sections,
                removed,
                discarded,
            } => {
                self.project = project.clone();
                self.sections_tree = Tree::of(sections.iter().cloned());
                self.removed = removed.clone();
                self.discarded = *discarded;
            }
        }
    }

    fn has_ended(&self) -> bool {
        self.discarded
    }

    fn snapshot(&self) -> OutlineEvent {
        OutlineEvent::Snapshotted {
            project: self.project.clone(),
            sections: self.sections(),
            removed: self.removed.clone(),
            discarded: self.discarded,
        }
    }
}
